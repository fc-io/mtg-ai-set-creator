//! Versions of a card's art. Every image in `card art/` (or a subfolder of
//! it, any depth) whose name matches the card's name is a version of its art ([`crate::art_match`]):
//! `card art/serra_angel.png` and `card art/Serra Angel.png` are version 1,
//! `card art/Serra Angel – 2.png` version 2, in any image format. The card's
//! `art` names the version shown (else version 1, the lowest), and
//! `printed_art` the versions printed ([`printed_art`], [`art_for_copy`]).
//! Versions may be spread over subfolders; a new version goes beside the
//! lowest one ([`version_base`]), and a card in `card/red/` without art
//! gets its first in `card art/red/` when that folder exists
//! ([`version_base_at`]).
//!
//! A card whose `art` names a file that doesn't match its name keeps the
//! older rule: its versions are the files beside that one with the same
//! key ([`art_versions`]).

use std::path::Path;

use crate::Card;
use crate::art_match::{self, ArtFolders, ArtIndex};
use crate::face_edit;
use crate::folders::{art_dir_name, strip_art_dir};
use crate::project::slug;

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
/// `<art folder>/<card name>.png`. Only the art folder's name is read from
/// the disk; [`primary_art`] looks for the files.
pub fn card_art_path(root: &Path, card: &Card) -> String {
    match explicit_art(card) {
        Some(art) => art.to_string(),
        None => format!("{}/{}.png", art_dir_name(root), slug(&card.name)),
    }
}

/// The versions in `card art/` matching the card's name (`index` is
/// [`ArtIndex::scan`] or [`ArtIndex::cached`] of the project), files named
/// before accents were folded too ([`ArtIndex::name_versions`]).
pub fn matched_versions(index: &ArtIndex, card: &Card) -> Vec<ArtVersion> {
    index
        .name_versions(&card.name)
        .into_iter()
        .map(|file| ArtVersion { number: file.number, path: file.path.clone() })
        .collect()
}

/// Whether the card's `art` (if any) is one of its name-matched versions.
fn art_matches_name(card: &Card, matched: &[ArtVersion]) -> bool {
    explicit_art(card).is_none_or(|art| matched.iter().any(|version| version.path == art))
}

/// Every version of the card's art: the images in `card art/` matching its
/// name; or, if its `art` names another file, that file's versions.
pub fn card_versions(root: &Path, card: &Card) -> Vec<ArtVersion> {
    card_versions_in(&ArtFolders::new(root), card)
}

/// [`card_versions`] with the folders read once for a pass over many cards.
pub fn card_versions_in(art: &ArtFolders, card: &Card) -> Vec<ArtVersion> {
    let matched = matched_versions(art.names(), card);
    match explicit_art(card) {
        Some(path) if !art_matches_name(card, &matched) => art_versions_in(art, path),
        _ => matched,
    }
}

/// The art the card shows: its `art`, else its lowest-numbered matched
/// version; `None` when there is neither.
pub fn primary_art(root: &Path, card: &Card) -> Option<String> {
    primary_art_in(&ArtFolders::new(root), card)
}

/// The art whose file a copy starts from (New Art Version, an export):
/// the art the card shows ([`primary_art`]) when it is an image inside the
/// set. A card's `art` naming a file outside it (`..`, a full path), a
/// file behind a link out of the set nobody allowed on this computer
/// ([`crate::links::may_take`], [`art_link`] says which), or a file that
/// isn't an image, is never copied into the set or an export; drawing it
/// is another matter, it is shown on the card.
pub fn copyable_art(root: &Path, card: &Card) -> Option<String> {
    primary_art(root, card).filter(|art| {
        let path = root.join(art);
        crate::paths::is_inside(art)
            && crate::links::may_take(&path)
            && crate::image_file::real_file_extension(&path).is_some()
    })
}

/// The link out of the set, not allowed on this computer, that the art
/// the card shows is behind: why [`copyable_art`] copies nothing.
pub fn art_link(root: &Path, card: &Card) -> Option<crate::links::OutsideLink> {
    primary_art(root, card).and_then(|art| crate::links::taking_through(&root.join(art)))
}

/// [`primary_art`] with the folders read once for a pass over many cards.
pub fn primary_art_in(art: &ArtFolders, card: &Card) -> Option<String> {
    if let Some(path) = explicit_art(card) {
        return Some(path.to_string());
    }
    matched_versions(art.names(), card).into_iter().next().map(|version| version.path)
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
    printed_art_in(&ArtFolders::new(root), card)
}

/// [`printed_art`] with the folders read once for a pass over many cards.
pub fn printed_art_in(art: &ArtFolders, card: &Card) -> Vec<String> {
    printed_art_of(art, card, &card_versions_in(art, card))
}

