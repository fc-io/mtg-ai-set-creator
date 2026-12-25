//! Pruning a set's snapshots: never through a link, never one in use.
//! Those with links or permissions are for Unix; the rest run anywhere.
use super::tests::{cards, deal, new_set, prune_until_gone, read, write};
use super::*;
use crate::draft::store;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;
#[cfg(unix)]
use std::path::PathBuf;

const HEX: &str = "0123456789abcdef0123456789abcdef01234567";

#[cfg(unix)]
#[test]
fn prune_never_reaches_through_a_linked_snapshots_folder() {
    let (dir, _history) = new_set();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), &format!("{HEX}/keep.png"), "keep me");
    symlink(outside.path(), root.join(snapshot::DIR)).unwrap();
    assert_eq!(snapshot::prune(root, &[]), 0);
    assert_eq!(read(outside.path(), &format!("{HEX}/keep.png")), "keep me");
}

#[cfg(unix)]
#[test]
fn prune_takes_a_linked_snapshot_for_what_it_is() {
    let (dir, _history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    store::save(root, &d).unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "keep.png", "keep me");
    fs::create_dir_all(root.join(snapshot::DIR)).unwrap();
    let link = root.join(snapshot::DIR).join(d.deal.commit.as_deref().unwrap());
    symlink(outside.path(), &link).unwrap();
    snapshot::prune(root, &[]);
    assert!(link.symlink_metadata().is_err(), "a link is never a snapshot: it goes");
    assert_eq!(read(outside.path(), "keep.png"), "keep me");
}

/// The bear's art painted over and recorded.
fn paint(root: &Path, history: &History, art: &str) {
    write(root, "card art/Bear.png", art);
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
}

#[test]
fn a_snapshot_in_use_is_kept_though_no_file_of_the_set_names_it() {
    let (dir, history) = new_set();
    let root = dir.path();
    // As a constructed game: pinned, named only in the Play library.
    let bear = cards(root, &["bear"]);
    let first = pin(root, &bear).commit().unwrap();
    paint(root, &history, "middle bear");
    let open = Frozen::for_cards(root, Some(&first), bear.values());
    assert_eq!(read(open.root(), "card art/Bear.png"), "old bear");
    // A draft of the set writes its own snapshot, which prunes.
    let d = deal(root, &["bear"]);
    store::save(root, &d).unwrap();
    paint(root, &history, "new bear");
    let other = Frozen::for_draft(root, &d);
    assert_eq!(read(other.root(), "card art/Bear.png"), "middle bear");
    assert_eq!(read(open.root(), "card art/Bear.png"), "old bear", "the open game's snapshot stays");
}

#[test]
fn a_snapshot_used_within_the_hour_is_kept_and_an_older_one_named_by_nothing_goes() {
    let (dir, history) = new_set();
    let root = dir.path();
    let bear = cards(root, &["bear"]);
    let first = pin(root, &bear).commit().unwrap();
    paint(root, &history, "middle bear");
    let snap = Frozen::for_cards(root, Some(&first), bear.values()).root().to_path_buf();
    assert_ne!(snap, root);
    // Another app (or window) writes a snapshot of its own.
    let d = deal(root, &["bear"]);
    store::save(root, &d).unwrap();
    paint(root, &history, "new bear");
    drop(Frozen::for_draft(root, &d));
    assert!(snap.exists(), "used a moment ago");
    // Two hours later, no longer used.
    let used = snap.join(".mtg/used");
    let two_hours = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
    fs::File::options().write(true).open(&used).unwrap().set_modified(two_hours).unwrap();
    prune_until_gone(root, &snap);
    assert!(!snap.exists());
}

/// Holds the snapshot `name`'s lock as another app drawing from it does:
/// shared, on a file handle of its own.
fn in_use_elsewhere(root: &Path, name: &str) -> fs::File {
    let locks = root.join(snapshot::DIR).join(".locks");
    fs::create_dir_all(&locks).unwrap();
    let file =
        fs::File::options().create(true).truncate(false).write(true).open(locks.join(format!("{name}.lock"))).unwrap();
    file.lock_shared().unwrap();
    file
}

