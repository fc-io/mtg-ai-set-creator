//! The default template's files, built into the binary, and the files of
//! a set's template folder: their fingerprint and copying the default in.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use include_dir::{Dir, include_dir};

static DEFAULT: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/template-default");

/// The default's file `rel` (a `/`-separated path in the template).
pub fn builtin(rel: &str) -> Option<&'static [u8]> {
    DEFAULT.get_file(rel).map(|file| file.contents())
}

/// Every file of the default template: its path in the template and its
/// bytes, sorted by path.
pub fn builtin_files() -> Vec<(PathBuf, &'static [u8])> {
    fn walk(dir: &'static Dir<'static>, out: &mut Vec<(PathBuf, &'static [u8])>) {
        for file in dir.files() {
            out.push((file.path().to_path_buf(), file.contents()));
        }
        for dir in dir.dirs() {
            walk(dir, out);
        }
    }
    let mut out = Vec::new();
    walk(&DEFAULT, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

static BUILTIN_HASH: LazyLock<blake3::Hash> = LazyLock::new(|| {
    let mut hasher = blake3::Hasher::new();
    for (path, bytes) in builtin_files() {
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize()
});

/// The files under `dir`, recursively, skipping hidden ones, sorted.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// A hash of the default template and every file in `dir` (path, size
/// and modification time; the files aren't read): equal fingerprints
/// mean the same template.
pub fn fingerprint(dir: Option<&Path>) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BUILTIN_HASH.as_bytes());
    if let Some(dir) = dir {
        let mut files = Vec::new();
        walk(dir, &mut files);
        files.sort();
        for path in files {
            let rel = path.strip_prefix(dir).unwrap_or(&path);
            hasher.update(rel.to_string_lossy().as_bytes());
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_nanos());
            hasher.update(&meta.len().to_le_bytes());
            hasher.update(&modified.to_le_bytes());
        }
    }
    hasher.finalize()
}

/// Copies the default template into `dir`, leaving every file that is
/// already there as it is. Returns the files it wrote.
pub fn copy_default(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for (rel, bytes) in builtin_files() {
        let path = dir.join(&rel);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, bytes)?;
        written.push(path);
    }
    Ok(written)
}