/// [`printed_art`] given the card's versions ([`card_versions_in`]).
pub fn printed_art_of(art: &ArtFolders, card: &Card, versions: &[ArtVersion]) -> Vec<String> {
    let printed: Vec<String> = card
        .printed_art
        .iter()
        .filter_map(|number| versions.iter().find(|v| v.number == *number))
        .map(|version| version.path.clone())
        .collect();
    if !printed.is_empty() {
        return printed;
    }
    primary_art_in(art, card).into_iter().collect()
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
    let folder = path.parent().map(crate::paths::slashed).unwrap_or_default();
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
    art_versions_in(&ArtFolders::new(root), art)
}

/// [`art_versions`] with the folders read once for a pass over many cards.
pub fn art_versions_in(folders: &ArtFolders, art: &str) -> Vec<ArtVersion> {
    let (folder, base, _) = folder_and_base(art);
    let index = folders.folder(&folder);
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
/// `card art/serra_angel.png`, 3, `png` is `card art/serra_angel-3.png`.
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
/// ([`numbered_path`]), always a PNG in `card art/`:
/// - if its `art` is a file in `card art/` that doesn't match its name, that
///   file's base (the older rule, so new versions show beside it);
/// - if it has matched versions, the base of the lowest one
///   (`card art/serra_angel.png`, `card art/Serra Angel.png`), or when
///   that is named the older way, accents dropped (`Norrbrke.png` for
///   `Norrbärke`), the new base below in its folder;
/// - else its slug if that matches its name (`card art/serra_angel.png`,
///   `Bjära` `card art/bjara.png`), else its name with accents folded and
///   only ASCII letters and spaces: `Niv-Mizzet, Parun` is `card
///   art/NivMizzet Parun.png`, since `niv_mizzet_parun` keys as `niv mizzet
///   parun`, not `nivmizzet parun`.
pub fn version_base(root: &Path, card: &Card) -> String {
    version_base_at(root, card, None)
}

/// [`version_base`] for the card in the file `file`: a card in a
/// subfolder of the card folder (`card/red/bolt.toml`) without art yet gets
/// its new art in the same subfolder of the art folder (`card art/red/`)
/// when that folder exists. Art it has already decides, as in
/// [`version_base`].
pub fn version_base_at(root: &Path, card: &Card, file: Option<&Path>) -> String {
    let matched = matched_versions(&ArtIndex::cached(root), card);
    if let Some(art) = explicit_art(card)
        && !art_matches_name(card, &matched)
        && strip_art_dir(art).is_some()
        && crate::paths::is_inside(art)
    {
        return numbered_path(art, 1, "png");
    }
    let key = art_match::name_key(&card.name);
    let slug = slug(&card.name);
    let base = if art_match::normalize(&slug) == key || key.is_empty() {
        slug
    } else {
        art_match::clean_name(split_version(&card.name).0)
    };
    if let Some(first) = matched.first() {
        let (folder, first_base, _) = folder_and_base(&first.path);
        if art_match::normalize(&first_base) == key {
            return numbered_path(&first.path, 1, "png");
        }
        return join(&folder, &format!("{base}.png"));
    }
    let folder = match file.and_then(|file| card_subfolder(root, file)) {
        Some(sub) if root.join(art_dir_name(root)).join(&sub).is_dir() => format!("{}/{sub}", art_dir_name(root)),
        _ => art_dir_name(root).to_string(),
    };
    format!("{folder}/{base}.png")
}

/// The subfolder of the card folder the card file `file` is in (`red`,
/// `red/goblins`), if any.
pub fn card_subfolder(root: &Path, file: &Path) -> Option<String> {
    let rel = crate::paths::try_rel(root, file)?;
    let inside = crate::folders::strip_cards_dir(&rel)?;
    let (sub, _) = inside.rsplit_once('/')?;
    (!sub.is_empty() && !sub.split('/').any(|part| part.is_empty() || part.starts_with('.') || part == ".."))
        .then(|| sub.to_string())
}

/// The highest version number among the card's versions (1 if none).
pub fn highest_card_version(root: &Path, card: &Card) -> u32 {
    highest_version_from(root, card, &version_base(root, card))
}

fn highest_version_from(root: &Path, card: &Card, base: &str) -> u32 {
    card_versions(root, card)
        .iter()
        .map(|version| version.number)
        .chain(art_versions(root, base).iter().map(|version| version.number))
        .max()
        .unwrap_or(1)
}

/// The number a new version of the card's art gets: 1 when it has none
/// (so it is the card's art by name), else the one after the highest.
pub fn next_card_version(root: &Path, card: &Card) -> u32 {
    next_card_version_at(root, card, None)
}

/// [`next_card_version`] for the card in `file` ([`version_base_at`]).
pub fn next_card_version_at(root: &Path, card: &Card, file: Option<&Path>) -> u32 {
    let base = version_base_at(root, card, file);
    if card_versions(root, card).is_empty() && art_versions(root, &base).is_empty() {
        1
    } else {
        highest_version_from(root, card, &base) + 1
    }
}

/// Where version `number` of the card's art goes ([`version_base`]).
pub fn card_version_path(root: &Path, card: &Card, number: u32) -> String {
    card_version_path_at(root, card, number, None)
}

/// [`card_version_path`] for the card in `file` ([`version_base_at`]).
pub fn card_version_path_at(root: &Path, card: &Card, number: u32, file: Option<&Path>) -> String {
    numbered_path(&version_base_at(root, card, file), number, "png")
}

/// Where version `number` of the card's art goes as a copy of the image
/// `source` ([`card_version_path`]), in `source`'s real format whatever
/// its extension says: a copy of a JPEG is `-N.jpg`. A PNG without one.
pub fn copy_version_path(root: &Path, card: &Card, number: u32, source: Option<&Path>) -> String {
    copy_version_path_at(root, card, number, source, None)
}

/// [`copy_version_path`] for the card in `file` ([`version_base_at`]).
pub fn copy_version_path_at(
    root: &Path,
    card: &Card,
    number: u32,
    source: Option<&Path>,
    file: Option<&Path>,
) -> String {
    let path = card_version_path_at(root, card, number, file);
    match source.and_then(crate::image_file::real_file_extension) {
        Some(ext) => crate::image_file::with_extension(&path, ext),
        None => path,
    }
}

/// When the card's `art` names an image in the art folder that isn't one
/// of its own versions (another card's art, which matches that card's
/// name), where the card's own copy of it goes: its next version
/// ([`copy_version_path_at`], in the image's format), so each card owns
/// its art and new versions go beside its own. `(the image, the copy)`.
/// Only an image inside the set's art folder ([`crate::paths::is_inside`]),
/// not behind a link out of the set nobody allowed ([`crate::links`]).
pub fn own_copy(root: &Path, card: &Card, file: Option<&Path>) -> Option<(String, String)> {
    let art = explicit_art(card)?;
    let path = root.join(art);
    if strip_art_dir(art).is_none()
        || !crate::paths::is_inside(art)
        || !path.is_file()
        || !crate::links::may_take(&path)
        || crate::image_file::real_file_extension(&path).is_none()
    {
        return None;
    }
    if art_matches_name(card, &matched_versions(&ArtIndex::cached(root), card)) {
        return None;
    }
    let own = Card { art: None, ..card.clone() };
    let number = next_card_version_at(root, &own, file);
    Some((art.to_string(), copy_version_path_at(root, &own, number, Some(&root.join(art)), file)))
}

/// Face `face` (0 the front) of the card file `text`, as a card of its own.
fn face_of(text: &str, face: usize) -> anyhow::Result<Card> {
    Card::from_toml(text)?.face(face).ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))
}

