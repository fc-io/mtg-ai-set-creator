//! Moving files and folders between the subfolders of a set's content
//! folders (the file tree's drag and drop, `docs/features.md`): where a
//! drop may go ([`destination`]) and what else has to change so every
//! reference keeps working afterwards ([`fixups`]).
//!
//! A file or folder moves only within its own content folder (`card/`,
//! `card art/`, `lore/`, `print runs/`, `boosters/`, `art styles/`,
//! `template/cards/`, or any other top-level folder): a card can't go into
//! `card art/`. The content folders themselves don't move.
//!
//! After a move, references follow:
//! - print runs and booster files name cards by id ([`crate::card_ids`]):
//!   ids that changed are renamed in them;
//! - booster files name runs by their path in `print runs/`: a moved run
//!   is renamed in them ([`crate::print_run::edit::rename_run`]);
//! - cards' `art` and `card_image` paths follow moved art, their `lore`
//!   entries moved pages, their `art_style` (and `set.toml`'s) moved style
//!   files.

use std::path::{Path, PathBuf};

use crate::card_ids::{self, CardId, moved_path};
use crate::folders;
use crate::print_run::{self, Folder};

/// The content folder `path` is in, as its path: `card/`, `template/cards/`
/// for part overrides, else the top-level folder. `None` for the set's
/// root, a file directly in it, or anything outside or hidden.
pub fn area_of(root: &Path, path: &Path) -> Option<PathBuf> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned());
    let top = parts.next()?;
    if top.starts_with('.') {
        return None;
    }
    let parts_dir = root.join(crate::card_parts::PARTS_DIR);
    if path.starts_with(&parts_dir) {
        return Some(parts_dir);
    }
    let dir = root.join(&top);
    dir.is_dir().then_some(dir)
}

/// What a content folder holds, for messages: "Cards", "Art"…
fn holds(root: &Path, area: &Path) -> String {
    let name = area.strip_prefix(root).unwrap_or(area).to_string_lossy().replace('\\', "/");
    match name.as_str() {
        n if folders::is_cards_dir_name(std::ffi::OsStr::new(n)) => "Cards".into(),
        n if folders::is_art_dir_name(std::ffi::OsStr::new(n)) => "Card art".into(),
        folders::LORE_DIR => "Lore pages".into(),
        print_run::RUNS_DIR => "Print runs".into(),
        print_run::BOOSTERS_DIR => "Booster files".into(),
        folders::ART_STYLES_DIR => "Art styles".into(),
        folders::KEYWORDS_DIR => "Keywords".into(),
        crate::card_parts::PARTS_DIR => "Part overrides".into(),
        other => format!("Files in {other}/"),
    }
}

/// Where `from` (a file or folder) goes when dropped on the folder `into`,
/// or why it can't: `Err("")` for a drop that changes nothing (onto its
/// own folder), else a message to show.
pub fn destination(root: &Path, from: &Path, into: &Path) -> Result<PathBuf, String> {
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(area) = area_of(root, from) else {
        return Err(format!("{name} can't be moved"));
    };
    if from == area {
        return Err(format!("{name}/ is one of the set's folders; it stays where it is"));
    }
    if from.parent() == Some(into) {
        return Err(String::new());
    }
    if into.starts_with(from) {
        return Err(format!("Can't move {name} into itself"));
    }
    if !into.is_dir() {
        return Err(format!("{} isn't a folder", into.display()));
    }
    let target = area_of(root, into);
    if target.as_deref() != Some(area.as_path()) {
        let there = target
            .as_deref()
            .and_then(|t| t.strip_prefix(root).ok())
            .map_or("there".to_string(), |t| format!("into {}/", t.to_string_lossy()));
        let home = area.strip_prefix(root).unwrap_or(&area).to_string_lossy().into_owned();
        return Err(format!("{} stay in {home}/: {name} can't move {there}", holds(root, &area)));
    }
    let to = into.join(&name);
    if to.exists() {
        let folder = into.strip_prefix(root).unwrap_or(into).to_string_lossy().into_owned();
        return Err(format!("{folder}/ already has a {name}"));
    }
    Ok(to)
}

/// `path` relative to `root` with `/`.
fn rel(root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/"))
}

/// The files to rewrite after `moves` (already done on disk) so references
/// keep working, and the card ids that changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fixups {
    /// Each file that changes, with its new text.
    pub texts: Vec<(PathBuf, String)>,
    /// `(old, new)` card ids ([`card_ids::changes`]).
    pub card_ids: Vec<(String, String)>,
}

