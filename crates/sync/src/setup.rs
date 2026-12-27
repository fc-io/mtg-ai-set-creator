//! Making a set shareable: its history moves from the app's own
//! `.mtg/history.git` into a normal `<set>/.git` (every version kept),
//! with a `.gitignore` for what isn't the set's (`.mtg/`, `export/`), a
//! `README.md` if it has none ([`crate::readme`]), a
//! remote (`origin`, the GitHub repository) and the person's name on
//! commits; or a set cloned from GitHub. Either way the repository is
//! marked `mtg.sync = true`, which makes the history commit there
//! (`card::history::is_shared`).
//!
//! A set inside another git repository (the sample set, inside the app's)
//! can't have a `.git` of its own without confusing that one, so sharing
//! it is refused ([`enclosing_repo`]); the app offers to share a copy
//! ([`share_copy`]), and goes on in the copy.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use anyhow::{Context as _, bail};
use card::history::{self, History};

use crate::engine::{self, BRANCH};
use crate::git::{self, Auth, Repo};
use crate::kind::Kind;
use crate::progress::Progress;

/// The `.gitignore` a shared set starts with.
pub const GITIGNORE: &str = "# Card Set Creator (with AI integration): the app's caches, session and archive, and exports.\n\
.mtg/\nexport/\n.DS_Store\n*.partial\n";

/// Who commits: the GitHub account's name and its no-reply email.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

impl Identity {
    /// GitHub's private email for the account (`<id>+<login>@users.noreply.github.com`).
    pub fn github(login: &str, id: u64, name: Option<&str>) -> Self {
        let name = name.map(str::trim).filter(|name| !name.is_empty()).unwrap_or(login);
        Self { name: name.to_string(), email: format!("{id}+{login}@users.noreply.github.com") }
    }
}

/// Sets the repository's name and email for commits.
pub fn set_identity(repo: &Repo, identity: &Identity) -> anyhow::Result<()> {
    if repo.config("user.name").as_deref() != Some(identity.name.as_str()) {
        repo.set_config("user.name", &identity.name)?;
    }
    if repo.config("user.email").as_deref() != Some(identity.email.as_str()) {
        repo.set_config("user.email", &identity.email)?;
    }
    Ok(())
}

/// The git repository `root` sits inside, if it isn't `root`'s own.
pub fn enclosing_repo(root: &Path) -> Option<PathBuf> {
    if root.join(".git").exists() {
        return None;
    }
    let output = git::command(None).args(["rev-parse", "--show-toplevel"]).current_dir(root).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let top = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let canonical = card::platform::canonical_or_same;
    (canonical(&top) != canonical(root)).then_some(top)
}

/// The GitHub `owner/name` of a remote URL (`https://github.com/o/r.git`,
/// `git@github.com:o/r.git`).
pub fn github_slug(url: &str) -> Option<(String, String)> {
    card::git_safety::github_slug(url)
}

/// The clone URL of `owner/name`.
pub fn github_url(owner: &str, name: &str) -> String {
    format!("https://github.com/{owner}/{name}.git")
}

/// Makes the set at `root` shared with `url`: its history moved into
/// `.git` (or its own `.git` adopted), a `.gitignore`, the remote and
/// `identity`; `history` is opened again on `.git`. The old
/// `.mtg/history.git`, if its history moved, to be put in the Trash.
pub fn share(root: &Path, history: &Mutex<History>, url: &str, identity: &Identity) -> anyhow::Result<Option<PathBuf>> {
    card::magic_set::check_shareable(root)?;
    if !git::available() {
        bail!(git::NO_GIT);
    }
    if let Some(outer) = enclosing_repo(root) {
        if Kind::of(root) == Some(Kind::Format) {
            bail!(
                "The Play library is inside another Git repository ({}), so its formats can't be shared.",
                outer.display()
            );
        }
        bail!(
            "This set is inside another Git repository ({}). Share a copy of it instead, in a folder of its own.",
            outer.display()
        );
    }
    let mut guard = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    engine::commit_local(&guard)?;
    let repo = Repo::new(root);
    let old = root.join(history::APP_DIR).join("history.git");
    let mut moved = None;
    if !repo.exists() {
        if old.join("HEAD").is_file() {
            copy_dir(&old, repo.git_dir()).context("couldn't copy the history")?;
            repo.set_config("core.bare", "false")?;
            moved = Some(old);
        } else {
            git::output(
                {
                    let mut command = git::command(None);
                    command.args(["init", "-q", &format!("--initial-branch={BRANCH}")]).arg(root);
                    command
                },
                "init",
            )?;
        }
    }
    // The branch is `main`, whatever it was called.
    if repo.rev("HEAD").is_some() && repo.git(&["symbolic-ref", "--short", "HEAD"])?.trim() != BRANCH {
        repo.git(&["branch", "-M", BRANCH])?;
    } else if repo.rev("HEAD").is_none() {
        repo.git(&["symbolic-ref", "HEAD", &format!("refs/heads/{BRANCH}")])?;
    }
    // A bare history has no index: make one from HEAD.
    if repo.rev("HEAD").is_some() {
        repo.git(&["reset", "-q"])?;
    }
    mark(&repo, url, identity)?;
    crate::readme::write_new(root, url).context("couldn't write the README")?;
    *guard = History::open(root)?;
    let changed = guard.changed_files()?;
    if !changed.is_empty() {
        guard.commit("Share on GitHub")?;
    }
    Ok(moved)
}

