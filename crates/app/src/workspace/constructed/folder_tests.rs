//! Folders of a collection's decks in the sidebar, with the mouse as a person
//! uses it: made, renamed, a deck made in one, decks and folders dragged
//! between them, a card dragged onto a deck in a closed one, archived and
//! restored; and two decks of one name in two folders, everywhere.
use std::path::PathBuf;
use std::time::Duration;

use card::decks::Part;
use card::play::Library;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext,
};

use super::super::Workspace;
use super::tests::{active, at, click, drag, draw, library, open, overview, preview, rows, search, settle, window};

/// Alpha's collection with decks in folders: Aggro (Burn, and Red with a Burn
/// of its own), Control (Wall) and Burn beside them.
fn nested() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    for (folder, name) in [("", "Burn"), ("Aggro", "Burn"), ("Aggro/Red", "Sligh"), ("Control", "Wall")] {
        library.new_deck_in("ALP", folder, name).unwrap();
    }
    (dir, library)
}

/// A point on the tree row of `file` (under `collections/`).
pub(super) fn row(view: &Entity<Workspace>, file: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    assert!(rows(view, cx).iter().any(|row| row == file), "no row {file}");
    at(cx, format!("library-row {file}"))
}

/// A left click on the row of `file`.
fn click_row(view: &Entity<Workspace>, file: &str, cx: &mut VisualTestContext) {
    let point = row(view, file, cx);
    cx.simulate_click(point, Modifiers::default());
    draw(cx);
}

