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
/// microseconds (a `stat` of the folder), not a listing of every file;
/// once the short window after a read whose times are recent is past
/// ([`TreeStamps`]), in which a hit lists the folder (measured and printed
/// first).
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
    // The clock held still: every hit in the window after the read.
    super::test_clock::pin();
    cache.get(&art, || 1).unwrap();
    let in_window = 200;
    let start = std::time::Instant::now();
    for _ in 0..in_window {
        assert_eq!(*cache.get(&art, || 2).unwrap(), 1);
    }
    println!("a stamped hit over 1,000 images in the window after a read: {:?}", start.elapsed() / in_window);
    // Past the window: one more listing, then a `stat` per folder.
    super::test_clock::ahead(super::COARSE_WINDOW);
    assert_eq!(*cache.get(&art, || 2).unwrap(), 1);
    let calls = 2000;
    let start = std::time::Instant::now();
    for _ in 0..calls {
        assert_eq!(*cache.get(&art, || 2).unwrap(), 1);
    }
    let each = start.elapsed() / calls;
    println!("a stamped hit over 1,000 images: {each:?}");
    assert!(each < std::time::Duration::from_micros(40), "{each:?} a hit");
}

/// A time some way into a second (a disk with fine times), an hour ago.
#[cfg(unix)]
fn a_fine_time() -> std::time::SystemTime {
    std::time::SystemTime::now() - std::time::Duration::from_secs(3600) + std::time::Duration::from_millis(123)
}

