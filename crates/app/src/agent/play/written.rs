//! What an answer did to the library as the chat keeps it: each
//! [`Done`] of `card::play::Library::apply` as a chip ([`chip`]), and back
//! for Undo ([`done_of`]), also after a restart.

use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use card::decks::DeckFile;
use card::play::{Done, How, Library, deck_rel, folder_rel};

use super::desk;
use crate::agent::{Applied, Back};

pub fn chip(root: &Path, done: &Done) -> Applied {
    let at = |file: &str| root.join(file);
    match done {
        Done::Created { file } => Applied::new("Created", at(file)),
        Done::Updated { file, before } => {
            let mut chip = Applied::new("Updated", at(file));
            let after = std::fs::read_to_string(at(file)).unwrap_or_default();
            chip.changes = changed(before, &after);
            chip.before = Some(before.clone());
            chip.after = Some(after);
            chip
        }
        Done::Renamed { from, to } => {
            let mut chip = Applied::new("Renamed", at(to));
            chip.moved = vec![(at(from), at(to))];
            chip
        }
        Done::Transferred(did) => {
            let rel = |key: &str| match did.is_dir {
                true => folder_rel(key),
                false => deck_rel(key),
            };
            let mut chip = Applied::new(if did.how == How::Move { "Moved" } else { "Copied" }, at(&rel(&did.to)));
            if did.how == How::Move {
                chip.moved = vec![(at(&rel(&did.from)), at(&rel(&did.to)))];
            }
            chip.changes = did.renamed.iter().map(|(_, now)| format!("now called {now}")).collect();
            chip.play = Some(Box::new(done.clone()));
            chip
        }
        Done::FolderMade { key, .. } => {
            Applied { play: Some(Box::new(done.clone())), ..Applied::new("Made", at(&folder_rel(key))) }
        }
        Done::Restored { keys, folder } => {
            let rel = match folder {
                Some(folder) => folder_rel(folder),
                None => keys.first().map(|key| deck_rel(key)).unwrap_or_default(),
            };
            Applied { play: Some(Box::new(done.clone())), ..Applied::new("Restored", at(&rel)) }
        }
        Done::FolderRenamed { from, to } => {
            let mut chip = Applied::new("Renamed", at(&folder_rel(to)));
            chip.moved = vec![(at(&folder_rel(from)), at(&folder_rel(to)))];
            chip.play = Some(Box::new(done.clone()));
            chip
        }
        Done::FolderGone { key, .. } => {
            Applied { play: Some(Box::new(done.clone())), ..Applied::new("Removed", at(&folder_rel(key))) }
        }
        // The deck, which a click opens.
        Done::Commented { key, .. } | Done::Uncommented { key, .. } => {
            Applied { play: Some(Box::new(done.clone())), ..Applied::new("Commented on", at(&deck_rel(key))) }
        }
        // Its entry's folder in the archive, for Undo.
        Done::Archived { file, entry } => {
            let mut chip = Applied::new("Archived", at(file));
            chip.moved = vec![(card::archive::Archive::new(root).entry_dir(entry), at(file))];
            chip
        }
    }
}

/// "Main Deck: ALP:bolt 2 → 4", a line a change between two decks' texts;
/// that its cards lie elsewhere when that is all.
pub fn changed(before: &str, after: &str) -> Vec<String> {
    changed_in(before, after, &Default::default())
}

/// [`changed`], the cards called what they are in `pool`.
pub fn changed_in(before: &str, after: &str, pool: &card::play::Pool) -> Vec<String> {
    let read = |text: &str| card::decks::DeckFile::parse(text).unwrap_or_default();
    let (old, new) = (read(before), read(after));
    let shown = |value: Option<String>| value.unwrap_or_else(|| "none".into());
    let mut out: Vec<String> = desk::deck_changes(&old, &new, pool)
        .into_iter()
        .map(|change| format!("{} {} → {}", change.field, shown(change.before), shown(change.after)))
        .collect();
    if out.is_empty() && old.layout != new.layout {
        out.push("cards put in other places".into());
    }
    out
}

