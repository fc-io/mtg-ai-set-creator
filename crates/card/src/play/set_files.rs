//! Committing a set's Play Mode files when no editor has the set open.
//! Play Mode may draft or play in a set no editor window shows, so nothing
//! else records its `drafts/` and `games/` files in the set's history.
//!
//! The rules ([`commit_set_files`]):
//!
//! - Only Play Mode's own files ([`is_play_file`]): a draft, game or deck
//!   file directly in the set's `drafts/`, `games/` or `decks/` folder.
//!   Any other name given is left out; the rest are still committed.
//! - Only those files are committed ([`History::commit_files`]): other
//!   changes waiting in the set (someone's unsaved-to-history edits) stay
//!   for the editor's next commit. A shared set's held-back files and a
//!   merge in progress are left alone, as the editor leaves them.
//! - Not while an app holds the set's lock ([`set_lock::holder`]): an
//!   editor (in this app or another) has it open and commits everything
//!   that changed itself, so committing here could only collide with it.
//!   That is [`SetCommit::Deferred`], not an error. The lock isn't taken:
//!   an editor opening the set meanwhile must not see it as held.

use std::path::Path;

use anyhow::{Result, ensure};

use crate::history::History;
use crate::set_lock::{self, Holder};

/// What [`commit_set_files`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetCommit {
    /// Committed, with the commit's id.
    Committed(String),
    /// The files were as last committed.
    Unchanged,
    /// An app has the set open (who, as its lock says): its editor
    /// commits the files.
    Deferred(Holder),
}

/// Whether `rel` (relative to a set, with `/`) is a file Play Mode
/// commits there: a draft or game, `drafts/<id>.json` or
/// `games/<id>.json`, or a deck, `decks/<stem>.toml`. Directly in its
/// folder, not hidden, at most 200 bytes, and never a name Windows can't
/// hold (`:`, `\`, a device such as `con.json`). The app's watcher
/// queues only these; [`commit_set_files`] leaves out any other name.
pub fn is_play_file(rel: &str) -> bool {
    let Some((dir, name)) = rel.split_once('/') else { return false };
    let extension = if dir == crate::decks::DIR { ".toml" } else { ".json" };
    ["drafts", crate::game::store::DIR, crate::decks::DIR].contains(&dir)
        && name.strip_suffix(extension).is_some_and(|stem| !stem.is_empty())
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
        && !crate::platform::is_device_name(name)
}

/// Commits `files` (relative to the set at `set_root`, with `/`) to the
/// set's history with `message`, and nothing else; see the module's rules.
/// A name that isn't one of Play Mode's files ([`is_play_file`]) is left
/// out, said so in the log, and the rest are committed: one odd file
/// never holds up a draft's.
pub fn commit_set_files(set_root: &Path, files: &[String], message: &str) -> Result<SetCommit> {
    ensure!(set_root.join(crate::project::SET_FILE).is_file(), "{} isn't a set's folder", set_root.display());
    let (files, left_out): (Vec<&String>, Vec<&String>) = files.iter().partition(|file| is_play_file(file));
    if !left_out.is_empty() {
        let names: Vec<&str> = left_out.iter().map(|name| name.as_str()).collect();
        eprintln!(
            "mtg-ai-set-creator: left out of Play Mode's commit in {}, not a draft, game or deck file: {}",
            set_root.display(),
            names.join(", ")
        );
    }
    if files.is_empty() {
        return Ok(SetCommit::Unchanged);
    }
    if let Some(holder) = set_lock::holder(set_root) {
        return Ok(SetCommit::Deferred(holder));
    }
    let _one = super::commit_lock();
    let history = History::open(set_root)?;
    // A file made and gone again since the last commit has nothing to
    // record, and git refuses a name that matches nothing. A commit that
    // fails leaves the files changed, for the editor's or the next call's.
    let changed = history.changed_files()?;
    let files: Vec<String> = files.into_iter().filter(|file| changed.contains(file)).cloned().collect();
    if files.is_empty() {
        return Ok(SetCommit::Unchanged);
    }
    Ok(match history.commit_files(message, &files)? {
        Some(id) => SetCommit::Committed(id),
        None => SetCommit::Unchanged,
    })
}
