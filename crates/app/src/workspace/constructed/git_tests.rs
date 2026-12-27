//! Constructed on a computer without git, which is installed meanwhile.

use card::git_check::{StandIn, Version, write_git};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, TestAppContext};

use super::tests::{draw, library, settle, window};

#[gpui_kit::test]
fn constructed_says_git_is_missing_and_records_the_decks_once_it_is_there(cx: &mut TestAppContext) {
    let (dir, library) = library();
    let folder = library.new_collection(&["ALP".into()], None).unwrap().folder;
    let deck = library.collection_dir(&folder).join("decks/Burn.toml");
    // As a library from before collections had repositories, never recorded.
    std::fs::remove_dir_all(library.root().join(".mtg")).unwrap();
    std::fs::remove_dir_all(library.collection_dir(&folder).join(".mtg")).ok();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let _computer = StandIn::with_path(&bin);
    let (view, cx) = window(cx, &library);
    settle(cx);
    assert!(cx.debug_bounds("git-banner").is_some());
    std::fs::create_dir_all(deck.parent().unwrap()).unwrap();
    std::fs::write(&deck, "name = \"Burn\"\n").unwrap();
    assert!(library.commit(None).is_err());

    write_git(&bin, Version(2, 45, 1));
    let at = cx.update(|window, _| window.find("git-notice-check").bounds().center());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    draw(cx);
    assert!(cx.debug_bounds("git-banner").is_none());
    assert!(view.read_with(cx, |this, _| this.history.is_some()));
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    let history = library.collection_history(&folder).unwrap();
    let log = history.lock().unwrap().file_log("decks/Burn.toml", 0, 5).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].author, card::history::Author::You);
}
