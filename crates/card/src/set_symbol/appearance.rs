//! A percentage of the template's symbol box. Never resize or replace
//! the source SVG. Protected Magic sets keep display choices locally.
use crate::{SetMeta, app_dir, magic_set, platform, project, set_edit};
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};
use toml_edit::DocumentMut;

pub const MIN: i64 = 50;
pub const MAX: i64 = 115;
pub const DEFAULT: i64 = 100;
pub const STEP: i64 = 5;
const SIZE: &str = "symbol_size";
pub const LOCAL: &str = ".mtg/set-symbol-display.toml";

pub fn percent(set: &SetMeta) -> i64 {
    set.extra.get(SIZE).and_then(toml::Value::as_integer).unwrap_or(DEFAULT).clamp(MIN, MAX)
}

#[derive(Clone, Debug)]
pub enum Change {
    Resize(i64),
    Use { rel: String, size: Option<i64> },
    Reset,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Local {
    size: Option<i64>,
    #[serde(default)]
    original: bool,
}

fn local(root: &Path) -> Local {
    let path = root.join(LOCAL);
    // Never follow a redirected .mtg or a preference file that is a link.
    if !root.join(app_dir::APP_DIR).symlink_metadata().is_ok_and(|m| m.is_dir())
        || !path.symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return Local::default();
    }
    platform::read_regular_head(&path, 4096).ok().and_then(|b| toml::from_slice(&b).ok()).unwrap_or_default()
}

/// Only affect the displayed set. The stored source and gameplay receipt
/// are not edited, even when an older set had a custom symbol selected.
pub(crate) fn load_local(root: &Path, set: &mut SetMeta, take: &dyn Fn(&Path) -> bool) {
    if !set.extra.contains_key(magic_set::MARK) || !take(&root.join(LOCAL)) {
        return;
    }
    let display = local(root);
    if display.original {
        set.extra.remove("symbol");
    }
    if let Some(size) = display.size {
        set.extra.insert(SIZE.into(), size.clamp(MIN, MAX).into());
    }
}

/// Apply a single atomic edit. Return the changed file, if any.
pub fn change(root: &Path, edit: &Change) -> Result<Option<PathBuf>> {
    let size = match edit {
        Change::Resize(size) => Some(*size),
        Change::Use { size, .. } => *size,
        Change::Reset => Some(DEFAULT),
    };
    if let Some(size) = size {
        ensure!((MIN..=MAX).contains(&size), "Symbol size must be between {MIN}% and {MAX}%");
    }
    let path = root.join(project::SET_FILE);
    let text = platform::read_text(&path)?;
    let mut doc: DocumentMut = text.parse()?;
    if magic_set::managed::is_original(root) {
        ensure!(!matches!(edit, Change::Use { .. }), "{}", magic_set::managed::LOCKED);
        ensure!(doc.contains_key(magic_set::MARK), "Check the original Magic set before changing its display.");
        let mut display = local(root);
        display.original |= matches!(edit, Change::Reset);
        display.size = size;
        let file = root.join(LOCAL);
        let bytes = toml::to_string(&display)?;
        app_dir::real_dir(root, "")?;
        app_dir::write_replacing(&file, bytes.as_bytes())?;
        return Ok(Some(file));
    }
    if let Some(size) = size {
        if size == DEFAULT {
            doc.remove(SIZE);
        } else {
            doc[SIZE] = toml_edit::value(size);
        }
    }
    let updated = match edit {
        Change::Resize(_) => doc.to_string(),
        Change::Use { rel, .. } => {
            super::versions::validate(root, rel)?;
            let value = if rel == super::TEMPLATE_SYMBOL { "" } else { rel.as_str() };
            set_edit::with_field(&doc.to_string(), set_edit::SetField::Symbol, value)?
        }
        Change::Reset => {
            doc.remove("symbol");
            doc.to_string()
        }
    };
    if text == updated {
        return Ok(None);
    }
    project::atomic_write(&path, &updated)?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::set_symbol::{
        self,
        versions::{self, Source},
    };

    #[test]
    fn new_set_reset_restores_diamond_and_keeps_saved_art() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let before = "# My set\nname='Moon'\ncode='MO'\ncustom = 23\n";
        std::fs::write(root.join(project::SET_FILE), before).unwrap();
        let saved = versions::save(root, Source::Generated, "design").unwrap();
        change(root, &Change::Use { rel: saved.clone(), size: Some(85) }).unwrap();
        let read = || project::load_set(root).unwrap();
        assert_eq!(percent(&read()), 85);
        assert_eq!(set_symbol::resolved(root, &read()).as_ref(), Some(&saved));
        for size in [0, MIN - 1, MAX + 1] {
            assert!(change(root, &Change::Resize(size)).is_err());
        }
        assert_eq!(percent(&read()), 85);
        change(root, &Change::Resize(DEFAULT)).unwrap();
        assert_eq!(set_symbol::resolved(root, &read()).as_ref(), Some(&saved));
        change(root, &Change::Resize(MIN)).unwrap();
        change(root, &Change::Reset).unwrap();
        assert_eq!(percent(&read()), DEFAULT);
        assert_eq!(set_symbol::resolved(root, &read()), None);
        assert_eq!(std::fs::read_to_string(root.join(project::SET_FILE)).unwrap(), before);
        assert_eq!(std::fs::read_to_string(root.join(&saved)).unwrap(), "design");
        assert!(change(root, &Change::Reset).unwrap().is_none());
    }

    #[test]
    fn original_display_choices_are_local_and_never_unlock_source_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(project::SET_FILE);
        let legacy = "name='Magic'\ncode='DSK'\nsymbol='old/custom.svg'\n[scryfall]\nset='dsk'\n";
        set_symbol::install_default(root, "download").unwrap();
        std::fs::write(&path, legacy).unwrap();
        let read = || project::load_set(root).unwrap();
        assert_eq!(change(root, &Change::Resize(75)).unwrap(), Some(root.join(LOCAL)));
        assert_eq!(percent(&read()), 75);
        assert_eq!(set_symbol::resolved(root, &read()).as_deref(), Some("old/custom.svg"));
        assert!(versions::apply(root, set_symbol::TEMPLATE_SYMBOL).is_err());
        change(root, &Change::Reset).unwrap();
        assert_eq!(set_symbol::resolved(root, &read()).as_deref(), Some(set_symbol::TEMPLATE_SYMBOL));
        assert_eq!(percent(&read()), 100);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), legacy);
        assert_eq!(std::fs::read_to_string(root.join(set_symbol::TEMPLATE_SYMBOL)).unwrap(), "download");
        assert!(project::atomic_write(&path, "changed").is_err());
        assert!(project::atomic_write(&root.join("card/new.toml"), "changed").is_err());
    }

    #[test]
    fn template_symbol_survives_switches_and_reset() {
        for mark in ["[mse]\ngame='magic'", "[scryfall_copy]\nid='copy'"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::write(root.join(project::SET_FILE), format!("name='Moon'\n{mark}\n")).unwrap();
            set_symbol::install_default(root, "original").unwrap();
            let saved = versions::save(root, Source::Local, "new").unwrap();
            change(root, &Change::Use { rel: saved.clone(), size: Some(80) }).unwrap();
            change(root, &Change::Reset).unwrap();
            let set = project::load_set(root).unwrap();
            assert_eq!(set_symbol::resolved(root, &set).as_deref(), Some(set_symbol::TEMPLATE_SYMBOL));
            assert_eq!(percent(&set), DEFAULT);
            assert_eq!(versions::list(root), [set_symbol::TEMPLATE_SYMBOL, &saved]);
        }
    }
}
