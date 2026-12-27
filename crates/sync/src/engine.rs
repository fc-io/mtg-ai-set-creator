//! Syncing a shared set with its GitHub repository: commit what changed,
//! fetch, bring their commits in, push. Their commits come in by a merge
//! (never a rebase: nothing already shared is rewritten, and conflicts are
//! settled once): a fast-forward when only they changed things, else a
//! merge made in memory with `git merge-tree`, so the files on disk only
//! change once the merge is whole. Files both sides changed merge field by
//! field when they can ([`crate::conflict::classify`]); the rest wait in a
//! [`MergeState`] for a person ([`finish`]).
//!
//! A conflict holds back only its own files ([`crate::held`]): the merge
//! goes ahead and is pushed with *their* version of each conflicted file,
//! so GitHub never gets a half-merged file nor loses theirs, while the
//! file here keeps mine, out of commits, until settled. Everything else
//! keeps syncing both ways meanwhile; newer changes of theirs to a held
//! file refresh its "theirs", new conflicts join the same state. Settling
//! is a commit of its own on top, with the chosen versions.
//!
//! Nothing in the app's own folder, `.mtg/`, comes in: what is merged or
//! fast-forwarded to is their commit without it ([`crate::app_dir`]).
//!
//! The history (`card::history::History`) commits to the same repository
//! from other threads; everything that changes the index, `HEAD` or the
//! files holds its lock, the network doesn't.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use anyhow::{Context as _, anyhow, bail};
use card::history::History;

use crate::conflict::{Classified, FileConflict, Kind, MergeState, Resolution, classify, keep_both_path};
use crate::git::{self, Auth, Repo, Token};
use crate::held;
use crate::merge::FieldMerge;
use crate::unfinished::{self, HandOp};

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
    /// Since when (seconds since the Unix epoch; 0: unknown).
    pub conflicts_since: u64,
    /// A merge or rebase started by hand and not finished.
    pub unfinished: Option<HandOp>,
    /// Whether there is a remote at all.
    pub shared: bool,
    /// Folders a person put where the set's repository has a link (or,
    /// since, GitHub's file): kept on this computer, never uploaded, their
    /// files not counted in `outgoing` ([`crate::link_folders`]).
    pub kept_folders: Vec<String>,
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
    /// Synced as [`Outcome::Synced`], with `count` files waiting to be
    /// settled ([`MergeState`]), held back meanwhile.
    Conflicts {
        count: usize,
        pulled: Vec<String>,
        pushed: bool,
    },
    /// A merge or rebase started by hand in the set's folder isn't
    /// finished: nothing synced ([`crate::unfinished`]).
    Unfinished(HandOp),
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
    /// The files that changed here (held files aside: they keep mine).
    Updated(Vec<String>),
}

fn lock(history: &Mutex<History>) -> anyhow::Result<std::sync::MutexGuard<'_, History>> {
    history.lock().map_err(|_| anyhow!("the history is poisoned"))
}

/// Commits what changed ("Edit card/x.toml"), as the history does.
pub fn commit_local(history: &History) -> anyhow::Result<()> {
    // Marks that hide a file's changes from git, cleared first
    // (`card::history`), so what changed is all that changed.
    history.clear_marks_before_commit()?;
    let changed = history.changed_files()?;
    if !changed.is_empty() {
        history.commit(&card::history::describe_changes(history.root(), "Edit", &changed))?;
    }
    Ok(())
}

