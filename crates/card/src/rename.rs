//! Renaming card files with what is named after them: the agent's
//! `rename_card` (`docs/agent.md`, "Renaming files"). A card's file moves,
//! and with it the art versions and part overrides named after the file,
//! so `card/singe.toml` → `card/sveda.toml` takes `card art/singe.png` and
//! `card art/singe-2.png` to `sveda.png` and `sveda-2.png`.
//!
//! - **Art** ([`crate::art_match`]): every image in the art folder (any
//!   subfolder) whose key is the old file name's, and the versions of the
//!   card's own `art` with that key, keeping its folder, number and format;
//!   the card's `art` (and `card_image`) follow ([`crate::moves::fixups`]),
//!   and `printed_art` names numbers, which stay. Unless the card is still
//!   named after the old file name (`Singe` in `singe.toml` renamed to
//!   `brand.toml`): its art is then the name's, matched by it, and stays.
//!   So a card renamed `Sveda` whose file follows takes its art along.
//! - **Part overrides** ([`crate::card_parts`]) match by the card's name,
//!   not its file: those named after the old file name move only when the
//!   card's name matches the new one (a card renamed to `Sveda` whose file
//!   follows), `frame-Singe.png` → `frame-Sveda.png`; otherwise they would
//!   stop matching.
//! - A file another card uses (its name or `art` has the same key) stays,
//!   as does one whose new name is taken: nothing of another card moves,
//!   nothing is written over.
//!
//! The rest of the references (print runs' and boosters' card ids, cards'
//! `art` paths) follow as for any move: [`crate::moves::fixups`], over
//! every rename of a batch at once.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::Card;
use crate::art_match::{self, ArtFolders, ArtIndex};
use crate::card_parts::{PARTS_DIR, PartIndex};
use crate::folders;
use crate::project::slug;

/// `name` as a card file's stem: accented Latin letters as their plain
/// ones (`å`, `ä` → `a`, `ö`, `ø` → `o`, `ß` → `ss`, `æ` → `ae`), then
/// [`slug`] (lowercase ASCII letters, digits and `_`): `Häxans kittel` →
/// `haxans_kittel`.
pub fn file_slug(name: &str) -> String {
    let folded: String = name.chars().map(fold).collect();
    slug(&folded)
}

/// One letter without its accent (as a string: `ß` → `ss`).
fn fold(ch: char) -> String {
    let plain = match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'æ' => "ae",
        'Æ' => "AE",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Ć' | 'Č' => "C",
        'ď' | 'đ' | 'ð' => "d",
        'Ď' | 'Đ' | 'Ð' => "D",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
        'ğ' => "g",
        'Ğ' => "G",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'Į' | 'İ' => "I",
        'ł' | 'ľ' | 'ĺ' => "l",
        'Ł' | 'Ľ' | 'Ĺ' => "L",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'œ' => "oe",
        'Œ' => "OE",
        'ŕ' | 'ř' => "r",
        'Ŕ' | 'Ř' => "R",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'Ś' | 'Š' | 'Ş' | 'Ș' => "S",
        'ß' => "ss",
        'ť' | 'ţ' | 'ț' => "t",
        'Ť' | 'Ţ' | 'Ț' => "T",
        'þ' => "th",
        'Þ' => "TH",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' | 'Ų' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'ź' | 'ż' | 'ž' => "z",
        'Ź' | 'Ż' | 'Ž' => "Z",
        other => return other.to_string(),
    };
    plain.to_string()
}

