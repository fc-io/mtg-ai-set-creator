//! Syncing a shared set with its GitHub repository: commit what changed,
//! fetch, bring their commits in, push. Their commits come in by a merge
//! (never a rebase: nothing already shared is rewritten, and conflicts are
//! settled once): a fast-forward when only they changed things, else a
//! merge made in memory with `git merge-tree`, so the files on disk only
//! change once the merge is whole. Files both sides changed merge field by
//! field when they can ([`crate::conflict::classify`]); the rest wait in a
//! [`MergeState`] for a person ([`finish`]), and nothing is pushed until
//! then. The set stays usable meanwhile: edits keep being committed
//! locally.
//!
//! The history (`card::history::History`) commits to the same repository
//! from other threads; everything that changes the index, `HEAD` or the
//! files holds its lock, the network doesn't.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context as _, anyhow, bail};
use card::history::History;

use crate::conflict::{Classified, FileConflict, Kind, MergeState, Resolution, classify, keep_both_path};
use crate::git::{self, Auth, Repo};
use crate::merge::FieldMerge;

/// The branch a set syncs (`main`).
pub const BRANCH: &str = "main";
const REMOTE_REF: &str = "refs/remotes/origin/main";

/// Where the set stands against what was last fetched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Files changed here and not yet pushed (committed or not).
    pub outgoing: usize,
    /// Files changed there and not yet brought in.
    pub incoming: usize,
    /// Files waiting in an unsettled merge.
    pub conflicts: usize,
    /// Whether there is a remote at all.
    pub shared: bool,
}

/// How a sync went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Done: the files their commits changed here, and whether anything
    /// was pushed.
    Synced {
        pulled: Vec<String>,
        pushed: bool,
    },
    /// Files to settle ([`MergeState`]); nothing was pushed.
    Conflicts(usize),
    /// No network: try again later.
    Offline(String),
    /// GitHub refused the token or the repository.
    Refused(String),
    /// The account may only read the repository: their commits came in
    /// (`pulled`), mine stay here until the owner invites it. Also when
    /// pushing was skipped ([`sync_with`]) with commits waiting.
    ReadOnly {
        pulled: Vec<String>,
    },
    Failed(String),
}

/// What bringing their commits in did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Integrated {
    Nothing,
    /// The files that changed here.
    Updated(Vec<String>),
    Conflicts(usize),
}

fn lock(history: &Mutex<History>) -> anyhow::Result<std::sync::MutexGuard<'_, History>> {
    history.lock().map_err(|_| anyhow!("the history is poisoned"))
}

/// Commits what changed ("Edit card/x.toml"), as the history does.
pub fn commit_local(history: &History) -> anyhow::Result<()> {
    let changed = history.changed_files()?;
    if !changed.is_empty() {
        history.commit(&card::history::describe("Edit", &changed))?;
    }
    Ok(())
}