/// Marks the set's `.git` shared (`mtg.sync`) with `identity` on its
/// commits and `origin` at `url`, and writes the `.gitignore` if it has
/// none.
fn mark(repo: &Repo, url: &str, identity: &Identity) -> anyhow::Result<()> {
    repo.set_config("mtg.sync", "true")?;
    set_identity(repo, identity)?;
    set_remote(repo, url)?;
    let gitignore = repo.root.join(".gitignore");
    if gitignore.symlink_metadata().is_err() {
        card::project::atomic_write(&gitignore, GITIGNORE)?;
    }
    Ok(())
}

/// A set someone cloned from GitHub without the app (`git clone`, GitHub
/// Desktop, a copied folder): its own `.git` (not a folder inside a bigger
/// repository, see [`enclosing_repo`]) with `origin` on GitHub and a
/// `set.toml` (or a format's `format.toml`) at the top, but not marked `mtg.sync`, so it doesn't sync.
/// Its `owner/name`; the app offers to turn syncing on ([`turn_on`]).
pub fn github_copy(root: &Path) -> Option<(String, String)> {
    if history::is_shared(root) || !root.join(".git").join("HEAD").is_file() || Kind::of(root).is_none() {
        return None;
    }
    github_slug(&Repo::new(root).config("remote.origin.url")?)
}

/// Turns syncing on for a [`github_copy`]: marked as [`share`] marks a
/// set (`origin` set to the `https://` URL, which the app's sign-in can
/// push to), the history opened again on `.git`. The branch must be
/// `main`. Changes not yet committed stay, for the first sync; the app's
/// own `.mtg/history.git`, if the set had one, is left alone, as
/// [`share`] leaves it when the set has a `.git` already.
pub fn turn_on(root: &Path, history: &Mutex<History>, identity: &Identity) -> anyhow::Result<(String, String)> {
    let Some((owner, name)) = github_copy(root) else { bail!("this folder isn't a copy of a GitHub repository") };
    turn_on_with(root, history, &github_url(&owner, &name), identity)?;
    Ok((owner, name))
}

