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
/// is read from: relative, and only plain names (`.` parts aside), so no
/// `..`, root, drive or share. Judged the same on every platform, `\` a
/// separator as `/` is, since a set made on one is opened on another:
/// `card art/..\..\x` leaves the set on Windows, so it does everywhere.
/// Also refused: `:` in a part (a drive, `C:x`, or a stream), NUL, a
/// part of only dots and spaces other than `.` (Windows drops a part's
/// trailing dots and spaces), and a Windows device name (`COM1.png`, `nul`:
/// a device there, not a file; [`crate::platform::is_device_name`]). A link
/// on the way is another matter ([`crate::links`]).
pub fn is_inside(rel: &str) -> bool {
    inside(rel, true)
}

/// When `rel` isn't [`is_inside`] only because a part of it is named like a
/// Windows device (`aux.png`, `con.toml`): that part, for words that say so
/// (it isn't outside the set; the name can't be a file on Windows).
pub fn device_part(rel: &str) -> Option<&str> {
    if is_inside(rel) || !inside(rel, false) {
        return None;
    }
    rel.split(['/', '\\']).find(|part| crate::platform::is_device_name(part))
}

/// [`is_inside`], Windows device names refused or not (`devices`).
fn inside(rel: &str, devices: bool) -> bool {
    if rel.trim().is_empty() || rel.starts_with(['/', '\\']) || rel.contains('\0') {
        return false;
    }
    let mut named = false;
    for part in rel.split(['/', '\\']) {
        match part {
            "" | "." => {}
            part if part.contains(':')
                || part.chars().all(|c| c == '.' || c == ' ')
                || (devices && crate::platform::is_device_name(part)) =>
            {
                return false;
            }
            _ => named = true,
        }
    }
    named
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
