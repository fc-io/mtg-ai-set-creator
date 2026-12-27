//! Folders in a format's `decks/`: only structure for the person, at any
//! depth, as a set's subfolders. A folder goes by its path as a deck does
//! ([`super::deck_key`]): `Modern/Aggro/Red` is `decks/Aggro/Red` of the
//! format in `Modern`, and `Modern/` its `decks/` itself.

use super::Library;
use super::formats::{deck_key, is_folder};
use crate::decks as files;

/// Whether `name` may be a new folder's: one every platform can make, as a
/// format's own folder.
pub fn is_folder_name(name: &str) -> bool {
    is_folder(name)
}

impl Library {
    /// Every folder of the formats' decks, as keys, in the sidebar's order.
    pub fn deck_folders(&self) -> Vec<String> {
        fn walk(root: &std::path::Path, dir: &str, out: &mut Vec<String>) {
            for dir in files::dirs(root, dir) {
                out.push(dir.clone());
                walk(root, &dir, out);
            }
        }
        let mut out = Vec::new();
        for format in self.formats().0.list {
            let mut dirs = Vec::new();
            walk(&self.format_dir(&format.folder), "", &mut dirs);
            out.extend(dirs.iter().map(|dir| deck_key(&format.folder, dir)));
        }
        out
    }
}
