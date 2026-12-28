//! Decks and folders moved and copied in Constructed's sidebar, with the
//! mouse and the keys as a person uses them: a drag that copies while the key
//! is held, Move to ▸ and Copy to ▸, `⌘C` and `⌘V`, the question before a
//! shared collection loses a deck, and the status bar's Undo and sets.

use card::play::{Library, deck_rel};
use card::reviews::{self, Author, Kind};
use gpui_kit::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, TestAppContext, VisualTestContext, px,
};

use super::super::Workspace;
use super::folder_tests::{drag_row, expand, keys, notice, right_click, row};
use super::sync_tests::{share, sign_in, sync_now};
use super::tests::{active, click, draw, library, preview, rows, search, settle, window};

/// Alpha's collection ALP with Burn (a bolt) and Aggro/Rush, and Both of
/// Alpha's and Beta's sets with a deck of Beta's, Owls.
pub(super) fn two() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    for (collection, folder, name, card) in [
        ("ALP", "", "Burn", "4 ALP:bolt"),
        ("ALP", "Aggro", "Rush", "4 ALP:bear"),
        ("Both", "", "Owls", "4 BET:owl"),
        ("Both", "Old", "Tired", "1 ALP:bear"),
    ] {
        let deck = card::decks::DeckFile { main: vec![card.into()], ..Default::default() };
        library.new_deck_from_in(collection, folder, name, &deck).unwrap();
    }
    (dir, library)
}

pub(super) fn comment(library: &Library, key: &str, text: &str) {
    let author = Author { login: Some("anna".into()), name: None };
    let path = library.root().join(deck_rel(key));
    reviews::write(library.root(), &path, &author, text, 1_796_558_400, Kind::Comment).unwrap();
    library.commit(None).unwrap();
}

/// The key that makes a drag copy.
fn copying() -> Modifiers {
    if cfg!(target_os = "macos") { Modifiers::alt() } else { Modifiers::control() }
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

/// Drags the row of `from` to that of `to`; the key pressed and let go of
/// midway, and held at the end for `copy`.
fn drag_with_key(view: &Entity<Workspace>, from: &str, to: &str, copy: bool, cx: &mut VisualTestContext) {
    let (from, to) = (row(view, from, cx), row(view, to, cx));
    let (none, button) = (Modifiers::default(), MouseButton::Left);
    cx.simulate_event(MouseDownEvent { button, position: from, modifiers: none, click_count: 1, first_mouse: false });
    let over = |x: f32, modifiers: Modifiers, cx: &mut VisualTestContext| {
        let position = gpui_kit::point(to.x + px(x), to.y);
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers });
    };
    over(-3., none, cx);
    over(-2., none, cx);
    assert!(!shows(cx, "drag-copies"), "a drag moves");
    // The pointer still: the + comes and goes with the key.
    cx.simulate_modifiers_change(copying());
    assert!(shows(cx, "drag-copies"));
    cx.simulate_modifiers_change(none);
    assert!(!shows(cx, "drag-copies"));
    let held = if copy { copying() } else { none };
    cx.simulate_modifiers_change(held);
    over(0., held, cx);
    assert_eq!(shows(cx, "drag-copies"), copy);
    cx.simulate_event(MouseUpEvent { button, position: to, modifiers: held, click_count: 1 });
    cx.simulate_modifiers_change(none);
    settle(cx);
    assert!(!shows(cx, "drag-copies"));
}

/// Chooses `path` (labels) in the right-click menu of the row of `file`, with
/// the arrows and Enter.
fn choose_in(view: &Entity<Workspace>, file: &str, steps: &[(usize, bool)], cx: &mut VisualTestContext) {
    right_click(view, file, cx);
    for (downs, opens) in steps {
        for _ in 0..*downs {
            cx.simulate_keystrokes("down");
        }
        cx.simulate_keystrokes(if *opens { "right" } else { "enter" });
        draw(cx);
    }
    settle(cx);
}

