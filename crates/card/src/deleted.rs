//! Keeping cards right when an art version or a part override is deleted
//! (to the Trash, from the file tree or the sidebar). Run before the file
//! goes, while its versions are still on disk; each returns the card
//! file's new text, or `None` when the card doesn't change.
//!
//! - A card whose `art` names the deleted file shows the next version up,
//!   else the nearest one down; its `art` line goes when that version is
//!   the one it shows by name anyway, or when no version is left (it
//!   falls back to name matching, so the last real art leaves the
//!   placeholder and the missing-art lint).
//! - `printed_art` loses the deleted version's number; the line goes when
//!   it empties. Other versions keep their numbers.
//! - `[parts]` follows the same rule as `art` for the deleted part.
//!
//! When another file has the same number (a duplicate), the version
//! isn't gone: `art` moves to that file and the numbers stay.
//! Only those lines change; the rest of the file stays as it was.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Value};

use crate::Card;
use crate::art_match::ArtIndex;
use crate::art_versions::{self, ArtVersion};
use crate::card_parts::PartIndex;

/// Sets `doc[key]` to `value`, keeping the old value's comments and
/// spacing.
fn replace_value(item: &mut Item, value: Value) {
    match item {
        Item::Value(old) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        item => *item = Item::Value(value),
    }
}

/// Of the versions left, the one to show instead of number `gone`: the
/// next up, else the nearest down.
fn next_number<T>(left: &[T], number: impl Fn(&T) -> u32, gone: u32) -> Option<&T> {
    left.iter().find(|version| number(version) > gone).or(left.last())
}

/// The card file `text` after `deleted` (an art file, relative to the
/// project, with `/`) goes. Call it before deleting the file.
pub fn art_deleted_text(root: &Path, text: &str, deleted: &str) -> anyhow::Result<Option<String>> {
    let card = Card::from_toml(text)?;
    let versions = art_versions::card_versions(root, &card);
    let Some(gone) = versions.iter().find(|version| version.path == deleted) else {
        return Ok(None);
    };
    let number = gone.number;
    let index = ArtIndex::cached(root);
    // Another file in `art/` with the deleted one's key and number.
    let twin = index
        .files
        .iter()
        .find(|file| file.path == deleted)
        .and_then(|gone| {
            index.with_key(&gone.key).iter().find(|file| file.number == number && file.path != deleted)
        })
        .map(|file| file.path.clone());
    let mut doc: DocumentMut = text.parse()?;
    let mut changed = false;
    if art_versions::explicit_art(&card) == Some(deleted) {
        let left: Vec<&ArtVersion> = versions.iter().filter(|version| version.path != deleted).collect();
        let next = twin
            .clone()
            .or_else(|| next_number(&left, |version| version.number, number).map(|version| version.path.clone()));
        let by_name = art_versions::matched_versions(&index, &card)
            .into_iter()
            .find(|version| version.path != deleted)
            .map(|version| version.path);
        match next {
            Some(next) if Some(&next) != by_name.as_ref() => replace_value(&mut doc["art"], Value::from(next)),
            _ => {
                doc.remove("art");
            }
        }
        changed = true;
    }
    if twin.is_none() && card.printed_art.contains(&number) {
        if let Some(array) = doc.get_mut("printed_art").and_then(Item::as_array_mut) {
            array.retain(|value| value.as_integer() != Some(i64::from(number)));
            if let Some(first) = array.get_mut(0) {
                // The first number had a space before it after a comma.
                first.decor_mut().set_prefix("");
            }
            if array.is_empty() {
                doc.remove("printed_art");
            }
        }
        changed = true;
    }
    Ok(changed.then(|| doc.to_string()))
}

/// The card file `text` after `deleted` (a part override in
/// `template/cards/`, relative to the project) goes. `index` is the
/// project's [`PartIndex`] with the file still in it.
pub fn part_deleted_text(index: &PartIndex, text: &str, deleted: &str) -> anyhow::Result<Option<String>> {
    let card = Card::from_toml(text)?;
    let Some(file) = index.files.iter().find(|file| file.path == deleted) else {
        return Ok(None);
    };
    let (part, number) = (file.part.clone(), file.number);
    let twin = index
        .files
        .iter()
        .any(|other| other.part == part && other.key == file.key && other.number == number && other.path != deleted);
    if twin || card.parts.get(&part) != Some(&number) {
        return Ok(None);
    }
    let Some((_, versions)) = index.for_card(&card).into_iter().find(|(name, _)| *name == part) else {
        return Ok(None);
    };
    let left: Vec<u32> = versions.iter().map(|file| file.number).filter(|n| *n != number).collect();
    let next = next_number(&left, |n| *n, number).copied();
    let mut doc: DocumentMut = text.parse()?;
    let Some(table) = doc.get_mut("parts").and_then(|item| item.as_table_like_mut()) else {
        return Ok(None);
    };
    match next {
        Some(next) if Some(next) != left.first().copied() => {
            if let Some(item) = table.get_mut(&part) {
                replace_value(item, Value::from(i64::from(next)));
            }
        }
        _ => {
            table.remove(&part);
            if table.is_empty() {
                doc.remove("parts");
            }
        }
    }
    Ok(Some(doc.to_string()))
}

#[cfg(test)]
#[path = "deleted_tests.rs"]
mod tests;
