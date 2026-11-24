//! The names of a set's content folders, in one place: `card/` (one
//! TOML file per card), `card art/` (illustrations) and `lore/` (Markdown
//! about the set's world, [`crate::lore`]) and `art styles/` (one TOML
//! file per style generated art can be drawn in, [`crate::art_styles`]). Sets made before
//! the rename use `cards/` and `art/`; they keep working. A set's folder is
//! the new name if that exists, else the legacy name if that exists, else
//! the new name (what a new set gets).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The card files' folder in a new set.
pub const CARDS_DIR: &str = "card";
/// The illustrations' folder in a new set.
pub const ART_DIR: &str = "card art";
/// The set's lore pages (Markdown), [`crate::lore`].
pub const LORE_DIR: &str = "lore";
/// The set's art styles, one TOML file per style ([`crate::art_styles`]).
pub const ART_STYLES_DIR: &str = "art styles";
/// The card files' folder in sets made before the rename.
pub const LEGACY_CARDS_DIR: &str = "cards";
/// The illustrations' folder in sets made before the rename.
pub const LEGACY_ART_DIR: &str = "art";

fn resolve(root: &Path, new: &'static str, legacy: &'static str) -> &'static str {
    if !root.join(new).is_dir() && root.join(legacy).is_dir() { legacy } else { new }
}

/// The name of the set's card folder: `card`, or `cards` in an older set.
pub fn cards_dir_name(root: &Path) -> &'static str {
    resolve(root, CARDS_DIR, LEGACY_CARDS_DIR)
}

/// The name of the set's art folder: `card art`, or `art` in an older set.
pub fn art_dir_name(root: &Path) -> &'static str {
    resolve(root, ART_DIR, LEGACY_ART_DIR)
}

/// `<root>/card` (or `<root>/cards` in an older set).
pub fn cards_dir(root: &Path) -> PathBuf {
    root.join(cards_dir_name(root))
}

/// `<root>/card art` (or `<root>/art` in an older set).
pub fn art_dir(root: &Path) -> PathBuf {
    root.join(art_dir_name(root))
}

/// `<root>/lore`.
pub fn lore_dir(root: &Path) -> PathBuf {
    root.join(LORE_DIR)
}

/// `<root>/art styles`.
pub fn art_styles_dir(root: &Path) -> PathBuf {
    root.join(ART_STYLES_DIR)
}

/// Whether a folder called `name` holds card files (`card` or `cards`).
pub fn is_cards_dir_name(name: &OsStr) -> bool {
    name == CARDS_DIR || name == LEGACY_CARDS_DIR
}

/// Whether a folder called `name` holds art (`card art` or `art`).
pub fn is_art_dir_name(name: &OsStr) -> bool {
    name == ART_DIR || name == LEGACY_ART_DIR
}

/// `rel` (a `/`-separated path from the set's root) without its leading
/// card folder, if it starts with one: `card/bolt.toml` → `bolt.toml`.
pub fn strip_cards_dir(rel: &str) -> Option<&str> {
    [CARDS_DIR, LEGACY_CARDS_DIR].iter().find_map(|dir| rel.strip_prefix(dir)?.strip_prefix('/'))
}

/// `rel` without its leading art folder: `card art/bolt.png` → `bolt.png`.
pub fn strip_art_dir(rel: &str) -> Option<&str> {
    [ART_DIR, LEGACY_ART_DIR].iter().find_map(|dir| rel.strip_prefix(dir)?.strip_prefix('/'))
}

/// A set still using a legacy folder name where the new one is free.
pub fn has_legacy_folders(root: &Path) -> bool {
    !legacy_renames(root).is_empty()
}

/// The `(from, to)` folder renames that move a set to the new names:
/// `cards` → `card` and `art` → `card art`, each only if the legacy folder
/// exists and the new one doesn't.
pub fn legacy_renames(root: &Path) -> Vec<(&'static str, &'static str)> {
    [(LEGACY_CARDS_DIR, CARDS_DIR), (LEGACY_ART_DIR, ART_DIR)]
        .into_iter()
        .filter(|(from, to)| root.join(from).is_dir() && !root.join(to).exists())
        .collect()
}

/// Renames a set's legacy folders to the new names and points every card's
/// art paths (`art = "art/…"`, faces' too, `card_image`) at the new art
/// folder. Returns the renames done.
pub fn rename_legacy_folders(root: &Path) -> std::io::Result<Vec<(&'static str, &'static str)>> {
    let renames = legacy_renames(root);
    for (from, to) in &renames {
        std::fs::rename(root.join(from), root.join(to))?;
    }
    if renames.iter().any(|(from, _)| *from == LEGACY_ART_DIR) {
        for path in crate::project::card_files(root) {
            let text = std::fs::read_to_string(&path)?;
            let moved = repoint_art_paths(&text);
            if moved != text {
                crate::project::atomic_write(&path, &moved)?;
            }
        }
    }
    Ok(renames)
}

