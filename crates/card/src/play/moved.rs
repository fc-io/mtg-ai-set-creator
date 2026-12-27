//! Decks moved from a collection to another, each with a repository of its own:
//! a step in both, and the deck's past goes along, so that its History goes
//! on where it is now ([`Library::record_move`]).
//!
//! The past comes in beside the target's own: the deck's versions as a line
//! of commits of their own, with their messages, authors and times, joined
//! to the target's by a merge that puts the deck where those had it,
//! [`ASIDE`]; the move then takes it from there to its place, a rename that
//! its History follows ([`crate::history`], `followed`). Nothing of the
//! target's history is rewritten, and it is one step of its branch: there
//! whole, or (cut short, or when it can't be made) not at all, and then the
//! deck is recorded where it is as any new file.
//!
//! Not into a shared collection: a deck's earlier versions in a collection of the
//! person's own aren't uploaded unasked. They stay in the history of the
//! collection it left.

use std::collections::HashMap;

use anyhow::{Context as _, Result, ensure};

use super::Library;
use super::carry::{Commit, git, log, quoted};
use super::repos::place;
use crate::history::{DEFAULT_EMAIL, DEFAULT_NAME, History};

/// Where the merge has a deck coming in, in the target's `decks/`: only in
/// that one commit, never on disk.
const ASIDE: &str = "decks/.moved";

/// A file on its way: its name in the collection it left and in the one it
/// goes to.
type Moving = (String, String);

/// One file's past: its versions, oldest first, each with which of its
/// names it had then, and their contents by blob.
struct Past {
    commits: Vec<(usize, Commit)>,
    texts: HashMap<String, Vec<u8>>,
}

impl Past {
    /// The past of `file` in `history`, through the names it has had.
    fn of(history: &History, file: &str) -> Result<Past> {
        let mut commits = Vec::new();
        for (n, (name, at)) in history.names_of(file)?.into_iter().rev().enumerate() {
            let versions = log(history, &["--no-renames", &at, "--", &format!(":(literal){name}")])?;
            commits.extend(versions.into_iter().map(|version| (n, version)));
        }
        let ids: Vec<String> =
            commits.iter().flat_map(|(_, c)| c.there.iter().map(|(_, (_, id))| id.clone())).collect();
        ensure!(!ids.is_empty(), "{file} has no version yet");
        Ok(Past { texts: history.blobs(&ids)?, commits })
    }

    fn text(&self, commit: &Commit) -> Result<Option<&[u8]>> {
        let Some((_, (_, id))) = commit.there.first() else { return Ok(None) };
        Ok(Some(self.texts.get(id).context("a version is missing")?))
    }
}

/// A file of a `git fast-import` commit: its contents, or gone.
fn put(out: &mut Vec<u8>, file: &str, text: Option<&[u8]>) {
    match text {
        Some(text) => {
            out.extend(format!("M 100644 inline {}\ndata {}\n", quoted(file), text.len()).bytes());
            out.extend(text);
            out.push(b'\n');
        }
        None => out.extend(format!("D {}\n", quoted(file)).bytes()),
    }
}

fn commit(out: &mut Vec<u8>, to: &str, author: &str, committer: &str, message: &str) {
    out.extend(format!("commit {to}\nauthor {author}\ncommitter {committer}\n").bytes());
    out.extend(format!("data {}\n{message}\n", message.len()).bytes());
}

impl Library {
    /// Records files moved from their place to another (paths relative to
    /// the library), as one step; from one collection to another, a step in
    /// each, with the past of what moved.
    pub(super) fn record_move(&self, message: &str, moves: &[(String, String)]) {
        let across = moves.first().and_then(|(from, to)| Some((place(from)?.0, place(to)?.0)));
        if let Some((from, to)) = across.filter(|(from, to)| from != to) {
            let inside = |rel: &str| place(rel).map(|(_, file)| file.to_owned());
            // Not what only made room in one of them (a review thread).
            let crossed = moves.iter().filter(|(old, new)| {
                place(old).is_some_and(|(at, _)| at == from) && place(new).is_some_and(|(at, _)| at == to)
            });
            let files: Vec<Moving> = crossed.filter_map(|(old, new)| Some((inside(old)?, inside(new)?))).collect();
            if let Err(err) = self.bring_past(from, to, &files, message) {
                eprintln!(
                    "mtg-ai-set-creator: Play library history ({message}): without the earlier versions: {err:#}"
                );
            }
        }
        let touched: Vec<String> = moves.iter().flat_map(|(from, to)| [from.clone(), to.clone()]).collect();
        self.record(message, &touched);
    }