/// Where `to` (a new name for the card file `from`) puts it, or why it
/// can't go there. A plain name (`sveda.toml`, `.toml` optional) stays in
/// `from`'s folder; a name with a folder (`red/sveda.toml`, `card/` in
/// front optional) is a path in the card folder, subfolders made as
/// needed. The file's stem is made a [`file_slug`] (`Sveda` →
/// `sveda.toml`); folders must be plain names (no `..`, nothing hidden).
/// Refused: a name that is taken, or leaves the card folder.
pub fn target(root: &Path, from: &Path, to: &str) -> Result<PathBuf, String> {
    let cards = folders::cards_dir(root);
    let given = to.trim();
    let rel = folders::strip_cards_dir(given).unwrap_or(given);
    let bad = || format!("“{to}” isn't a card file name");
    if rel.is_empty() || rel.contains('\\') || rel.contains(':') {
        return Err(bad());
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|part| part.trim().is_empty() || part.starts_with('.')) {
        return Err(bad());
    }
    let (file, dirs) = parts.split_last().ok_or_else(bad)?;
    let stem = file.strip_suffix(".toml").unwrap_or(file);
    let stem = file_slug(stem);
    if stem == "card" && !file.trim_end_matches(".toml").eq_ignore_ascii_case("card") {
        return Err(format!("“{to}” has no letters to name a file by"));
    }
    let folder = match (dirs.is_empty(), given.contains('/')) {
        // A name alone stays beside the file.
        (true, false) => from.parent().map(Path::to_path_buf).unwrap_or_else(|| cards.clone()),
        _ => dirs.iter().fold(cards.clone(), |dir, part| dir.join(part.trim())),
    };
    let path = folder.join(format!("{stem}.toml"));
    if !path.starts_with(&cards) {
        return Err(bad());
    }
    if path != from && path.exists() {
        let shown = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        return Err(format!("{shown} already exists"));
    }
    Ok(path)
}

/// One card's rename, worked out ([`plan`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardRename {
    /// The card file, before and after.
    pub from: PathBuf,
    pub to: PathBuf,
    /// Its art versions and part overrides that move with it, `(from, to)`.
    pub with: Vec<(PathBuf, PathBuf)>,
}

impl CardRename {
    /// Every file that moves, the card first.
    pub fn moves(&self) -> Vec<(PathBuf, PathBuf)> {
        std::iter::once((self.from.clone(), self.to.clone())).chain(self.with.iter().cloned()).collect()
    }

    /// Moves the files: the card (or `Err`, and nothing moves), then each
    /// of the others that can (one whose new name came meanwhile stays).
    /// Returns the moves made, the card's first.
    pub fn apply(&self) -> std::io::Result<Vec<(PathBuf, PathBuf)>> {
        if self.to.exists() {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "its new name is taken"));
        }
        move_file(&self.from, &self.to)?;
        let mut done = vec![(self.from.clone(), self.to.clone())];
        for (from, to) in &self.with {
            if !to.exists() && move_file(from, to).is_ok() {
                done.push((from.clone(), to.clone()));
            }
        }
        Ok(done)
    }
}

/// Moves a file, making its new folder.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(from, to)
}

/// Moves files back, last first: each `to` that is there goes back to its
/// `from` if that is free. Returns the moves undone, as `(to, from)`.
pub fn undo(moves: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, PathBuf)> {
    moves
        .iter()
        .rev()
        .filter(|(from, to)| to.exists() && !from.exists() && move_file(to, from).is_ok())
        .map(|(from, to)| (to.clone(), from.clone()))
        .collect()
}

/// `path` relative to `root` with `/`.
fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// The key a card file's stem gives its art ([`art_match::name_key`]).
fn stem_key(path: &Path) -> String {
    path.file_stem().map(|stem| art_match::name_key(&stem.to_string_lossy())).unwrap_or_default()
}

