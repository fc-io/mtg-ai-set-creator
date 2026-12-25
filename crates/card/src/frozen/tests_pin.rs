//! Pinning alongside the editor, sync and other apps that write the set.
use super::tests::{cards, deal, new_set, write};
use super::*;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn head(history: &History) -> String {
    history.log(0, 1).unwrap()[0].entry.id.clone()
}

#[test]
fn a_commit_waits_for_another_writers_index_lock() {
    let (dir, history) = new_set();
    let root = dir.path();
    let lock = root.join(".mtg/history.git/index.lock");
    for files in [true, false] {
        write(root, "card art/Bear.png", if files { "new bear" } else { "newer bear" });
        fs::write(&lock, "").unwrap();
        let held = lock.clone();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            fs::remove_file(held).unwrap();
        });
        let commit =
            if files { history.commit_files("Paint", &["card art/Bear.png".into()]) } else { history.commit("Paint") };
        other.join().unwrap();
        assert!(commit.unwrap().is_some());
    }
}

/// The set's lock, as an app that has the set open holds it.
fn open_elsewhere(root: &Path) -> crate::set_lock::SetLock {
    crate::set_lock::SetLock::acquire(root, &crate::set_lock::Holder::this_process("Other", "dev")).unwrap()
}

#[test]
fn a_set_another_app_has_open_is_pinned_as_recorded_with_its_changes_followed_live() {
    let (dir, history) = new_set();
    let root = dir.path();
    let before = head(&history);
    let lock = open_elsewhere(root);
    write(root, "card art/Bear.png", "unrecorded bear");
    let pin = pin(root, &cards(root, &["bear"]));
    assert_eq!(head(&history), before, "nothing committed in a set another app has open");
    assert_eq!(pin.commit(), Some(before));
    assert_eq!(pin.live(), ["card art/Bear.png"]);
    drop(lock);
    // Drawn with that file as it is: nothing else changed, no snapshot.
    // Dealt as the bear's (a deal of the bear would record its art).
    let mut d = deal(root, &["wolf"]);
    d.deal.cards = cards(root, &["bear"]);
    d.deal.copies = vec!["bear".into(); d.deal.copies.len()];
    d.deal.commit = pin.commit();
    d.deal.live = pin.live();
    crate::draft::store::save(root, &d).unwrap();
    assert_eq!(crate::draft::store::read(root, &d.id).unwrap().deal.live, ["card art/Bear.png"]);
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root);
    assert_eq!(frozen.unpinned_reason(), None);
    // Recorded later, then painted again: still followed live.
    history.commit("Paint").unwrap().unwrap();
    write(root, "template/template.toml", "# new\n");
    history.commit("Edit template/template.toml").unwrap().unwrap();
    write(root, "card art/Bear.png", "repainted bear");
    let frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(fs::read_to_string(frozen.root().join("template/template.toml")).unwrap(), "# old\n");
    assert_eq!(fs::read_to_string(frozen.root().join("card art/Bear.png")).unwrap(), "repainted bear");
}

#[test]
fn a_set_an_editor_of_this_app_has_open_is_recorded_through_its_history() {
    let (dir, history) = new_set();
    let root = dir.path();
    let before = head(&history);
    let editor = Arc::new(Mutex::new(History::open(root).unwrap()));
    history::share(&editor);
    let _lock = open_elsewhere(root);
    write(root, "card art/Bear.png", "new bear");
    let busy = editor.lock().unwrap();
    let (root_path, bear) = (root.to_path_buf(), cards(root, &["bear"]));
    let pinning = std::thread::spawn(move || pin(&root_path, &bear));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(head(&history), before, "waits for the editor's own commit to finish");
    drop(busy);
    let pin = pinning.join().unwrap();
    assert_ne!(head(&history), before);
    assert_eq!(pin.commit(), Some(head(&history)));
    assert!(pin.live().is_empty());
    assert_eq!(history.file_at(&head(&history), "card art/Bear.png").unwrap().unwrap(), b"new bear");
}