/// The status, from the last fetch (no network).
pub fn status(repo: &Repo) -> Status {
    let shared = repo.config("remote.origin.url").is_some();
    let conflicts = MergeState::load(&repo.root).map(|state| state.files.len()).unwrap_or(0);
    let uncommitted = repo
        .git(&["status", "--porcelain", "-z", "--untracked-files=all"])
        .map(|out| {
            out.split('\0')
                .filter(|entry| !entry.is_empty())
                .filter(|entry| entry.len() > 3 && !entry.starts_with('R'))
                .map(|entry| entry[3..].to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let names = |range: &str| -> Vec<String> {
        repo.git(&["diff", "--name-only", "-z", "--no-renames", range])
            .map(|out| out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    };
    let (mut outgoing, incoming) = match (repo.rev("HEAD"), repo.rev(REMOTE_REF)) {
        (Some(_), Some(_)) => (names(&format!("{REMOTE_REF}...HEAD")), names(&format!("HEAD...{REMOTE_REF}")).len()),
        (Some(head), None) if shared => (
            repo.git(&["ls-tree", "-r", "--name-only", "-z", &head])
                .map(|out| out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect())
                .unwrap_or_default(),
            0,
        ),
        _ => (Vec::new(), 0),
    };
    for file in uncommitted {
        if !outgoing.contains(&file) {
            outgoing.push(file);
        }
    }
    Status { outgoing: outgoing.len(), incoming, conflicts, shared }
}

/// Fetches `main`; `Ok(false)` when the repository has no `main` yet
/// (just created).
fn fetch(repo: &Repo, auth: Option<&Auth>) -> anyhow::Result<bool> {
    let refspec = format!("+refs/heads/{BRANCH}:{REMOTE_REF}");
    match repo.git_auth(auth, &["fetch", "--quiet", "--no-tags", "origin", &refspec]) {
        Ok(_) => Ok(true),
        Err(err) if err.to_string().contains("couldn't find remote ref") => Ok(false),
        Err(err) => Err(err),
    }
}

/// Syncs once: commit, fetch, bring their commits in, push (again, if
/// someone pushed in between).
pub fn sync(repo: &Repo, history: &Mutex<History>, auth: Option<&Auth>) -> Outcome {
    sync_with(repo, history, auth, true)
}

/// [`sync`], pushing only if `push` (not while the set is known to be
/// read-only, so a refused push isn't tried every few minutes).
pub fn sync_with(repo: &Repo, history: &Mutex<History>, auth: Option<&Auth>, push: bool) -> Outcome {
    match sync_inner(repo, history, auth, push) {
        Ok(outcome) => outcome,
        Err(err) => {
            let message = format!("{err:#}");
            if git::is_offline(&message) {
                Outcome::Offline(message)
            } else if git::is_auth_error(&message) {
                Outcome::Refused(message)
            } else {
                Outcome::Failed(message)
            }
        }
    }
}

fn sync_inner(repo: &Repo, history: &Mutex<History>, auth: Option<&Auth>, push: bool) -> anyhow::Result<Outcome> {
    if repo.config("remote.origin.url").is_none() {
        bail!("this set isn't shared yet");
    }
    {
        let guard = lock(history)?;
        // The README's generated part follows the set's name and remote.
        if let Err(err) = crate::readme::refresh(&repo.root) {
            eprintln!("mtg-ai-set-creator: couldn't update {}: {err}", crate::readme::FILE);
        }
        commit_local(&guard)?;
    }
    let mut pulled = Vec::new();
    for _attempt in 0..3 {
        let has_remote = fetch(repo, auth)?;
        if let Some(state) = MergeState::load(&repo.root) {
            // Merged by hand meanwhile (`git merge` in a terminal): done.
            if repo.rev("HEAD").is_some_and(|head| repo.is_ancestor(&state.theirs, &head)) {
                MergeState::clear(&repo.root)?;
            } else {
                return Ok(Outcome::Conflicts(state.files.len()));
            }
        }
        if repo.git_dir().join("MERGE_HEAD").exists() {
            bail!("a merge started in another tool isn't finished: finish it there (git commit) or abort it");
        }
        if has_remote && let Some(theirs) = repo.rev(REMOTE_REF) {
            match integrate(repo, history, &theirs)? {
                Integrated::Nothing => {}
                Integrated::Updated(files) => pulled.extend(files),
                Integrated::Conflicts(count) => return Ok(Outcome::Conflicts(count)),
            }
        }
        let Some(head) = repo.rev("HEAD") else { return Ok(Outcome::Synced { pulled, pushed: false }) };
        if repo.rev(REMOTE_REF).as_deref() == Some(head.as_str()) {
            return Ok(Outcome::Synced { pulled, pushed: false });
        }
        if !push {
            return Ok(Outcome::ReadOnly { pulled });
        }
        let pushed = repo.git_auth(auth, &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{BRANCH}")]);
        match pushed {
            Ok(_) => {
                repo.git(&["update-ref", REMOTE_REF, &head])?;
                return Ok(Outcome::Synced { pulled, pushed: true });
            }
            // Someone pushed since the fetch: fetch and merge again.
            Err(err) if is_forbidden(&err.to_string()) => return Ok(Outcome::ReadOnly { pulled }),
            Err(err) if is_rejected(&err.to_string()) => continue,
            Err(err) => return Err(err),
        }
    }
    bail!("others kept pushing while this synced; try again")
}

/// A push GitHub refused for want of write access: its own words, or a
/// bare 403 with no sign of a bad token.
fn is_forbidden(message: &str) -> bool {
    git::is_no_write_access(message)
        || (message.contains("error: 403")
            && !message.to_lowercase().contains("authentication failed")
            && !message.to_lowercase().contains("invalid username or token"))
}

fn is_rejected(message: &str) -> bool {
    ["rejected", "fetch first", "non-fast-forward"].iter().any(|needle| message.contains(needle))
}

/// Brings commit `theirs` into `HEAD`: nothing, a fast-forward, a merge
/// made in memory, or conflicts saved for a person.
pub fn integrate(repo: &Repo, history: &Mutex<History>, theirs: &str) -> anyhow::Result<Integrated> {
    let guard = lock(history)?;
    commit_local(&guard)?;
    let Some(head) = repo.rev("HEAD") else {
        // Nothing here yet: take theirs.
        repo.git(&["update-ref", &format!("refs/heads/{BRANCH}"), theirs])?;
        repo.git(&["reset", "-q", "--hard", theirs])?;
        return Ok(Integrated::Updated(names_in(repo, theirs)?));
    };
    if repo.is_ancestor(theirs, &head) {
        return Ok(Integrated::Nothing);
    }
    if repo.is_ancestor(&head, theirs) {
        return fast_forward(repo, &head, theirs).map(Integrated::Updated);
    }
    let unrelated = repo.run(&["merge-base", &head, theirs])?.stdout.is_empty();
    let mut args = vec!["merge-tree", "--write-tree", "-z", "--no-messages"];
    if unrelated {
        args.push("--allow-unrelated-histories");
    }
    args.extend([head.as_str(), theirs]);
    let output = repo.run(&args)?;
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut fields = out.split('\0');
    let tree = fields.next().unwrap_or_default().trim().to_string();
    let them = their_name(repo, &head, theirs, None);
    match output.status.code() {
        Some(0) => {
            let merge = commit_tree(repo, &tree, &[&head, theirs], &format!("Merge changes from {them}"))?;
            fast_forward(repo, &head, &merge).map(Integrated::Updated)
        }
        Some(1) => {
            // `<mode> <oid> <stage>\t<path>` for each conflicted file.
            let mut stages: BTreeMap<String, [Option<String>; 3]> = BTreeMap::new();
            for field in fields.take_while(|field| !field.is_empty()) {
                let Some((info, path)) = field.split_once('\t') else { continue };
                let mut parts = info.split_whitespace();
                let (_mode, oid, stage) = (parts.next(), parts.next(), parts.next());
                let (Some(oid), Some(stage)) = (oid, stage.and_then(|stage| stage.parse::<usize>().ok())) else {
                    continue;
                };
                if (1..=3).contains(&stage) {
                    stages.entry(path.to_string()).or_default()[stage - 1] = Some(oid.to_string());
                }
            }
            let index = TempIndex::new(repo, &tree)?;
            let mut files = Vec::new();
            for (path, [base, mine, theirs_blob]) in stages {
                let bytes = |oid: &Option<String>| oid.as_ref().map(|oid| repo.blob(oid)).transpose();
                let (b, m, t) = (bytes(&base)?, bytes(&mine)?, bytes(&theirs_blob)?);
                match classify(&path, b.as_deref(), m.as_deref(), t.as_deref()) {
                    Classified::Auto(Some(merged)) => index.put(&path, &repo.write_blob(&merged)?)?,
                    Classified::Auto(None) => index.remove(&path)?,
                    Classified::Ask(kind) => files.push(FileConflict {
                        who: their_name(repo, &head, theirs, Some(&path)),
                        path,
                        base,
                        mine,
                        theirs: theirs_blob,
                        kind,
                        fields: Default::default(),
                        resolution: None,
                    }),
                }
            }
            let tree = index.write()?;
            if files.is_empty() {
                let merge = commit_tree(repo, &tree, &[&head, theirs], &format!("Merge changes from {them}"))?;
                return fast_forward(repo, &head, &merge).map(Integrated::Updated);
            }
            let count = files.len();
            MergeState { ours: head, theirs: theirs.to_string(), tree, their_name: them, files }.save(&repo.root)?;
            Ok(Integrated::Conflicts(count))
        }
        _ => bail!("git merge-tree failed: {}", String::from_utf8_lossy(&output.stderr).trim()),
    }
}

/// Moves `HEAD` and the files from `head` to its descendant `to`; the
/// files that changed.
fn fast_forward(repo: &Repo, head: &str, to: &str) -> anyhow::Result<Vec<String>> {
    let changed = repo.git(&["diff", "--name-only", "-z", "--no-renames", head, to])?;
    repo.git(&["merge", "--ff-only", "--quiet", to])?;
    Ok(changed.split('\0').filter(|name| !name.is_empty()).map(String::from).collect())
}

fn names_in(repo: &Repo, rev: &str) -> anyhow::Result<Vec<String>> {
    let out = repo.git(&["ls-tree", "-r", "--name-only", "-z", rev])?;
    Ok(out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect())
}

fn commit_tree(repo: &Repo, tree: &str, parents: &[&str], message: &str) -> anyhow::Result<String> {
    let mut args = vec!["commit-tree", tree, "-m", message];
    for parent in parents {
        args.extend(["-p", parent]);
    }
    Ok(repo.git(&args)?.trim().to_string())
}

/// Who made their side's newest change (to `path`, if given).
fn their_name(repo: &Repo, head: &str, theirs: &str, path: Option<&str>) -> String {
    let range = format!("{head}..{theirs}");
    let mut args = vec!["log", "-1", "--format=%an", &range];
    if let Some(path) = path {
        args.extend(["--", path]);
    }
    repo.git(&args)
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "they".to_string())
}

/// An index of its own (`.mtg/sync/index`) to build a merge's tree in.
struct TempIndex<'a> {
    repo: &'a Repo,
    path: std::path::PathBuf,
}

impl<'a> TempIndex<'a> {
    fn new(repo: &'a Repo, tree: &str) -> anyhow::Result<Self> {
        let path = repo.root.join(".mtg/sync/index");
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        std::fs::remove_file(&path).ok();
        let index = Self { repo, path };
        index.git(&["read-tree", tree])?;
        Ok(index)
    }

    fn git(&self, args: &[&str]) -> anyhow::Result<String> {
        self.repo.git_env(args, &[("GIT_INDEX_FILE", &self.path)])
    }

    fn put(&self, path: &str, oid: &str) -> anyhow::Result<()> {
        self.git(&["update-index", "--add", "--cacheinfo", &format!("100644,{oid},{path}")]).map(drop)
    }

    fn remove(&self, path: &str) -> anyhow::Result<()> {
        self.git(&["update-index", "--force-remove", "--", path]).map(drop)
    }

    fn write(&self) -> anyhow::Result<String> {
        Ok(self.git(&["write-tree"])?.trim().to_string())
    }
}

impl Drop for TempIndex<'_> {
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).ok();
    }
}