/// `text` (a card file) with every `art` and `card_image` path (faces'
/// too) starting `art/` changed to start `card art/`, everything else
/// (comments, order) as it was.
pub fn repoint_art_paths(text: &str) -> String {
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return text.to_string() };
    fn walk(table: &mut dyn toml_edit::TableLike) {
        for (key, item) in table.iter_mut() {
            let is_path = key == "art" || key == "card_image";
            match item {
                toml_edit::Item::Value(value) if is_path => fix(value),
                toml_edit::Item::Value(toml_edit::Value::InlineTable(table)) => walk(table),
                toml_edit::Item::Value(toml_edit::Value::Array(array)) => {
                    array.iter_mut().filter_map(toml_edit::Value::as_inline_table_mut).for_each(|table| walk(table))
                }
                toml_edit::Item::Table(table) => walk(table),
                toml_edit::Item::ArrayOfTables(tables) => tables.iter_mut().for_each(|table| walk(table)),
                _ => {}
            }
        }
    }
    fn fix(value: &mut toml_edit::Value) {
        if let toml_edit::Value::String(string) = value
            && let Some(rest) = string.value().strip_prefix(&format!("{LEGACY_ART_DIR}/"))
        {
            let decor = string.decor().clone();
            *string = toml_edit::Formatted::new(format!("{ART_DIR}/{rest}"));
            *string.decor_mut() = decor;
        }
    }
    walk(doc.as_table_mut());
    doc.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_set_gets_the_new_names() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(cards_dir_name(dir.path()), "card");
        assert_eq!(art_dir_name(dir.path()), "card art");
        assert_eq!(cards_dir(dir.path()), dir.path().join("card"));
        assert!(!has_legacy_folders(dir.path()));
    }

    #[test]
    fn an_older_set_keeps_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("cards")).unwrap();
        std::fs::create_dir(dir.path().join("art")).unwrap();
        assert_eq!(cards_dir_name(dir.path()), "cards");
        assert_eq!(art_dir(dir.path()), dir.path().join("art"));
        assert!(has_legacy_folders(dir.path()));
        std::fs::write(dir.path().join("cards/bolt.toml"), "name = \"Bolt\"\n").unwrap();
        assert_eq!(crate::project::card_files(dir.path()), [dir.path().join("cards/bolt.toml")]);
        assert!(crate::project::is_card_file(&dir.path().join("cards/bolt.toml")));
        assert!(crate::project::new_card_path(dir.path(), "Shock").ends_with("cards/shock.toml"));
        // The new name wins when both exist.
        std::fs::create_dir(dir.path().join("card art")).unwrap();
        assert_eq!(art_dir_name(dir.path()), "card art");
        assert_eq!(legacy_renames(dir.path()), [("cards", "card")]);
    }

    #[test]
    fn strips_either_folder() {
        assert_eq!(strip_cards_dir("card/bolt.toml"), Some("bolt.toml"));
        assert_eq!(strip_cards_dir("cards/bolt.toml"), Some("bolt.toml"));
        assert_eq!(strip_cards_dir("cardsx/bolt.toml"), None);
        assert_eq!(strip_art_dir("card art/bolt.png"), Some("bolt.png"));
        assert_eq!(strip_art_dir("art/bolt.png"), Some("bolt.png"));
        assert_eq!(strip_art_dir("artwork/bolt.png"), None);
        assert!(is_cards_dir_name(OsStr::new("cards")) && is_art_dir_name(OsStr::new("card art")));
    }

    #[test]
    fn renames_legacy_folders_and_repoints_art() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::create_dir_all(root.join("art")).unwrap();
        std::fs::write(root.join("art/bolt.png"), "").unwrap();
        let text = "name = \"Bolt\"\nart = \"art/bolt.png\" # v1\nart_prompt = \"art/ is not a path here\"\n\n[[faces]]\nname = \"Back\"\nart = \"art/back.png\"\n";
        std::fs::write(root.join("cards/bolt.toml"), text).unwrap();
        assert_eq!(rename_legacy_folders(root).unwrap(), [("cards", "card"), ("art", "card art")]);
        assert!(root.join("card art/bolt.png").is_file() && !root.join("art").exists());
        let moved = std::fs::read_to_string(root.join("card/bolt.toml")).unwrap();
        assert_eq!(
            moved,
            "name = \"Bolt\"\nart = \"card art/bolt.png\" # v1\nart_prompt = \"art/ is not a path here\"\n\n[[faces]]\nname = \"Back\"\nart = \"card art/back.png\"\n"
        );
        assert!(rename_legacy_folders(root).unwrap().is_empty());
    }
}
