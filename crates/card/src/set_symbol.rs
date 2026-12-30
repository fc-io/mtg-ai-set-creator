//! Where a set keeps its set symbol: `template/set-symbol/symbol.svg`,
//! beside the template's rarity gems ([`TEMPLATE_SYMBOL`]; the renderer's
//! resolution order is in `docs/templates.md`, "Set symbol"). Sets from
//! before had it in their own folder, named by `symbol = "symbol.svg"` in
//! `set.toml`; [`migrate`] moves such a file into the template when the
//! app opens the set. `symbol` naming a file in a subfolder
//! (`symbol = "symbols/alt.svg"`) stays: an explicit override.

use std::path::Path;

use toml_edit::DocumentMut;

pub mod appearance;
pub mod design;
pub mod versions;

pub const DIR: &str = "template/set-symbol";

/// The set symbol's place, relative to the set's folder.
pub const TEMPLATE_SYMBOL: &str = "template/set-symbol/symbol.svg";
/// Where MSE import saves a symbol into a set that has one already.
pub const IMPORTED_SYMBOL: &str = "template/set-symbol/symbol (imported).svg";

/// Installs a downloaded symbol without replacing an existing file,
/// including one that appeared while the download was running.
pub fn install_default(root: &Path, svg: &str) -> std::io::Result<()> {
    write_new(root, TEMPLATE_SYMBOL, svg)
}

fn write_new(root: &Path, rel: &str, svg: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let path = root.join(rel);
    crate::links::create_dir_all(&root.join(DIR))?;
    crate::links::check(&path)?;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    if let Err(err) = file.write_all(svg.as_bytes()) {
        let _ = crate::links::remove_file(&path);
        return Err(err);
    }
    Ok(())
}

/// The set's symbol file, relative to its folder, as the renderer finds
/// it for a card without its own: `set.toml`'s `symbol`, else
/// [`TEMPLATE_SYMBOL`] if it exists.
pub fn resolved(root: &Path, set: &crate::SetMeta) -> Option<String> {
    // A path that leaves the set (`..`, a full path) names no symbol of it.
    let own = set.extra.get("symbol").and_then(|v| v.as_str()).map(str::trim).filter(|s| crate::paths::is_inside(s));
    own.map(str::to_string).or_else(|| root.join(TEMPLATE_SYMBOL).is_file().then(|| TEMPLATE_SYMBOL.to_string()))
}

/// `set.toml`'s `symbol`, trimmed, if it is a non-empty string.
fn set_toml_symbol(doc: &DocumentMut) -> Option<String> {
    doc.get("symbol").and_then(|item| item.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Whether `symbol` is a file for [`migrate`]: an SVG in the set's own
/// folder (no folder in its path) that exists, or the template's symbol
/// itself (the line is then only redundant).
fn movable(root: &Path, symbol: &str) -> bool {
    let rel = symbol.trim_start_matches("./");
    rel == TEMPLATE_SYMBOL
        || (!rel.contains(['/', '\\']) && rel.to_ascii_lowercase().ends_with(".svg") && root.join(rel).is_file())
}

/// Whether `set.toml`'s `symbol` names a file [`migrate`] would move.
pub fn needs_migration(root: &Path) -> bool {
    let text = crate::platform::read_text(&root.join(crate::project::SET_FILE)).unwrap_or_default();
    let Ok(doc) = text.parse::<DocumentMut>() else { return false };
    set_toml_symbol(&doc).is_some_and(|symbol| movable(root, &symbol))
}

/// What [`migrate`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Migrated {
    /// The file (its old name) moved to [`TEMPLATE_SYMBOL`].
    Moved(String),
    /// The file moved, and the template's different symbol went to the
    /// archive: the set's was the one cards showed.
    Replaced(String),
    /// The template had the same symbol already: the set's copy went to
    /// the archive.
    Same(String),
    /// `symbol` named the template's symbol already: only the line went.
    Line,
}

/// Moves the SVG `set.toml`'s `symbol` names in the set's folder to
/// [`TEMPLATE_SYMBOL`] and takes the `symbol` line out of `set.toml`, the
/// rest of it, comments included, as it was. A different template symbol
/// there already goes to the archive first (the set's is what the cards
/// show); an identical one stays and the set's copy is archived. `None`
/// if there was nothing to move.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    let set_path = root.join(crate::project::SET_FILE);
    let text = std::fs::read_to_string(&set_path)?;
    let mut doc: DocumentMut = text.parse()?;
    let Some(symbol) = set_toml_symbol(&doc).filter(|symbol| movable(root, symbol)) else { return Ok(None) };
    let rel = symbol.trim_start_matches("./").to_string();
    let migrated = if rel == TEMPLATE_SYMBOL {
        Migrated::Line
    } else {
        let to = root.join(TEMPLATE_SYMBOL);
        // Through a link out of the set nobody allowed: nothing is moved,
        // rather than the template's symbol archived and the new one left.
        crate::links::check(&root.join(&rel))?;
        crate::links::check(&to)?;
        if let Some(dir) = to.parent() {
            crate::links::check_folder(dir)?;
        }
        let archive = crate::archive::Archive::new(root);
        let migrated = match std::fs::read(&to) {
            Ok(old) if old == std::fs::read(root.join(&rel))? => {
                archive.archive(&rel, None, Vec::new())?;
                Migrated::Same(rel.clone())
            }
            Ok(_) => {
                archive.archive(TEMPLATE_SYMBOL, None, Vec::new())?;
                Migrated::Replaced(rel.clone())
            }
            Err(_) => Migrated::Moved(rel.clone()),
        };
        if !matches!(migrated, Migrated::Same(_)) {
            if let Some(dir) = to.parent() {
                crate::links::create_dir_all(dir)?;
            }
            crate::links::rename(&root.join(&rel), &to)?;
        }
        migrated
    };
    doc.remove("symbol");
    crate::project::atomic_write(&set_path, &doc.to_string())?;
    Ok(Some(migrated))
}

#[cfg(test)]
#[path = "set_symbol_tests.rs"]
mod tests;