/// The status, from the last fetch (no network).
pub fn status(repo: &Repo) -> Status {
    let shared = repo.config("remote.origin.url").is_some();
    let state = MergeState::load(&repo.root);
    let conflicts = state.as_ref().map_or(0, |state| state.files.len());
    let conflicts_since = state.as_ref().map_or(0, |state| state.since);
    let held = card::history::held(&repo.root);
    // Nor a folder held back, or what it holds, by any name the disk
    // takes for it: never uploaded (`crate::link_folders`).
    let folders = crate::link_folders::listing(repo)
        .map(|out| card::history::Held::new(&repo.root, &out))
        .unwrap_or_else(|_| card::history::Held::none(&repo.root));
    let mut kept_folders = folders.paths();
    // And those held back with no link left in their place.
    for hold in card::history::holds(&repo.root) {
        if !kept_folders.iter().any(|kept| card::history::same_folder(&repo.root, kept, &hold)) {
            kept_folders.push(hold);
        }
    }
    // A rename changes two files: the new name and the old one.
    // Never a look inside a repository in the set's folder, which runs
    // git under that one's config (`card::git_safety`).
    let uncommitted: Vec<String> = repo
        .git(&["status", "--porcelain", "-z", "--untracked-files=all", "--ignore-submodules=all"])
        .map(|out| {
            card::git_status::parse(&out)
                .into_iter()
                .flat_map(|entry| std::iter::once(entry.path).chain(entry.from))
                .filter(|file| {
                    // Held, or in a held path the person made a folder.
                    let in_held = held.iter().any(|held| {
                        file.strip_prefix(held.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                    });
                    !in_held && !folders.contains(file)
                })
                .collect()
        })
        .unwrap_or_default();
    let names = |out: anyhow::Result<String>| -> BTreeSet<String> {
        out.map(|out| out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect()).unwrap_or_default()
    };
    let diff = |range: &str| names(repo.git(&["diff", "--name-only", "-z", "--no-renames", range]));
    let (mut outgoing, incoming) = match (repo.rev("HEAD"), repo.rev(REMOTE_REF)) {
        (Some(_), Some(_)) => (diff(&format!("{REMOTE_REF}...HEAD")), diff(&format!("HEAD...{REMOTE_REF}")).len()),
        (Some(head), None) if shared => (names(repo.git(&["ls-tree", "-r", "--name-only", "-z", &head])), 0),
        _ => (BTreeSet::new(), 0),
    };
    outgoing.extend(uncommitted);
    Status {
        outgoing: outgoing.len(),
        incoming,
        conflicts,
        conflicts_since,
        unfinished: unfinished::detect(repo),
        shared,
        kept_folders,
    }
}

/// Fetches `main`; `Ok(false)` when the repository has no `main` yet
/// (just created).
///
/// Until a fetch or push has left `origin/main` here (a set just shared,
/// duplicated or turned on), it first asks whether the repository has a
/// `main` at all ([`remote_has_branch`]) instead of fetching one that
/// isn't there: against an empty GitHub repository that fetch fails as
/// it should, but can then wait forever for its `git-remote-https`
/// helper, which waits for it in turn (seen with Apple Git 2.54). Once
/// `origin/main` is known, syncs fetch straight away.
fn fetch(repo: &Repo, token: Option<&Token>) -> anyhow::Result<bool> {
    if repo.rev(REMOTE_REF).is_none() && !remote_has_branch(repo, token)? {
        return Ok(false);
    }
    let refspec = format!("+refs/heads/{BRANCH}:{REMOTE_REF}");
    // Not into submodules, whatever `.gitmodules` says (`card::git`).
    match repo.git_auth(token, &["fetch", "--quiet", "--no-tags", "--no-recurse-submodules", "origin", &refspec]) {
        Ok(_) => Ok(true),
        // Gone since it was asked about, or since the last fetch.
        Err(err) if err.to_string().contains("couldn't find remote ref") => Ok(false),
        Err(err) => Err(err),
    }
}

/// Whether `origin` has `main`, from its list of refs (`git ls-remote`),
/// without fetching.
fn remote_has_branch(repo: &Repo, token: Option<&Token>) -> anyhow::Result<bool> {
    let branch = format!("refs/heads/{BRANCH}");
    let refs = repo.git_auth(token, &["ls-remote", "origin", &branch])?;
    Ok(refs.lines().any(|line| line.split('\t').nth(1) == Some(branch.as_str())))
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
        Ok(outcome) => {
            if matches!(outcome, Outcome::Synced { .. } | Outcome::Conflicts { .. } | Outcome::ReadOnly { .. }) {
                housekeep(repo);
            }
            outcome
        }
        // What failed on this computer, told as it is.
        Err(err) if err.downcast_ref::<crate::link_folders::Here>().is_some() => Outcome::Failed(format!("{err:#}")),
        Err(err) => {
            let message = format!("{err:#}");
            if git::is_offline(&message) {
                Outcome::Offline(message)
            } else if let Some(told) = crate::remote::ssh_problem(&message) {
                // ssh refused or asked: signing in to GitHub wouldn't help.
                Outcome::Failed(told)
            } else if git::is_auth_error(&message) {
                Outcome::Refused(message)
            } else if message.contains("transport '") && message.contains("not allowed") {
                // A git://, `ext::` or local `origin`: the app pins every
                // transport but https and ssh off (`card::git`).
                Outcome::Failed(format!(
                    "{message}\nThe app syncs with GitHub over https or ssh only: point origin at \
                     https://github.com/owner/name.git (in Terminal, in the set's folder: git remote set-url \
                     origin https://github.com/owner/name.git)"
                ))
            } else {
                Outcome::Failed(message)
            }
        }
    }
}