#[gpui_kit::test]
fn a_drag_copies_while_the_key_is_held(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Burn", window, cx));
    settle(cx);
    drag_with_key(&view, "ALP/decks/Burn.toml", "Both", true, cx);
    assert_eq!(keys(&library), ["ALP/Aggro/Rush", "ALP/Burn", "Both/Old/Tired", "Both/Burn", "Both/Owls"]);
    assert_eq!(notice(&view, cx), "Copied Burn to Both");
    assert_eq!(active(&view, cx), "ALP/decks/Burn.toml", "the tab stays on the deck");
    // Again: a number, in the sidebar too.
    drag_with_key(&view, "ALP/decks/Burn.toml", "Both/decks/Owls.toml", true, cx);
    assert_eq!(notice(&view, cx), "Copied Burn to Both as Burn 2");
    assert_eq!(view.read_with(cx, |this, _| this.deck_name("Both/Burn 2")), "Burn 2");
    // In its own folder too; without the key a drag there does nothing.
    drag_with_key(&view, "ALP/decks/Burn.toml", "ALP/decks", true, cx);
    assert!(library.deck("ALP/Burn 2").is_ok());
    drag_with_key(&view, "ALP/decks/Burn.toml", "ALP/decks", false, cx);
    assert!(library.deck("ALP/Burn").is_ok() && library.deck("ALP/Burn 3").is_err());
    // Let go of the key before the drop: it moves, its tab too, and gets a
    // number where its name is taken.
    drag_with_key(&view, "ALP/decks/Burn.toml", "Both/decks", false, cx);
    assert_eq!(active(&view, cx), "Both/decks/Burn 3.toml");
    assert_eq!(notice(&view, cx), "Moved Burn to Both as Burn 3");
    assert!(library.deck("ALP/Burn").is_err());
    // Its preview has the new name: what it saves next keeps it.
    preview(&view, "Both/Burn 3", cx).update(cx, |deck, cx| {
        deck.add_card("ALP:bear", card::decks::Part::Main, cx).unwrap();
        deck.save_now(cx);
    });
    let saved = library.deck("Both/Burn 3").unwrap();
    assert_eq!((saved.name.as_str(), saved.main.len()), ("Burn 3", 2));
    // A folder, with the key.
    drag_with_key(&view, "ALP/decks/Aggro", "Both/decks/Old", true, cx);
    assert!(library.deck("Both/Old/Aggro/Rush").is_ok() && library.deck("ALP/Aggro/Rush").is_ok());
    // Esc lets go.
    let before = keys(&library);
    let (from, to) = (row(&view, "ALP/decks/Aggro", cx), row(&view, "Both", cx));
    let (modifiers, button) = (Modifiers::default(), MouseButton::Left);
    cx.simulate_event(MouseDownEvent { button, position: from, modifiers, click_count: 1, first_mouse: false });
    for x in [1., 2.] {
        let position = gpui_kit::point(to.x + px(x), to.y);
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers });
    }
    cx.simulate_keystrokes("escape");
    cx.simulate_event(MouseUpEvent { button, position: to, modifiers, click_count: 1 });
    settle(cx);
    assert_eq!(keys(&library), before);
}

#[gpui_kit::test]
fn the_menus_move_and_copy_to_any_folder(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = window(cx, &library);
    // Burn ▸ Copy to ▸ Both ▸ Old, by the arrows. The menu: Open, Play This
    // Deck, Duplicate…, Rename…, Copy Deck List, Export…, Move to, Copy to.
    choose_in(&view, "ALP/decks/Burn.toml", &[(8, true), (1, true), (1, false)], cx);
    assert!(library.deck("Both/Old/Burn").is_ok(), "{:?} {}", keys(&library), notice(&view, cx));
    assert_eq!(notice(&view, cx), "Copied Burn to Old in Both");
    // Aggro ▸ Move to ▸ Both ▸ decks. The menu: four to make things, then
    // Rename…, Move to.
    choose_in(&view, "ALP/decks/Aggro", &[(6, true), (1, true), (0, false)], cx);
    assert!(library.deck("Both/Aggro/Rush").is_ok(), "{:?} {}", keys(&library), notice(&view, cx));
    assert!(library.deck_folders().iter().all(|folder| folder != "ALP/Aggro"));
}

