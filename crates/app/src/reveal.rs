//! Showing a file in the system's file manager, selected in its folder
//! (GPUI's `reveal_path`: Finder, Explorer, or the Linux desktop's own),
//! and what a menu calls it.

use std::path::Path;

use gpui_kit::App;

/// A menu's label for showing a file, on this system.
pub const FILE_LABEL: &str = file_label(std::env::consts::OS.as_bytes());

/// The label on `os` ([`std::env::consts::OS`], as bytes so a constant can
/// match it).
const fn file_label(os: &[u8]) -> &'static str {
    match os {
        b"macos" => "Show in Finder",
        b"windows" => "Show in Explorer",
        _ => "Show in File Manager",
    }
}

/// Shows `path` in the system's file manager.
#[cfg(not(test))]
pub fn reveal(path: &Path, cx: &mut App) {
    cx.reveal_path(path);
}

/// What [`reveal`] was asked to show: tests open no file manager.
#[cfg(test)]
#[derive(Default)]
pub struct Revealed(pub Vec<std::path::PathBuf>);

#[cfg(test)]
impl gpui_kit::Global for Revealed {}

#[cfg(test)]
pub fn reveal(path: &Path, cx: &mut App) {
    cx.default_global::<Revealed>().0.push(path.to_path_buf());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_names_its_file_manager() {
        assert_eq!(file_label(b"macos"), "Show in Finder");
        assert_eq!(file_label(b"windows"), "Show in Explorer");
        assert_eq!(file_label(b"linux"), "Show in File Manager");
    }
}