/// How many loose objects, and how many packs, make a shared set's
/// repository worth packing ([`housekeep`]): git's own `gc.auto` and
/// `gc.autoPackLimit` defaults (fewer in tests, which make them).
const LOOSE_LIMIT: u64 = if cfg!(test) { 60 } else { 6700 };
const PACK_LIMIT: u64 = if cfg!(test) { 3 } else { 50 };

/// How git packs in [`housekeep`]: git's defaults, over any packing or
/// compression setting a set brought (a huge `pack.window` or `pack.depth`
/// makes a repack take hours; a tiny `pack.packSizeLimit` makes a pack per
/// object; bitmaps and delta islands only cost). A `-c` here reaches the
/// `pack-objects` repack starts (tried: a set's `pack.window=0` packed
/// without deltas, the pin with them).
const PACKING: [&str; 14] = [
    "pack.window=10",
    "pack.depth=50",
    "pack.windowMemory=0",
    "pack.threads=0",
    "pack.compression=-1",
    "core.compression=-1",
    "core.bigFileThreshold=512m",
    "pack.packSizeLimit=0",
    "pack.deltaCacheSize=256m",
    "pack.deltaCacheLimit=1000",
    "pack.usePathWalk=false",
    "repack.writeBitmaps=false",
    "repack.useDeltaIslands=false",
    "repack.packKeptObjects=false",
];

/// Packs a shared set's repository when it needs it, as git's own
/// housekeeping would after a commit or fetch, which the app turns off
/// there (`card::git::SHARED_PINS`) so that nothing the set's settings say
/// runs it. Only packs: `git repack -d -l` puts the reachable loose objects
/// in a pack once there are [`LOOSE_LIMIT`] loose ones, and `-a -d -l -k`
/// puts all packs in one, unreachable objects included, once there are
/// [`PACK_LIMIT`] packs, or right away when what stayed loose is still
/// [`LOOSE_LIMIT`] (unreachable ones, which only it packs). Not
/// `git gc`, which expires reflogs, prunes unreachable objects and
/// worktrees and forgets rerere records under the repository's own
/// settings, some of which no command line can override (a set's
/// `gc."refs/heads/*".reflogExpire=now` wins over `-c gc.reflogExpire`,
/// tried): the person's safety net after a reset or rebase. Those stay
/// their own git's business, under their settings; nothing here deletes
/// anything that was there. Under git's packing defaults ([`PACKING`]), in
/// the foreground once a sync is through; mostly it finds nothing to do.
fn housekeep(repo: &Repo) {
    let counts = |repo: &Repo| -> Option<(u64, u64)> {
        let out = repo.git(&["count-objects", "-v"]).ok()?;
        let count =
            |key: &str| out.lines().find_map(|line| line.strip_prefix(key)?.trim().parse::<u64>().ok()).unwrap_or(0);
        Some((count("count:"), count("packs:")))
    };
    let repack = |all: bool| {
        let mut args: Vec<&str> = PACKING.iter().flat_map(|pin| ["-c", pin]).collect();
        args.extend(if all {
            &["repack", "-a", "-d", "-l", "-k", "-q"][..]
        } else {
            &["repack", "-d", "-l", "-q"][..]
        });
        if let Err(err) = repo.git(&args) {
            eprintln!("mtg-ai-set-creator: couldn't pack {}: {err:#}", repo.root.display());
        }
    };
    let Some((loose, packs)) = counts(repo) else { return };
    if packs >= PACK_LIMIT {
        repack(true);
    } else if loose >= LOOSE_LIMIT {
        repack(false);
        // What's still loose is unreachable, which only `-a -k` packs (and
        // keeps): once, rather than a small pack at every sync until there
        // are enough packs for that.
        if counts(repo).is_some_and(|(loose, _)| loose >= LOOSE_LIMIT) {
            repack(true);
        }
    }
}

