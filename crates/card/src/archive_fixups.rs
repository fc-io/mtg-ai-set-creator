//! What archiving a file changes in the set's other files, worked out
//! away from the window: the app archives in the background, with the
//! open tabs' texts taken before ([`Texts`]). A [`Change`] makes the
//! [`Fixup`]s the archive records; a tab edited while the archiving ran
//! takes the fix-up on top of the edit ([`Change::redo`]), so both stay.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::archive::Fixup;
use crate::card_parts::{self, PartIndex};
use crate::{Card, deleted, print_run, project};

/// The set's files as the app has them: an open tab's text (which may not
/// be written yet), else the file's.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    open: HashMap<PathBuf, String>,
}

impl Texts {
    pub fn new(open: HashMap<PathBuf, String>) -> Texts {
        Texts { open }
    }

    /// The file's text: its open tab's, else the file's when it reads as
    /// text (a regular file, UTF-8: [`crate::platform::read_text`]); none
    /// for one that doesn't, which then gets no fix-up.
    pub fn get(&self, path: &Path) -> Option<String> {
        self.open.get(path).cloned().or_else(|| crate::platform::read_text(path).ok())
    }
}

/// How a deletion changes the set's other files.
#[derive(Clone, Debug)]
pub enum Change {
    /// Cards (by id) leave every print run and booster file.
    RemoveCards(Vec<String>),
    /// An art file (relative to the set) leaves the cards that showed or
    /// printed it.
    Art { root: PathBuf, rel: String },
    /// A part override leaves the cards' `[parts]`; `index` has it still.
    Part { index: PartIndex, rel: String },
}

impl Change {
    /// The change deleting `rel` (a file that isn't a card) makes: an art
    /// file's or a part override's, else none. Reads `template/cards/`.
    pub fn deleted_file(root: &Path, rel: &str) -> Option<Change> {
        let rel = rel.to_string();
        if rel.starts_with(&format!("{}/", crate::folders::art_dir_name(root))) {
            Some(Change::Art { root: root.to_path_buf(), rel })
        } else if rel.starts_with(&format!("{}/", card_parts::PARTS_DIR)) {
            Some(Change::Part { index: PartIndex::scan(root), rel })
        } else {
            None
        }
    }

    /// The files it may change.
    pub fn files(&self, root: &Path) -> Vec<PathBuf> {
        match self {
            Change::RemoveCards(_) => print_run::all_paths(root),
            Change::Art { .. } | Change::Part { .. } => project::card_files(root),
        }
    }

    /// `text` changed; `None` if this doesn't change it.
    pub fn apply(&self, text: &str) -> Option<String> {
        match self {
            Change::RemoveCards(ids) => {
                let mut changed = None;
                for id in ids {
                    let now = changed.as_deref().unwrap_or(text);
                    if let Some(after) = print_run::edit::remove_card(now, id) {
                        changed = Some(after);
                    }
                }
                changed
            }
            Change::Art { root, rel } => deleted::art_deleted_text(root, text, rel).ok().flatten(),
            Change::Part { index, rel } => deleted::part_deleted_text(index, text, rel).ok().flatten(),
        }
    }

    /// `now` (the fix-up's file, edited since `fixup.before`) with the
    /// fix-up too: print runs have the cards taken out again; a card's art
    /// and part lines (worked out from files gone by now) are carried
    /// over ([`merge`]). `None`: nothing to change, or it can't be done.
    pub fn redo(&self, fixup: &Fixup, now: &str) -> Option<String> {
        match self {
            Change::RemoveCards(_) => self.apply(now),
            Change::Art { .. } | Change::Part { .. } => merge(&fixup.before, &fixup.after, now),
        }
    }

    /// Each file it changes, as it is and as it will be.
    pub fn fixups(&self, root: &Path, texts: &Texts) -> Vec<Fixup> {
        self.files(root)
            .into_iter()
            .filter_map(|path| {
                let before = texts.get(&path)?;
                let after = self.apply(&before)?;
                let file = relative(root, &path)?;
                Some(Fixup { file, before, after })
            })
            .collect()
    }
}

