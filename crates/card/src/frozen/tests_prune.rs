//! Pruning a set's snapshots: never through a link, never one in use.
use super::tests::{cards, deal, new_set, read, write};
use super::*;
use crate::draft::store;
use std::fs;
use std::os::unix::fs::symlink;

const HEX: &str = "0123456789abcdef0123456789abcdef01234567";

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
    snapshot::prune(root, &[]);
    assert!(!snap.exists());
}