#[gpui_kit::test]
fn copy_and_paste_on_the_rows_copy_decks_and_folders(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = window(cx, &library);
    expand(&view, &library, &["Aggro"], cx);
    let press = |file: &str, key: &str, cx: &mut VisualTestContext| {
        let point = row(&view, file, cx);
        cx.simulate_click(point, Modifiers::default());
        draw(cx);
        cx.simulate_keystrokes(key);
        settle(cx);
    };
    press("ALP/decks/Burn.toml", "secondary-c", cx);
    assert!(notice(&view, cx).starts_with("Copied Burn: "), "{}", notice(&view, cx));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("Burn"));
    press("Both/decks/Owls.toml", "secondary-v", cx);
    assert!(library.deck("Both/Burn").is_ok(), "into the selected deck's folder");
    // The copy is selected: again, beside it.
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert!(library.deck("Both/Burn 2").is_ok());
    // A folder, into another (the click closes it).
    press("ALP/decks/Aggro", "secondary-c", cx);
    press("Both/decks/Old", "secondary-v", cx);
    assert!(library.deck("Both/Old/Aggro/Rush").is_ok(), "{}", notice(&view, cx));
    // Not a file of a collection, nor what is gone by now.
    press("ALP/format.toml", "secondary-c", cx);
    assert!(notice(&view, cx).contains("Only decks and their folders"), "{}", notice(&view, cx));
    library.archive_folder("ALP/Aggro").unwrap();
    let before = keys(&library);
    press("Both/decks/Owls.toml", "secondary-v", cx);
    assert!(notice(&view, cx).contains("isn't there any more"), "{}", notice(&view, cx));
    // The search box keeps its own.
    search(&view, "owls", cx);
    click(cx, "tree-search".to_owned());
    cx.simulate_keystrokes("secondary-a secondary-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("owls"));
    cx.simulate_keystrokes("right secondary-v");
    settle(cx);
    assert_eq!(view.read_with(cx, |this, cx| this.filter.read(cx).value().to_string()), "owlsowls");
    assert_eq!(keys(&library), before);
    // Words copied elsewhere aren't a deck.
    search(&view, "", cx);
    press("Both/decks/Owls.toml", "secondary-v", cx);
    assert!(notice(&view, cx).starts_with("Copy a deck"), "{}", notice(&view, cx));
    assert_eq!(keys(&library), before);
}

