//! Versions of a card's art. Every image directly in `art/` whose name
//! matches the card's name is a version of its art ([`crate::art_match`]):
//! `art/serra_angel.png` and `art/Serra Angel.png` are version 1,
//! `art/Serra Angel – 2.png` version 2, in any image format. The card's
//! `art` names the version shown (else version 1, the lowest), and
//! `printed_art` the versions printed ([`printed_art`], [`art_for_copy`]).
//!
//! A card whose `art` names a file that doesn't match its name keeps the
//! older rule: its versions are the files beside that one with the same
//! key ([`art_versions`]).

use std::path::Path;

use crate::Card;
use crate::art_match::{self, ArtIndex};
use crate::project::{ART_DIR, slug};

/// The file extensions art can have, as the preview loads them.
pub const IMAGE_EXTENSIONS: [&str; 5] = art_match::MATCH_EXTENSIONS;

/// One version of a card's art.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtVersion {
    /// 1 for the file without a suffix (or with `-1`).
    pub number: u32,
    /// Relative to the project folder, with `/`, as `art` holds it.
    pub path: String,
}

/// A file stem's base and version: `serra_angel-2` and `serra_angel – 2`
/// are `("serra_angel", 2)`, `serra_angel` and `serra_angel-1`
/// `("serra_angel", 1)` ([`art_match::split_suffix`]).
pub fn split_version(stem: &str) -> (&str, u32) {
    let (base, number) = art_match::split_suffix(stem);
    (base, number.unwrap_or(1))
}

/// Whether `path` names an image the preview can show.
pub fn is_image(path: &Path) -> bool {
    art_match::has_art_extension(path)
}

/// The card's own `art`, trimmed, if it has one.
pub(crate) fn explicit_art(card: &Card) -> Option<&str> {
    card.art.as_deref().map(str::trim).filter(|art| !art.is_empty())
}

/// The art path a card uses, or would use: its `art`, else
/// `art/<card name>.png`. Without the disk; [`primary_art`] looks there.
pub fn card_art_path(card: &Card) -> String {
    match explicit_art(card) {
        Some(art) => art.to_string(),
        None => format!("{ART_DIR}/{}.png", slug(&card.name)),
    }
}

/// The versions in `art/` matching the card's name (`index` is
/// [`ArtIndex::scan`] or [`ArtIndex::cached`] of the project).
pub fn matched_versions(index: &ArtIndex, card: &Card) -> Vec<ArtVersion> {
    index
        .versions(&art_match::name_key(&card.name))
        .into_iter()
        .map(|file| ArtVersion { number: file.number, path: file.path.clone() })
        .collect()
}

/// Whether the card's `art` (if any) is one of its name-matched versions.
fn art_matches_name(card: &Card, matched: &[ArtVersion]) -> bool {
    explicit_art(card).is_none_or(|art| matched.iter().any(|version| version.path == art))
}

/// Every version of the card's art: the images in `art/` matching its
/// name; or, if its `art` names another file, that file's versions.
pub fn card_versions(root: &Path, card: &Card) -> Vec<ArtVersion> {
    let matched = matched_versions(&ArtIndex::cached(root), card);
    match explicit_art(card) {
        Some(art) if !art_matches_name(card, &matched) => art_versions(root, art),
        _ => matched,
    }
}

/// The art the card shows: its `art`, else its lowest-numbered matched
/// version; `None` when there is neither.
pub fn primary_art(root: &Path, card: &Card) -> Option<String> {
    if let Some(art) = explicit_art(card) {
        return Some(art.to_string());
    }
    matched_versions(&ArtIndex::cached(root), card).into_iter().next().map(|version| version.path)
}

/// The number of the version the card shows, among `versions`.
pub fn primary_number(card: &Card, versions: &[ArtVersion]) -> Option<u32> {
    match explicit_art(card) {
        Some(art) => versions.iter().find(|v| v.path == art).map(|v| v.number),
        None => versions.first().map(|v| v.number),
    }
}

/// The art printed, in order: the versions `printed_art` names that exist
/// (unknown numbers skipped), else just the art shown. Empty without art.
pub fn printed_art(root: &Path, card: &Card) -> Vec<String> {
    let versions = card_versions(root, card);
    let printed: Vec<String> = card
        .printed_art
        .iter()
        .filter_map(|number| versions.iter().find(|v| v.number == *number))
        .map(|version| version.path.clone())
        .collect();
    if !printed.is_empty() {
        return printed;
    }
    primary_art(root, card).into_iter().collect()
}

