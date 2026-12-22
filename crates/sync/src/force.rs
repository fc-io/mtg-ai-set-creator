//! Force Sync, the last resort for a waiting conflict (`docs/github.md`,
//! "Force Sync"): every file in the [`MergeState`] takes one side's
//! version at once. The side that changed more since the common ancestor
//! is suggested ([`winner`]; theirs on a tie), the person confirms or picks
//! the other ([`plan`]), and [`apply`] settles the files as Finish does
//! ([`crate::engine::finish_as`]): a commit on top, never a rewrite, so
//! the other side's versions stay in the history. Everything that didn't
//! conflict was already merged and stays.

use std::path::Path;
use std::sync::Mutex;

use card::history::History;

use crate::conflict::{MergeState, Resolution, is_text};
use crate::engine::{Integrated, finish_as};
use crate::git::Repo;
use crate::merge::{FieldMerge, Side};

/// git's empty tree, the base of histories with no common commit.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// How much one side changed since the common ancestor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Files added, changed or deleted.
    pub files: usize,
    /// Fields (TOML) or lines (other text) changed inside them.
    pub edits: usize,
}

impl Changes {
    pub fn total(&self) -> usize {
        self.files + self.edits
    }
}

/// The side with more changes; theirs (the shared copy) on a tie.
pub fn winner(mine: Changes, theirs: Changes) -> Side {
    if mine.total() > theirs.total() { Side::Mine } else { Side::Theirs }
}

/// The edits inside one file a side changed from `base` to `side`: the
/// TOML fields that differ, else the lines (a changed line counts once);
/// none for an image, or a file added or deleted as a whole.
pub fn edits_in(path: &str, base: Option<&[u8]>, side: Option<&[u8]>) -> usize {
    let (Some(base), Some(side)) = (base, side) else { return 0 };
    if !is_text(base) || !is_text(side) {
        return 0;
    }
    let (base, side) = (String::from_utf8_lossy(base), String::from_utf8_lossy(side));
    if path.to_lowercase().ends_with(".toml")
        && let Ok(merge) = FieldMerge::new(Some(&base), &side, &base)
    {
        return merge.changed_by(Side::Mine).count();
    }
    let (added, removed) = card::diff::counts(&card::diff::lines(&base, &side));
    added.max(removed)
}

/// What Force Sync would do, for its confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub mine: Changes,
    pub theirs: Changes,
    /// The side suggested ([`winner`]).
    pub suggested: Side,
    /// Who they are ("Anna") and who I am ("Fredrik"; "you" unknown).
    pub their_name: String,
    pub my_name: String,
    /// The files that take the winner's version.
    pub files: Vec<String>,
}

impl Plan {
    pub fn name(&self, side: Side) -> &str {
        match side {
            Side::Mine => &self.my_name,
            Side::Theirs => &self.their_name,
        }
    }

    /// The commit's message: "Force sync: keep Anna's versions of 2 files".
    pub fn message(&self, side: Side) -> String {
        let n = self.files.len();
        format!("Force sync: keep {}'s versions of {n} file{}", self.name(side), if n == 1 { "" } else { "s" })
    }
}

/// How much `rev` changed since `base`, file by file: one `git diff
/// --raw` for the paths and their blobs, and one `cat-file --batch` for
/// the files whose edits count (changed text, not images, and not files
/// added or deleted whole, which [`edits_in`] counts as none).
fn changes(repo: &Repo, base: &str, rev: &str) -> anyhow::Result<Changes> {
    let out = repo.git(&["diff", "--raw", "-z", "--no-renames", "--no-abbrev", base, rev])?;
    let files = raw_diff(&out);
    let wanted: Vec<&str> = files
        .iter()
        .filter(|file| file.edited() && !card::art_versions::is_image(Path::new(file.path)))
        .flat_map(|file| [file.old, file.new])
        .collect();
    let blobs = repo.blobs(&wanted)?;
    let mut changes = Changes::default();
    for file in &files {
        changes.files += 1;
        let bytes = |oid: &str| blobs.get(oid).map(Vec::as_slice);
        changes.edits += edits_in(file.path, bytes(file.old), bytes(file.new));
    }
    Ok(changes)
}