#[gpui_kit::test]
fn the_status_bar_offers_undo_and_the_sets_a_deck_needs(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = window(cx, &library);
    comment(&library, "Both/Owls", "Hoot?");
    let format = |library: &Library, name: &str| {
        library.collections().0.list.into_iter().find(|c| c.folder == name).map(|c| c.format.sets)
    };
    view.update_in(cx, |this, window, cx| this.open_deck("Both/Owls", window, cx));
    settle(cx);
    drag_row(&view, "Both/decks/Owls.toml", "ALP", cx);
    assert_eq!(active(&view, cx), "ALP/decks/Owls.toml");
    let count = view.read_with(cx, |this, cx| this.active_card_tab().unwrap().read(cx).history_state().count);
    assert_eq!(count, Some(2), "made, moved");
    assert_eq!(library.deck("ALP/Owls").unwrap().main, ["4 BET:owl"], "every card is kept");
    let illegal = preview(&view, "ALP/Owls", cx).read_with(cx, |deck, _| deck.facts().unwrap().illegal);
    assert!(illegal[0].message.contains("BET isn't one of its format's sets"), "{illegal:?}");
    // Add BET to ALP: named after its sets, it is ALP + BET from then on.
    click(cx, "transfer-add-sets".to_owned());
    settle(cx);
    assert_eq!(format(&library, "ALP + BET"), Some(vec!["ALP".into(), "BET".into()]));
    assert_eq!(active(&view, cx), "ALP + BET/decks/Owls.toml");
    assert_eq!(notice(&view, cx), "Added BET to the sets of ALP + BET");
    assert!(!shows(cx, "transfer-add-sets"));
    // Undo: the deck, its comment and the sets are as they were.
    click(cx, "transfer-undo".to_owned());
    settle(cx);
    assert_eq!(notice(&view, cx), "Moved Owls back to Both");
    assert_eq!(active(&view, cx), "Both/decks/Owls.toml");
    assert_eq!(library.deck_thread("Both/Owls").len(), 1);
    assert_eq!(format(&library, "ALP"), Some(vec!["ALP".into()]));
    assert!(!shows(cx, "transfer-undo"), "once");
    // From the Decks menu, when something else was said since; a copy goes
    // to the archive.
    drag_with_key(&view, "ALP/decks/Burn.toml", "Both", true, cx);
    view.update(cx, |this, cx| {
        this.notice = Some("Something else".into());
        cx.notify();
    });
    assert!(!shows(cx, "transfer-undo"));
    assert!(view.read_with(cx, |this, cx| this.menu_state(cx).scope.transferred));
    cx.dispatch_action(super::UndoTransfer);
    settle(cx);
    assert!(library.deck("Both/Burn").is_err() && library.deck("ALP/Burn").is_ok());
    assert_eq!(library.deleted_decks().len(), 1);
    assert!(!view.read_with(cx, |this, cx| this.menu_state(cx).scope.transferred));
    cx.dispatch_action(super::UndoTransfer);
    assert_eq!(notice(&view, cx), "There is no move or copy to undo.");
    // Within a collection too, back to its folder.
    drag_row(&view, "ALP/decks/Burn.toml", "ALP/decks/Aggro", cx);
    click(cx, "transfer-undo".to_owned());
    settle(cx);
    assert!(library.deck("ALP/Burn").is_ok() && library.pending().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_shared_collection_asks_before_it_loses_a_deck(cx: &mut TestAppContext) {
    let (dir, library) = two();
    let (view, cx) = window(cx, &library);
    sign_in(cx);
    comment(&library, "ALP/Burn", "Too slow?");
    comment(&library, "ALP/Burn", "No.");
    share(&view, "Both", dir.path(), cx);
    let asked =
        |view: &Entity<Workspace>, cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.leaving_words());
    // In: no question, and what others will see.
    drag_row(&view, "ALP/decks/Burn.toml", "Both", cx);
    assert_eq!(asked(&view, cx), None);
    assert_eq!(
        notice(&view, cx),
        "Moved Burn to Both. Everyone in Both will see it after the next sync, with its 2 review comments"
    );
    assert_eq!(library.deck_thread("Both/Burn").len(), 2);
    drag_with_key(&view, "ALP/decks/Aggro", "Both", true, cx);
    assert_eq!(notice(&view, cx), "Copied Aggro/ to Both. Everyone in Both will see it after the next sync");
    // Within it: no question.
    drag_row(&view, "Both/decks/Burn.toml", "Both/decks/Old", cx);
    assert!(asked(&view, cx).is_none() && library.deck("Both/Old/Burn").is_ok());
    // Out: asked first, in the app's own dialog.
    let ask = |answer: &dyn Fn(&mut VisualTestContext), cx: &mut VisualTestContext| {
        drag_row(&view, "Both/decks/Owls.toml", "ALP", cx);
        let [title, what, instead] = asked(&view, cx).expect("asked");
        assert_eq!(title, "Others will lose this deck");
        assert_eq!(
            what,
            "Both is shared. If you move Owls to ALP, everyone in Both loses the deck at the next sync. Its versions \
             until now stay in Both's history."
        );
        assert_eq!(instead, "If you copy instead, Both keeps the deck too.");
        assert!(library.deck("Both/Owls").is_ok() && library.deck("ALP/Owls").is_err(), "nothing before the answer");
        answer(cx);
        settle(cx);
        assert_eq!(asked(&view, cx), None);
        ["Both/Owls", "ALP/Owls"].map(|key| library.deck(key).is_ok())
    };
    let button = |id: &'static str| move |cx: &mut VisualTestContext| click(cx, id.to_owned());
    let key = |key: &'static str| move |cx: &mut VisualTestContext| cx.simulate_keystrokes(key);
    assert_eq!(ask(&button("leaving-cancel"), cx), [true, false]);
    assert_eq!(ask(&key("escape"), cx), [true, false]);
    // Enter never takes it from the others.
    for copies in [&key("enter") as &dyn Fn(&mut VisualTestContext), &button("leaving-copy")] {
        assert_eq!(ask(copies, cx), [true, true]);
        library.delete_deck("ALP/Owls").unwrap();
    }
    assert_eq!(ask(&button("leaving-move"), cx), [false, true]);
    // What it said of the versions.
    let log = super::super::sync_run::tests::git(
        &library.collection_dir("Both"),
        &["log", "--format=%s", "--", "decks/Owls.toml"],
    );
    assert!(log.contains("Create deck Owls"), "{log}");
    // A copy out needs no question; a folder's says how many go.
    drag_with_key(&view, "Both/decks/Old", "ALP", true, cx);
    assert!(asked(&view, cx).is_none() && library.deck("ALP/Old/Burn").is_ok());
    drag_row(&view, "Both/decks/Old", "ALP", cx);
    assert_eq!(asked(&view, cx).unwrap()[0], "Others will lose these 2 decks");
    click(cx, "leaving-move".to_owned());
    settle(cx);
    assert!(library.deck("ALP/Old 2/Burn").is_ok() && library.deck_thread("ALP/Old 2/Burn").len() == 2);
    // Taken back: a new step in the shared one, nothing rewritten.
    sync_now(&view, "Both", cx);
    let head = super::super::sync_run::tests::git(&library.collection_dir("Both"), &["rev-parse", "HEAD"]);
    view.update_in(cx, |this, window, cx| this.undo_transfer(window, cx));
    settle(cx);
    assert!(library.deck("Both/Old/Burn").is_ok() && library.deck_thread("Both/Old/Burn").len() == 2);
    super::super::sync_run::tests::git(
        &library.collection_dir("Both"),
        &["merge-base", "--is-ancestor", head.trim(), "HEAD"],
    );
    sync_now(&view, "Both", cx);
    assert!(rows(&view, cx).iter().any(|row| row == "Both/decks/Old"));
}