/// [`turn_on`] with `origin` at `url` (tests: a local bare repository).
pub fn turn_on_with(root: &Path, history: &Mutex<History>, url: &str, identity: &Identity) -> anyhow::Result<()> {
    card::magic_set::check_shareable(root)?;
    if !git::available() {
        bail!(git::NO_GIT);
    }
    let repo = Repo::new(root);
    match repo.git(&["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Ok(branch) if branch.trim() == BRANCH => {}
        Ok(branch) => bail!(
            "This folder is on the branch `{}`, and the app syncs `{BRANCH}`. Switch it to `{BRANCH}` (in GitHub \
             Desktop or `git switch {BRANCH}`), then turn on syncing.",
            branch.trim()
        ),
        Err(_) => bail!(
            "This folder isn't on a branch (a detached HEAD), and the app syncs `{BRANCH}`. Switch it to `{BRANCH}` \
             (`git switch {BRANCH}`), then turn on syncing."
        ),
    }
    let mut guard = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    // The private history keeps the last edits, and stays as it is.
    engine::commit_local(&guard)?;
    mark(&repo, url, identity)?;
    *guard = History::open(root)?;
    Ok(())
}

/// Stops sharing the set or format at `root`: its history goes back into
/// the app's own `.mtg/history.git`, every version kept, without the
/// remote, and nothing is synced from then on. What is on GitHub stays as
/// it is, for the others too; sharing with the same repository again
/// (Link) goes on from there. In a partial clone the old versions left on
/// GitHub are downloaded first. Refused while changes wait to be settled,
/// or a merge by hand isn't finished; nothing is changed then.
pub fn stop_sharing(root: &Path, history: &Mutex<History>) -> anyhow::Result<()> {
    let mut guard = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    if !history::is_shared(root) {
        bail!("this set isn't shared");
    }
    let repo = Repo::new(root);
    if crate::conflict::MergeState::load(root).is_some() || crate::conflict::MergeState::unreadable(root).is_some() {
        bail!("changes on both sides wait to be settled: resolve them first");
    }
    if let Some(op) = crate::unfinished::detect(&repo) {
        bail!("a git {} in this folder isn't finished: finish or abort it first", op.name());
    }
    engine::commit_local(&guard)?;
    guard.fetch_all().context("the old versions couldn't be downloaded from GitHub")?;
    let app = root.join(history::APP_DIR);
    std::fs::create_dir_all(&app)?;
    let own = app.join("history.git");
    if own.symlink_metadata().is_ok() {
        // The history from before it was shared, if one was left.
        let aside = (1..).map(|n| app.join(format!("history.git.before-sharing-{n}"))).find(|to| !to.exists());
        std::fs::rename(&own, aside.context("no place for the old history")?)?;
    }
    std::fs::rename(repo.git_dir(), &own).context("couldn't move the history back")?;
    *guard = History::open(root)?;
    Ok(())
}

/// Points `origin` at `url`, with `main` tracking it (so `git pull` works
/// in a terminal too).
pub fn set_remote(repo: &Repo, url: &str) -> anyhow::Result<()> {
    match repo.config("remote.origin.url") {
        Some(current) if current == url => {}
        Some(_) => repo.git(&["remote", "set-url", "origin", url]).map(drop)?,
        None => repo.git(&["remote", "add", "origin", url]).map(drop)?,
    }
    repo.set_config(&format!("branch.{BRANCH}.remote"), "origin")?;
    repo.set_config(&format!("branch.{BRANCH}.merge"), &format!("refs/heads/{BRANCH}"))
}

/// Clones `url` into `dest` (which must not exist or be empty), marked as
/// a shared set with `identity`: [`clone_with`] without progress.
pub fn clone(url: &str, dest: &Path, auth: Option<&Auth>, identity: &Identity) -> anyhow::Result<Repo> {
    clone_with(url, dest, auth, identity, &mut |_| {}, &AtomicBool::new(false))
}

/// Clones `url` into `dest` (which must not exist or be empty) as a
/// partial clone ([`crate::clone`]: old versions' files stay on GitHub
/// until read), with `on_progress` as it goes and stopped by `cancel`;
/// marked as a shared set with `identity`.
pub fn clone_with(
    url: &str,
    dest: &Path,
    auth: Option<&Auth>,
    identity: &Identity,
    on_progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> anyhow::Result<Repo> {
    if !git::available() {
        bail!(git::NO_GIT);
    }
    if dest.exists() && std::fs::read_dir(dest)?.next().is_some() {
        bail!("{} isn't empty", dest.display());
    }
    let repo = crate::clone::partial(url, dest, auth, on_progress, cancel)?;
    repo.set_config("mtg.sync", "true")?;
    set_identity(&repo, identity)?;
    if repo.rev("HEAD").is_some() && repo.git(&["symbolic-ref", "--short", "HEAD"])?.trim() != BRANCH {
        bail!("this repository's branch isn't `main`");
    }
    set_remote(&repo, url)?;
    Ok(repo)
}

/// Whether `remote` (a set's `origin`) is the repository at `url`: the
/// same GitHub `owner/name` however it's spelled (`https`/`ssh`, `.git`
/// or not, any case), else the same URL.
fn same_repository(remote: &str, url: &str) -> bool {
    match (github_slug(remote), github_slug(url)) {
        (Some((o1, n1)), Some((o2, n2))) => o1.eq_ignore_ascii_case(&o2) && n1.eq_ignore_ascii_case(&n2),
        _ => remote.trim_end_matches('/') == url.trim_end_matches('/'),
    }
}

/// A copy of `url` already at `dest`, as "Open from GitHub…" finds it
/// when the repository was opened there before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Existing {
    /// A set syncing with `url`, synced just now: how it went.
    Synced(engine::Outcome),
    /// A plain clone of `url` (not syncing yet, [`github_copy`]): opened
    /// as it is; the app offers to turn syncing on.
    Copy,
}

/// "Open from GitHub…" into a folder that already has the repository:
/// rather than refusing (the folder isn't empty) or downloading it again,
/// the copy there is brought up to date with GitHub ([`engine::sync`])
/// and opened. `None` when `dest` isn't a copy of `url` (missing, empty or
/// something else: [`clone_with`] decides).
pub fn update_existing(
    url: &str,
    dest: &Path,
    auth: Option<&Auth>,
    identity: &Identity,
) -> anyhow::Result<Option<Existing>> {
    if !dest.join(".git").join("HEAD").is_file() || Kind::of(dest).is_none() {
        return Ok(None);
    }
    let repo = Repo::new(dest);
    let Some(remote) = repo.config("remote.origin.url") else { return Ok(None) };
    if !same_repository(&remote, url) {
        return Ok(None);
    }
    if !history::is_shared(dest) {
        return Ok(github_copy(dest).map(|_| Existing::Copy));
    }
    set_identity(&repo, identity)?;
    let history = Mutex::new(History::open(dest)?);
    Ok(Some(Existing::Synced(engine::sync(&repo, &history, auth))))
}

/// Copies the set at `from` to `to` (a new folder), its history and
/// session too, without any `.git`.
pub fn copy_set(from: &Path, to: &Path) -> anyhow::Result<()> {
    if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        bail!("{} isn't empty", to.display());
    }
    Ok(copy_dir(from, to)?)
}

