//! Paths inside a set as text: always with `/`, on Windows too.
//!
//! Every set-relative path the app shows, writes to history or TOML, or
//! passes to git or a command goes through [`rel`] (or [`try_rel`],
//! [`slashed`]), never `strip_prefix(..).display()` or `.to_string_lossy()`,
//! which give `\` on Windows. `paths_tests.rs` scans the sources for that.

use std::path::Path;

/// `path` relative to `root` with `/`; `path` itself (with `/`) when it
/// isn't inside `root`.
pub fn rel(root: &Path, path: &Path) -> String {
    slashed(path.strip_prefix(root).unwrap_or(path))
}

/// Whether `rel`, a path a set's own text names (a template's file, a set
/// symbol, a card's art, a style's reference), stays inside the folder it
/// is read from: relative, and only plain names (after a leading `./`), so
/// no `..`, root or drive. A link on the way is another matter (a person's
/// own linked folder is read on purpose).
pub fn is_inside(rel: &str) -> bool {
    use std::path::Component;
    let parts: Vec<Component> = Path::new(rel).components().collect();
    !rel.trim().is_empty()
        && parts.iter().any(|part| matches!(part, Component::Normal(_)))
        && parts.iter().all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// `path` relative to `root` with `/`, or `None` when it isn't inside `root`.
pub fn try_rel(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root).ok().map(slashed)
}

/// A (relative) path as text with `/`.
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
