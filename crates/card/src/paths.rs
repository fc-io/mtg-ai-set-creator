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