/// What else `moves` (files or folders, `(from, to)`, done on disk) change:
/// `before` is the set's card ids from before the move, `read` a file's
/// current text (an open tab's, else the file's) by its path now.
pub fn fixups(
    root: &Path,
    moves: &[(PathBuf, PathBuf)],
    before: &[CardId],
    read: &dyn Fn(&Path) -> Option<String>,
) -> Fixups {
    let after = card_ids::ids(root);
    let card_ids = card_ids::changes(before, &after, moves);
    let moved = |path: PathBuf| {
        let new = moved_path(&path, moves);
        (new != path).then_some(new)
    };
    // A path in a card (`card art/x.png`), a page id, a style id.
    let art = |old: &str| rel(root, &moved(root.join(old))?);
    let lore_dir = folders::lore_dir(root);
    let page = |id: &str| {
        let new = moved(lore_dir.join(format!("{id}.md")))?;
        folders::rel_id(&lore_dir, &new)
    };
    let styles_dir = folders::art_styles_dir(root);
    let style = |id: &str| {
        let new = moved(styles_dir.join(format!("{id}.toml")))?;
        folders::rel_id(&styles_dir, &new)
    };
    let runs_dir = print_run::dir(root, Folder::Runs);
    let run_renames: Vec<(String, String)> = moves
        .iter()
        .flat_map(|(from, to)| match to.is_dir() {
            true => folders::files_under(to)
                .into_iter()
                .filter_map(|new| Some((from.join(new.strip_prefix(to).ok()?), new)))
                .collect(),
            false => vec![(from.clone(), to.clone())],
        })
        .filter(|(_, new)| new.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|(old, new)| Some((folders::rel_id(&runs_dir, &old)?, folders::rel_id(&runs_dir, &new)?)))
        .collect();
    let mut texts = Vec::new();
    for card in &after {
        let Some(text) = read(&card.path) else { continue };
        let new = repoint(&text, &art, &page, &style);
        if new != text {
            texts.push((card.path.clone(), new));
        }
    }
    let set_file = root.join(crate::project::SET_FILE);
    if let Some(text) = read(&set_file) {
        let new = repoint(&text, &|_| None, &|_| None, &style);
        if new != text {
            texts.push((set_file, new));
        }
    }
    for path in print_run::all_paths(root) {
        let Some(text) = read(&path) else { continue };
        let mut new = text.clone();
        if let Some(renamed) = print_run::edit::rename_cards(&new, &card_ids) {
            new = renamed;
        }
        for (from, to) in &run_renames {
            if let Some(renamed) = print_run::edit::rename_run(&new, from, to) {
                new = renamed;
            }
        }
        if new != text {
            texts.push((path, new));
        }
    }
    Fixups { texts, card_ids }
}

/// `text` (a card or `set.toml`) with its `art` and `card_image` paths,
/// `lore` entries and `art_style`, faces' too, changed where `art`, `page`
/// and `style` give a new one; everything else (comments, order) kept.
fn repoint(
    text: &str,
    art: &dyn Fn(&str) -> Option<String>,
    page: &dyn Fn(&str) -> Option<String>,
    style: &dyn Fn(&str) -> Option<String>,
) -> String {
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return text.to_string() };
    let change = |key: &str, value: &str| match key {
        "art" | "card_image" => art(value.trim()),
        "lore" => page(value.trim()),
        "art_style" => style(value.trim()),
        _ => None,
    };
    fn set(value: &mut toml_edit::Value, new: Option<String>) {
        if let Some(new) = new {
            let decor = value.decor().clone();
            *value = toml_edit::Value::from(new);
            *value.decor_mut() = decor;
        }
    }
    fn walk(table: &mut dyn toml_edit::TableLike, change: &dyn Fn(&str, &str) -> Option<String>) {
        for (key, item) in table.iter_mut() {
            let key = key.get().to_string();
            match item {
                toml_edit::Item::Value(toml_edit::Value::InlineTable(table)) => walk(table, change),
                toml_edit::Item::Value(toml_edit::Value::Array(array)) => {
                    for value in array.iter_mut() {
                        match value {
                            toml_edit::Value::InlineTable(table) => walk(table, change),
                            value => {
                                let new = value.as_str().and_then(|text| change(&key, text));
                                set(value, new);
                            }
                        }
                    }
                }
                toml_edit::Item::Value(value) => {
                    let new = value.as_str().and_then(|text| change(&key, text));
                    set(value, new);
                }
                toml_edit::Item::Table(table) => walk(table, change),
                toml_edit::Item::ArrayOfTables(tables) => tables.iter_mut().for_each(|table| walk(table, change)),
                toml_edit::Item::None => {}
            }
        }
    }
    walk(doc.as_table_mut(), &change);
    doc.to_string()
}

/// Moves `from` to `to` (a file or folder, `to`'s folder already there),
/// as [`destination`] gave it.
pub fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(from, to)
}

/// A free name for a new folder `name` in `parent`: `name`, `name 2`, …
pub fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let name = name.trim().trim_matches('/');
    let name = if name.is_empty() { "New Folder" } else { name };
    (1..)
        .map(|n| if n == 1 { parent.join(name) } else { parent.join(format!("{name} {n}")) })
        .find(|path| !path.exists())
        .expect("a free name")
}

/// Whether `name` is usable as a folder name: not empty, no `/` or `\`,
/// not hidden, not `.`/`..`.
pub fn valid_folder_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

#[cfg(test)]
#[path = "moves_tests.rs"]
mod tests;
