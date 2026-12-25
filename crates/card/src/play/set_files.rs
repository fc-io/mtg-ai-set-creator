//! Committing a set's Play Mode files when no editor has the set open.
//! Play Mode may draft or play in a set no editor window shows, so nothing
//! else records its `drafts/` and `games/` files in the set's history.
//!
//! The rules ([`commit_set_files`]):
//!
//! - Only Play Mode's own files: a file directly in the set's `drafts/`,
//!   `games/` or `decks/` folder. Anything else is refused.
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
/// writes there: `drafts/<file>`, `games/<file>` or `decks/<file>`.
fn play_file(rel: &str) -> bool {
    let Some((dir, name)) = rel.split_once('/') else { return false };
    ["drafts", crate::game::store::DIR, crate::decks::DIR].contains(&dir)
        && !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
}

/// Commits `files` (relative to the set at `set_root`, with `/`) to the
/// set's history with `message`, and nothing else; see the module's rules.
pub fn commit_set_files(set_root: &Path, files: &[String], message: &str) -> Result<SetCommit> {
    for file in files {
        ensure!(play_file(file), "{file} isn't a draft, game or deck file of the set");
    }
    ensure!(set_root.join(crate::project::SET_FILE).is_file(), "{} isn't a set's folder", set_root.display());
    if let Some(holder) = set_lock::holder(set_root) {
        return Ok(SetCommit::Deferred(holder));
    }
    let _one = super::commit_lock();
    Ok(match History::open(set_root)?.commit_files(message, files)? {
        Some(id) => SetCommit::Committed(id),
        None => SetCommit::Unchanged,
    })
}
