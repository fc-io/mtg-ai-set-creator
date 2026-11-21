//! Which cards have no art yet, for "Generate Art for Cards Without Art"
//! and `generate-art --missing`. A card is without art when none of its
//! versions ([`crate::art_versions::card_versions`]) is real art: it has no
//! version, or only placeholder ones ([`crate::art::is_placeholder`]), or
//! its `art` names a missing file. A card with a `card_image` is never
//! without art (the finished image is the whole card), nor is a card whose
//! TOML doesn't parse (there is nothing to draw from).
//!
//! Once cards have faces, each face that needs art is one item; today a
//! card is one item with `face: None`.

use std::path::{Path, PathBuf};

use crate::art_versions::{card_versions, primary_art};
use crate::{Card, art, project};

/// One card (or face) that needs art.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingArt {
    /// The card's file.
    pub path: PathBuf,
    /// The card's name, as shown in the batch.
    pub name: String,
    /// The face that needs art, for multi-face cards; `None` for the card.
    pub face: Option<usize>,
    /// Whether it has an `art_prompt`; without one the prompt is drawn
    /// from its name, type line and flavor text (`art::prompt`).
    pub has_prompt: bool,
}

/// Whether `card` needs art: no `card_image`, and no version of its art
/// that is a real image.
pub fn needs_art(root: &Path, card: &Card) -> bool {
    if card.card_image.as_deref().is_some_and(|image| !image.trim().is_empty()) {
        return false;
    }
    let real = |art: &str| !art::is_placeholder(&root.join(art));
    let has_real = card_versions(root, card).iter().any(|version| real(&version.path))
        || primary_art(root, card).is_some_and(|art| real(&art));
    !has_real
}

/// Every card in the set at `root` that needs art ([`needs_art`]), by
/// file name.
pub fn cards_without_art(root: &Path) -> Vec<MissingArt> {
    project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok()?;
            needs_art(root, &card).then(|| MissingArt {
                name: card.name.clone(),
                has_prompt: card.art_prompt.as_deref().is_some_and(|prompt| !prompt.trim().is_empty()),
                face: None,
                path,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "art_missing_tests.rs"]
mod tests;