/// The card file `text` showing version `path` of face `face`'s art (0
/// the front, else its `[[faces]]` table): without an `art` line when
/// `path` is the version it shows by name anyway (its lowest matched
/// version), else with `art = path`. Only that line changes.
pub fn use_art_text(root: &Path, text: &str, face: usize, path: &str) -> anyhow::Result<String> {
    let card = face_of(text, face)?;
    let by_name = matched_versions(&ArtIndex::cached(root), &card).into_iter().next();
    let by_name = by_name.is_some_and(|version| version.path == path);
    if face == 0 && !by_name {
        // A new line goes after the other top-level fields.
        return Ok(crate::project::set_string_field(text, "art", path));
    }
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = face_edit::table_mut(&mut doc, face)?;
    if by_name {
        table.remove("art");
    } else {
        face_edit::set_value(table, "art", path);
    }
    Ok(doc.to_string())
}

/// The card file `text` with new art `path` as both the art shown and the
/// art printed of face `face` (0 the front), for a face that had no real
/// art: [`use_art_text`], and no `printed_art`, which could only name
/// placeholders.
pub fn adopt_art_text(root: &Path, text: &str, face: usize, path: &str) -> anyhow::Result<String> {
    let text = use_art_text(root, text, face, path)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if face_edit::table_mut(&mut doc, face)?.remove("printed_art").is_none() {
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

/// The card file `text` with version `number` of face `face`'s art
/// printed or not, toggled: `printed_art` (in the face's table) lists the
/// versions in order, and is left out when it would only hold the version
/// shown (the default). `None` when that would leave nothing to print.
pub fn toggle_printed_text(root: &Path, text: &str, face: usize, number: u32) -> anyhow::Result<Option<String>> {
    let card = face_of(text, face)?;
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
    let table = face_edit::table_mut(&mut doc, face)?;
    if printed == primary_number(&card, &versions).into_iter().collect::<Vec<_>>() {
        table.remove("printed_art");
    } else {
        let array: toml_edit::Array = printed.iter().map(|n| i64::from(*n)).collect();
        face_edit::set_value(table, "printed_art", array);
    }
    Ok(Some(doc.to_string()))
}

#[cfg(test)]
#[path = "art_versions_tests.rs"]
mod tests;
