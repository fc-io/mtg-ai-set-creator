//! A set project: a folder with `set.toml` and one card per file in
//! `cards/*.toml`, their images usually in `art/`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Card;

pub const SET_FILE: &str = "set.toml";
pub const CARDS_DIR: &str = "cards";
pub const ART_DIR: &str = "art";

/// `set.toml`: the set's metadata. Unknown fields are kept, as a card's are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SetMeta {
    #[serde(default)]
    pub name: String,
    /// Three to five letters, shown as the set symbol when a card has none.
    #[serde(default)]
    pub code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl SetMeta {
    pub fn from_toml(text: &str) -> Result<SetMeta, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("set metadata always serialises")
    }
}

/// Reads `<root>/set.toml`; a missing file is an empty set named after the
/// folder.
pub fn load_set(root: &Path) -> anyhow::Result<SetMeta> {
    let path = root.join(SET_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(SetMeta::from_toml(&text)?),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(SetMeta {
            name: root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Default::default()
        }),
        Err(err) => Err(err.into()),
    }
}

/// The card files of the project at `root`, sorted by file name.
pub fn card_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(CARDS_DIR))
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| is_card_file(path))
        .collect();
    files.sort();
    files
}

/// Whether `path` is a `.toml` file directly in a `cards` folder.
pub fn is_card_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == CARDS_DIR)
}

/// `Serra Angel` → `serra_angel`: lower case letters and digits, the rest
/// one underscore.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.ends_with('_') && !slug.is_empty() {
            slug.push('_');
        }
    }
    let slug = slug.trim_end_matches('_').to_string();
    if slug.is_empty() { "card".into() } else { slug }
}

/// A path in `cards/` for a new card named `name` that no file has yet.
pub fn new_card_path(root: &Path, name: &str) -> PathBuf {
    let dir = root.join(CARDS_DIR);
    let base = slug(name);
    let mut path = dir.join(format!("{base}.toml"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base}_{n}.toml"));
        n += 1;
    }
    path
}

/// Writes `text` to `path` through a temporary file beside it, so a reader
/// never sees half a file.
pub fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Writes `card` to a new file in `cards/` and returns its path.
pub fn create_card(root: &Path, card: &Card) -> std::io::Result<PathBuf> {
    let path = new_card_path(root, &card.name);
    atomic_write(&path, &card.to_toml())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Serra Angel"), "serra_angel");
        assert_eq!(slug("Jace, the Mind Sculptor"), "jace_the_mind_sculptor");
        assert_eq!(slug("!!!"), "card");
    }

    #[test]
    fn creates_and_lists_cards() {
        let dir = tempfile::tempdir().unwrap();
        let a = create_card(dir.path(), &Card::named("Grizzly Bears")).unwrap();
        let b = create_card(dir.path(), &Card::named("Grizzly Bears")).unwrap();
        assert!(a.ends_with("cards/grizzly_bears.toml"));
        assert!(b.ends_with("cards/grizzly_bears_2.toml"));
        assert_eq!(card_files(dir.path()), vec![a.clone(), b]);
        let text = std::fs::read_to_string(a).unwrap();
        assert_eq!(Card::from_toml(&text).unwrap().name, "Grizzly Bears");
    }

    #[test]
    fn set_meta_keeps_unknown_fields() {
        let text = "name = \"Alpha\"\ncode = \"LEA\"\nrelease = 1993\n";
        let set = SetMeta::from_toml(text).unwrap();
        assert_eq!(set.extra["release"].as_integer(), Some(1993));
        assert_eq!(set.to_toml(), text);
    }
}