/// A file in `git diff --raw`: its blob before and after (all zeros when
/// it was added or deleted).
struct RawFile<'a> {
    old: &'a str,
    new: &'a str,
    path: &'a str,
}

impl RawFile<'_> {
    /// Whether it changed rather than came or went whole.
    fn edited(&self) -> bool {
        let none = |oid: &str| oid.bytes().all(|byte| byte == b'0');
        !none(self.old) && !none(self.new)
    }
}

/// `git diff --raw -z --no-renames` read: `:<mode> <mode> <old> <new>
/// <status>` and the path, each ending in a NUL.
fn raw_diff(out: &str) -> Vec<RawFile<'_>> {
    let mut parts = out.split('\0');
    let mut files = Vec::new();
    while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
        let mut fields = meta.trim_start_matches(':').split(' ');
        let (Some(_), Some(_), Some(old), Some(new)) = (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        files.push(RawFile { old, new, path });
    }
    files
}

/// Counts both sides of `state` since their common ancestor (my commit
/// and theirs as the merge saw them) and suggests the winner.
pub fn plan(repo: &Repo, state: &MergeState) -> anyhow::Result<Plan> {
    let base = repo.git(&["merge-base", &state.ours, &state.theirs]).map(|out| out.trim().to_string());
    let base = base.ok().filter(|base| !base.is_empty()).unwrap_or_else(|| EMPTY_TREE.to_string());
    let mine = changes(repo, &base, &state.ours)?;
    let theirs = changes(repo, &base, &state.theirs)?;
    let their_name = if state.their_name.is_empty() { "they".to_string() } else { state.their_name.clone() };
    Ok(Plan {
        mine,
        theirs,
        suggested: winner(mine, theirs),
        their_name,
        my_name: repo.config("user.name").unwrap_or_else(|| "you".to_string()),
        files: state.files.iter().map(|file| file.path.clone()).collect(),
    })
}

/// Settles every waiting file with `side`'s version (deleted, if that
/// side deleted it) and commits it as "Force sync: …"; the caller syncs
/// next, as after Finish.
pub fn apply(repo: &Repo, history: &Mutex<History>, state: &MergeState, side: Side) -> anyhow::Result<Integrated> {
    let plan = plan(repo, state)?;
    let mut state = state.clone();
    for file in &mut state.files {
        file.fields.clear();
        file.resolution = Some(match side {
            Side::Mine => Resolution::Mine,
            Side::Theirs => Resolution::Theirs,
        });
    }
    finish_as(repo, history, &state, Some(&plan.message(side)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(files: usize, edits: usize) -> Changes {
        Changes { files, edits }
    }

    #[test]
    fn the_side_with_more_changes_wins_and_a_tie_goes_to_theirs() {
        assert_eq!(winner(changes(3, 11), changes(1, 2)), Side::Mine);
        assert_eq!(winner(changes(1, 2), changes(2, 12)), Side::Theirs);
        assert_eq!(winner(changes(2, 2), changes(1, 3)), Side::Theirs);
        assert_eq!(winner(Changes::default(), Changes::default()), Side::Theirs);
    }

    #[test]
    fn counts_fields_in_toml_and_lines_in_text() {
        let base = b"name = \"A\"\npower = \"1\"\ntoughness = \"1\"\n";
        let side = b"name = \"B\"\npower = \"2\"\ntoughness = \"1\"\n";
        assert_eq!(edits_in("card/a.toml", Some(base), Some(side)), 2);
        assert_eq!(edits_in("lore/a.md", Some(b"one\ntwo\nthree\n"), Some(b"one\n2\nthree\nfour\n")), 2);
        assert_eq!(edits_in("card/a.toml", None, Some(side)), 0, "added whole: the file counts");
        assert_eq!(edits_in("card/a.toml", Some(base), None), 0);
        assert_eq!(edits_in("art/a.png", Some(&[0x89, 0, 1]), Some(&[0x89, 0, 2])), 0);
    }
}