/// The art of copy `copy` (from 0) of a card printed with `printed`
/// ([`printed_art`]): copies cycle through the versions in order, so
/// four copies of `[v1, v3]` are v1, v3, v1, v3. The PDF and the print
/// preview both use this.
pub fn art_for_copy(printed: &[String], copy: usize) -> Option<&str> {
    (!printed.is_empty()).then(|| printed[copy % printed.len()].as_str())
}

/// `art`'s folder (as written, `""` for the project's), its base name
/// and extension.
fn folder_and_base(art: &str) -> (String, String, String) {
    let path = Path::new(art);
    let folder = path.parent().map(|dir| dir.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|ext| ext.to_string_lossy().into_owned()).unwrap_or_else(|| "png".into());
    (folder, split_version(&stem).0.to_string(), ext)
}

fn join(folder: &str, file: &str) -> String {
    if folder.is_empty() { file.to_string() } else { format!("{folder}/{file}") }
}

/// Every version of the art at `art` (relative to `root`) on disk: the
/// image files in its folder with the same key as its name, with or
/// without a version suffix, by number (one file per number).
pub fn art_versions(root: &Path, art: &str) -> Vec<ArtVersion> {
    let (folder, base, _) = folder_and_base(art);
    let index = ArtIndex::scan_folder(root, &folder);
    index
        .versions(&art_match::normalize(&base))
        .into_iter()
        .map(|file| ArtVersion { number: file.number, path: file.path.clone() })
        .collect()
}

/// Where the next version of `art` goes: its base with the number after
/// the highest on disk (at least 2), in `art`'s format.
pub fn next_version_path(root: &Path, art: &str) -> String {
    let (_, _, ext) = folder_and_base(art);
    numbered_path(art, highest_version(root, art) + 1, &ext)
}

/// Version `number` of the art at `art`, as a file with extension `ext`:
/// `art/serra_angel.png`, 3, `png` is `art/serra_angel-3.png`.
pub fn numbered_path(art: &str, number: u32, ext: &str) -> String {
    let (folder, base, _) = folder_and_base(art);
    let file = if number <= 1 { format!("{base}.{ext}") } else { format!("{base}-{number}.{ext}") };
    join(&folder, &file)
}

/// The highest version number of the art at `art` on disk (1 if none).
pub fn highest_version(root: &Path, art: &str) -> u32 {
    art_versions(root, art).iter().map(|version| version.number).max().unwrap_or(1)
}

/// The version-1 path new versions of the card's art are numbered after
/// ([`numbered_path`]), always a PNG in `art/`:
/// - if its `art` is a file in `art/` that doesn't match its name, that
///   file's base (the older rule, so new versions show beside it);
/// - if it has matched versions, the base of the lowest one
///   (`art/serra_angel.png`, `art/Serra Angel.png`);
/// - else its slug if that matches its name (`art/serra_angel.png`),
///   else its name with only ASCII letters and spaces: `Niv-Mizzet,
///   Parun` is `art/NivMizzet Parun.png`, since `niv_mizzet_parun` keys
///   as `niv mizzet parun`, not `nivmizzet parun`.
pub fn version_base(root: &Path, card: &Card) -> String {
    let matched = matched_versions(&ArtIndex::cached(root), card);
    if let Some(art) = explicit_art(card)
        && !art_matches_name(card, &matched)
        && art.starts_with(&format!("{ART_DIR}/"))
        && !art[ART_DIR.len() + 1..].contains('/')
        && !art.contains("..")
    {
        return numbered_path(art, 1, "png");
    }
    if let Some(first) = matched.first() {
        return numbered_path(&first.path, 1, "png");
    }
    let key = art_match::name_key(&card.name);
    let slug = slug(&card.name);
    let base = if art_match::normalize(&slug) == key || key.is_empty() {
        slug
    } else {
        art_match::clean_name(split_version(&card.name).0)
    };
    format!("{ART_DIR}/{base}.png")
}

/// The highest version number among the card's versions (1 if none).
pub fn highest_card_version(root: &Path, card: &Card) -> u32 {
    let versions = card_versions(root, card);
    let base = version_base(root, card);
    versions
        .iter()
        .map(|version| version.number)
        .chain(art_versions(root, &base).iter().map(|version| version.number))
        .max()
        .unwrap_or(1)
}