/// `now` (`before`, edited) with the change from `before` to `after`
/// too: each changed stretch of lines is replaced where `now` still has
/// it as `before` had it (a line added, after the line it followed).
/// `None` if a stretch was edited in `now` too, or nothing changes.
pub fn merge(before: &str, after: &str, now: &str) -> Option<String> {
    use similar::{Algorithm, DiffTag, capture_diff_slices};
    let lines = |text: &str| text.split_inclusive('\n').map(String::from).collect::<Vec<_>>();
    let (base, ours, mut theirs) = (lines(before), lines(after), lines(now));
    // Where each line of `before` is in `now`, if it is unchanged there.
    let mut at: Vec<Option<usize>> = vec![None; base.len()];
    for op in capture_diff_slices(Algorithm::Myers, &base, &theirs) {
        let (tag, old, new) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            for (o, n) in old.zip(new) {
                at[o] = Some(n);
            }
        }
    }
    // The edits to `now`, as (start, lines replaced, new lines).
    let mut edits = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &base, &ours) {
        let (tag, old, new) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        let start = if old.is_empty() {
            // Added after the line before (or at the start).
            match old.start.checked_sub(1) {
                Some(line) => at[line]? + 1,
                None => 0,
            }
        } else {
            let first = at[old.start]?;
            // The whole stretch unchanged and in one piece in `now`.
            if old.clone().enumerate().any(|(i, line)| at[line] != Some(first + i)) {
                return None;
            }
            first
        };
        edits.push((start, old.len(), ours[new].to_vec()));
    }
    if edits.is_empty() {
        return None;
    }
    for (start, len, lines) in edits.into_iter().rev() {
        theirs.splice(start..start + len, lines);
    }
    let merged = theirs.concat();
    (merged != now).then_some(merged)
}

/// The path relative to the set, with `/`.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    crate::paths::try_rel(root, path)
}

/// Writes each fix-up's new text; none, when a file it would write over is
/// there but can't be read as text (not UTF-8, not readable): what was
/// worked out for it wasn't worked out from the file.
pub fn write(root: &Path, fixups: &[Fixup]) -> anyhow::Result<()> {
    for fixup in fixups {
        crate::platform::read_text_to_change(&root.join(&fixup.file))
            .map_err(|err| anyhow::anyhow!("{} can't be read ({err}), so it isn't changed", fixup.file))?;
    }
    for fixup in fixups {
        project::atomic_write(&root.join(&fixup.file), &fixup.after)
            .map_err(|err| anyhow::anyhow!("couldn't update {}: {err}", fixup.file))?;
    }
    Ok(())
}