/// The [`Done`] a chip was made from; none for a chip that isn't of the
/// library at `root`.
pub fn done_of(root: &Path, chip: &Applied) -> Option<Done> {
    let rel = |path: &Path| card::paths::try_rel(root, path);
    if let Some(done) = &chip.play {
        return Some((**done).clone());
    }
    let file = rel(&chip.path)?;
    Some(match chip.verb {
        "Created" => Done::Created { file },
        "Updated" => Done::Updated { file, before: chip.before.clone()? },
        "Renamed" => Done::Renamed { from: rel(chip.renamed_from()?)?, to: file },
        "Archived" => {
            let entry = chip.moved.first()?.0.file_name()?.to_string_lossy().into_owned();
            Done::Archived { file, entry }
        }
        _ => return None,
    })
}

/// How to make `chip`'s change again after `did` undid it.
pub fn back_of(root: &Path, chip: &Applied, did: &Done) -> Option<Back> {
    if chip.play.is_some() {
        return Some(Back::Play(Box::new(did.clone())));
    }
    match did {
        Done::Updated { before: now, .. } => match chip.before.as_ref() == Some(now) {
            // Put back by hand already (⌘Z in the deck): the answer's own.
            true => chip.after.clone().map(Back::Text),
            false => Some(Back::Text(now.clone())),
        },
        Done::Renamed { .. } => Some(Back::Moved),
        Done::Archived { entry, .. } => Some(Back::Entry(entry.clone())),
        // Only at its own place: beside another deck it is another one.
        // Above: each has what it did.
        Done::Commented { .. }
        | Done::Uncommented { .. }
        | Done::Transferred(_)
        | Done::FolderMade { .. }
        | Done::FolderRenamed { .. }
        | Done::FolderGone { .. }
        | Done::Restored { .. } => None,
        Done::Created { file } => {
            let path = root.join(file);
            (path == chip.path).then(|| std::fs::read_to_string(path).ok().map(Back::File)).flatten()
        }
    }
}

/// Whether two texts of a library's file are the same, a deck's however
/// it is written.
fn same(a: &str, b: &str) -> bool {
    let deck = |text| DeckFile::parse(text).ok();
    a == b || deck(a).zip(deck(b)).is_some_and(|(a, b)| a.same_file(&b))
}

/// Makes `chip`'s change, undone as `back` says, again; what it did, if
/// it wasn't so already. An error when the file isn't as the Undo left it.
pub fn redo_one(library: &Library, chip: &Applied, back: &Back) -> Result<Option<Done>> {
    let root = library.root();
    let file = card::paths::try_rel(root, &chip.path).context("it isn't in the Play library")?;
    let now = std::fs::read_to_string(&chip.path).ok();
    let changed = "it changed since the undo";
    let turned = match back {
        Back::Play(done) => (**done).clone(),
        Back::Text(text) => {
            let now = now.context("it isn't there any more")?;
            if same(&now, text) {
                return Ok(None);
            }
            ensure!(chip.before.as_ref().is_some_and(|before| same(&now, before)), changed);
            Done::Updated { file, before: text.clone() }
        }
        Back::File(text) => {
            let Some(now) = now else { return Ok(None) };
            ensure!(same(&now, text), changed);
            Done::Created { file }
        }
        Back::Entry(entry) => {
            ensure!(!chip.path.exists(), "another file has its place by now");
            Done::Archived { file, entry: entry.clone() }
        }
        Back::Moved => {
            let from = chip.renamed_from().and_then(|from| card::paths::try_rel(root, from));
            Done::Renamed { from: file, to: from.context("it isn't in the Play library")? }
        }
    };
    let (did, left) = library.undo(std::slice::from_ref(&turned));
    ensure!(left.is_empty(), "{}", left.join(". "));
    Ok(did.into_iter().next())
}