/// The number a new version of the card's art gets: 1 when it has none
/// (so it is the card's art by name), else the one after the highest.
pub fn next_card_version(root: &Path, card: &Card) -> u32 {
    let base = version_base(root, card);
    if card_versions(root, card).is_empty() && art_versions(root, &base).is_empty() {
        1
    } else {
        highest_card_version(root, card) + 1
    }
}

/// Where version `number` of the card's art goes ([`version_base`]).
pub fn card_version_path(root: &Path, card: &Card, number: u32) -> String {
    numbered_path(&version_base(root, card), number, "png")
}

/// The card file `text` showing version `path` of its art: without an
/// `art` line when `path` is the version it shows by name anyway (its
/// lowest matched version), else with `art = path`. Only that line
/// changes.
pub fn use_art_text(root: &Path, text: &str, path: &str) -> anyhow::Result<String> {
    let card = Card::from_toml(text)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let by_name = matched_versions(&ArtIndex::cached(root), &card).into_iter().next();
    if by_name.is_some_and(|version| version.path == path) {
        doc.remove("art");
        Ok(doc.to_string())
    } else {
        Ok(crate::project::set_string_field(text, "art", path))
    }
}

/// The card file `text` with new art `path` as both the art shown and the
/// art printed of face `face` (0 the front), for a face that had no real
/// art. The front: [`use_art_text`], and no `printed_art`, which could
/// only name placeholders. A later face: the same `art` rule in its
/// `[[faces]]` table, against the versions matching the face's name.
pub fn adopt_art_text(root: &Path, text: &str, face: usize, path: &str) -> anyhow::Result<String> {
    if face > 0 {
        let card = Card::from_toml(text)?;
        let face_card = card.face(face).ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))?;
        let by_name = matched_versions(&ArtIndex::cached(root), &face_card).into_iter().next();
        let mut doc: toml_edit::DocumentMut = text.parse()?;
        let table = doc
            .get_mut("faces")
            .and_then(toml_edit::Item::as_array_of_tables_mut)
            .and_then(|faces| faces.get_mut(face - 1))
            .ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))?;
        if by_name.is_some_and(|version| version.path == path) {
            table.remove("art");
        } else {
            table.insert("art", toml_edit::value(path));
        }
        return Ok(doc.to_string());
    }
    let text = use_art_text(root, text, path)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if doc.remove("printed_art").is_none() {
        return Ok(text);
    }
    Ok(doc.to_string())
}

/// The version numbers printed: `printed_art`'s that exist, else the one
/// shown.
pub fn printed_numbers(card: &Card, versions: &[ArtVersion]) -> Vec<u32> {
    let printed: Vec<u32> =
        card.printed_art.iter().copied().filter(|number| versions.iter().any(|v| v.number == *number)).collect();
    if printed.is_empty() { primary_number(card, versions).into_iter().collect() } else { printed }
}

/// The card file `text` with version `number` printed or not, toggled:
/// `printed_art` lists the versions in order, and is left out when it
/// would only hold the version shown (the default). `None` when that
/// would leave nothing to print.
pub fn toggle_printed_text(root: &Path, text: &str, number: u32) -> anyhow::Result<Option<String>> {
    let card = Card::from_toml(text)?;
    let versions = card_versions(root, &card);
    let mut printed = printed_numbers(&card, &versions);
    match printed.iter().position(|n| *n == number) {
        Some(ix) => {
            printed.remove(ix);
        }
        None => printed.push(number),
    }
    if printed.is_empty() {
        return Ok(None);
    }
    printed.sort_unstable();
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if printed == primary_number(&card, &versions).into_iter().collect::<Vec<_>>() {
        doc.remove("printed_art");
    } else {
        let array: toml_edit::Array = printed.iter().map(|n| i64::from(*n)).collect();
        match doc.get_mut("printed_art") {
            Some(toml_edit::Item::Value(old)) => {
                let decor = old.decor().clone();
                let mut new = toml_edit::Value::Array(array);
                *new.decor_mut() = decor;
                *old = new;
            }
            _ => {
                doc.insert("printed_art", toml_edit::value(array));
            }
        }
    }
    Ok(Some(doc.to_string()))
}

#[cfg(test)]
#[path = "art_versions_tests.rs"]
mod tests;
