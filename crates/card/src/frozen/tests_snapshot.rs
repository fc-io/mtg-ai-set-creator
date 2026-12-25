//! What a snapshot holds as the set changes around it.
use super::tests::{deal, new_set, read, write};
use super::*;
use std::fs;
use std::path::Path;

#[test]
fn a_held_file_in_a_snapshot_follows_the_set_until_it_is_no_longer_held() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    write(root, "template/template.toml", "# new\n");
    history.commit_files("Edit template/template.toml", &["template/template.toml".into()]).unwrap().unwrap();
    // A sync conflict holds the bear's art back.
    write(root, history::HELD, "card art/Bear.png\n");
    write(root, "card art/Bear.png", "theirs");
    let mut frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(read(frozen.root(), "template/template.toml"), "# old\n");
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "theirs");
    write(root, "card art/Bear.png", "mine");
    frozen.refresh([root.join("card art/Bear.png").as_path()]);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "mine", "a held file follows the set");
    // Settled.
    fs::remove_file(root.join(history::HELD)).unwrap();
    frozen.refresh([root.join(history::HELD).as_path()]);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "old bear", "as dealt once no longer held");
}

/// A bear and a wolf dealt in two drafts of the same version, then both
/// painted over: each draft draws from the one snapshot of that version.
fn two_drafts(root: &Path, history: &History) -> (crate::draft::Draft, crate::draft::Draft) {
    let bear = deal(root, &["bear"]);
    let wolf = deal(root, &["wolf"]);
    assert_eq!(bear.deal.commit, wolf.deal.commit);
    write(root, "card art/Bear.png", "new bear");
    write(root, "card art/Wolf.png", "new wolf");
    write(root, "template/template.toml", "# new\n");
    history.commit("Paint").unwrap().unwrap();
    (bear, wolf)
}

#[test]
fn a_second_app_drawing_other_cards_of_the_version_keeps_the_files_the_first_draws() {
    let (dir, history) = new_set();
    let root = dir.path();
    let (bear, wolf) = two_drafts(root, &history);
    let first = Frozen::for_draft(root, &bear);
    let snap = first.root().to_path_buf();
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
    // Another app, which hasn't checked this snapshot yet, opens the wolf.
    snapshot::forget_verified(&snap);
    let second = Frozen::for_draft(root, &wolf);
    assert_eq!(second.root(), snap);
    assert_eq!(read(&snap, "card art/Wolf.png"), "old wolf");
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear", "the first app's draft still draws its bear");
}

#[test]
fn a_second_app_keeps_the_copy_of_a_held_file_the_first_draws() {
    let (dir, history) = new_set();
    let root = dir.path();
    let (bear, wolf) = two_drafts(root, &history);
    write(root, history::HELD, "card art/Bear.png\n");
    write(root, "card art/Bear.png", "theirs");
    let first = Frozen::for_draft(root, &bear);
    let snap = first.root().to_path_buf();
    assert_eq!(snap, root.join(snapshot::DIR).join(bear.deal.commit.as_deref().unwrap()));
    assert_eq!(read(&snap, "card art/Bear.png"), "theirs");
    snapshot::forget_verified(&snap);
    drop(Frozen::for_draft(root, &wolf));
    assert_eq!(read(&snap, "card art/Bear.png"), "theirs");
}

#[test]
fn a_second_app_keeps_another_apps_held_copy_after_the_set_changed() {
    let (dir, history) = new_set();
    let root = dir.path();
    let (bear, wolf) = two_drafts(root, &history);
    write(root, history::HELD, "card art/Bear.png\n");
    write(root, "card art/Bear.png", "theirs");
    let first = Frozen::for_draft(root, &bear);
    let snap = first.root().to_path_buf();
    assert_eq!(read(&snap, "card art/Bear.png"), "theirs");
    // The held file changes again before the first app looks again.
    write(root, "card art/Bear.png", "theirs again");
    snapshot::forget_verified(&snap);
    drop(Frozen::for_draft(root, &wolf));
    assert_eq!(read(&snap, "card art/Bear.png"), "theirs", "another app's held copy, until that app looks again");
}

#[test]
fn names_windows_refuses_are_left_out_there_and_kept_elsewhere() {
    let long = format!("card art/{}.png", "a".repeat(256));
    for path in ["card art/Bear.png", "card art/Bear 2.png", "template/frame.png", "card art/connie.png"] {
        assert!(snapshot::storable_on(path, true), "{path} on Windows");
        assert!(snapshot::storable_on(path, false), "{path}");
    }
    for path in [
        "card art/CON.png",
        "card art/aux.png",
        "card art/nul",
        "card art/com1.png",
        "card art/LPT9.jpg",
        "card art/Bear.",
        "card art/Bear ",
        "card art/What?.png",
        "card art/a:b.png",
        "card art/a*b.png",
        "card art/<b>.png",
        "card art/a\"b.png",
        "card art/a|b.png",
        "card art/tab\there.png",
        "CON/Bear.png",
    ] {
        assert!(!snapshot::storable_on(path, true), "{path:?} on Windows");
        assert!(snapshot::storable_on(path, false), "{path:?}");
    }
    assert!(!snapshot::storable_on(&long, true) && !snapshot::storable_on(&long, false), "too long anywhere");
}