/// The text of a blob, if it is one.
pub fn text_of(repo: &Repo, oid: Option<&String>) -> Option<String> {
    let bytes = repo.blob(oid?).ok()?;
    String::from_utf8(bytes).ok()
}

/// The fields' merge of a [`Kind::Fields`] file.
pub fn field_merge(repo: &Repo, file: &FileConflict) -> Option<FieldMerge> {
    let base = text_of(repo, file.base.as_ref());
    FieldMerge::new(base.as_deref(), &text_of(repo, file.mine.as_ref())?, &text_of(repo, file.theirs.as_ref())?).ok()
}

/// Ends a merge whose files are all settled: its commit (mine and theirs
/// as parents), brought into `HEAD` as any of their commits is (`HEAD`
/// may have moved on since: edits made meanwhile merge in, and may
/// conflict again). The merge state is cleared.
pub fn finish(repo: &Repo, history: &Mutex<History>, state: &MergeState) -> anyhow::Result<Integrated> {
    let index = TempIndex::new(repo, &state.tree)?;
    let mut paths = names_in(repo, &state.tree)?;
    for file in &state.files {
        let blob = |oid: &Option<String>| -> anyhow::Result<()> {
            match oid {
                Some(oid) => index.put(&file.path, oid),
                None => index.remove(&file.path),
            }
        };
        let resolution = match &file.resolution {
            Some(resolution) => resolution.clone(),
            None if file.kind == Kind::Fields => {
                let merge = field_merge(repo, file).context("couldn't read the file's versions")?;
                if !file.is_resolved(Some(&merge)) {
                    bail!("{} still has fields to choose", file.path);
                }
                let mine = text_of(repo, file.mine.as_ref()).unwrap_or_default();
                let theirs = text_of(repo, file.theirs.as_ref()).unwrap_or_default();
                Resolution::Merged(file.merged_fields(&merge, &mine, &theirs)?)
            }
            None => bail!("{} isn't settled yet", file.path),
        };
        match resolution {
            Resolution::Mine => blob(&file.mine)?,
            Resolution::Theirs => blob(&file.theirs)?,
            Resolution::Restore => blob(if file.mine.is_some() { &file.mine } else { &file.theirs })?,
            Resolution::Delete => index.remove(&file.path)?,
            Resolution::Merged(text) => index.put(&file.path, &repo.write_blob(text.as_bytes())?)?,
            Resolution::KeepBoth => {
                blob(&file.mine)?;
                if let Some(theirs) = &file.theirs {
                    let mut existing = paths.clone();
                    existing.extend(names_in(repo, &state.ours).unwrap_or_default());
                    let other = keep_both_path(&file.path, &existing);
                    index.put(&other, theirs)?;
                    paths.push(other);
                }
            }
        }
    }
    let tree = index.write()?;
    drop(index);
    let message = format!("Merge changes from {}", state.their_name);
    let merge = commit_tree(repo, &tree, &[&state.ours, &state.theirs], &message)?;
    MergeState::clear(&repo.root)?;
    integrate(repo, history, &merge)
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
