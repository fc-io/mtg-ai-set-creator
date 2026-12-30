//! Downloaded Magic originals are sources, not editable projects. The
//! marker survives a move. A private receipt also protects a known folder
//! if its marker is removed outside the app. A copy retains provenance but
//! never satisfies a request for the original or receives its updates.

use crate::{platform, project};
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub mod rules;
#[cfg(test)]
mod tests;
pub const COPY: &str = "scryfall_copy";
pub const LOCKED: &str = "This Magic set is read-only. Duplicate it as an editable set to make changes.";
static REGISTRY: OnceLock<PathBuf> = OnceLock::new();
static OPEN: std::sync::LazyLock<std::sync::RwLock<std::collections::HashSet<PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

pub fn use_registry(path: PathBuf) {
    REGISTRY.set(path).ok();
}

pub(crate) fn private_file(root: &Path) -> PathBuf {
    if let Some(dir) = REGISTRY.get() {
        let path = platform::canonical_or_same(root);
        let id = blake3::hash(path.as_os_str().as_encoded_bytes());
        dir.join(format!("{id}.json"))
    } else {
        // Library-only callers and temporary test fixtures have no app storage.
        root.join(crate::history::APP_DIR).join("magic-original.json")
    }
}

/// A receipt *inside* a folder can travel with a copy. Only a private
/// registration or a source opened as an original can lock a folder
/// independently of its metadata.
pub fn registered(root: &Path) -> bool {
    // remember() stores the resolved folder. A caller may still have the
    // short Windows spelling, or have reached it through a linked parent.
    registered_at(&platform::canonical_or_same(root))
}

fn registered_at(root: &Path) -> bool {
    let known = OPEN.read().unwrap_or_else(|e| e.into_inner());
    known.contains(root) || REGISTRY.get().is_some() && private_file(root).is_file()
}

pub fn remember(root: &Path) {
    let real = platform::canonical_or_same(root);
    if !is_original(&real) {
        return;
    }
    OPEN.write().unwrap_or_else(|e| e.into_inner()).insert(real.clone());
    if REGISTRY.get().is_some() {
        let file = private_file(&real);
        if let Some(dir) = file.parent()
            && std::fs::create_dir_all(dir).is_ok()
        {
            // A legacy installation has a lock but no attested data yet.
            let _ = std::fs::OpenOptions::new().create_new(true).write(true).open(file);
        }
    }
}

pub fn is_original(root: &Path) -> bool {
    if registered(root) {
        return true;
    }
    let Ok(text) = platform::read_text(&root.join(project::SET_FILE)) else { return false };
    match toml::from_str::<toml::Table>(&text) {
        Ok(meta) => meta.contains_key(super::MARK),
        Err(_) => text.lines().any(|line| line.trim_start().starts_with("[scryfall]")),
    }
}

pub fn copy_id(set: &crate::SetMeta) -> Option<&str> {
    set.extra.get(COPY)?.get("id")?.as_str()
}

pub fn editable(root: &Path) -> Result<()> {
    ensure!(!is_original(root), LOCKED);
    Ok(())
}

/// Maintenance is synchronous, scoped to a single real directory on this
/// thread, and never grants another window or a symlink target permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Install,
    Update,
    Art,
    Symbol,
}

thread_local! {
    static WRITER: RefCell<Option<(PathBuf,Operation)>> = const { RefCell::new(None) };
}

pub fn maintain<T>(root: &Path, op: Operation, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<(PathBuf, Operation)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            WRITER.replace(self.0.take());
        }
    }
    let _reset = Reset(WRITER.replace(Some((platform::canonical_or_same(root), op))));
    f()
}

fn allowed(root: &Path, rel: &Path) -> bool {
    let Some(top) = rel.iter().next().and_then(|s| s.to_str()) else { return false };
    if matches!(top, ".mtg" | "export" | "reviews" | "decks" | "games" | "drafts") {
        return true;
    }
    WRITER.with_borrow(|writer| {
        let Some((at, op)) = writer else { return false };
        if at != root {
            return false;
        }
        match op {
            Operation::Install => true,
            Operation::Update => matches!(top, "card" | "cards" | "set.toml" | "art" | "card art"),
            Operation::Art => matches!(top, "art" | "card art"),
            Operation::Symbol => {
                rel == Path::new("template")
                    || rel == Path::new(crate::set_symbol::DIR)
                    || rel == Path::new(crate::set_symbol::TEMPLATE_SYMBOL)
            }
        }
    })
}

/// Resolve even the parent of a not-yet-created file. Check both spellings:
/// a link into an original and a link out of it are both protected.
pub(crate) fn check_write(path: &Path) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let check = |path: &Path| -> io::Result<()> {
        for root in path.ancestors().skip(1) {
            // This walk already runs on both the given and resolved path.
            if !root.join(project::SET_FILE).is_file() && !registered_at(root) {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap();
            if !allowed(&platform::canonical_or_same(root), rel) && is_original(root) {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, LOCKED));
            }
        }
        Ok(())
    };
    check(&path)?;
    if let Some((ancestor, real)) =
        path.ancestors().find_map(|dir| platform::canonical(dir).ok().map(|real| (dir, real)))
    {
        let target = real.join(path.strip_prefix(ancestor).unwrap());
        if target != path {
            check(&target)?;
        }
    }
    Ok(())
}

/// Give a copy an independent identity and remove its automatic link to
/// updates. Keep the source code and release metadata for attribution.
pub fn copy_text(text: &str, to: &Path) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let mut source = doc
        .remove(super::MARK)
        .or_else(|| doc.remove(COPY))
        .unwrap_or_else(|| toml_edit::Item::Table(toml_edit::Table::new()));
    ensure!(source.is_table_like(), "The Magic source metadata can't be read.");
    let mut id = blake3::Hasher::new();
    id.update(to.as_os_str().as_encoded_bytes());
    id.update(&std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos().to_le_bytes());
    source["id"] = toml_edit::value(id.finalize().to_string());
    doc[COPY] = source;
    Ok(doc.to_string())
}
