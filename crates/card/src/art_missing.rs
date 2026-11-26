//! Which cards have no art yet, for "Generate Art for Cards Without Art"
//! and `generate-art --missing`. A card is without art when none of its
//! versions ([`crate::art_versions::card_versions`]) is real art: it has no
//! version, or only placeholder ones ([`crate::art::is_placeholder`]), or
//! its `art` names a missing file. A card with a `card_image` is never
//! without art (the finished image is the whole card), nor is a card whose
//! TOML doesn't parse (there is nothing to draw from).
//!
//! Each face that wants art of its own ([`Card::face_wants_art`]: every
//! face of a double-faced or split card, only the first of the others) is
//! checked on its own, as a card ([`Card::face`]) whose art matches the
//! face's name: a Delver of Secrets with front art but none for Insectile
//! Aberration is one item, face 1.

use std::path::{Path, PathBuf};

use crate::art_match::ArtFolders;
use crate::art_versions::{card_versions_in, primary_art_in};
use crate::{Card, art, project};

/// One card (or face) that needs art.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingArt {
    /// The card's file.
    pub path: PathBuf,
    /// The face's name, as shown in the batch.
    pub name: String,
    /// The face that needs art: 0 for the front (or the only face).
    pub face: usize,
    /// Whether it has an `art_prompt`; without one the prompt is drawn
    /// from its name, type line and flavor text (`art::prompt`).
    pub has_prompt: bool,
}

/// Whether `card` needs art: no `card_image`, and no version of its art
/// that is a real image.
pub fn needs_art(root: &Path, card: &Card) -> bool {
    needs_art_in(&ArtFolders::new(root), card)
}

/// [`needs_art`] with the art folders read once for many cards.
pub fn needs_art_in(folders: &ArtFolders, card: &Card) -> bool {
    if card.card_image.as_deref().is_some_and(|image| !image.trim().is_empty()) {
        return false;
    }
    let root = folders.root();
    let real = |art: &str| !art::is_placeholder(&root.join(art));
    let has_real = card_versions_in(folders, card).iter().any(|version| real(&version.path))
        || primary_art_in(folders, card).is_some_and(|art| real(&art));
    !has_real
}

/// The faces of `card` (at `path`) that need art ([`needs_art`] of each
/// face that wants art of its own); none for a card with a `card_image`.
pub fn faces_without_art(root: &Path, path: &Path, card: &Card) -> Vec<MissingArt> {
    faces_without_art_in(&ArtFolders::new(root), path, card)
}

/// [`faces_without_art`] with the art folders read once for many cards.
pub fn faces_without_art_in(folders: &ArtFolders, path: &Path, card: &Card) -> Vec<MissingArt> {
    if card.card_image.as_deref().is_some_and(|image| !image.trim().is_empty()) {
        return Vec::new();
    }
    (0..card.face_count())
        .filter(|ix| card.face_wants_art(*ix))
        .filter_map(|ix| Some((ix, card.face(ix)?)))
        .filter(|(_, face)| needs_art_in(folders, face))
        .map(|(ix, face)| MissingArt {
            path: path.to_path_buf(),
            has_prompt: face.art_prompt.as_deref().is_some_and(|prompt| !prompt.trim().is_empty()),
            name: face.name,
            face: ix,
        })
        .collect()
}

/// Every card face in the set at `root` that needs art, by file name and
/// face.
pub fn cards_without_art(root: &Path) -> Vec<MissingArt> {
    let folders = ArtFolders::new(root);
    project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok()?;
            Some(faces_without_art_in(&folders, &path, &card))
        })
        .flatten()
        .collect()
}

/// Every card face in the set that wants art of its own, with art or
/// without (none of a card with a `card_image`): what "Draw all art in a
/// style…" draws a new version of.
pub fn all_art_faces(root: &Path) -> Vec<MissingArt> {
    project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok()?;
            if card.card_image.as_deref().is_some_and(|image| !image.trim().is_empty()) {
                return None;
            }
            let faces: Vec<MissingArt> = (0..card.face_count())
                .filter(|ix| card.face_wants_art(*ix))
                .filter_map(|ix| Some((ix, card.face(ix)?)))
                .map(|(ix, face)| MissingArt {
                    path: path.clone(),
                    has_prompt: face.art_prompt.as_deref().is_some_and(|prompt| !prompt.trim().is_empty()),
                    name: face.name,
                    face: ix,
                })
                .collect();
            Some(faces)
        })
        .flatten()
        .collect()
}

#[cfg(test)]
#[path = "art_missing_tests.rs"]
mod tests;
