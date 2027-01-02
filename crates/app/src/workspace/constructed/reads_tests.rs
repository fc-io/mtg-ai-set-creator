//! Sets that come in one after another (an import): each is in `sets.toml`
//! at once, the library is read again in the background, at most every two
//! seconds, and the import never waits for it.
use std::fs;

use card::play::Library;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::{TabItem, Workspace};
use super::reads::GAP;
use super::tests::{library, settle, window};
use crate::constructed_view::DecksOverview;
use crate::magic_set::jobs::{Added, jobs};

/// A set of one card made beside the library, not known to it yet: how it
/// comes from Scryfall.
fn made(dir: &std::path::Path, code: &str) -> Added {
    let (name, scryfall) = (format!("Set {code}"), code.to_lowercase());
    let root = dir.join("sets").join(&name);
    fs::create_dir_all(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n[scryfall]\nset = '{scryfall}'\n"))
        .unwrap();
    fs::write(root.join("card/elf.toml"), "name = 'Elf'\nmana_cost = '{G}'\ntype_line = 'Creature — Elf'\n").unwrap();
    let root = card::platform::canonical_or_same(&root);
    Added { root, name, code: code.into(), scryfall, update: false, notes: Vec::new() }
}

/// Constructed in a window that hears of the sets that come.
fn listening<'a>(cx: &'a mut TestAppContext, library: &Library) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = window(cx, library);
    view.update_in(cx, |this, window, cx| this.download_magic_sets(Vec::new(), window, cx));
    (view, cx)
}

fn comes(added: Added, cx: &mut VisualTestContext) {
    let queue = cx.update(|_, cx| jobs(cx));
    queue.update(cx, |_, cx| cx.emit(added));
}

fn reads(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.constructed.as_ref().unwrap().reads.done)
}

fn known(view: &Entity<Workspace>, code: &str, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.constructed.as_ref().unwrap().sets.get(code).is_some())
}

fn decks_tab(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<DecksOverview> {
    view.read_with(cx, |this, _| {
        this.all_items().find_map(|item| if let TabItem::Decks(view) = item { Some(view.clone()) } else { None })
    })
    .expect("the Decks tab is open")
}

#[gpui_kit::test]
fn a_set_that_comes_is_registered_at_once_and_read_in_the_background(cx: &mut TestAppContext) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = listening(cx, &library);
    let before = reads(&view, cx);
    comes(made(dir.path(), "ICE"), cx);
    // The import is told at once, with the set in `sets.toml`; nothing was
    // read on the way.
    assert!(library.sets().0.get("ICE").is_some(), "registered");
    assert_eq!(reads(&view, cx), before, "the import doesn't wait for a read of the library");
    assert!(!known(&view, "ICE", cx));
    settle(cx);
    assert_eq!(reads(&view, cx), before + 1);
    assert!(known(&view, "ICE", cx), "the workspace has it once read");
}

#[gpui_kit::test]
fn sets_that_come_in_a_row_are_read_at_most_every_two_seconds_and_once_after(cx: &mut TestAppContext) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = listening(cx, &library);
    let before = reads(&view, cx);
    comes(made(dir.path(), "ONE"), cx);
    settle(cx);
    assert_eq!(reads(&view, cx), before + 1, "the first, after a quiet while, at once");
    for code in ["TWO", "THR", "FOU"] {
        comes(made(dir.path(), code), cx);
        settle(cx);
    }
    assert_eq!(reads(&view, cx), before + 1, "the rest wait for their turn");
    assert!(view.read_with(cx, |this, _| this.constructed.as_ref().unwrap().reads.busy()));
    cx.executor().advance_clock(GAP);
    settle(cx);
    assert_eq!(reads(&view, cx), before + 2, "one read for the three");
    for code in ["ONE", "TWO", "THR", "FOU"] {
        assert!(known(&view, code, cx), "{code}");
    }
    assert!(!view.read_with(cx, |this, _| this.constructed.as_ref().unwrap().reads.busy()));
    // A change made here reads at once, whatever waits.
    comes(made(dir.path(), "FIV"), cx);
    view.update(cx, |this, cx| this.library_edited(cx));
    assert!(known(&view, "FIV", cx));
    cx.executor().advance_clock(GAP);
    settle(cx);
    assert!(known(&view, "FIV", cx), "an older read in the background doesn't undo a newer one");
}

#[gpui_kit::test]
fn a_decks_tab_reads_its_decks_again_only_for_a_set_they_name(cx: &mut TestAppContext) {
    let (dir, library) = library();
    let folder = library.new_collection(&["ALP".into(), "ICE".into(), "DSK".into()], Some("Mine")).unwrap().folder;
    let deck = card::decks::DeckFile::parse("name = 'Elves'\nmain = ['4 ICE:elf', '2 ALP:bear']").unwrap();
    library.new_deck_from(&folder, "Elves", &deck).unwrap();
    let (view, cx) = listening(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_decks_overview(&folder, window, cx));
    settle(cx);
    let tab = decks_tab(&view, cx);
    let before = tab.read_with(cx, |tab, _| tab.reloads);
    // A set of the format no deck names: the decks are as they were.
    comes(made(dir.path(), "DSK"), cx);
    settle(cx);
    assert!(known(&view, "DSK", cx));
    assert_eq!(tab.read_with(cx, |tab, _| tab.reloads), before);
    // One a deck names: it has its cards now.
    cx.executor().advance_clock(GAP);
    comes(made(dir.path(), "ICE"), cx);
    cx.executor().advance_clock(GAP);
    settle(cx);
    assert!(known(&view, "ICE", cx));
    assert_eq!(tab.read_with(cx, |tab, _| tab.reloads), before + 1);
}
