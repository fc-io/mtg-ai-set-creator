//! Per-card template part overrides, matched to cards by name as art is
//! ([`crate::art_match`]). An image in `<set>/template/cards/` named
//! `<part>-<Card Name>[-N].<ext>` replaces that part of the template on
//! that card only: `textbox-Island.png`, `landsymbol – island.svg`,
//! `frame_Serra Angel-2.png`, `mana-u-Island.svg`.
//!
//! - `<part>` is one of [`PART_KEYWORDS`] (or `mana-<code>`), matched
//!   case-insensitively, and must be followed by a separator: a run of
//!   spaces, `_` and dashes ([`DASHES`]) holding at least one dash or `_`.
//!   A file whose stem doesn't start that way isn't a part file, so
//!   `Frame of Mind.png` is ignored and `frame-Frame of Mind.png` is the
//!   frame of the card "Frame of Mind".
//! - The rest is the card name and version as an art file's stem
//!   ([`art_match::art_key`]): a dash and digits at the end is the
//!   version, `_` is a space, only ASCII letters count, case is ignored.
//! - The card shows its lowest version of each part unless its `[parts]`
//!   table names another (`landsymbol = 2`).
//!
//! Rules and decisions: `docs/templates.md`, "Per-card overrides".

use std::path::Path;

use crate::Card;
use crate::art_match::{self, DASHES};

/// Where part overrides live, relative to the set's root.
pub const PARTS_DIR: &str = "template/cards";

/// The file extensions a part override can have: the art formats and SVG.
pub const PART_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "svg"];

/// The parts a card can override, as the keyword starts the file name.
/// The layer parts are the default template's layer names; `mana` takes a
/// symbol code after it (`mana-u-`, `mana-2-`, `mana-wu-`).
pub const PART_KEYWORDS: [(&str, &str); 15] = [
    ("frame", "the frame body (the whole card)"),
    ("border", "the border round the frame"),
    ("window", "the art window's edge"),
    ("crown", "the legendary crown"),
    ("title", "the title plate"),
    ("type", "the type line plate"),
    ("textbox", "the rules text box"),
    ("pt", "the power/toughness plate"),
    ("shield", "the loyalty or custom counter shield"),
    ("loyaltyplus", "a planeswalker's +N badge"),
    ("loyaltyminus", "a planeswalker's −N badge"),
    ("loyaltyzero", "a planeswalker's 0 badge"),
    ("setsymbol", "the set symbol on the type line"),
    ("landsymbol", "the big mana symbol in a basic land's text box"),
    ("mana", "one mana symbol, wherever the card shows it: mana-<code>-"),
];

/// One override file in `template/cards/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartFile {
    /// The part: a keyword, or `mana-<code>` (lower case).
    pub part: String,
    /// The card name's key ([`art_match::normalize`]).
    pub key: String,
    pub number: u32,
    /// Relative to the project folder, with `/`:
    /// `template/cards/landsymbol-Island.png`.
    pub path: String,
}

impl PartFile {
    /// The path relative to the template folder, as the renderer reads
    /// template files: `cards/landsymbol-Island.png`.
    pub fn template_rel(&self) -> &str {
        self.path.strip_prefix("template/").unwrap_or(&self.path)
    }
}

fn is_separator(ch: char) -> bool {
    ch == ' ' || ch == '_' || DASHES.contains(&ch)
}

/// `text` after a separator at its start (a run of spaces, `_` and dashes
/// with at least one dash or `_`), or `None`.
fn after_separator(text: &str) -> Option<&str> {
    let end = text.find(|ch: char| !is_separator(ch)).unwrap_or(text.len());
    let sep = &text[..end];
    sep.chars().any(|ch| ch != ' ').then_some(&text[end..])
}

/// A part file's stem split into its part, card key and version:
/// `landsymbol – Island-2` is `("landsymbol", "island", 2)`,
/// `mana_U_Island` `("mana-u", "island", 1)`. `None` when the stem
/// doesn't start with a keyword and a separator, or names no card.
pub fn parse_part_stem(stem: &str) -> Option<(String, String, u32)> {
    let lower = stem.to_ascii_lowercase();
    // The longest keyword the stem starts with that a separator follows.
    let (keyword, rest) = PART_KEYWORDS
        .iter()
        .map(|(keyword, _)| *keyword)
        .filter(|keyword| lower.starts_with(keyword))
        .filter_map(|keyword| Some((keyword, after_separator(&stem[keyword.len()..])?)))
        .max_by_key(|(keyword, _)| keyword.len())?;
    let (part, rest) = if keyword == "mana" {
        let end = rest.find(is_separator)?;
        let code = rest[..end].to_ascii_lowercase();
        if code.is_empty() || code.len() > 8 || !code.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            return None;
        }
        (format!("mana-{code}"), after_separator(&rest[end..])?)
    } else {
        (keyword.to_string(), rest)
    };
    let (key, number) = art_match::art_key(rest);
    (!key.is_empty()).then_some((part, key, number))
}

/// Whether `path` has an extension a part override can have.
pub fn has_part_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| PART_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

/// The part files in a set's `template/cards/` and its subfolders, by
/// part, key, number and path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartIndex {
    pub files: Vec<PartFile>,
}