/// A change made in the same tick as the read (on Windows, every change a
/// few milliseconds apart; on a FAT or HFS+ disk, in the same second) leaves
/// every folder's time as it was: imitated by putting the times back. Each
/// is read again at the next `get`, and kept right after, as the other
/// changes are.
#[cfg(unix)]
#[test]
fn a_change_in_the_same_tick_as_the_read_is_read_again() {
    use super::test_clock::{pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old/deeper")).unwrap();
    std::fs::write(art.join("bolt.png"), "a").unwrap();
    let tick = a_fine_time();
    pin();
    set_folder_times(&art, tick);
    let cache = Counted::new();
    cache.expect(&art, true, "first");
    let steps: [(&str, &dyn Fn()); 7] = [
        ("added at the top", &|| std::fs::write(art.join("shock.png"), "a").unwrap()),
        ("renamed at the top", &|| std::fs::rename(art.join("shock.png"), art.join("shock-2.png")).unwrap()),
        ("deleted at the top", &|| std::fs::remove_file(art.join("shock-2.png")).unwrap()),
        ("added two folders down", &|| std::fs::write(art.join("old/deeper/x.png"), "a").unwrap()),
        ("renamed two folders down", &|| {
            std::fs::rename(art.join("old/deeper/x.png"), art.join("old/deeper/y.png")).unwrap()
        }),
        ("a new folder", &|| std::fs::create_dir(art.join("new")).unwrap()),
        ("a folder removed", &|| std::fs::remove_dir(art.join("new")).unwrap()),
    ];
    for (what, change) in steps {
        change();
        set_folder_times(&art, tick);
        cache.expect(&art, true, what);
    }
}

/// Right after a read whose times are recent, nothing changed: kept, the
/// caller's read not called, at the cost of a listing per `get`; once the
/// window is past, one more listing, then none (a `stat` per folder only).
#[cfg(unix)]
#[test]
fn a_recent_read_lists_for_its_window_then_never() {
    use super::test_clock::{ahead, listings, pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    let tick = a_fine_time();
    pin();
    set_folder_times(&art, tick);
    let cache = Counted::new();
    assert_eq!(cache.get(&art), Some((1, true)));
    let before = listings();
    for _ in 0..3 {
        assert_eq!(cache.get(&art), Some((1, false)), "kept in the window");
    }
    assert_eq!(listings() - before, 3, "a listing per get in the window");
    // Past either window (the temp folder may be on a disk of either grain).
    ahead(super::COARSE_WINDOW);
    assert_eq!(cache.get(&art), Some((1, false)));
    assert_eq!(listings() - before, 4, "one more, past the window");
    for _ in 0..5 {
        assert_eq!(cache.get(&art), Some((1, false)));
    }
    assert_eq!(listings() - before, 4, "then none");
}

/// A folder whose times are long before the read (every folder of a set at
/// the app's start, or a share whose server's clock is behind) lists in the
/// window after its read too, once past it, then never: no listing is
/// left to this computer's wall clock.
#[cfg(unix)]
#[test]
fn an_old_folder_lists_in_its_window_once_after_then_never() {
    use super::test_clock::{ahead, listings, pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    let tick = a_fine_time();
    pin();
    set_folder_times(&art, tick);
    let cache = Counted::new();
    assert_eq!(cache.get(&art), Some((1, true)));
    let before = listings();
    assert_eq!(cache.get(&art), Some((1, false)));
    // Past either window (the temp folder may be on a disk of either grain).
    ahead(super::COARSE_WINDOW);
    for _ in 0..5 {
        assert_eq!(cache.get(&art), Some((1, false)));
    }
    assert_eq!(listings() - before, 2, "in the window, and once past it");
}

/// A folder on a share whose server's clock is far behind this computer's:
/// its newest time looks old, but a change made in the same grain right
/// after the read (an art save's temporary file renamed into place, a
/// render between) leaves the times as they were all the same, and is read
/// again at the next `get`.
#[cfg(unix)]
#[test]
fn a_change_on_a_share_whose_clock_is_behind_is_read_again() {
    use super::test_clock::{pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    std::fs::write(art.join("bolt.png"), "a").unwrap();
    let now = a_fine_time();
    pin();
    let server = now - std::time::Duration::from_secs(24 * 3600);
    set_folder_times(&art, server);
    let cache = Counted::new();
    cache.expect(&art, true, "first");
    std::fs::write(art.join(".bolt.png.partial"), "b").unwrap();
    set_folder_times(&art, server);
    std::fs::rename(art.join(".bolt.png.partial"), art.join("bolt-2.png")).unwrap();
    set_folder_times(&art, server);
    cache.expect(&art, true, "saved through a temporary file");
    std::fs::write(art.join("old/x.png"), "a").unwrap();
    set_folder_times(&art, server);
    cache.expect(&art, true, "added a folder down");
}

/// A folder time far ahead of this computer's clock (a share whose server's
/// clock is ahead) is racy only for the window after a read, not at every
/// `get` for as long as it is ahead; and a change there is still seen.
#[cfg(unix)]
#[test]
fn a_folder_time_far_ahead_costs_listings_only_in_the_window() {
    use super::test_clock::{ahead, listings, pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    let now = a_fine_time();
    pin();
    let server = now + std::time::Duration::from_secs(24 * 3600);
    set_folder_times(&art, server);
    let cache = Counted::new();
    assert_eq!(cache.get(&art), Some((1, true)));
    let before = listings();
    assert_eq!(cache.get(&art), Some((1, false)));
    // Past either window (the temp folder may be on a disk of either grain).
    ahead(super::COARSE_WINDOW);
    for _ in 0..5 {
        assert_eq!(cache.get(&art), Some((1, false)));
    }
    assert_eq!(listings() - before, 2, "in the window, and once past it");
    // A change there, the server's times moving on.
    std::fs::write(art.join("new.png"), "a").unwrap();
    set_folder_times(&art, server + std::time::Duration::from_secs(3));
    assert_eq!(cache.get(&art), Some((2, true)));
}

/// On a real disk with whole-second times (an HFS+ and a FAT32 disk image,
/// made and mounted with `hdiutil`): every change of the steps above is
/// seen by the next `get`, the clocks as they are.
/// `cargo test -p card --lib coarse_disk -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "makes and mounts disk images with hdiutil"]
fn on_a_coarse_disk_every_change_is_read_again() {
    struct Mounted(std::path::PathBuf);
    impl Drop for Mounted {
        fn drop(&mut self) {
            std::process::Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&self.0).status().ok();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    for (fs, name) in [("HFS+", "hfs"), ("MS-DOS FAT32", "fat")] {
        let image = dir.path().join(format!("{name}.dmg"));
        let mount = dir.path().join(name);
        std::fs::create_dir_all(&mount).unwrap();
        let made = std::process::Command::new("hdiutil")
            .args(["create", "-quiet", "-size", "40m", "-fs", fs, "-volname", "T"])
            .arg(&image)
            .status()
            .unwrap();
        assert!(made.success(), "hdiutil create {fs}");
        let attached = std::process::Command::new("hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(&image)
            .status()
            .unwrap();
        assert!(attached.success(), "hdiutil attach {fs}");
        let _mounted = Mounted(mount.clone());
        let art = mount.join("art");
        std::fs::create_dir_all(art.join("old/deeper")).unwrap();
        std::fs::write(art.join("bolt.png"), "a").unwrap();
        let cache = Counted::new();
        cache.expect(&art, true, "first");
        std::fs::write(art.join("shock.png"), "a").unwrap();
        cache.expect(&art, true, &format!("{fs}: added at the top"));
        std::fs::rename(art.join("shock.png"), art.join("shock-2.png")).unwrap();
        cache.expect(&art, true, &format!("{fs}: renamed at the top"));
        std::fs::remove_file(art.join("shock-2.png")).unwrap();
        cache.expect(&art, true, &format!("{fs}: deleted at the top"));
        std::fs::write(art.join("old/deeper/x.png"), "a").unwrap();
        cache.expect(&art, true, &format!("{fs}: added two folders down"));
        std::fs::create_dir(art.join("new")).unwrap();
        cache.expect(&art, true, &format!("{fs}: a new folder"));
        std::fs::write(art.join("bolt.png"), "a new image").unwrap();
        cache.expect(&art, false, &format!("{fs}: written over in place"));
    }
}

/// A fine-grained `card art/` with one folder on a whole second (a folder
/// linked in from a FAT or HFS+ stick, which the walk follows): the coarse
/// window, so a change there 0.1 to 2 s after the read, in the same grain,
/// is read again.
#[cfg(unix)]
#[test]
fn one_whole_second_folder_gives_the_coarse_window() {
    use super::test_clock::{ahead, pin, set_folder_times};
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    let stick = art.join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    std::fs::write(art.join("bolt.png"), "a").unwrap();
    let fine = a_fine_time();
    let whole = std::time::UNIX_EPOCH
        + std::time::Duration::from_secs(fine.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    pin();
    let times = || {
        set_folder_times(&art, fine);
        set_folder_times(&stick, whole);
    };
    times();
    let cache = Counted::new();
    cache.expect(&art, true, "first");
    // Past the fine window, inside the coarse one.
    ahead(super::FINE_WINDOW + std::time::Duration::from_millis(400));
    assert_eq!(cache.get(&art), Some((1, false)));
    std::fs::write(stick.join("x.png"), "a").unwrap();
    times();
    cache.expect(&art, true, "added on the stick in the same second");
}