/// Whether `to` can take a copy of a set: missing or empty.
pub fn copy_target_free(to: &Path) -> bool {
    std::fs::read_dir(to).map_or(!to.exists(), |mut entries| entries.next().is_none())
}

/// Shares a copy of the set at `from` (one inside another repository,
/// which can't be shared itself) with `url`: copied to `to` with its
/// history ([`copy_set`]), then shared as [`share`] does. `from` is left
/// as it was. The copy's history, open on its `.git`.
pub fn share_copy(from: &Path, to: &Path, url: &str, identity: &Identity) -> anyhow::Result<Mutex<History>> {
    card::magic_set::check_shareable(from)?;
    copy_set(from, to)?;
    let history = Mutex::new(History::open(to).context("couldn't open the copy's history")?);
    if let Some(old) = share(to, &history, url, identity)? {
        // The copy's own copy of the history: it lives in .git now, and
        // the original still has its own.
        std::fs::remove_dir_all(old).ok();
    }
    Ok(history)
}

/// Shares a duplicate made by File ▸ Duplicate Set… (`card::duplicate`,
/// which leaves out the original's `.git` and `.mtg/`) with `url`, a new
/// repository: a fresh history, shared as [`share`] does, the README's
/// generated part naming the copy and its repository. The copy's
/// history, open on its `.git`; nothing links it to the original's.
pub fn share_duplicate(root: &Path, url: &str, identity: &Identity) -> anyhow::Result<Mutex<History>> {
    if root.join(".git").exists() || root.join(history::APP_DIR).exists() {
        bail!("{} isn't a fresh duplicate", root.display()); // slash-ok: a real path, shown as is
    }
    let history = Mutex::new(History::open(root).context("couldn't start the copy's history")?);
    if let Some(old) = share(root, &history, url, identity)? {
        // The history lives in .git now; this one was only just made.
        std::fs::remove_dir_all(old).ok();
    }
    if crate::readme::refresh(root).context("couldn't update the README")? == crate::readme::Change::Updated {
        let guard = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
        guard.commit("Update README")?;
    }
    Ok(history)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let kind = entry.file_type()?;
        let target = to.join(&name);
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "setup_copy_tests.rs"]
mod copy_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_github_urls() {
        let slug = |url| github_slug(url).map(|(o, n)| format!("{o}/{n}"));
        assert_eq!(slug("https://github.com/fc-io/my-set.git").as_deref(), Some("fc-io/my-set"));
        assert_eq!(slug("https://github.com/fc-io/my-set").as_deref(), Some("fc-io/my-set"));
        assert_eq!(slug("git@github.com:fc-io/my-set.git").as_deref(), Some("fc-io/my-set"));
        assert_eq!(slug("https://gitlab.com/a/b"), None);
        assert_eq!(slug("/tmp/remote.git"), None);
        assert_eq!(github_url("a", "b"), "https://github.com/a/b.git");
    }

    #[test]
    fn github_identity_uses_the_noreply_email() {
        let id = Identity::github("fclawbot", 42, None);
        assert_eq!(id, Identity { name: "fclawbot".into(), email: "42+fclawbot@users.noreply.github.com".into() });
        assert_eq!(Identity::github("anna", 7, Some("Anna K")).name, "Anna K");
    }
}
