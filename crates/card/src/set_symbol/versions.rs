//! Each candidate is an independent, ordinary SVG. Applying one changes
//! only the set's symbol field. Never overwrite the original or another version.

use super::{DIR, TEMPLATE_SYMBOL};
use crate::{links, paths, platform, project, set_edit};
use anyhow::{Result, ensure};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Magic,
    Import,
    Generated,
    Local,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Magic => "Magic",
            Self::Import => "imported",
            Self::Generated => "generated",
            Self::Local => "design",
        }
    }
}

/// Not the template's fallback gems or arbitrary files elsewhere.
pub fn is_symbol(root: &Path, path: &Path) -> bool {
    path.parent() == Some(root.join(DIR).as_path())
        && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
        && path.file_stem().and_then(|s| s.to_str()).is_some_and(|name| {
            !name.starts_with('.')
                && !["common", "uncommon", "rare", "mythic", "special"].iter().any(|gem| gem.eq_ignore_ascii_case(name))
        })
}

pub fn list(root: &Path) -> Vec<String> {
    let dir = root.join(DIR);
    if links::check_folder(&dir).is_err() {
        return vec![];
    }
    let mut files = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .map(|entry| entry.path())
        .filter(|path| is_symbol(root, path))
        .map(|path| paths::rel(root, &path))
        .filter(|rel| paths::is_inside(rel))
        .collect::<Vec<_>>();
    files.sort_by_key(|name| (name != TEMPLATE_SYMBOL, name.to_lowercase()));
    files
}

pub fn save(root: &Path, source: Source, svg: &str) -> Result<String> {
    ensure!(!svg.trim().is_empty(), "The symbol is empty");
    let label = source.label();
    for n in 1..=10000 {
        let rel = format!("{DIR}/symbol ({label} {n}).svg");
        match super::write_new(root, &rel, svg) {
            Ok(()) => return Ok(rel),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("No free name for a new symbol")
}

/// The workspace flushes the set tab before this edit. The original
/// template symbol stays in place, with no override needed to use it.
pub fn apply(root: &Path, rel: &str) -> Result<()> {
    let path = root.join(rel);
    ensure!(paths::is_inside(rel) && is_symbol(root, &path), "Choose a symbol from this set");
    links::check_take(&path)?;
    ensure!(path.symlink_metadata()?.is_file(), "Choose a regular SVG file");
    let file = root.join(project::SET_FILE);
    let text = platform::read_text(&file)?;
    let value = if rel == TEMPLATE_SYMBOL { "" } else { rel };
    let next = set_edit::with_field(&text, set_edit::SetField::Symbol, value)?;
    project::atomic_write(&file, &next)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_leaves_other_versions_and_set_data_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "# Mine\nname = 'One'\ncode = 'ONE'\ncustom = 42\n").unwrap();
        super::super::install_default(root, "original").unwrap();
        assert!(super::super::install_default(root, "other").is_err());
        let a = save(root, Source::Import, "first").unwrap();
        let b = save(root, Source::Import, "second").unwrap();
        std::fs::write(root.join(DIR).join("rare.svg"), "gem").unwrap();
        assert_eq!(list(root), [TEMPLATE_SYMBOL, &a, &b]);
        let active = || super::super::resolved(root, &project::load_set(root).unwrap()).unwrap();
        assert_eq!(active(), TEMPLATE_SYMBOL);
        apply(root, &b).unwrap();
        assert_eq!(active(), b);
        assert!(apply(root, "template/set-symbol/rare.svg").is_err());
        assert!(apply(root, "template/set-symbol/../other.svg").is_err());
        apply(root, TEMPLATE_SYMBOL).unwrap();
        assert_eq!(active(), TEMPLATE_SYMBOL);
        assert_eq!(platform::read_text(&root.join(TEMPLATE_SYMBOL)).unwrap(), "original");
        let text = platform::read_text(&root.join("set.toml")).unwrap();
        assert!(text.contains("# Mine") && text.contains("custom = 42") && !text.contains("symbol ="));
    }
}
