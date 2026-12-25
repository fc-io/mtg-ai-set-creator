//! A set from GitHub may carry files under `.mtg/` (git protects only
//! `.git`): links, lists or images planted there must never let a
//! snapshot reach outside its folder, or stand in for a version.
use super::tests::{deal, new_set, read, shared_set, write};
use super::*;
use crate::draft::Draft;
use std::fs;
use std::os::unix::fs::symlink;
use tempfile::TempDir;

/// A folder outside the set, with one file in it.
fn outside() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "victim.png", "keep me");
    dir
}

fn assert_untouched(outside: &Path) {
    let mut names: Vec<String> =
        fs::read_dir(outside).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["victim.png"], "nothing made or removed outside the set");
    assert_eq!(read(outside, "victim.png"), "keep me");
}

/// A set whose bear was dealt, then painted over: opening the draft
/// writes a snapshot of its commit, the draft's.
fn painted() -> (TempDir, History, Draft) {
    let (dir, history) = new_set();
    let d = deal(dir.path(), &["bear"]);
    assert!(d.deal.commit.is_some());
    write(dir.path(), "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    (dir, history, d)
}

fn snapshot_of(root: &Path, d: &Draft) -> PathBuf {
    root.join(snapshot::DIR).join(d.deal.commit.as_deref().unwrap())
}

/// Drawn from the old art in a snapshot whose every folder, up to the
/// set, is a folder of its own.
fn assert_written_inside(root: &Path, frozen: &Frozen, d: &Draft) {
    let snap = snapshot_of(root, d);
    assert_eq!(frozen.root(), snap, "{:?}", frozen.unpinned_reason());
    for dir in [root.join(".mtg"), root.join(snapshot::DIR), snap.clone(), snap.join("card art")] {
        assert!(fs::symlink_metadata(&dir).unwrap().is_dir(), "{} is a folder of its own", dir.display());
    }
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
}

#[test]
fn a_link_planted_inside_a_snapshot_never_reaches_outside_the_set() {
    let (dir, _history, d) = painted();
    let root = dir.path();
    let outside = outside();
    let snap = snapshot_of(root, &d);
    fs::create_dir_all(snap.join(".mtg")).unwrap();
    symlink(outside.path(), snap.join("card art")).unwrap();
    write(&snap, ".mtg/fallback", "card art/victim.png\n");
    let frozen = Frozen::for_draft(root, &d);
    assert_untouched(outside.path());
    assert_eq!(frozen.root(), snap);
    assert!(fs::symlink_metadata(snap.join("card art")).unwrap().is_dir(), "a folder of its own now");
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
}

#[test]
fn snapshots_are_never_written_through_a_linked_snapshots_folder() {
    let (dir, _history, d) = painted();
    let root = dir.path();
    let outside = outside();
    symlink(outside.path(), root.join(snapshot::DIR)).unwrap();
    let frozen = Frozen::for_draft(root, &d);
    assert_untouched(outside.path());
    assert_written_inside(root, &frozen, &d);
}

#[test]
fn images_planted_in_a_snapshot_never_stand_in_for_a_version() {
    let (dir, _history, d) = painted();
    let root = dir.path();
    let snap = snapshot_of(root, &d);
    write(&snap, "card art/Bear.png", "planted");
    // Matched by name before the bear's own `.png`.
    write(&snap, "card art/Bear.jpg", "planted too");
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), snap);
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
    assert!(!snap.join("card art/Bear.jpg").exists());
}

#[test]
fn a_linked_app_folder_never_sends_a_snapshot_out_of_the_set() {
    let (dir, history) = shared_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    let outside = outside();
    symlink(outside.path(), root.join(".mtg")).unwrap();
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    assert_untouched(outside.path());
    assert_written_inside(root, &frozen, &d);
}

#[test]
fn a_set_whose_repository_records_files_under_its_app_folder_gets_no_snapshots() {
    let (dir, history) = shared_set();
    let root = dir.path();
    write(root, ".mtg/snapshots/readme.txt", "planted");
    history.git(&["add", "-f", ".mtg/snapshots/readme.txt"]).unwrap();
    history.git(&["commit", "-q", "-m", "Plant"]).unwrap();
    let d = deal(root, &["bear"]);
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root);
    assert!(frozen.unpinned_reason().is_some_and(|why| why.contains(".mtg")), "{:?}", frozen.unpinned_reason());
}

#[test]
fn a_held_file_that_is_now_a_link_is_never_copied_into_a_snapshot() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    write(root, "template/template.toml", "# new\n");
    history.commit_files("Edit", &["template/template.toml".into()]).unwrap().unwrap();
    // Held back by a sync conflict, and now a link to a private file.
    let private = tempfile::tempdir().unwrap();
    write(private.path(), "secret.txt", "private");
    write(root, history::HELD, "card art/Bear.png\n");
    fs::remove_file(root.join("card art/Bear.png")).unwrap();
    symlink(private.path().join("secret.txt"), root.join("card art/Bear.png")).unwrap();
    let frozen = Frozen::for_draft(root, &d);
    let snap = snapshot_of(root, &d);
    assert_eq!(frozen.root(), snap);
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear", "the dealt version in its place");
}

#[test]
fn a_versions_file_named_as_the_snapshots_own_folder_is_never_written_there() {
    let (dir, history) = new_set();
    let root = dir.path();
    // A version from before the app kept `.mtg/` out of the history holds
    // `.MTG/fallback`, which its set.toml names as the set symbol: on a
    // disk that ignores case, that is the snapshot's own list.
    write(root, "set.toml", "name = \"Test\"\ncode = \"TST\"\nsymbol = \".MTG/fallback\"\n");
    write(root, ".MTG/fallback", "card art/Bear.png\n");
    let oid = history.git(&["hash-object", "-w", ".MTG/fallback"]).unwrap().trim().to_string();
    history.git(&["update-index", "--add", "--cacheinfo", &format!("100644,{oid},.MTG/fallback")]).unwrap();
    history.git(&["add", "set.toml"]).unwrap();
    history.git(&["commit", "-q", "-m", "Plant"]).unwrap();
    let d = deal(root, &["bear"]);
    assert_eq!(d.deal.commit.as_deref(), Some(history.log(0, 1).unwrap()[0].entry.id.as_str()));
    history.git(&["rm", "-q", "--cached", ".MTG/fallback"]).unwrap();
    history.git(&["commit", "-q", "-m", "Unplant"]).unwrap();
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    let snap = snapshot_of(root, &d);
    assert_eq!(frozen.root(), snap);
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
    assert!(!snap.join(".mtg/fallback").exists(), "the snapshot's own list is its own");
}