/// The right-click menu of the row of `file`.
pub(super) fn right_click(view: &Entity<Workspace>, file: &str, cx: &mut VisualTestContext) {
    let position = row(view, file, cx);
    let (button, modifiers) = (MouseButton::Right, Modifiers::default());
    cx.simulate_event(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
    cx.simulate_event(MouseUpEvent { button, position, modifiers, click_count: 1 });
    draw(cx);
}

/// Item `item` of the right-click menu of the row of `file`.
fn choose(view: &Entity<Workspace>, file: &str, item: usize, cx: &mut VisualTestContext) {
    right_click(view, file, cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

/// A folder's menu: New Deck…, Paste Deck List…, Import Deck…, New Folder…,
/// a line, Rename…, Move to ▸, Copy to ▸, Move to Archive.
const NEW_FOLDER: usize = 3;
const RENAME: usize = 5;
const ARCHIVE: usize = 8;

pub(super) fn drag_row(view: &Entity<Workspace>, from: &str, to: &str, cx: &mut VisualTestContext) {
    let (from, to) = (row(view, from, cx), row(view, to, cx));
    drag(cx, from, to);
    settle(cx);
}

pub(super) fn notice(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, _| this.notice.as_ref().map(ToString::to_string).unwrap_or_default())
}

pub(super) fn keys(library: &Library) -> Vec<String> {
    library.all_deck_keys().into_iter().map(|(_, key)| key).collect()
}

/// Opens the folders `dirs` of Alpha's decks.
pub(super) fn expand(view: &Entity<Workspace>, library: &Library, dirs: &[&str], cx: &mut VisualTestContext) {
    let decks = library.collection_dir("ALP").join("decks");
    view.update(cx, |this, cx| {
        this.expanded.extend(dirs.iter().map(|dir| decks.join(dir)));
        this.refresh_entries_from(cx);
        cx.notify();
    });
    settle(cx);
}

#[gpui_kit::test]
fn a_folder_is_made_named_and_gets_a_deck_with_the_mouse(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = window(cx, &library);
    // Right-click decks ▸ New Folder…: its name to type, as in a set.
    choose(&view, "ALP/decks", NEW_FOLDER, cx);
    at(cx, "tree-rename-field".to_owned());
    cx.simulate_input("Aggro");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(library.deck_folders(), ["ALP/Aggro"]);
    assert!(rows(&view, cx).contains(&"ALP/decks/Aggro".to_owned()), "shown though empty");
    // The folder's + ▸ New Folder…, then ▸ New Deck… in it.
    click(cx, "decks-plus ALP/Aggro".to_owned());
    cx.update(|window, cx| window.within("popup-menu").click(NEW_FOLDER, cx));
    draw(cx);
    cx.simulate_input("Red");
    cx.simulate_keystrokes("enter");
    settle(cx);
    click(cx, "decks-plus ALP/Aggro/Red".to_owned());
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(cx);
    cx.simulate_input("Burn");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(keys(&library), ["ALP/Aggro/Red/Burn"]);
    assert_eq!(active(&view, cx), "ALP/decks/Aggro/Red/Burn.toml");
    at(cx, "deck-row ALP/Aggro/Red/Burn".to_owned());
    // Rename… in place: a name that can't be used says why; the deck's
    // tab follows the folder.
    choose(&view, "ALP/decks/Aggro", RENAME, cx);
    cx.simulate_input("con");
    draw(cx);
    let error = view.read_with(cx, |this, _| this.renaming.as_ref().unwrap().error.clone());
    assert!(error.is_some_and(|error| error.contains("isn't a folder name")));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" });
    cx.simulate_input("Fast");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(keys(&library), ["ALP/Fast/Red/Burn"]);
    assert_eq!(active(&view, cx), "ALP/decks/Fast/Red/Burn.toml");
    assert_eq!(
        preview(&view, "ALP/Fast/Red/Burn", cx).read_with(cx, |p, _| p.key().map(str::to_owned)).unwrap(),
        "ALP/Fast/Red/Burn"
    );
    // A click closes a folder; a later window has it as it was left.
    click_row(&view, "ALP/decks/Fast", cx);
    assert!(!rows(&view, cx).contains(&"ALP/decks/Fast/Red".to_owned()));
    let mut again = cx.clone();
    let (later, cx) = open(&mut again, &library);
    let shown = rows(&later, cx);
    assert!(shown.contains(&"ALP/decks/Fast".to_owned()), "{shown:?}");
    assert_eq!(active(&later, cx), "ALP/decks/Fast/Red/Burn.toml", "its tab comes back");
}

#[gpui_kit::test]
fn decks_and_folders_drag_between_folders_and_collections(cx: &mut TestAppContext) {
    let (_dir, library) = nested();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    expand(&view, &library, &["Aggro", "Aggro/Red", "Control"], cx);
    // Folders first, by name, then the decks, as the editor's.
    assert_eq!(
        rows(&view, cx)[4..12],
        [
            "ALP/decks",
            "ALP/decks/Aggro",
            "ALP/decks/Aggro/Red",
            "ALP/decks/Aggro/Red/Sligh.toml",
            "ALP/decks/Aggro/Burn.toml",
            "ALP/decks/Control",
            "ALP/decks/Control/Wall.toml",
            "ALP/decks/Burn.toml",
        ]
    );
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Aggro/Red/Sligh", window, cx));
    settle(cx);
    let sligh = preview(&view, "ALP/Aggro/Red/Sligh", cx);
    sligh.update(cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    // A deck onto a folder: its tab follows, the edit just made is saved.
    drag_row(&view, "ALP/decks/Aggro/Red/Sligh.toml", "ALP/decks/Control", cx);
    assert_eq!(active(&view, cx), "ALP/decks/Control/Sligh.toml");
    assert_eq!(library.deck("ALP/Control/Sligh").unwrap().count_of(Part::Main, "ALP:bolt"), 1);
    assert_eq!(notice(&view, cx), "Moved Sligh to Control in ALP");
    // Onto a taken name: refused, neither changed.
    drag_row(&view, "ALP/decks/Burn.toml", "ALP/decks/Aggro/Burn.toml", cx);
    assert!(notice(&view, cx).contains("already has a Burn.toml"), "{}", notice(&view, cx));
    assert!(library.deck("ALP/Burn").is_ok() && library.deck("ALP/Aggro/Burn").is_ok());
    // A folder into a folder, with the empty one in it; not into itself.
    drag_row(&view, "ALP/decks/Aggro", "ALP/decks/Aggro/Red", cx);
    assert!(notice(&view, cx).contains("into itself"));
    drag_row(&view, "ALP/decks/Control", "ALP/decks/Aggro", cx);
    assert_eq!(active(&view, cx), "ALP/decks/Aggro/Control/Sligh.toml");
    assert_eq!(library.deck_folders(), ["ALP/Aggro", "ALP/Aggro/Control", "ALP/Aggro/Red"]);
    // Out onto decks itself, and to another collection: onto its row.
    drag_row(&view, "ALP/decks/Aggro/Control", "ALP/decks", cx);
    assert!(library.deck("ALP/Control/Sligh").is_ok());
    drag_row(&view, "ALP/decks/Control", "Both", cx);
    assert_eq!(active(&view, cx), "Both/decks/Control/Sligh.toml");
    drag_row(&view, "ALP/decks/Aggro/Burn.toml", "Both/decks/Control", cx);
    assert_eq!(keys(&library), ["ALP/Burn", "Both/Control/Burn", "Both/Control/Sligh", "Both/Control/Wall"]);
    // Its versions came along.
    settle(cx);
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    view.update(cx, |this, cx| this.sync_history(cx));
    settle(cx);
    let log = library.collection_history("Both").unwrap().lock().unwrap().clone();
    let read = log.file_versions(&mut Default::default(), &[("decks/Control/Sligh.toml".to_owned(), 20)]);
    assert!(read[0].log.iter().any(|entry| entry.message == "Create deck Sligh"), "{:?}", read[0].log);
    assert!(tab.read_with(cx, |tab, _| tab.parse_error().is_none()));
}

#[gpui_kit::test]
fn a_card_drags_onto_a_deck_in_a_closed_folder(cx: &mut TestAppContext) {
    let (_dir, library) = nested();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let none = Modifiers::default();
    let from = at(cx, "format-card ALP:bolt".to_owned());
    let to = row(&view, "ALP/decks/Aggro", cx);
    let button = MouseButton::Left;
    cx.simulate_event(MouseDownEvent { button, position: from, modifiers: none, click_count: 1, first_mouse: false });
    let over = |position: Point<Pixels>, cx: &mut VisualTestContext| {
        for nudge in [0., 1.] {
            let position = Point { x: position.x + gpui_kit::px(nudge), y: position.y };
            cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: none });
        }
        draw(cx);
    };
    over(Point { x: from.x + gpui_kit::px(20.), y: from.y }, cx);
    // Over the closed folder, and the one in it: each opens after a moment.
    over(to, cx);
    assert!(!rows(&view, cx).contains(&"ALP/decks/Aggro/Red".to_owned()), "not at once");
    cx.executor().advance_clock(Duration::from_millis(700));
    draw(cx);
    let red = row(&view, "ALP/decks/Aggro/Red", cx);
    over(red, cx);
    cx.executor().advance_clock(Duration::from_millis(700));
    draw(cx);
    let position = at(cx, "deck-row ALP/Aggro/Red/Sligh".to_owned());
    over(position, cx);
    cx.simulate_event(MouseUpEvent { button, position, modifiers: none, click_count: 1 });
    settle(cx);
    assert_eq!(library.deck("ALP/Aggro/Red/Sligh").unwrap().count_of(Part::Main, "ALP:bolt"), 1);
    assert!(notice(&view, cx).contains("Sligh"));
}

#[gpui_kit::test]
fn a_folder_goes_to_the_archive_and_comes_back(cx: &mut TestAppContext) {
    let (_dir, library) = nested();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Aggro/Burn", window, cx));
    settle(cx);
    choose(&view, "ALP/decks/Aggro", ARCHIVE, cx);
    assert!(cx.has_pending_prompt(), "asked first, as a set does");
    cx.simulate_prompt_answer("Move to Archive");
    settle(cx);
    assert_eq!(keys(&library), ["ALP/Control/Wall", "ALP/Burn"]);
    let shown = rows(&view, cx);
    assert!(!shown.iter().any(|row| row.contains("Aggro")), "{shown:?}");
    view.read_with(cx, |this, _| {
        assert_eq!((this.archive_count, this.library_counts().as_str()), (1, "1 collection · 2 decks"));
        assert!(this.open_deck_view("ALP/Aggro/Burn").is_none(), "its tab closed");
    });
    let entry = library.deleted_decks().remove(0);
    assert_eq!(entry.card.as_deref(), Some("Aggro (2 decks)"));
    // Restore, in the Archive tab.
    click(cx, "tree-archive".to_owned());
    click(cx, format!("restore {}", entry.id));
    settle(cx);
    assert_eq!(keys(&library), ["ALP/Aggro/Red/Sligh", "ALP/Aggro/Burn", "ALP/Control/Wall", "ALP/Burn"]);
    assert!(rows(&view, cx).contains(&"ALP/decks/Aggro/Burn.toml".to_owned()), "shown where it was");
    // A deck in a folder, from its menu; and an empty folder, unasked.
    view.update_in(cx, |this, window, cx| this.delete_deck("ALP/Aggro/Red/Sligh", window, cx).unwrap());
    settle(cx);
    choose(&view, "ALP/decks/Aggro/Red", ARCHIVE, cx);
    settle(cx);
    assert!(!cx.has_pending_prompt() && library.deck_folders() == ["ALP/Aggro", "ALP/Control"]);
    let id = library.deleted_decks()[0].id.clone();
    view.update_in(cx, |this, window, cx| this.restore_archived(&id, true, window, cx));
    settle(cx);
    assert_eq!(active(&view, cx), "ALP/decks/Aggro/Red/Sligh.toml", "its folder came back too");
}

#[gpui_kit::test]
fn two_decks_of_one_name_stay_two_everywhere(cx: &mut TestAppContext) {
    let (_dir, library) = nested();
    let (view, cx) = window(cx, &library);
    expand(&view, &library, &["Aggro"], cx);
    view.update_in(cx, |this, window, cx| {
        this.open_deck("ALP/Burn", window, cx);
        this.open_deck("ALP/Aggro/Burn", window, cx);
    });
    settle(cx);
    preview(&view, "ALP/Aggro/Burn", cx).update(cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    // Their tabs' tooltips say which is which.
    let tips = view.read_with(cx, |this, cx| {
        let tabs = this.all_items().filter_map(super::super::TabItem::as_card);
        tabs.map(|tab| tab.read(cx).title_tip(cx).to_string()).collect::<Vec<_>>()
    });
    assert_eq!(tips, ["Burn", "Burn · Aggro"]);
    let held = |key: &str| library.deck(key).unwrap().count_of(Part::Main, "ALP:bolt");
    assert_eq!((held("ALP/Burn"), held("ALP/Aggro/Burn")), (0, 1));
    // The overview's Decks menu: a submenu per folder, then the decks.
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let cards = overview(&view, "ALP", cx);
    let decks = cards.read_with(cx, |o, _| o.menu_decks());
    let shown = |dir: &str| crate::constructed_view::menu_rows(&decks, dir);
    let deck = |key: &str, name: &str| (key.to_owned(), name.to_owned());
    assert_eq!(shown(""), (vec!["Aggro".into(), "Control".into()], vec![deck("ALP/Burn", "Burn")]));
    assert_eq!(shown("Aggro"), (vec!["Aggro/Red".into()], vec![deck("ALP/Aggro/Burn", "Burn")]));
    assert_eq!(shown("Aggro/Red"), (vec![], vec![deck("ALP/Aggro/Red/Sligh", "Sligh")]));
    // The search finds a folder's decks by its name, and an empty folder.
    library.new_folder("ALP/Control", "Aggressive ideas").unwrap();
    view.update(cx, |this, cx| {
        this.library_edited(cx);
        this.refresh_entries_from(cx);
    });
    settle(cx);
    assert_eq!(
        search(&view, "aggr", cx),
        [
            "ALP",
            "ALP/decks",
            "ALP/decks/Aggro",
            "ALP/decks/Aggro/Red",
            "ALP/decks/Aggro/Red/Sligh.toml",
            "ALP/decks/Aggro/Burn.toml",
            "ALP/decks/Control",
            "ALP/decks/Control/Aggressive ideas",
        ]
    );
    assert_eq!(search(&view, "red sligh", cx).last().unwrap(), "ALP/decks/Aggro/Red/Sligh.toml");
    // Neither the empty folder nor any other is a file to go to.
    view.read_with(cx, |this, _| {
        let folders: Vec<PathBuf> =
            this.search.files().filter(|(path, _)| path.is_dir()).map(|(path, _)| path.to_path_buf()).collect();
        assert!(folders.is_empty(), "{folders:?}");
    });
    // A game's seats say which, and Play This Deck plays that one.
    let game = cx.update(|_, cx| {
        use gpui_kit::AppContext as _;
        cx.new(|cx| crate::game_view::GameView::constructed(library.clone(), cx))
    });
    let labels = game.read_with(cx, |game, _| game.deck_labels());
    assert!(labels.iter().any(|label| label.starts_with("Aggro/Burn  ·")), "{labels:?}");
    assert!(labels.iter().any(|label| label.starts_with("Burn  ·")) && labels.iter().any(|l| l.starts_with("Sligh")));
    game.update(cx, |game, _| {
        game.setup_with_deck("ALP/Aggro/Burn", None);
        assert_eq!(game.new_game_says().1, Some("ALP/Aggro/Burn"));
    });
}