fn sync_inner(repo: &Repo, history: &Mutex<History>, auth: Option<&Auth>, push: bool) -> anyhow::Result<Outcome> {
    if !card::git_check::installed() {
        bail!(git::no_git());
    }
    if repo.config("remote.origin.url").is_none() {
        bail!("this set isn't shared yet");
    }
    // Real Magic cards are never uploaded, whatever the folder is tied to
    // (`card::magic_set`). Asked again before the push, below: what comes
    // in may be such a set.
    let shareable =
        || card::magic_set::check_shareable(&repo.root).map_err(|why| crate::link_folders::Here(why.to_string()));
    if push {
        shareable()?;
    }
    // Nothing its settings or folder could make git do, the token
    // included (`card::git_safety`): checked on opening, and again here
    // since a sync may run long after.
    card::git_safety::check_shared(repo.git_dir())?;
    // Only where `remote.origin.url` says, and the token only over https
    // (`crate::remote`).
    let remote = crate::remote::check(repo)?;
    let (fetch_token, push_token) = (remote.fetch_token(auth), remote.push_token(auth));
    if let Some(op) = unfinished::detect(repo) {
        return Ok(Outcome::Unfinished(op));
    }
    {
        let guard = lock(history)?;
        // A clone from before `.mtg/` was left out stops tracking it.
        crate::app_dir::untrack(repo)?;
        // Only what a merge waiting holds back is held back.
        MergeState::reconcile_held(&repo.root)?;
        // The README's generated part follows the set's name and remote.
        if let Err(err) = crate::readme::refresh(&repo.root) {
            eprintln!("mtg-ai-set-creator: couldn't update {}: {err}", crate::readme::FILE);
        }
        // Their file back where a folder held over it is gone
        // (`crate::link_folders`), before a commit could see it missing.
        crate::link_folders::settle(repo);
        commit_local(&guard)?;
        // Marks a person set with their own Git, cleared before that
        // commit (or another since the last sync): told, once each.
        let cleared: Vec<crate::app_dir::Noted> =
            guard.take_marks_cleared().into_iter().map(crate::app_dir::Noted::MarkCleared).collect();
        crate::app_dir::note_or_log(&repo.root, &cleared);
        // A folder in a link's place, left out of that commit: told when
        // new, or holding something new (`crate::link_folders`).
        crate::link_folders::tell(repo);
    }
    // The person's changes are recorded here. Nothing goes up or is merged
    // with a git too old to merge, which would stop half way.
    git::ready()?;
    let mut pulled = Vec::new();
    for _attempt in 0..3 {
        let has_remote = fetch(repo, fetch_token.as_ref())?;
        if let Some(op) = unfinished::detect(repo) {
            return Ok(Outcome::Unfinished(op));
        }
        if has_remote
            && let Some(theirs) = repo.rev(REMOTE_REF)
            && let Integrated::Updated(files) = integrate(repo, history, &theirs)?
        {
            pulled.extend(files);
        }
        let Some(head) = repo.rev("HEAD") else { return Ok(synced(repo, pulled, false)) };
        if repo.rev(REMOTE_REF).as_deref() == Some(head.as_str()) {
            return Ok(synced(repo, pulled, false));
        }
        if !push {
            return Ok(Outcome::ReadOnly { pulled });
        }
        shareable()?;
        let pushed =
            repo.git_auth(push_token.as_ref(), &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{BRANCH}")]);
        match pushed {
            Ok(_) => {
                repo.git(&["update-ref", REMOTE_REF, &head])?;
                return Ok(synced(repo, pulled, true));
            }
            // Someone pushed since the fetch: fetch and merge again.
            Err(err) if is_forbidden(&err.to_string()) => return Ok(Outcome::ReadOnly { pulled }),
            Err(err) if is_rejected(&err.to_string()) => continue,
            Err(err) => return Err(err),
        }
    }
    bail!("others kept pushing while this synced; try again")
}

/// A sync that went through: [`Outcome::Synced`], or
/// [`Outcome::Conflicts`] while files wait.
fn synced(repo: &Repo, pulled: Vec<String>, pushed: bool) -> Outcome {
    match MergeState::load(&repo.root).map_or(0, |state| state.files.len()) {
        0 => Outcome::Synced { pulled, pushed },
        count => Outcome::Conflicts { count, pulled, pushed },
    }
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

/// Brings commit `theirs` into `HEAD`: nothing, a fast-forward or a merge
/// made in memory; files both changed that need a person join the
/// [`MergeState`] and are held back ([`crate::held`]). Never anything in
/// `.mtg/`: what comes in is `theirs` without it ([`crate::app_dir`]).
pub fn integrate(repo: &Repo, history: &Mutex<History>, theirs: &str) -> anyhow::Result<Integrated> {
    // Changes waiting to be settled that can't be read: nothing comes in
    // over them, or the files they hold would be committed as mine.
    if let Some(why) = MergeState::unreadable(&repo.root) {
        return Err(crate::link_folders::Here(MergeState::unreadable_message(&repo.root, &why)).into());
    }
    let guard = lock(history)?;
    let mut state = MergeState::load(&repo.root);
    // A merge saved by an older version waited whole: merged by hand
    // meanwhile (`git merge` in a terminal), it's done; else it's made
    // again below, its choices kept.
    let mut older = None;
    if let Some(old) = state.take_if(|state| !state.held) {
        if !repo.rev("HEAD").is_some_and(|head| repo.is_ancestor(&old.theirs, &head)) {
            older = Some(old);
        }
        MergeState::clear(&repo.root)?;
    }
    commit_local(&guard)?;
    let Some(head) = repo.rev("HEAD") else {
        // Nothing here yet: take theirs.
        let theirs = crate::app_dir::without(repo, theirs)?;
        repo.git(&["update-ref", &format!("refs/heads/{BRANCH}"), &theirs])?;
        repo.git(&["reset", "-q", "--hard", &theirs])?;
        crate::links::not_created(repo, None, &theirs);
        return Ok(Integrated::Updated(names_in(repo, &theirs)?));
    };
    // Theirs as it is (who made it), and without `.mtg/` (what comes in).
    let raw = theirs;
    let theirs = &if repo.is_ancestor(raw, &head) { raw.to_string() } else { crate::app_dir::without(repo, raw)? };
    let (target, new_files) = if repo.is_ancestor(theirs, &head) {
        (None, Vec::new())
    } else if repo.is_ancestor(&head, theirs) || only_app_dir_here(repo, &head, raw)? {
        (Some(theirs.to_string()), Vec::new())
    } else {
        let (merge, files) = merge(repo, &head, theirs, raw)?;
        (Some(merge), files)
    };
    let before = state.clone();
    let mut state = state.unwrap_or_else(|| MergeState {
        ours: head.clone(),
        theirs: theirs.to_string(),
        their_name: their_name(repo, &head, raw, None),
        held: true,
        since: now(),
        ..Default::default()
    });
    for mut file in new_files {
        if state.files.iter().any(|held| held.path == file.path) {
            continue;
        }
        let same = |old: &&FileConflict| (&old.path, &old.mine, &old.theirs) == (&file.path, &file.mine, &file.theirs);
        if let Some(old) = older.as_ref().and_then(|older| older.files.iter().find(same)) {
            (file.fields, file.resolution) = (old.fields.clone(), old.resolution.clone());
        }
        state.files.push(file);
    }
    let paths: Vec<String> = state.files.iter().map(|file| file.path.clone()).collect();
    let saved = held::read(&repo.root, &paths);
    if target.is_some() {
        state.theirs = theirs.to_string();
    }
    // Once HEAD holds theirs, the folder mine for each file waiting: the
    // files held back (`.mtg/sync/held`) written before HEAD moves, or a
    // crash in between would let the next sync commit mine over theirs
    // unasked. A crash after the write and before the move holds them
    // early: the next sync makes the same merge, finds them waiting
    // already, and moves on.
    let save = |state: &MergeState| -> anyhow::Result<()> {
        if state.files.is_empty() { MergeState::clear(&repo.root) } else { state.save(&repo.root) }
    };
    if target.is_some() {
        save(&state)?;
    }
    let mut changed = match &target {
        Some(target) => match held::move_to(repo, &head, target, &saved) {
            Ok(changed) => changed,
            Err(err) => {
                // HEAD didn't move: what waited before, as it was.
                if repo.rev("HEAD").as_deref() == Some(head.as_str()) {
                    match &before {
                        Some(before) => before.save(&repo.root)?,
                        None => MergeState::clear(&repo.root)?,
                    }
                }
                return Err(err);
            }
        },
        None => Vec::new(),
    };
    save(&state)?;
    changed.retain(|path| !saved.contains_key(path));
    changed.extend(held::refresh(repo, &mut state, &saved)?);
    save(&state)?;
    // Links that came in as placeholders (`crate::links`), and a folder
    // held back over what came in at its path (`crate::link_folders`):
    // told, never failing the sync.
    if let Some(target) = &target {
        crate::links::not_created(repo, Some(&head), target);
        crate::link_folders::tell(repo);
    }
    Ok(if changed.is_empty() && target.is_none() { Integrated::Nothing } else { Integrated::Updated(changed) })
}

/// Whether all `head` has that `raw` (their commit) hasn't is `.mtg/`
/// left out: a computer that can't push keeps a commit leaving it out
/// ([`crate::app_dir::without`]) while GitHub still has it, which theirs
/// without it, made the same way, replaces, rather than a merge each time
/// GitHub changes.
fn only_app_dir_here(repo: &Repo, head: &str, raw: &str) -> anyhow::Result<bool> {
    let Ok(base) = repo.git(&["merge-base", head, raw]) else { return Ok(false) };
    let out = repo.git(&["diff", "--name-only", "-z", "--no-renames", base.trim(), head])?;
    let mut paths = out.split('\0').filter(|path| !path.is_empty()).peekable();
    Ok(paths.peek().is_some() && paths.all(crate::app_dir::is_app_path))
}

/// Merges `theirs` into `head` in memory: the merge commit, with their
/// version of each file a person has to settle, and those files. Who made
/// them is read from `raw`, their commit before `.mtg/` was left out.
fn merge(repo: &Repo, head: &str, theirs: &str, raw: &str) -> anyhow::Result<(String, Vec<FileConflict>)> {
    let unrelated = repo.run(&["merge-base", head, theirs])?.stdout.is_empty();
    let mut args = vec!["merge-tree", "--write-tree", "-z", "--no-messages"];
    if unrelated {
        args.push("--allow-unrelated-histories");
    }
    args.extend([head, theirs]);
    let output = repo.run(&args)?;
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut fields = out.split('\0');
    let tree = fields.next().unwrap_or_default().trim().to_string();
    let message = format!("Merge changes from {}", their_name(repo, head, raw, None));
    match output.status.code() {
        Some(0) => Ok((commit_tree(repo, &tree, &[head, theirs], &message)?, Vec::new())),
        Some(1) => {
            // `<mode> <oid> <stage>\t<path>` for each conflicted file.
            let mut stages: BTreeMap<String, [Option<Entry>; 3]> = BTreeMap::new();
            for field in fields.take_while(|field| !field.is_empty()) {
                let Some((info, path)) = field.split_once('\t') else { continue };
                let mut parts = info.split_whitespace();
                let (mode, oid, stage) = (parts.next(), parts.next(), parts.next());
                let (Some(mode), Some(oid), Some(stage)) =
                    (mode, oid, stage.and_then(|stage| stage.parse::<usize>().ok()))
                else {
                    continue;
                };
                if (1..=3).contains(&stage) {
                    let entry = Entry { mode: mode.to_string(), oid: oid.to_string() };
                    stages.entry(path.to_string()).or_default()[stage - 1] = Some(entry);
                }
            }
            let index = TempIndex::new(repo, &tree)?;
            // A link against a file: git put one side at `<path>~<commit>`;
            // back at its path, as one conflict.
            let moved: Vec<(String, String)> = stages
                .keys()
                .filter_map(|path| {
                    let (original, label) = path.rsplit_once('~')?;
                    ((label == head || label == theirs) && stages.contains_key(original))
                        .then(|| (path.clone(), original.to_string()))
                })
                .collect();
            for (moved, original) in moved {
                index.remove(&moved)?;
                let entries = stages.remove(&moved).unwrap_or_default();
                let at = stages.entry(original).or_default();
                for (slot, entry) in at.iter_mut().zip(entries) {
                    if entry.is_some() {
                        *slot = entry;
                    }
                }
            }
            let mut files = Vec::new();
            let mut links = Vec::new();
            // A file against a folder at its path (one side made it one, or
            // put a file where one was): git put the file's side at
            // `<path>~<commit>`, the folder at the path. That side's file,
            // changed there, is kept beside the folder at a free name in the
            // merge itself, and told: never dropped, nor at a `~` name.
            let beside: Vec<String> = stages
                .keys()
                .filter(|path| {
                    path.rsplit_once('~').is_some_and(|(original, label)| {
                        (label == head || label == theirs) && !stages.contains_key(original)
                    })
                })
                .cloned()
                .collect();
            if !beside.is_empty() {
                let names = names_in(repo, &tree)?;
                let taken: BTreeSet<String> = names.iter().map(|name| name.to_lowercase()).collect();
                for moved in beside {
                    let [_, mine, theirs_entry] = stages.remove(&moved).unwrap_or_default();
                    let (original, label) = moved.rsplit_once('~').unwrap_or((&moved, ""));
                    let mine_moved = label == head;
                    index.remove(&moved)?;
                    let Some(entry) = (if mine_moved { mine } else { theirs_entry }) else { continue };
                    let to = crate::link_folders::aside_name(&repo.root, original, &names, &taken)?;
                    index.put(&to, &entry.mode, &entry.oid)?;
                    let (path, to) = (original.to_string(), to);
                    links.push(if mine_moved {
                        crate::app_dir::Noted::MineBesideTheirFolder { path, to }
                    } else {
                        crate::app_dir::Noted::TheirsBesideMyFolder { path, to }
                    });
                }
            }
            for (path, [base, mine, theirs_entry]) in stages {
                // Mine or theirs a link (or a repository): nobody can see
                // or settle that in the app. A link only in the base is
                // not: two files (a page written in a placeholder, either
                // side) or a file and nothing are asked about as any.
                if [&mine, &theirs_entry].iter().any(|entry| entry.as_ref().is_some_and(|entry| !entry.is_file())) {
                    // The file, if one side has a file and the other a
                    // link; else theirs as it is.
                    let file_of_mine = mine.as_ref().is_some_and(Entry::is_file)
                        && theirs_entry.as_ref().is_some_and(|entry| !entry.is_file());
                    let kept = if file_of_mine { &mine } else { &theirs_entry };
                    match kept {
                        Some(entry) => index.put(&path, &entry.mode, &entry.oid)?,
                        None => index.remove(&path)?,
                    }
                    links.push(if file_of_mine {
                        crate::app_dir::Noted::LinkFileKept(path)
                    } else {
                        crate::app_dir::Noted::LinkTheirsKept(path)
                    });
                    continue;
                }
                let bytes = |entry: &Option<Entry>| entry.as_ref().map(|entry| repo.blob(&entry.oid)).transpose();
                // A repository (`160000`) only in the base has no bytes: no
                // file there to merge from.
                let base_file = base.clone().filter(|entry| entry.mode != "160000");
                let (mut b, m, t) = (bytes(&base_file)?, bytes(&mine)?, bytes(&theirs_entry)?);
                if b.is_none() && path == card::play::COLLECTION_FILE {
                    b = old_collection_file(repo, head, theirs);
                }
                // The file's mode (executable or not): theirs where they
                // changed it, else mine.
                let mode = match (&base, &mine, &theirs_entry) {
                    (Some(base), Some(mine), Some(theirs)) if theirs.mode == base.mode => mine.mode.as_str(),
                    (_, _, Some(theirs)) => theirs.mode.as_str(),
                    (_, Some(mine), None) => mine.mode.as_str(),
                    _ => "100644",
                };
                match classify(&path, b.as_deref(), m.as_deref(), t.as_deref()) {
                    Classified::Auto(Some(merged)) => index.put(&path, mode, &repo.write_blob(&merged)?)?,
                    Classified::Auto(None) => index.remove(&path)?,
                    Classified::Ask(kind) => {
                        // Theirs goes ahead; mine waits here.
                        match &theirs_entry {
                            Some(entry) => index.put(&path, &entry.mode, &entry.oid)?,
                            None => index.remove(&path)?,
                        }
                        files.push(FileConflict {
                            who: their_name(repo, head, raw, Some(&path)),
                            path,
                            base: base.map(|entry| entry.oid),
                            mine: mine.map(|entry| entry.oid),
                            theirs: theirs_entry.map(|entry| entry.oid),
                            kind,
                            fields: Default::default(),
                            resolution: None,
                            draft: None,
                        });
                    }
                }
            }
            // Told in the status, as what a sync left out (`crate::app_dir`).
            crate::app_dir::note_or_log(&repo.root, &links);
            let tree = index.write()?;
            Ok((commit_tree(repo, &tree, &[head, theirs], &message)?, files))
        }
        _ => bail!("git merge-tree failed: {}", String::from_utf8_lossy(&output.stderr).trim()),
    }
}

/// What `collection.toml` would have been where `mine` and `theirs` parted,
/// for one both made since: its name was in `format.toml` until then. So one
/// who has renamed the collection and one who only moved it over agree.
fn old_collection_file(repo: &Repo, mine: &str, theirs: &str) -> Option<Vec<u8>> {
    let base = repo.git(&["merge-base", mine, theirs]).ok()?;
    let format = repo.git(&["show", &format!("{}:{}", base.trim(), card::play::FORMAT_FILE)]).ok()?;
    let name = card::play::Format::parse(&format).old_name?;
    Some(card::play::Collection { name, ..Default::default() }.to_toml().into_bytes())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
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

/// One side's version of a conflicted path in [`merge`]: its mode and
/// object.
#[derive(Clone, Debug, Default)]
struct Entry {
    mode: String,
    oid: String,
}

impl Entry {
    /// A file (`100644`, `100755`), not a link or a repository.
    fn is_file(&self) -> bool {
        matches!(self.mode.as_str(), "100644" | "100755")
    }
}

/// An index of its own (`.mtg/sync/index`) to build a merge's tree in
/// (or the tree a move starts from, `crate::link_folders`).
pub(crate) struct TempIndex<'a> {
    repo: &'a Repo,
    path: std::path::PathBuf,
}

impl<'a> TempIndex<'a> {
    pub(crate) fn new(repo: &'a Repo, tree: &str) -> anyhow::Result<Self> {
        // In folders of the app's own, never through a link.
        let path = card::app_dir::real_dir(&repo.root, "sync")?.join("index");
        std::fs::remove_file(&path).ok();
        let index = Self { repo, path };
        index.git(&["read-tree", tree])?;
        Ok(index)
    }

    fn git(&self, args: &[&str]) -> anyhow::Result<String> {
        self.repo.git_env(args, &[("GIT_INDEX_FILE", &self.path)])
    }

    /// `oid` at `path` with `mode`: a file's (`100644`, `100755`) or a
    /// link's (`120000`), as the side it comes from has it.
    pub(crate) fn put(&self, path: &str, mode: &str, oid: &str) -> anyhow::Result<()> {
        self.git(&["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")]).map(drop)
    }

    pub(crate) fn remove(&self, path: &str) -> anyhow::Result<()> {
        self.git(&["update-index", "--force-remove", "--", path]).map(drop)
    }

    pub(crate) fn write(&self) -> anyhow::Result<String> {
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

/// Settles the waiting files with the choices made: the chosen versions
/// here, committed on top of `HEAD` (which holds theirs) and no longer
/// held back; the merge state is cleared. The files written.
pub fn finish(repo: &Repo, history: &Mutex<History>, state: &MergeState) -> anyhow::Result<Integrated> {
    finish_as(repo, history, state, None)
}

/// [`finish`], committed with `message` when given (Force Sync's,
/// [`crate::force`]).
pub fn finish_as(
    repo: &Repo,
    history: &Mutex<History>,
    state: &MergeState,
    message: Option<&str>,
) -> anyhow::Result<Integrated> {
    let mut state = state.clone();
    if !state.held {
        // Saved by an older version: merge it as this one does first.
        state.save(&repo.root)?;
        integrate(repo, history, &state.theirs.clone())?;
        let Some(again) = MergeState::load(&repo.root) else { return Ok(Integrated::Nothing) };
        state = again;
    }
    let guard = lock(history)?;
    let mut existing = names_in(repo, "HEAD")?;
    let mut written = Vec::new();
    for file in &state.files {
        let bytes = |oid: &Option<String>| oid.as_ref().map(|oid| repo.blob(oid)).transpose();
        let put = |path: &str, bytes: Option<Vec<u8>>| held::write(&repo.root, path, bytes.as_deref());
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
        // Mine is the file here as it is (edits since included).
        written.push(file.path.clone());
        match resolution {
            Resolution::Mine => {}
            Resolution::Restore if file.mine.is_some() => {}
            Resolution::Theirs | Resolution::Restore => put(&file.path, bytes(&file.theirs)?)?,
            Resolution::Delete => put(&file.path, None)?,
            Resolution::Merged(text) => put(&file.path, Some(text.into_bytes()))?,
            Resolution::KeepBoth => {
                if file.theirs.is_some() {
                    let other = keep_both_path(&file.path, &existing);
                    put(&other, bytes(&file.theirs)?)?;
                    written.push(other.clone());
                    existing.push(other);
                }
            }
        }
    }
    MergeState::clear(&repo.root)?;
    let paths: Vec<String> = state.files.iter().map(|file| file.path.clone()).collect();
    match message {
        // Kept as a step of its own even when theirs was already in.
        Some(message) => {
            if guard.commit(message)?.is_none() {
                repo.git(&["commit", "-q", "--allow-empty", "-m", message])?;
            }
        }
        None => {
            guard.commit(&card::history::describe(&format!("Settle changes from {} in", state.their_name), &paths))?;
        }
    }
    Ok(Integrated::Updated(written))
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