/// `rel_path` (a file relative to the set) with its stem's base replaced
/// by `base`, version `number` kept: `card art/red/singe-2.png`, `sveda`
/// → `card art/red/sveda-2.png`.
fn renamed_file(rel_path: &str, base: &str, number: u32) -> String {
    let path = Path::new(rel_path);
    let folder = path.parent().map(|dir| dir.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let ext = path.extension().map(|ext| format!(".{}", ext.to_string_lossy())).unwrap_or_default();
    let file = match number {
        0 | 1 => format!("{base}{ext}"),
        n => format!("{base}-{n}{ext}"),
    };
    if folder.is_empty() { file } else { format!("{folder}/{file}") }
}

/// Works out `renames` (card files, `(from, to)`, each `to` from
/// [`target`]) together: what moves with each card, read once for them
/// all. `read` gives a file's text now (an open tab's, else the file's).
pub fn plan(root: &Path, renames: &[(PathBuf, PathBuf)], read: &dyn Fn(&Path) -> Option<String>) -> Vec<CardRename> {
    let art = ArtIndex::scan(root);
    let folders_read = ArtFolders::new(root);
    let parts = PartIndex::scan(root);
    let cards: Vec<(PathBuf, Card)> = crate::card_ids::ids(root)
        .into_iter()
        .filter_map(|id| Some((id.path.clone(), Card::from_toml(&read(&id.path)?).ok()?)))
        .collect();
    // Who uses each key: cards by a face's name or `art`.
    let mut users: HashMap<String, HashSet<&Path>> = HashMap::new();
    for (path, card) in &cards {
        for face in card.face_cards() {
            users.entry(art_match::name_key(&face.name)).or_default().insert(path);
            if let Some(explicit) = face.art.as_deref().map(str::trim).filter(|art| !art.is_empty()) {
                let stem =
                    Path::new(explicit).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                users.entry(art_match::art_key(&stem).0).or_default().insert(path);
            }
        }
    }
    let used_by_other = |key: &str, card: &Path| users.get(key).is_some_and(|by| by.iter().any(|by| *by != card));
    // Paths the batch has given out, lowercased (a case-insensitive disk).
    let mut claimed: HashSet<String> = HashSet::new();
    let mut free = |rel_path: &str, taken_key: &dyn Fn() -> bool| -> bool {
        let lower = rel_path.to_lowercase();
        if root.join(rel_path).exists() || claimed.contains(&lower) || taken_key() {
            return false;
        }
        claimed.insert(lower);
        true
    };
    let mut out = Vec::new();
    for (from, to) in renames {
        let mut rename = CardRename { from: from.clone(), to: to.clone(), ..CardRename::default() };
        let (old_key, new_key) = (stem_key(from), stem_key(to));
        let new_base = to.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let card = cards.iter().find(|(path, _)| path == from).map(|(_, card)| card);
        if old_key.is_empty() || old_key == new_key || used_by_other(&old_key, from) {
            out.push(rename);
            continue;
        }
        let faces = card.map(Card::face_cards).unwrap_or_default();
        // The art named after the old file: in the art folder, and beside
        // the card's own `art` wherever that is; not when that is the art
        // of the card's name.
        let named_after = faces.iter().any(|face| art_match::name_key(&face.name) == old_key);
        let mut files: Vec<(String, u32)> = match named_after {
            true => Vec::new(),
            false => art.with_key(&old_key).iter().map(|file| (file.path.clone(), file.number)).collect(),
        };
        for face in faces.iter().filter(|_| !named_after) {
            if let Some(explicit) = face.art.as_deref().map(str::trim).filter(|art| !art.is_empty()) {
                for version in crate::art_versions::art_versions_in(&folders_read, explicit) {
                    let stem = Path::new(&version.path).file_stem().map(|s| s.to_string_lossy().into_owned());
                    if stem.is_some_and(|stem| art_match::art_key(&stem).0 == old_key)
                        && !files.iter().any(|(path, _)| *path == version.path)
                    {
                        files.push((version.path, version.number));
                    }
                }
            }
        }
        let mut art_moves: Vec<(String, String)> = Vec::new();
        for (path, number) in files {
            let new = renamed_file(&path, &new_base, number);
            let folder = Path::new(&new).parent().map(Path::to_path_buf).unwrap_or_default();
            // Another file of that key and number in the folder is taken too.
            let taken = || {
                art.with_key(&new_key)
                    .iter()
                    .any(|file| file.number == number && Path::new(&file.path).parent() == Some(folder.as_path()))
            };
            if free(&new, &taken) {
                art_moves.push((path, new));
            }
        }
        // Part overrides named after the old file, when the card's name
        // matches the new one: they match it again.
        if let Some(face) = faces.iter().find(|face| art_match::name_key(&face.name) == new_key) {
            let name = art_match::clean_name(art_match::split_suffix(&face.name).0);
            for file in parts.files.iter().filter(|file| file.key == old_key) {
                let ext = Path::new(&file.path).extension().map(|e| e.to_string_lossy().into_owned());
                let sub = file
                    .path
                    .strip_prefix(PARTS_DIR)
                    .and_then(|rest| Path::new(rest.trim_start_matches('/')).parent().map(Path::to_path_buf))
                    .filter(|sub| !sub.as_os_str().is_empty());
                let stem = match file.number {
                    0 | 1 => format!("{}-{name}", file.part),
                    n => format!("{}-{name}-{n}", file.part),
                };
                let file_name = format!("{stem}.{}", ext.unwrap_or_else(|| "png".into()));
                let new = match sub {
                    Some(sub) => format!("{PARTS_DIR}/{}/{file_name}", sub.to_string_lossy().replace('\\', "/")),
                    None => format!("{PARTS_DIR}/{file_name}"),
                };
                let taken = || {
                    parts
                        .files
                        .iter()
                        .any(|other| other.part == file.part && other.key == new_key && other.number == file.number)
                };
                if free(&new, &taken) {
                    art_moves.push((file.path.clone(), new));
                }
            }
        }
        rename.with = art_moves.into_iter().map(|(old, new)| (root.join(old), root.join(new))).collect();
        out.push(rename);
    }
    out
}

/// `new`, a card's whole new text worked out before its art moved (an
/// update of the same answer, accepted after the rename), with each
/// face's `art` and `card_image` as `current` (the card now) has them
/// where `new` names a file that isn't there and `current` one that is:
/// the card keeps showing its art. Else `new` as it is.
pub fn keep_art(root: &Path, current: &str, new: &str) -> String {
    let Ok(now) = current.parse::<toml::Table>() else { return new.to_string() };
    let Ok(mut doc) = new.parse::<toml_edit::DocumentMut>() else { return new.to_string() };
    let faces = doc.get("faces").and_then(toml_edit::Item::as_array_of_tables).map_or(0, |faces| faces.len());
    let mut changed = false;
    for face in 0..=faces {
        let now_face = match face {
            0 => Some(&now),
            n => now
                .get("faces")
                .and_then(toml::Value::as_array)
                .and_then(|f| f.get(n - 1))
                .and_then(toml::Value::as_table),
        };
        let Ok(table) = crate::face_edit::table_mut(&mut doc, face) else { continue };
        for key in ["art", "card_image"] {
            let given = table.get(key).and_then(toml_edit::Item::as_str).map(str::trim).map(str::to_string);
            let shown = now_face.and_then(|t| t.get(key)).and_then(toml::Value::as_str).map(str::trim);
            if let (Some(given), Some(shown)) = (given, shown)
                && given != shown
                && !given.is_empty()
                && !root.join(&given).exists()
                && root.join(shown).is_file()
            {
                crate::face_edit::set_value(table, key, shown);
                changed = true;
            }
        }
    }
    if changed { doc.to_string() } else { new.to_string() }
}

/// A one-line account of what moved with a card, for its chip: "with 2
/// art versions and 1 part override", or "" for none.
pub fn describe_with(root: &Path, moves: &[(PathBuf, PathBuf)]) -> String {
    let files: Vec<String> = moves.iter().skip(1).map(|(from, _)| rel(root, from)).collect();
    match crate::card_bundle::describe_files(&files) {
        none if none.is_empty() => String::new(),
        some => format!("with {some}"),
    }
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
