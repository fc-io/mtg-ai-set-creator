//! [`atomic_write`]: a set from someone else may bring a link where the
//! app writes, and two writers may write one file at once.
use super::*;

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// A set's card folder with `bear.toml`, and a file outside the set.
#[cfg(unix)]
fn set_and_outside() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join("set/card");
    std::fs::create_dir_all(&cards).unwrap();
    std::fs::write(cards.join("bear.toml"), "name = \"Bear\"\n").unwrap();
    let outside = dir.path().join("outside.txt");
    std::fs::write(&outside, "someone else's file\n").unwrap();
    (dir, cards, outside)
}

#[cfg(unix)]
#[test]
fn a_link_at_the_old_temporary_name_is_never_written_through() {
    let (_dir, cards, outside) = set_and_outside();
    let planted = cards.join(".bear.toml.tmp");
    std::os::unix::fs::symlink(&outside, &planted).unwrap();
    atomic_write(&cards.join("bear.toml"), "name = \"Bear\"\npower = \"2\"\n").unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "someone else's file\n", "the file outside is untouched");
    let bear = std::fs::symlink_metadata(cards.join("bear.toml")).unwrap();
    assert!(bear.is_file(), "the card is a file of its own, not a link");
    assert_eq!(std::fs::read_to_string(cards.join("bear.toml")).unwrap(), "name = \"Bear\"\npower = \"2\"\n");
    assert!(std::fs::symlink_metadata(&planted).unwrap().is_symlink(), "the planted link is left as it was");
}

#[cfg(unix)]
#[test]
fn a_link_at_the_file_itself_is_replaced_and_never_followed() {
    let (_dir, cards, outside) = set_and_outside();
    let bear = cards.join("bear.toml");
    std::fs::remove_file(&bear).unwrap();
    std::os::unix::fs::symlink(&outside, &bear).unwrap();
    atomic_write(&bear, "name = \"Bear\"\n").unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "someone else's file\n");
    assert!(std::fs::symlink_metadata(&bear).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&bear).unwrap(), "name = \"Bear\"\n");
    assert_eq!(names(&cards), ["bear.toml"]);
}

#[test]
fn two_writers_of_one_file_never_trip_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bear.toml");
    let texts: Vec<String> = ['a', 'b', 'c', 'd'].iter().map(|c| c.to_string().repeat(64 << 10)).collect();
    std::thread::scope(|scope| {
        for text in &texts {
            let path = &path;
            scope.spawn(move || {
                for _ in 0..100 {
                    atomic_write(path, text).unwrap();
                }
            });
        }
    });
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(texts.contains(&written), "the file is one writer's, whole");
    assert_eq!(names(dir.path()), ["bear.toml"], "no temporary file is left");
}

#[cfg(unix)]
#[test]
fn an_existing_files_permissions_are_kept() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for kept in [0o600, 0o755, 0o640] {
        let path = dir.path().join(format!("f{kept:o}.toml"));
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(kept)).unwrap();
        atomic_write(&path, "new").unwrap();
        assert_eq!((mode(&path), std::fs::read_to_string(&path).unwrap().as_str()), (kept, "new"), "{kept:o}");
    }
}

#[test]
fn a_write_that_fails_leaves_nothing_and_what_was_there_stays() {
    let dir = tempfile::tempdir().unwrap();
    // A folder where the file goes, with something in it: the temporary
    // file is written, and the rename over the folder fails.
    let path = dir.path().join("deck.toml");
    std::fs::create_dir_all(path.join("inside")).unwrap();
    assert!(atomic_write(&path, "name = 'Burn'").is_err());
    assert_eq!(names(dir.path()), ["deck.toml"], "its temporary file is gone");
    assert!(path.join("inside").is_dir(), "what was there is left as it was");
    // Something at the old fixed temporary name is neither used nor removed.
    let other = dir.path().join("other.toml");
    std::fs::create_dir_all(dir.path().join(".other.toml.tmp")).unwrap();
    atomic_write(&other, "x").unwrap();
    assert!(dir.path().join(".other.toml.tmp").is_dir());
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "x");
}

#[test]
fn a_temporary_name_is_hidden_partial_new_each_time_and_never_too_long() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bear.toml");
    let (first, _) = new_temp_file(&path).unwrap();
    let (second, _) = new_temp_file(&path).unwrap();
    for tmp in [&first, &second] {
        let name = tmp.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".bear.toml.") && name.ends_with(".partial"), "{name}");
    }
    assert_ne!(first, second);
    assert!(crate::history::EXCLUDE.lines().any(|line| line == "*.partial"), "a set's history never records one");
    // A name near the limit still gets a temporary name within it.
    let long = dir.path().join(format!("{}.png", "ö".repeat(125)));
    atomic_write_bytes(&long, b"png").unwrap();
    assert_eq!(std::fs::read(&long).unwrap(), b"png");
}

#[test]
fn a_refused_write_fails_leaves_nothing_and_works_again_once_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("decks/burn.toml");
    let refused = refuse_writes(&path);
    assert!(atomic_write(&path, "x").is_err());
    assert!(!dir.path().join("decks").exists(), "nothing was made");
    atomic_write(&dir.path().join("decks/other.toml"), "y").unwrap();
    drop(refused);
    atomic_write(&path, "x").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
}

/// A disk that keeps no modes (FAT, ExFAT, some network shares) never
/// fails a save.
#[cfg(unix)]
#[test]
fn a_save_never_fails_because_a_mode_cant_be_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bear.toml");
    std::fs::write(&path, "old").unwrap();
    MODE_FAILS.set(true);
    let saved = atomic_write(&path, "new");
    MODE_FAILS.set(false);
    saved.unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(names(dir.path()), ["bear.toml"]);
}

/// Only this user's own file keeps its mode: someone else's gets this
/// user's usual one, so its owner or group never loses access by it.
#[cfg(unix)]
#[test]
fn only_this_users_own_file_keeps_its_mode() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let dir = tempfile::tempdir().unwrap();
    let (mine, made) = (dir.path().join("mine.toml"), dir.path().join("made.toml"));
    std::fs::write(&mine, "x").unwrap();
    std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::write(&made, "x").unwrap();
    let new = std::fs::metadata(&made).unwrap();
    assert_eq!(mode_to_keep(&std::fs::metadata(&mine).unwrap(), &new), Some(0o640));
    // A file of root's, as one of another user's in a shared folder.
    let theirs = std::fs::metadata("/etc/hosts").unwrap();
    assert!(theirs.is_file());
    if theirs.uid() != new.uid() {
        assert_eq!(mode_to_keep(&theirs, &new), None);
    }
}

/// A disk whose names are at most 143 bytes, and a card file whose name
/// is near that: its temporary file gets a short name of its own, and the
/// save goes through.
#[test]
fn a_name_near_a_short_disk_limit_still_saves() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("{}.toml", "a".repeat(130));
    let path = dir.path().join(&name);
    NAME_LIMIT.set(Some(143));
    let saved = atomic_write(&path, "name = \"A\"\n");
    let (tmp, _) = new_temp_file(&path).unwrap();
    NAME_LIMIT.set(None);
    saved.unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "name = \"A\"\n");
    let tmp = tmp.file_name().unwrap().to_str().unwrap().to_owned();
    assert!(tmp.starts_with('.') && tmp.ends_with(".partial") && tmp.len() <= 143, "{tmp}");
    std::fs::remove_file(dir.path().join(&tmp)).unwrap();
    assert_eq!(names(dir.path()), [name]);
}
