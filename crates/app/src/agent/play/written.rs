//! What an answer did to the library as the chat keeps it: each
//! [`Done`] of `card::play::Library::apply` as a chip ([`chip`]), and back
//! for Undo ([`done_of`]), also after a restart.

use std::path::Path;

use card::play::Done;

use super::desk;
use crate::agent::Applied;

pub fn chip(root: &Path, done: &Done) -> Applied {
    let at = |file: &str| root.join(file);
    match done {
        Done::Created { file } => Applied::new("Created", at(file)),
        Done::Updated { file, before } => {
            let mut chip = Applied::new("Updated", at(file));
            chip.changes = changed(before, &std::fs::read_to_string(at(file)).unwrap_or_default());
            chip.before = Some(before.clone());
            chip
        }
        Done::Renamed { from, to } => {
            let mut chip = Applied::new("Renamed", at(to));
            chip.moved = vec![(at(from), at(to))];
            chip
        }
        // Its entry's folder in the archive, for Undo.
        Done::Archived { file, entry } => {
            let mut chip = Applied::new("Archived", at(file));
            chip.moved = vec![(card::archive::Archive::new(root).entry_dir(entry), at(file))];
            chip
        }
    }
}

/// "Main Deck: ALP:bolt 2 → 4", a line a change between two decks' texts.
fn changed(before: &str, after: &str) -> Vec<String> {
    let read = |text: &str| card::decks::DeckFile::parse(text).unwrap_or_default();
    let shown = |value: Option<String>| value.unwrap_or_else(|| "none".into());
    desk::deck_changes(&read(before), &read(after), &Default::default())
        .into_iter()
        .map(|change| format!("{} {} → {}", change.field, shown(change.before), shown(change.after)))
        .collect()
}

/// The [`Done`] a chip was made from; none for a chip that isn't of the
/// library at `root`.
pub fn done_of(root: &Path, chip: &Applied) -> Option<Done> {
    let rel = |path: &Path| card::paths::try_rel(root, path);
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
