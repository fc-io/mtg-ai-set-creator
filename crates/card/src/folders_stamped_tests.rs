//! [`StampedCache`]: kept while nothing under the folder was added,
//! removed or renamed, read again as soon as something was, at any depth.

use super::*;
use std::cell::Cell;

/// A cache over `dir` whose value is how many reads it has taken.
struct Counted {
    cache: StampedCache<usize>,
    reads: Cell<usize>,
}

impl Counted {
    fn new() -> Self {
        Counted { cache: StampedCache::new(), reads: Cell::new(0) }
    }

    /// The value for `dir`, and whether it took a read.
    fn get(&self, dir: &Path) -> Option<(usize, bool)> {
        let before = self.reads.get();
        let value = self.cache.get(dir, || {
            self.reads.set(self.reads.get() + 1);
            self.reads.get()
        })?;
        Some((*value, self.reads.get() > before))
    }

    /// Asserts that `dir` is read again (`true`) or kept (`false`).
    #[track_caller]
    fn expect(&self, dir: &Path, read: bool, what: &str) {
        let (_, did) = self.get(dir).expect("the folder is there");
        assert_eq!(did, read, "{what}: read again = {did}");
        // And kept right after.
        assert_eq!(self.get(dir).map(|(_, did)| did), Some(false), "{what}: kept after the read");
    }
}

#[test]
fn a_stamped_cache_is_kept_while_nothing_under_the_folder_changes() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old/deeper")).unwrap();
    std::fs::write(art.join("bolt.png"), "a").unwrap();
    std::fs::write(art.join("old/deeper/x.png"), "a").unwrap();
    let cache = Counted::new();
    assert_eq!(cache.get(&art), Some((1, true)));
    for _ in 0..5 {
        assert_eq!(cache.get(&art), Some((1, false)));
    }
    // A file written over in place names nothing new.
    std::fs::write(art.join("bolt.png"), "a new image").unwrap();
    std::fs::write(art.join("old/deeper/x.png"), "a new image").unwrap();
    assert_eq!(cache.get(&art), Some((1, false)));
}

#[test]
fn a_stamped_cache_is_read_again_when_a_file_comes_goes_or_is_renamed_at_any_depth() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old/deeper")).unwrap();
    std::fs::write(art.join("bolt.png"), "a").unwrap();
    let cache = Counted::new();
    cache.expect(&art, true, "first");

    std::fs::write(art.join("shock.png"), "a").unwrap();
    cache.expect(&art, true, "added at the top");
    std::fs::rename(art.join("shock.png"), art.join("shock-2.png")).unwrap();
    cache.expect(&art, true, "renamed at the top");
    std::fs::remove_file(art.join("shock-2.png")).unwrap();
    cache.expect(&art, true, "deleted at the top");

    std::fs::write(art.join("old/deeper/x.png"), "a").unwrap();
    cache.expect(&art, true, "added two folders down");
    std::fs::rename(art.join("old/deeper/x.png"), art.join("old/deeper/y.png")).unwrap();
    cache.expect(&art, true, "renamed two folders down");
    std::fs::rename(art.join("old/deeper/y.png"), art.join("old/y.png")).unwrap();
    cache.expect(&art, true, "moved up a folder");
    std::fs::remove_file(art.join("old/y.png")).unwrap();
    cache.expect(&art, true, "deleted in a subfolder");

    // A new folder, then a file in it, then a folder in that.
    std::fs::create_dir(art.join("new")).unwrap();
    cache.expect(&art, true, "a new folder");
    std::fs::write(art.join("new/z.png"), "a").unwrap();
    cache.expect(&art, true, "a file in the new folder");
    std::fs::create_dir(art.join("new/inner")).unwrap();
    cache.expect(&art, true, "a folder in the new folder");
    std::fs::write(art.join("new/inner/w.png"), "a").unwrap();
    cache.expect(&art, true, "a file in a folder in the new folder");

    // A folder renamed, then removed.
    std::fs::rename(art.join("new"), art.join("newer")).unwrap();
    cache.expect(&art, true, "a folder renamed");
    std::fs::write(art.join("newer/inner/v.png"), "a").unwrap();
    cache.expect(&art, true, "a file in the renamed folder");
    std::fs::remove_dir_all(art.join("newer")).unwrap();
    cache.expect(&art, true, "a folder removed");

    // A folder moved in from outside, with files in it.
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(outside.join("sub")).unwrap();
    std::fs::write(outside.join("sub/u.png"), "a").unwrap();
    std::fs::rename(&outside, art.join("moved in")).unwrap();
    cache.expect(&art, true, "a folder moved in");
    std::fs::write(art.join("moved in/sub/t.png"), "a").unwrap();
    cache.expect(&art, true, "a file in a folder moved in");
}

#[test]
fn a_stamped_cache_follows_its_folder_going_and_coming_back() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    let cache = Counted::new();
    assert_eq!(cache.get(&art), None, "not there");
    std::fs::create_dir_all(&art).unwrap();
    cache.expect(&art, true, "made");
    std::fs::remove_dir_all(&art).unwrap();
    assert_eq!(cache.get(&art), None, "gone");
    std::fs::create_dir_all(art.join("sub")).unwrap();
    cache.expect(&art, true, "back");
    // Each folder has its own entry.
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    cache.expect(&other, true, "another folder");
    cache.expect(&art, false, "the first is still kept");
}

#[cfg(unix)]
#[test]
fn a_stamped_cache_follows_files_in_a_symlinked_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (art, elsewhere) = (dir.path().join("art"), dir.path().join("elsewhere"));
    std::fs::create_dir_all(&art).unwrap();
    std::fs::create_dir_all(elsewhere.join("sub")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, art.join("linked")).unwrap();
    let cache = Counted::new();
    cache.expect(&art, true, "first");
    std::fs::write(elsewhere.join("one.png"), "a").unwrap();
    cache.expect(&art, true, "added in the linked folder");
    std::fs::write(elsewhere.join("sub/two.png"), "a").unwrap();
    cache.expect(&art, true, "added in a folder in the linked folder");
}

/// A hit is checked on every card image key and every art lint, so it
/// mustn't read the folder: with 1,000 images in it, a hit takes a few
/// microseconds (a `stat` of the folder), not a listing of every file.
/// `cargo test --release -p card --lib stamped_hit -- --ignored --nocapture`
#[test]
#[ignore = "timing; run in release"]
fn time_a_stamped_hit_in_a_big_art_folder() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("card art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    for n in 0..1000 {
        std::fs::write(art.join(format!("Card {n}.png")), "").unwrap();
    }
    let cache: StampedCache<usize> = StampedCache::new();
    cache.get(&art, || 1).unwrap();
    let calls = 2000;
    let start = std::time::Instant::now();
    for _ in 0..calls {
        assert_eq!(*cache.get(&art, || 2).unwrap(), 1);
    }
    let each = start.elapsed() / calls;
    println!("a stamped hit over 1,000 images: {each:?}");
    assert!(each < std::time::Duration::from_micros(40), "{each:?} a hit");
}