/// The card at `path` and the files to archive with it
/// ([`crate::card_bundle::files_with`], and its review thread:
/// [`crate::reviews::files`]); no card and no files if it
/// doesn't parse.
pub fn card_with(root: &Path, path: &Path, texts: &Texts) -> (Option<Card>, Vec<String>) {
    let card = |path: &Path| texts.get(path).and_then(|text| Card::from_toml(&text).ok());
    let Some(this) = card(path) else { return (None, Vec::new()) };
    let others: Vec<Card> =
        project::card_files(root).into_iter().filter(|p| p != path).filter_map(|p| card(&p)).collect();
    let mut with = crate::card_bundle::files_with(root, &this, &others);
    with.extend(crate::reviews::files(root, path));
    (Some(this), with)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "kind = \"print-run\"\n[sheet]\ncards = [\"alpha\", \"beta\", \"gamma\"]\n";

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\n").unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::create_dir_all(dir.path().join("print runs")).unwrap();
        dir
    }

    #[test]
    fn open_texts_come_before_the_files() {
        let dir = set();
        let (open, closed) = (dir.path().join("a.toml"), dir.path().join("b.toml"));
        std::fs::write(&open, "on disk").unwrap();
        std::fs::write(&closed, "closed").unwrap();
        let texts = Texts::new(HashMap::from([(open.clone(), "in the tab".to_string())]));
        assert_eq!(texts.get(&open).as_deref(), Some("in the tab"));
        assert_eq!(texts.get(&closed).as_deref(), Some("closed"));
        assert_eq!(texts.get(&dir.path().join("gone.toml")), None);
    }

    #[test]
    fn removed_cards_leave_every_run_from_the_texts_as_open() {
        let dir = set();
        let root = dir.path();
        let (main, extra, other) =
            (root.join("print runs/main.toml"), root.join("print runs/extra.toml"), root.join("print runs/other.toml"));
        std::fs::write(&main, "stale").unwrap();
        std::fs::write(&extra, RUN).unwrap();
        std::fs::write(&other, "kind = \"print-run\"\n[sheet]\ncards = [\"gamma\"]\n").unwrap();
        let texts = Texts::new(HashMap::from([(main.clone(), RUN.to_string())]));
        let change = Change::RemoveCards(vec!["alpha".into(), "beta".into()]);
        let fixups = change.fixups(root, &texts);
        let files: Vec<&str> = fixups.iter().map(|fixup| fixup.file.as_str()).collect();
        assert_eq!(files, ["print runs/extra.toml", "print runs/main.toml"]);
        let after = print_run::edit::remove_card(&print_run::edit::remove_card(RUN, "alpha").unwrap(), "beta").unwrap();
        assert!(fixups.iter().all(|fixup| fixup.before == RUN && fixup.after == after));
        // One card is one `remove_card`.
        let one = Change::RemoveCards(vec!["alpha".into()]);
        assert_eq!(one.apply(RUN), print_run::edit::remove_card(RUN, "alpha"));
        assert_eq!(one.apply("kind = \"print-run\"\n[sheet]\ncards = [\"gamma\"]\n"), None);

        write(root, &fixups).unwrap();
        assert_eq!(std::fs::read_to_string(&main).unwrap(), after);
        assert_eq!(std::fs::read_to_string(&extra).unwrap(), after);
    }

    #[test]
    fn a_deleted_art_file_leaves_its_cards_and_others_change_nothing() {
        let dir = set();
        let root = dir.path();
        std::fs::create_dir_all(root.join("card art")).unwrap();
        std::fs::write(root.join("card art/beta.png"), b"png").unwrap();
        std::fs::write(root.join("card art/beta-2.png"), b"png").unwrap();
        let beta = root.join("card/beta.toml");
        std::fs::write(&beta, "name = \"beta\"\nart = \"card art/beta-2.png\"\n").unwrap();
        std::fs::write(root.join("card/gamma.toml"), "name = \"gamma\"\n").unwrap();
        let change = Change::deleted_file(root, "card art/beta-2.png").unwrap();
        let fixups = change.fixups(root, &Texts::default());
        assert_eq!(fixups.len(), 1);
        assert_eq!(fixups[0].file, "card/beta.toml");
        assert!(!fixups[0].after.contains("beta-2"), "{}", fixups[0].after);
        // Once the file has gone: carried over to a text edited since.
        std::fs::remove_file(root.join("card art/beta-2.png")).unwrap();
        let edited = "name = \"beta\"\nflavor_text = \"New\"\nart = \"card art/beta-2.png\"\n";
        let again = change.redo(&fixups[0], edited).unwrap();
        assert_eq!(again, fixups[0].after.replace("name = \"beta\"\n", "name = \"beta\"\nflavor_text = \"New\"\n"));

        assert!(matches!(Change::deleted_file(root, "template/cards/frame-x.png"), Some(Change::Part { .. })));
        assert!(Change::deleted_file(root, "art styles/ink.toml").is_none());
    }

    #[test]
    fn merges_a_fixup_into_a_text_edited_since() {
        let before = "a\nart = \"x\"\nb\nc\n";
        let after = "a\nart = \"y\"\nb\nc\nprinted = 1\n";
        // Edited elsewhere: both stay.
        assert_eq!(
            merge(before, after, "top\na\nart = \"x\"\nb changed\nc\n").as_deref(),
            Some("top\na\nart = \"y\"\nb changed\nc\nprinted = 1\n")
        );
        assert_eq!(merge(before, after, before).as_deref(), Some(after));
        // The line the fix-up changes (or adds after) was edited too: the
        // edit wins.
        assert_eq!(merge(before, after, "a\nart = \"z\"\nb\nc\n"), None);
        assert_eq!(merge(before, after, "a\nart = \"x\"\nb\nc changed\n"), None);
        // A line removed; already there.
        assert_eq!(merge("a\nart = \"x\"\nb\n", "a\nb\n", "a\nart = \"x\"\nb\nd\n").as_deref(), Some("a\nb\nd\n"));
        assert_eq!(merge(before, after, after), None);
    }

    #[test]
    fn a_card_goes_with_the_art_no_other_card_uses() {
        let dir = set();
        let root = dir.path();
        std::fs::create_dir_all(root.join("card art")).unwrap();
        std::fs::write(root.join("card art/alpha.png"), b"png").unwrap();
        let alpha = root.join("card/alpha.toml");
        std::fs::write(&alpha, "name = \"alpha\"\n").unwrap();
        let (card, with) = card_with(root, &alpha, &Texts::default());
        assert_eq!(card.map(|card| card.name).as_deref(), Some("alpha"));
        assert_eq!(with, ["card art/alpha.png"]);
        let broken = Texts::new(HashMap::from([(alpha.clone(), "not = [toml".to_string())]));
        assert_eq!(card_with(root, &alpha, &broken), (None, Vec::new()));
    }
}