    /// Records the `files` that came into the collection `to` from `from`, with
    /// their past there; nothing in a shared collection, which [`Self::record`]
    /// then does as for any file.
    fn bring_past(&self, from: &str, to: &str, files: &[Moving], message: &str) -> Result<()> {
        let _one = super::commit_lock();
        if self.is_shared(to) {
            return Ok(());
        }
        let source = {
            let history = self.collection_history(from)?;
            let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
            history.clone()
        };
        // Old versions still on GitHub: not waited for.
        ensure!(!source.is_partial(), "the collection it left was opened from GitHub");
        let target = self.collection_history(to)?;
        let target = target.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
        let Some(head) = target.head()? else { return Ok(()) };

        let (line, joined) =
            (format!("refs/mtg/past-{}", std::process::id()), format!("refs/mtg/moved-{}", std::process::id()));
        let mut out = Vec::new();
        let (mut merges, mut aside, mut moved) = (String::new(), Vec::new(), Vec::new());
        for (n, (old, new)) in files.iter().enumerate() {
            let now = std::fs::read(self.collection_dir(to).join(new)).with_context(|| format!("Can't read {new}"))?;
            put(&mut moved, new, Some(&now));
            // Any other file goes without: only a deck's History follows it.
            if !new.ends_with(".toml") {
                continue;
            }
            let past = Past::of(&source, old)?;
            let base = new.rsplit('/').next().unwrap_or(new);
            let line = format!("{line}-{n}");
            // A place for each name it had, so that a step that only
            // renamed it is one here too.
            let named = |name: usize| format!("{ASIDE}/{n}/{name}/{base}");
            let mut at = None;
            for (name, version) in &past.commits {
                commit(&mut out, &line, &version.author, &version.committer, &version.message);
                if let Some(before) = at.replace(*name).filter(|before| before != name) {
                    put(&mut out, &named(before), None);
                }
                put(&mut out, &named(*name), past.text(version)?);
            }
            let held = named(at.unwrap_or_default());
            merges.push_str(&format!("merge {line}\n"));
            put(&mut aside, &held, Some(&now));
            put(&mut moved, &held, None);
        }
        if merges.is_empty() {
            return Ok(());
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
        let me = format!("{DEFAULT_NAME} <{DEFAULT_EMAIL}> {secs} +0000");
        let name = self.collection(from).map_or_else(|_| from.to_owned(), |collection| collection.name);
        commit(&mut out, &joined, &me, &me, &format!("Bring in the earlier versions from collection {name}"));
        out.extend(format!("from {head}\n{merges}").bytes());
        out.extend(aside);
        commit(&mut out, &joined, &me, &me, message);
        out.extend(moved);
        out.extend(b"done\n");

        let _at_work = target.at_work();
        let git_dir = self.collection_dir(to).join(crate::history::APP_DIR).join("history.git");
        let result = (|| {
            git(&git_dir, &["fast-import", "--quiet", "--done", "--force"], &out)?;
            // One step: the branch has all of it, or none.
            git(&git_dir, &["update-ref", "refs/heads/main", &joined, &head], b"")?;
            // The index as the last version: the next look at the files
            // compares them with it.
            target.git(&["reset", "-q"]).map(drop)
        })();
        let lines = (0..files.len()).map(|n| format!("{line}-{n}")).chain([joined.clone()]);
        for name in lines {
            git(&git_dir, &["update-ref", "-d", &name], b"").ok();
        }
        result
    }
}
