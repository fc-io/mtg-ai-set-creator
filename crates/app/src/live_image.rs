//! Images of the project's files that follow the files.
//!
//! GPUI's `img(path)` loads a file once and keeps it, keyed by its path,
//! until the app quits, so an art file written over in place would keep
//! showing its old pixels. Every image of a project file is drawn through
//! [`file_img`], which remembers the path and its [`FileStamp`]; when the
//! watcher sees files change, [`refresh`] drops each image whose file has a
//! new stamp (or is gone) from GPUI's asset cache and sprite atlas, so the
//! next frame reads it again and the old one's memory is freed.
//!
//! GPUI decodes a file in the format its bytes have (`image::guess_format`),
//! not its extension's, so a JPEG named `.png` draws as the card renderer
//! draws it ([`card::image_file`]).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use card::watch::FileStamp;
use gpui_kit::*;

/// The image files drawn so far, with their stamps when first drawn.
#[derive(Default)]
struct Shown(RefCell<HashMap<PathBuf, Option<FileStamp>>>);

impl Global for Shown {}

pub fn init(cx: &mut App) {
    cx.set_global(Shown::default());
}

/// `img(path)` for a file of the project, reloaded when the file changes.
pub fn file_img(path: PathBuf, cx: &App) -> Img {
    if let Some(shown) = cx.try_global::<Shown>() {
        shown.0.borrow_mut().entry(path.clone()).or_insert_with(|| FileStamp::of(&path));
    }
    img(path)
}

/// Drops the images of files that changed: those drawn whose stamp is new,
/// and any image among `changed` (the watcher's paths). Returns how many.
pub fn refresh(changed: &HashSet<PathBuf>, window: &mut Window, cx: &mut App) -> usize {
    // The card images' keys stamp the files too.
    crate::card_image::files_changed(cx);
    let mut paths = match cx.try_global::<Shown>() {
        Some(shown) => restamp(&mut shown.0.borrow_mut()),
        None => Vec::new(),
    };
    for path in changed {
        if card::art_versions::is_image(path) && !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    let mut dropped = 0;
    for path in &paths {
        dropped += usize::from(forget(path, window, cx));
    }
    dropped
}

/// The files whose stamp changed, with their new stamps taken; files that
/// are gone are forgotten, and remembered again when next drawn.
fn restamp(shown: &mut HashMap<PathBuf, Option<FileStamp>>) -> Vec<PathBuf> {
    let mut stale = Vec::new();
    shown.retain(|path, stamp| {
        let now = FileStamp::of(path);
        if now != *stamp {
            stale.push(path.clone());
            *stamp = now;
        }
        now.is_some()
    });
    stale
}

/// Drops `path`'s image from GPUI's cache and the window's atlas, if it
/// was loaded, and starts reading the file again.
fn forget(path: &Path, window: &mut Window, cx: &mut App) -> bool {
    let resource = Resource::Path(path.into());
    if !cx.has_asset::<ImgResourceLoader>(&resource) {
        return false;
    }
    if let Some(Ok(image)) = cx.fetch_asset::<ImgResourceLoader>(&resource) {
        cx.drop_image(image, Some(window));
    }
    cx.remove_asset::<ImgResourceLoader>(&resource);
    // Start reading the new file now rather than at the next frame, so the
    // image is blank for as short a time as can be.
    if path.is_file() {
        cx.fetch_asset::<ImgResourceLoader>(&resource);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{FileStamp, HashMap, restamp};
    use std::time::Duration;

    #[test]
    fn restamp_finds_files_written_over_and_forgets_deleted_ones() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("serra_angel.png");
        let other = dir.path().join("lightning_bolt.png");
        std::fs::write(&art, b"angel").unwrap();
        std::fs::write(&other, b"bolt").unwrap();
        let mut shown: HashMap<_, _> =
            [&art, &other].into_iter().map(|path| (path.clone(), FileStamp::of(path))).collect();
        assert!(restamp(&mut shown).is_empty(), "nothing changed yet");

        std::thread::sleep(Duration::from_millis(10));
        std::fs::write(&art, b"a red square").unwrap();
        assert_eq!(restamp(&mut shown), vec![art.clone()]);
        assert!(restamp(&mut shown).is_empty(), "the new stamp is kept");

        std::fs::remove_file(&art).unwrap();
        assert_eq!(restamp(&mut shown), vec![art.clone()]);
        assert!(!shown.contains_key(&art), "a deleted file is forgotten");
        assert!(shown.contains_key(&other));
    }
}