/// Marks the snapshot at `snap` last used two hours ago.
fn two_hours_ago(snap: &Path) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
    fs::File::options().write(true).open(snap.join(".mtg/used")).unwrap().set_modified(then).unwrap();
}

#[test]
fn a_snapshot_another_app_draws_from_is_never_pruned() {
    let (dir, history) = new_set();
    let root = dir.path();
    // As a constructed game: pinned, named only in the Play library.
    let bear = cards(root, &["bear"]);
    let first = pin(root, &bear).commit().unwrap();
    paint(root, &history, "middle bear");
    let open = Frozen::for_cards(root, Some(&first), bear.values());
    let snap = open.root().to_path_buf();
    assert_ne!(snap, root);
    // Another app has drawn from it for two hours; this one closed it.
    let other = in_use_elsewhere(root, &first);
    drop(open);
    two_hours_ago(&snap);
    // A draft of the set writes its own snapshot, which prunes.
    let d = deal(root, &["bear"]);
    store::save(root, &d).unwrap();
    paint(root, &history, "new bear");
    drop(Frozen::for_draft(root, &d));
    assert!(snap.exists(), "another app draws from it");
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
    drop(other);
    prune_until_gone(root, &snap);
    assert!(!snap.exists(), "no longer drawn from");
}

#[cfg(unix)]
#[test]
fn a_snapshot_prune_cant_wholly_remove_is_never_left_under_its_name() {
    use std::os::unix::fs::PermissionsExt as _;
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    paint(root, &history, "new bear");
    let snap = Frozen::for_draft(root, &d).root().to_path_buf();
    assert_ne!(snap, root);
    // A file in it can't be removed (as one an indexer or antivirus has
    // open on Windows): removing it stops partway.
    let stuck = snap.join("card art");
    fs::set_permissions(&stuck, fs::Permissions::from_mode(0o555)).unwrap();
    // Writable again wherever it is by then (set aside, maybe), also
    // when an assertion fails.
    struct Writable(PathBuf);
    impl Drop for Writable {
        fn drop(&mut self) {
            for entry in fs::read_dir(&self.0).into_iter().flatten().flatten() {
                let _ = fs::set_permissions(entry.path().join("card art"), fs::Permissions::from_mode(0o755));
            }
        }
    }
    let writable = Writable(root.join(snapshot::DIR));
    // Named by no draft, and unused for two hours: pruned.
    two_hours_ago(&snap);
    prune_until_gone(root, &snap);
    assert!(!snap.exists(), "never a snapshot half there under its name");
    let aside = |root: &Path| -> Vec<String> {
        fs::read_dir(root.join(snapshot::DIR))
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with(".removing"))
            .collect()
    };
    assert_eq!(aside(root).len(), 1, "what couldn't go waits aside");
    // Drawn again, it is written anew.
    assert_eq!(read(Frozen::for_draft(root, &d).root(), "card art/Bear.png"), "old bear");
    // Once it can go, the next prune takes it (and the one drawn anew,
    // named by no draft and unused for two hours too).
    drop(writable);
    two_hours_ago(&snap);
    prune_until_gone(root, &snap);
    snapshot::prune(root, &[]);
    assert_eq!(aside(root), Vec::<String>::new());
}

#[test]
fn what_an_earlier_prune_set_aside_goes_at_the_next() {
    let (dir, _history) = new_set();
    let root = dir.path();
    // Renamed aside by a prune that couldn't remove all of it (a file open
    // in another program, on Windows).
    let aside = root.join(snapshot::DIR).join(format!(".removing-{HEX}-1-0"));
    write(&aside, "card art/Bear.png", "old bear");
    write(&aside, ".mtg/used", "");
    snapshot::prune(root, &[]);
    assert!(!aside.exists(), "nothing half removed stays");
}