impl PartIndex {
    /// Reads `root/template/cards/`.
    pub fn scan(root: &Path) -> PartIndex {
        let dir = root.join(PARTS_DIR);
        let mut files: Vec<PartFile> = crate::folders::files_under(&dir)
            .into_iter()
            .filter(|path| has_part_extension(path))
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?;
                if file.starts_with('.') {
                    return None;
                }
                let (part, key, number) = parse_part_stem(path.file_stem()?.to_str()?)?;
                let rel = crate::paths::try_rel(&dir, &path)?;
                Some(PartFile { part, key, number, path: format!("{PARTS_DIR}/{rel}") })
            })
            .collect();
        files.sort_by(|a, b| (&a.part, &a.key, a.number, &a.path).cmp(&(&b.part, &b.key, b.number, &b.path)));
        PartIndex { files }
    }

    /// [`Self::scan`], read again only when a file was added, removed or
    /// renamed under `template/cards/` ([`crate::folders::StampedCache`]):
    /// cheap enough for every render.
    pub fn cached(root: &Path) -> std::sync::Arc<PartIndex> {
        static CACHE: crate::folders::StampedCache<PartIndex> = crate::folders::StampedCache::new();
        CACHE.get(&root.join(PARTS_DIR), || Self::scan(root)).unwrap_or_default()
    }

    /// The card's overrides: per part, its versions (one file per number,
    /// the first by path), lowest first; parts in name order.
    pub fn for_card(&self, card: &Card) -> Vec<(String, Vec<&PartFile>)> {
        // Files named before accents were folded match too.
        let keys = art_match::name_keys(&card.name);
        let mut files: Vec<&PartFile> = self.files.iter().filter(|file| keys.contains(&file.key)).collect();
        files.sort_by(|a, b| (&a.part, a.number, &a.path).cmp(&(&b.part, b.number, &b.path)));
        let mut parts: Vec<(String, Vec<&PartFile>)> = Vec::new();
        for file in files {
            match parts.last_mut() {
                Some((part, versions)) if *part == file.part => {
                    if versions.last().is_none_or(|last| last.number != file.number) {
                        versions.push(file);
                    }
                }
                _ => parts.push((file.part.clone(), vec![file])),
            }
        }
        parts
    }

    /// The file the card shows for each overridden part: the version its
    /// `[parts]` names if there is one, else the lowest.
    pub fn shown(&self, card: &Card) -> Vec<(String, &PartFile)> {
        self.for_card(card)
            .into_iter()
            .map(|(part, versions)| {
                let chosen = card
                    .parts
                    .get(&part)
                    .and_then(|number| versions.iter().find(|file| file.number == *number))
                    .unwrap_or(&versions[0]);
                (part, *chosen)
            })
            .collect()
    }
}

/// The number of the version of `part` the card shows, among `versions`.
pub fn shown_number(card: &Card, part: &str, versions: &[&PartFile]) -> Option<u32> {
    card.parts
        .get(part)
        .filter(|number| versions.iter().any(|file| file.number == **number))
        .copied()
        .or_else(|| versions.first().map(|file| file.number))
}

/// Where a new override of `part` for the card goes: version 1 if it has
/// none, else the one after its highest, as
/// `template/cards/<part>-<Card Name>[-N].<ext>`.
pub fn new_part_path(index: &PartIndex, card: &Card, part: &str, ext: &str) -> String {
    let highest = index
        .for_card(card)
        .into_iter()
        .find(|(name, _)| name == part)
        .and_then(|(_, versions)| versions.last().map(|file| file.number));
    let name = art_match::clean_name(art_match::split_suffix(&card.name).0);
    match highest {
        None => format!("{PARTS_DIR}/{part}-{name}.{ext}"),
        Some(n) => format!("{PARTS_DIR}/{part}-{name}-{}.{ext}", n + 1),
    }
}

/// The card file `text` showing version `number` of `part` on face
/// `face` (0 the front, whose overrides match its name; a later face's
/// match the face's name): `[parts]` (`[faces.parts]` for a later face)
/// gets `part = number`, or loses it when `number` is the lowest version
/// (shown anyway; the table goes when it empties). Only that changes.
pub fn use_part_text(index: &PartIndex, text: &str, face: usize, part: &str, number: u32) -> anyhow::Result<String> {
    let card = Card::from_toml(text)?.face(face).ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))?;
    let lowest = index
        .for_card(&card)
        .into_iter()
        .find(|(name, _)| name == part)
        .and_then(|(_, versions)| versions.first().map(|file| file.number));
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = crate::face_edit::table_mut(&mut doc, face)?;
    if lowest == Some(number) {
        if let Some(parts) = table.get_mut("parts").and_then(|item| item.as_table_like_mut()) {
            parts.remove(part);
            if parts.is_empty() {
                table.remove("parts");
            }
        }
    } else {
        if !table.contains_key("parts") {
            let mut parts = toml_edit::Table::new();
            // After the face's own fields, as `[parts]` / `[faces.parts]`.
            parts.set_implicit(false);
            table.insert("parts", toml_edit::Item::Table(parts));
        }
        table["parts"][part] = toml_edit::value(i64::from(number));
    }
    Ok(doc.to_string())
}

#[cfg(test)]
#[path = "card_parts_tests.rs"]
mod tests;
