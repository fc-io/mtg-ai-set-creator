//! Constructed in a window: that it is the editor's shell (the same bars,
//! panels and sizes, the same menus' items, session and search), its
//! collections and decks in the tree, a collection's card overview, dragging its
//! cards onto a deck in the sidebar or into a deck in another pane, a
//! deck's Preview and TOML in step, renames that open decks follow.
// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use std::fs;
use std::sync::Arc;

use card::decks::Part;
use card::play::{Candidate, Library};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext,
};

use super::super::pane_group::SplitDirection;
use super::super::{TabItem, Workspace};
use super::{NewDeck, OpenPlayStart, PlayPage};
use crate::card_tab::CardView;
use crate::constructed_view::FormatCards;
use crate::deck_view::DeckView;

const BOLT: &str = "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrarity='common'\ncollector_number='1'";

/// A library knowing Alpha (ALP) and Beta (BET), with no collections.
pub(super) fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let set = |name: &str, code: &str, cards: &[(&str, &str)]| {
        let root = dir.path().join(name);
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
        for (id, text) in cards {
            fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
        }
        Candidate { path: root, name: name.into(), code: code.into() }
    };
    let alpha = set(
        "Alpha",
        "ALP",
        &[
            ("bolt", BOLT),
            ("bear", "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'\ncollector_number='2'"),
            ("goblin", "name='Goblin'\ntype_line='Token Creature — Goblin'"),
        ],
    );
    let beta = set("Beta", "BET", &[("owl", "name='Owl'\nmana_cost='{1}{U}'\ntype_line='Creature — Bird'")]);
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&[alpha, beta]).unwrap();
    (dir, library)
}

/// Constructed in a window, drawn.
pub(super) fn window<'a>(
    cx: &'a mut TestAppContext,
    library: &Library,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
    open(cx, library)
}

/// Another window on the library (a session later).
pub(super) fn open<'a>(
    cx: &'a mut TestAppContext,
    library: &Library,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let library = library.clone();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| Workspace::constructed(library, Arc::new(crate::agent::stub::StubBackend), window, cx));
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let vcx = VisualTestContext::from_window(window.into(), cx).into_mut();
    vcx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1000.)));
    settle(vcx);
    (workspace.unwrap(), vcx)
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The overview of `folder` shown in any pane.
pub(super) fn overview(view: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) -> Entity<FormatCards> {
    view.read_with(cx, |this, cx| {
        let shown = this.all_items().find_map(|item| match item {
            TabItem::FormatCards(view) if view.read(cx).folder() == folder => Some(view.clone()),
            _ => None,
        });
        shown.expect("the overview is open")
    })
}

pub(super) fn preview(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) -> Entity<DeckView> {
    view.read_with(cx, |this, _| this.open_deck_view(key).expect("the deck is open"))
}

/// The active tab's title-like name: its path under `collections/`.
pub(super) fn active(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, cx| {
        let path = this.active_path(cx).unwrap();
        card::paths::rel(&this.library().unwrap().collections_dir(), &path)
    })
}

/// The middle of what `selector` (a debug selector) drew.
pub(super) fn at(cx: &mut VisualTestContext, selector: String) -> Point<Pixels> {
    let selector: &'static str = Box::leak(selector.into_boxed_str());
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn")).center()
}

pub(super) fn click(cx: &mut VisualTestContext, selector: String) {
    let point = at(cx, selector);
    cx.simulate_click(point, Modifiers::default());
    draw(cx);
}

/// Drags from `from` to `to` with the left button, as a person does.
pub(super) fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    let none = Modifiers::default();
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers: none,
        click_count: 1,
        first_mouse: false,
    });
    for step in 1..=8 {
        let t = step as f32 / 8.;
        let position = Point { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t };
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: none });
    }
    cx.simulate_event(MouseUpEvent { button: MouseButton::Left, position: to, modifiers: none, click_count: 1 });
    draw(cx);
}

/// Lets the overviews and previews read their cards.
pub(super) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        draw(cx);
    }
}

/// The names of the tree's rows as drawn: a deck's, a file's.
pub(super) fn rows(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |this, cx| {
        let query = this.filter_query(cx);
        let (rows, _) = this.visible_entries(query.as_ref());
        let collections = this.library().unwrap().collections_dir();
        rows.iter().map(|row| card::paths::rel(&collections, &row.path)).collect()
    })
}

pub(super) fn search(view: &Entity<Workspace>, words: &str, cx: &mut VisualTestContext) -> Vec<String> {
    view.update_in(cx, |this, window, cx| {
        this.filter.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
        this.search_changed(cx);
    });
    draw(cx);
    rows(view, cx)
}

#[gpui_kit::test]
fn the_tree_shows_collections_as_folders_and_the_decks_folders_plus_makes_a_new_deck(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let alpha = library.new_collection(&["ALP".into()], None).unwrap();
    let both = library.new_collection(&["ALP".into(), "BET".into()], None).unwrap();
    library.new_deck(&both.folder, "Birds").unwrap();
    let (view, cx) = window(cx, &library);
    // Each collection: its card overview, its format.toml and its decks folder.
    assert_eq!(
        rows(&view, cx),
        [
            "ALP",
            "ALP/.mtg/cards",
            "ALP/collection.toml",
            "ALP/format.toml",
            "ALP/decks",
            "ALP + BET",
            "ALP + BET/.mtg/cards",
            "ALP + BET/collection.toml",
            "ALP + BET/format.toml",
            "ALP + BET/decks",
            "ALP + BET/decks/Birds.toml",
        ]
    );
    at(cx, format!("decks-plus {}", both.folder));
    at(cx, "deck-row ALP + BET/Birds".to_owned());
    // The + is on the decks folder, with a set's folders' menu: New Deck…
    // is the editor's name prompt, Enter makes the deck and opens it.
    click(cx, format!("decks-plus {}", alpha.folder));
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(cx);
    assert!(view.read_with(cx, |this, _| this.palette.is_some()));
    cx.simulate_input("Burn");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(library.deck("ALP/Burn").is_ok(), "{:?}", library.all_deck_keys());
    at(cx, "deck-row ALP/Burn".to_owned());
    assert_eq!(active(&view, cx), "ALP/decks/Burn.toml");
    // A click on a folder folds it, as the editor's.
    let decks = library.collection_dir("ALP").join("decks");
    view.update_in(cx, |this, window, cx| this.click_row(decks, true, 1, window, cx));
    draw(cx);
    assert!(cx.debug_bounds("deck-row ALP/Burn").is_none());
}

#[gpui_kit::test]
fn the_search_finds_decks_by_name_and_file_and_collections(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let alpha = library.new_collection(&["ALP".into()], None).unwrap();
    library.new_collection(&["BET".into()], Some("Birds")).unwrap();
    let key = library.new_deck(&alpha.folder, "Red Rush").unwrap();
    library.new_deck(&alpha.folder, "Bears").unwrap();
    // A deck named otherwise than its file.
    let mut deck = library.deck(&key).unwrap();
    deck.name = "Sligh".into();
    library.save_deck(&key, &deck).unwrap();
    let file = format!("{}.toml", card::play::deck_rel(&key).rsplit_once('/').unwrap().1.trim_end_matches(".toml"));
    let (view, cx) = window(cx, &library);
    let found = ["ALP".to_owned(), "ALP/decks".into(), format!("ALP/decks/{file}")];
    assert_eq!(search(&view, "sligh", cx), found, "by its name");
    at(cx, format!("deck-row {key}"));
    assert_eq!(search(&view, "red rush", cx), found, "by its file's");
    // A collection: its cards and the file with its name, not every deck in it.
    assert_eq!(search(&view, "birds", cx), ["Birds", "Birds/.mtg/cards", "Birds/collection.toml"]);
    assert!(search(&view, "nothing here", cx).is_empty());
    assert_eq!(search(&view, "", cx).len(), 12);
    // Go to File… lists them with the editor's ranking.
    view.update(cx, |this, cx| {
        let project = this.project.read(cx);
        let (paths, (items, _)) =
            super::super::finder::finder_items(&this.root(cx), &this.search, &project.set, &project.recent_files);
        let sligh = items.iter().position(|item| item.label == "Sligh").unwrap();
        assert_eq!(items[sligh].keys, "Deck");
        assert!(paths[sligh].ends_with(&file));
        assert!(items.iter().any(|item| item.label == "Birds" && item.keys == "Collection"));
        assert!(items.iter().any(|item| item.label == "Birds · Cards overview"));
    });
}

#[gpui_kit::test]
fn new_collection_picks_sets_and_is_named_after_them(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let (view, cx) = window(cx, &library);
    click(cx, "tree-new-collection".to_owned());
    at(cx, "sets-dialog".to_owned());
    // Escape closes it.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("sets-dialog").is_none());
    view.update_in(cx, |this, window, cx| {
        this.new_collection(&["BET".to_owned(), "ALP".to_owned()], None, window, cx).unwrap();
    });
    settle(cx);
    assert_eq!(library.collections().0.list[0].name, "BET + ALP");
    assert!(library.collection_dir("BET + ALP").join("format.toml").is_file());
    // Its overview opened.
    assert_eq!(active(&view, cx), "BET + ALP/.mtg/cards");
    // Renamed in its row, as a file is: the folder and the tab follow.
    let row = library.collection_dir("BET + ALP");
    view.update_in(cx, |this, window, cx| this.start_rename(row, window, cx));
    draw(cx);
    at(cx, "tree-rename-field".to_owned());
    cx.simulate_input("Birds and Bolts");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(library.collection_dir("Birds and Bolts").join("format.toml").is_file());
    assert!(!library.collection_dir("BET + ALP").exists());
    assert_eq!(active(&view, cx), "Birds and Bolts/.mtg/cards");
    assert_eq!(rows(&view, cx)[0], "Birds and Bolts");
    assert_eq!(rows(&view, cx).len(), 5, "still open");
}

#[gpui_kit::test]
fn each_collection_has_a_card_overview_of_its_own_sets_cards(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_collection(&["BET".into(), "ALP".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    overview(&view, "ALP", cx).read_with(cx, |o, _| {
        assert!(o.loaded());
        assert_eq!(o.shown, ["ALP:bolt", "ALP:bear"], "collector-number order, tokens left out");
    });
    // The grid draws a tile per card.
    at(cx, "format-card ALP:bolt".to_owned());
    at(cx, "format-card ALP:bear".to_owned());
    // The other collection's overview: its own cards, its sets' order.
    view.update_in(cx, |this, window, cx| this.open_format_cards("Both", window, cx));
    settle(cx);
    let both = overview(&view, "Both", cx);
    both.read_with(cx, |o, _| assert_eq!(o.shown, ["BET:owl", "ALP:bolt", "ALP:bear"]));
    // The filter narrows it, as the set editor's Cards overview's does.
    both.update(cx, |o, cx| {
        o.filters.update(cx, |f, cx| f.change(|filter| filter.colors = "U".into(), cx));
    });
    settle(cx);
    both.read_with(cx, |o, _| assert_eq!(o.shown, ["BET:owl"]));
    view.read_with(cx, |this, _| assert_eq!(this.panes[0].len(), 2, "a tab each"));
}

#[gpui_kit::test]
fn a_card_dragged_from_the_overview_onto_a_deck_in_the_sidebar_joins_its_main_deck(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let (from, to) = (at(cx, "format-card ALP:bolt".to_owned()), at(cx, format!("deck-row {key}")));
    drag(cx, from, to);
    settle(cx);
    let deck = library.deck(&key).unwrap();
    assert_eq!(deck.count_of(Part::Main, "ALP:bolt"), 1, "{deck:?}");
    view.read_with(cx, |this, _| {
        assert!(this.notice.as_deref().is_some_and(|n| n.contains("Burn")), "{:?}", this.notice)
    });
}

#[gpui_kit::test]
fn the_overviews_decks_menu_adds_a_card_to_the_section_chosen(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let burn = library.new_deck(&collection.folder, "Burn").unwrap();
    library.new_deck(&collection.folder, "Green").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let cards = overview(&view, "ALP", cx);
    // Decks ▸ each deck of the collection ▸ its three sections.
    let decks = cards.read_with(cx, |o, _| o.menu_decks());
    assert_eq!(decks.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Burn", "Green"]);
    cards.update(cx, |o, cx| o.click("ALP:bear", Modifiers::default(), cx));
    for part in Part::ALL {
        cards.update(cx, |o, cx| o.choose_deck(&burn, part, cx));
    }
    settle(cx);
    let deck = library.deck(&burn).unwrap();
    assert_eq!(Part::ALL.map(|part| deck.count_of(part, "ALP:bear")), [1, 1, 1]);
    // A deck open in a tab takes it through its preview.
    view.update_in(cx, |this, window, cx| this.open_deck(&burn, window, cx));
    cards.update(cx, |o, cx| o.click("ALP:bolt", Modifiers::default(), cx));
    cards.update(cx, |o, cx| o.choose_deck(&burn, Part::Interest, cx));
    settle(cx);
    let held = preview(&view, &burn, cx)
        .read_with(cx, |p, _| p.open.as_ref().unwrap().deck.count_of(Part::Interest, "ALP:bolt"));
    assert_eq!(held, 1);
}

#[gpui_kit::test]
fn a_deck_beside_its_overview_in_a_split_takes_cards_dragged_into_a_section(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    // The deck in one tab, its collection's overview in a split beside it, by
    // the editor's own split.
    view.update_in(cx, |this, window, cx| {
        this.right_open = false;
        this.open_deck(&key, window, cx);
        this.split(SplitDirection::Right, window, cx);
        this.open_format_cards("ALP", window, cx);
    });
    settle(cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.panes.len(), 2);
        assert!(matches!(this.panes[0].active_item(), Some(TabItem::Card(_))));
        assert!(matches!(this.panes[1].active_item(), Some(TabItem::FormatCards(_))));
    });
    let deck = preview(&view, &key, cx);
    let held = |cx: &mut VisualTestContext, part| {
        deck.read_with(cx, |p, _| p.open.as_ref().unwrap().deck.count_of(part, "ALP:bolt"))
    };
    // Dragged onto the sideboard's area in the other pane: one copy there.
    let (from, to) = (at(cx, "format-card ALP:bolt".to_owned()), at(cx, "deck-area side".to_owned()));
    drag(cx, from, to);
    settle(cx);
    assert_eq!(held(cx, Part::Sideboard), 1);
    // And onto the main deck's empty column.
    let (from, to) = (at(cx, "format-card ALP:bolt".to_owned()), at(cx, "deck-area main".to_owned()));
    drag(cx, from, to);
    settle(cx);
    assert_eq!(held(cx, Part::Main), 1);
    // The file follows, half a second later.
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    let file = library.deck(&key).unwrap();
    assert_eq!((file.count_of(Part::Main, "ALP:bolt"), file.count_of(Part::Sideboard, "ALP:bolt")), (1, 1));
    // A tab moved to the other pane, which has it already (the split's
    // copy): dropped there, and the emptied pane closes, as the editor's.
    view.update_in(cx, |this, window, cx| {
        let (from, to) = (this.panes[0].id, this.panes[1].id);
        this.move_tab(from, 0, to, 0, window, cx);
        assert_eq!(this.panes.len(), 1);
        assert_eq!(this.panes[0].len(), 2);
    });
}

#[gpui_kit::test]
fn a_deck_in_two_panes_is_one_deck(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.open_deck(&key, window, cx);
        this.split(SplitDirection::Right, window, cx);
        let right = this.active_card_tab().cloned().unwrap();
        right.update(cx, |tab, cx| tab.set_view(CardView::Toml, window, cx));
    });
    settle(cx);
    // Both show it, the preview left and the TOML right.
    preview(&view, &key, cx).update(cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    settle(cx);
    view.read_with(cx, |this, cx| {
        let shown: Vec<String> =
            this.all_items().filter_map(TabItem::as_card).map(|tab| tab.read(cx).shown_text(cx)).collect();
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0], shown[1]);
        assert!(shown[0].contains("1 ALP:bolt"), "{}", shown[0]);
    });
    // Closing one keeps it; closing the last writes it.
    view.update_in(cx, |this, window, cx| this.close_tab(0, window, cx));
    settle(cx);
    assert!(view.read_with(cx, |this, _| this.open_deck_view(&key).is_some()));
    view.update_in(cx, |this, window, cx| this.close_tab(0, window, cx));
    settle(cx);
    assert!(view.read_with(cx, |this, _| this.open_deck_view(&key).is_none()), "let go");
    assert_eq!(library.deck(&key).unwrap().count_of(Part::Main, "ALP:bolt"), 1);
}

#[gpui_kit::test]
fn renaming_or_moving_a_deck_keeps_its_open_tab_on_it(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let alpha = library.new_collection(&["ALP".into()], None).unwrap();
    let both = library.new_collection(&["ALP".into(), "BET".into()], None).unwrap();
    let key = library.new_deck(&alpha.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    let deck = preview(&view, &key, cx);
    let shown = |cx: &mut VisualTestContext| deck.read_with(cx, |p, _| p.key().map(str::to_owned)).unwrap();
    deck.update(cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    view.update(cx, |this, cx| this.rename_deck(&key, "Sligh", cx).unwrap());
    settle(cx);
    assert_eq!((shown(cx).as_str(), active(&view, cx).as_str()), ("ALP/Sligh", "ALP/decks/Sligh.toml"));
    assert_eq!(library.deck("ALP/Sligh").unwrap().count_of(Part::Main, "ALP:bolt"), 1, "saved before the rename");
    let into = card::play::deck_key(&both.folder, "");
    view.update_in(cx, |this, window, cx| this.transfer("ALP/Sligh", false, &into, card::play::How::Move, window, cx));
    assert_eq!(shown(cx), "ALP + BET/Sligh");
    // The collection renamed: its folder, and the deck's key, follow.
    view.update_in(cx, |this, window, cx| this.rename_collection("ALP + BET", "Mixed", window, cx).unwrap());
    settle(cx);
    assert_eq!((shown(cx).as_str(), active(&view, cx).as_str()), ("Mixed/Sligh", "Mixed/decks/Sligh.toml"));
    at(cx, "deck-row Mixed/Sligh".to_owned());
    // Duplicate and Move to Archive, from the tree's menu.
    view.update_in(cx, |this, window, cx| {
        this.duplicate_deck("Mixed/Sligh", "Sligh Two", window, cx).unwrap();
        this.delete_deck("Mixed/Sligh", window, cx).unwrap();
    });
    settle(cx);
    assert!(library.deck("Mixed/Sligh Two").is_ok() && library.deck("Mixed/Sligh").is_err());
    let id = library.deleted_decks()[0].id.clone();
    view.read_with(cx, |this, _| {
        assert_eq!(this.archive_count, 1, "the Archive's count");
        assert!(this.open_deck_view("Mixed/Sligh").is_none(), "its tab closed");
    });
    // Restore, in the Archive tab.
    view.update_in(cx, |this, window, cx| {
        this.open_archive(window, cx);
        this.restore_archived(&id, true, window, cx);
    });
    settle(cx);
    assert!(library.deck("Mixed/Sligh").is_ok());
    assert_eq!(active(&view, cx), "Mixed/decks/Sligh.toml");
}

#[gpui_kit::test]
fn a_card_outside_the_collections_sets_is_flagged(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Mixed").unwrap();
    let mut deck = library.deck(&key).unwrap();
    deck.main = vec!["4 ALP:bolt".into(), "2 BET:owl".into()];
    library.save_deck(&key, &deck).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    let deck = preview(&view, &key, cx);
    let facts = deck.read_with(cx, |p, _| p.facts().unwrap());
    assert_eq!(facts.illegal.len(), 1);
    assert_eq!(
        facts.illegal[0].message,
        "Owl (BET:owl) in Main Deck isn't legal in ALP: BET isn't one of its format's sets (ALP)."
    );
    // Its card still draws (from its own set) and the deck still plays.
    deck.read_with(cx, |p, _| assert!(p.pool.get("BET:owl").is_some()));
    // Given the set, the collection allows it.
    view.update_in(cx, |this, window, cx| {
        this.set_format_sets("ALP", &["ALP".into(), "BET".into()], window, cx).unwrap()
    });
    settle(cx);
    assert_eq!(active(&view, cx), "ALP + BET/decks/Mixed.toml", "named after its sets, it follows them");
    let deck = preview(&view, "ALP + BET/Mixed", cx);
    assert!(deck.read_with(cx, |p, _| p.facts().unwrap().illegal.is_empty()));
}

#[gpui_kit::test]
fn the_sub_tabs_switch_and_a_decks_toml_and_preview_stay_in_step(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    let deck = preview(&view, &key, cx);
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    // The editor's row of views under the tab: Preview, TOML, History.
    let shown = |cx: &mut VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Preview);
    cx.update(|window, cx| window.click("view-toml", cx));
    draw(cx);
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Toml);
    assert!(!shown(cx, "deck-sidebar"), "as a card's sidebar, beside the Preview only");
    // Typed: the preview has it.
    let typed = "name = 'Burn'\nmain = ['3 ALP:bolt']\ninterest = ['ALP:bear']\n";
    tab.update_in(cx, |tab, window, cx| tab.set_text(typed, window, cx));
    let held = |cx: &mut VisualTestContext, part, key: &'static str| {
        deck.read_with(cx, |p, _| p.open.as_ref().unwrap().deck.count_of(part, key))
    };
    assert_eq!((held(cx, Part::Main, "ALP:bolt"), held(cx, Part::Interest, "ALP:bear")), (3, 1));
    // Text that doesn't read leaves the deck as it was, and says why.
    tab.update_in(cx, |tab, window, cx| tab.set_text("main = [", window, cx));
    settle(cx);
    assert!(tab.read_with(cx, |tab, _| tab.parse_error().is_some()));
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), "main = [", "left to be finished");
    assert_eq!(held(cx, Part::Main, "ALP:bolt"), 3);
    // An edit in the preview shows in the text; the file has both.
    cx.update(|window, cx| window.click("view-preview", cx));
    draw(cx);
    assert!(shown(cx, "deck-sidebar"));
    deck.update(cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    draw(cx);
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).contains("4 ALP:bolt"));
    assert!(tab.read_with(cx, |tab, _| tab.parse_error().is_none()), "it replaced the broken text");
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    assert_eq!(library.deck(&key).unwrap().count_of(Part::Main, "ALP:bolt"), 4);
    assert_eq!(tab.read_with(cx, |tab, _| tab.save_state().clone()), crate::card_tab::SaveState::Saved);
    // History lists the file's versions, and Restore brings one back.
    library.commit(None).unwrap();
    view.update(cx, |this, cx| this.sync_history(cx));
    settle(cx);
    cx.update(|window, cx| window.click("view-history", cx));
    draw(cx);
    let first = crate::deck_view::tests::all_commits(&library);
    let made = first.iter().find(|commit| commit.entry.message.contains("Create deck")).unwrap().entry.id.clone();
    let path = library.root().join(card::play::deck_rel(&key));
    view.update_in(cx, |this, window, cx| this.restore_version(&path, &made, window, cx));
    settle(cx);
    assert_eq!(library.deck(&key).unwrap().main_count(), 0, "as it was made");
    assert_eq!(held(cx, Part::Main, "ALP:bolt"), 0);
}

#[gpui_kit::test]
fn a_format_file_has_its_preview_and_its_toml(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_file("ALP", window, cx));
    settle(cx);
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    assert_eq!(tab.read_with(cx, |tab, cx| tab.title(cx).to_string()), "ALP · format.toml");
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Preview);
    // The format's own sets; the others are in the picker its button opens.
    at(cx, "format-chip ALP".to_owned());
    assert!(cx.debug_bounds("format-chip BET").is_none());
    click(cx, "format-edit-sets".to_owned());
    settle(cx);
    click(cx, "your-set BET".to_owned());
    click(cx, "magic-add".to_owned());
    settle(cx);
    at(cx, "format-chip BET".to_owned());
    assert_eq!(active(&view, cx), "ALP + BET/format.toml");
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).contains("BET"));
    // And the TOML saves itself, as any file of the editor's.
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx)).replace("    \"BET\",\n", "");
    tab.update_in(cx, |tab, window, cx| tab.set_text(&text, window, cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    let collection = library.collection("ALP + BET").unwrap();
    assert_eq!((collection.name.as_str(), &collection.format.sets), ("ALP + BET", &vec!["ALP".to_owned()]));
}

#[gpui_kit::test]
fn a_collection_file_is_a_page_whose_name_renames_the_folder(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_deck("ALP", "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    // From its row in the sidebar, above format.toml.
    let listed = rows(&view, cx);
    assert_eq!(listed[..5], ["ALP", "ALP/.mtg/cards", "ALP/collection.toml", "ALP/format.toml", "ALP/decks"]);
    click(cx, "library-row ALP/collection.toml".to_owned());
    settle(cx);
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    assert_eq!(tab.read_with(cx, |tab, cx| tab.title(cx).to_string()), "ALP · collection.toml");
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Preview);
    // Typed over, and Enter.
    click(cx, "collection-page-name".to_owned());
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Mono Red");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(active(&view, cx), "Mono Red/collection.toml");
    assert_eq!(library.collection("Mono Red").unwrap().name, "Mono Red");
    assert!(library.deck("Mono Red/Burn").is_ok() && library.collection("ALP").is_err());
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    assert!(text.contains("name = \"Mono Red\"") && !text.contains("sets ="), "{text}");
    // What its TOML has beside the name stays through a rename.
    let own = text.replace("name =", "theme = \"dark\"\nname =");
    tab.update_in(cx, |tab, window, cx| tab.set_text(&own, window, cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    view.update_in(cx, |this, window, cx| this.rename_collection("Mono Red", "Red", window, cx).unwrap());
    settle(cx);
    let kept = std::fs::read_to_string(library.collection_dir("Red").join("collection.toml")).unwrap();
    assert!(kept.contains("theme = \"dark\"") && kept.contains("name = \"Red\""), "{kept}");
    // To a name another has: numbered, and said.
    library.new_collection(&["BET".into()], Some("Blue")).unwrap();
    view.update_in(cx, |this, window, cx| this.rename_collection("Red", "Blue", window, cx).unwrap());
    settle(cx);
    assert_eq!(library.collection("Blue 2").unwrap().name, "Blue 2");
    assert_eq!(super::import_tests::notice(&view, cx), "Another collection is called Blue, so this one is Blue 2");
}

#[gpui_kit::test]
fn a_new_collection_is_offered_a_name_that_can_be_typed_over(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = window(cx, &library);
    let offered = |cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| this.magic_dialog().unwrap().read(cx).name_shown(cx))
    };
    click(cx, "tree-new-collection".to_owned());
    settle(cx);
    assert_eq!(offered(cx), "", "nothing to name it after yet");
    click(cx, "your-set ALP".to_owned());
    assert_eq!(offered(cx), "ALP 2", "the first has the name");
    click(cx, "your-set BET".to_owned());
    assert_eq!(offered(cx), "ALP + BET");
    // Typed, it stays whatever is picked.
    click(cx, "collection-name".to_owned());
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Mine");
    click(cx, "your-set BET".to_owned());
    assert_eq!(offered(cx), "Mine");
    click(cx, "collection-name".to_owned());
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(cx.debug_bounds("sets-dialog").is_none());
    let mine = library.collection("Mine").unwrap();
    assert_eq!((mine.name.as_str(), &mine.format.sets), ("Mine", &vec!["ALP".to_owned()]));
    // The name offered, taken as it is; and Escape makes nothing.
    click(cx, "tree-new-collection".to_owned());
    settle(cx);
    click(cx, "your-set ALP".to_owned());
    click(cx, "magic-add".to_owned());
    settle(cx);
    assert_eq!(library.collection("ALP 2").unwrap().name, "ALP 2");
    click(cx, "tree-new-collection".to_owned());
    settle(cx);
    click(cx, "collection-name".to_owned());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("sets-dialog").is_none());
    assert_eq!(library.collections().0.list.len(), 3);
}

#[gpui_kit::test]
fn the_view_menu_acts_on_a_deck_tab(cx: &mut TestAppContext) {
    use super::super::*;
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let burn = library.new_deck(&collection.folder, "Burn").unwrap();
    let bears = library.new_deck(&collection.folder, "Bears").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.open_deck(&burn, window, cx);
        this.open_deck(&bears, window, cx);
    });
    settle(cx);
    let tab_view =
        |cx: &mut VisualTestContext| view.read_with(cx, |this, cx| this.active_card_tab().unwrap().read(cx).view());
    cx.dispatch_action(ToggleCardView);
    assert_eq!(tab_view(cx), CardView::Toml);
    cx.dispatch_action(ToggleCardView);
    assert_eq!(tab_view(cx), CardView::Preview);
    let side = |cx: &mut VisualTestContext| {
        draw(cx);
        cx.update(|window, _| window.try_find("deck-sidebar").is_some())
    };
    assert!(side(cx));
    cx.dispatch_action(ToggleCardSidebar);
    assert!(!side(cx));
    cx.dispatch_action(ToggleCardSidebar);
    assert!(side(cx));
    cx.dispatch_action(ZoomIn);
    assert!(cx.update(|_, cx| crate::zoom::percent(cx)) > 100);
    cx.dispatch_action(ZoomOut);
    cx.dispatch_action(ZoomOut);
    assert!(cx.update(|_, cx| crate::zoom::percent(cx)) < 100);
    cx.dispatch_action(ResetZoom);
    assert_eq!(cx.update(|_, cx| crate::zoom::percent(cx)), 100);
    assert_eq!(active(&view, cx), "ALP/decks/Bears.toml");
    cx.dispatch_action(ActivateNextTab);
    assert_eq!(active(&view, cx), "ALP/decks/Burn.toml");
    cx.dispatch_action(ActivatePreviousTab);
    assert_eq!(active(&view, cx), "ALP/decks/Bears.toml");
    // Editor Layout: every split, Move Tab to Next Pane, Close Pane.
    // H draws a sample hand, as the sidebar says, with the tab just shown.
    let deck = preview(&view, &bears, cx);
    deck.update(cx, |deck, cx| deck.add_card("ALP:bear", Part::Main, cx).unwrap());
    draw(cx);
    cx.update(|window, cx| assert!(deck.focus_handle(cx).is_focused(window), "{:?}", window.focused(cx)));
    cx.simulate_keystrokes("h");
    assert_eq!(deck.read_with(cx, |deck, _| deck.hand.len()), 1);
    cx.simulate_keystrokes("escape");
    assert!(deck.read_with(cx, |deck, _| deck.hand.is_empty()));
    let panes = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.panes.len());
    cx.dispatch_action(MoveTabToNextPane);
    assert_eq!(panes(cx), 2);
    cx.dispatch_action(SplitRight);
    cx.dispatch_action(SplitDown);
    cx.dispatch_action(SplitLeft);
    cx.dispatch_action(SplitUp);
    assert_eq!(panes(cx), 6);
    for left in (1..6).rev() {
        cx.dispatch_action(ClosePane);
        assert_eq!(panes(cx), left);
    }
    // Focus Agent opens its panel and gives it the keys.
    cx.dispatch_action(ToggleRightDock);
    assert!(!view.read_with(cx, |this, _| this.right_open));
    cx.dispatch_action(FocusAgent);
    draw(cx);
    view.update_in(cx, |this, window, cx| {
        assert!(this.right_open);
        assert!(!this.focus_handle(cx).is_focused(window), "the composer has them");
    });
}

#[gpui_kit::test]
fn the_menus_have_what_applies_and_nothing_of_a_sets(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    let state = view.read_with(cx, |this, cx| this.menu_state(cx));
    let dump = crate::menus::dump(&state);
    let titles: Vec<&str> = dump.lines().filter(|line| !line.starts_with(' ')).skip(1).collect();
    assert_eq!(titles, ["File", "Edit", "View", "Decks", "GitHub", "Play Mode", "Window", "Help"]);
    let menu = |title: &str| {
        let lines = dump.lines().skip_while(|line| *line != title).skip(1);
        lines.take_while(|line| line.starts_with(' ')).map(str::trim).collect::<Vec<_>>().join("\n")
    };
    assert_eq!(
        menu("View"),
        "Command Palette…\n---\nToggle Project Panel\nFocus Project Panel\nToggle Agent Panel\n---\n\
         Show Flagged Decks\n---\nToggle Preview / TOML\nToggle Card Sidebar\nExpand Deck Area\nZoom In\nZoom Out\nActual Size\n---\nNext Tab\nPrevious Tab\n\
         Focus Agent\n---\nEditor Layout ▸\nSplit Up\nSplit Down\nSplit Left\nSplit Right\nClose Pane\n---\n\
         Move Tab to Next Pane\n---\nEnter Full Screen"
    );
    assert_eq!(menu("File"), "Add Magic Set…\n---\nGo to File…\n---\nClose Tab\nReopen Closed Tab\nClose All");
    assert_eq!(menu("Play Mode"), "Start Screen\n---\nLimited\nConstructed\nConstructed Games");
    assert!(menu("Decks").starts_with(
        "New Deck Collection…\nNew Deck…\nPaste Deck List…\nImport Deck…\n(Undo Import)\n(Undo Move or Copy)\n---\nCards Overview\nEdit Format's Sets…\n"
    ));
    assert!(
        menu("Decks").contains("Rename Deck Collection…\n---\nShare Deck Collection…\n---\nDelete Deck Collection"),
        "{}",
        menu("Decks")
    );
    assert_eq!(menu("GitHub"), "Sign In…\n---\nOpen from GitHub…\nShare on GitHub…");
    // A deck's flag, as the Card menu has a card's; nothing to clear yet.
    assert!(
        menu("Decks").contains("Move Deck to Archive\n---\nFlag for Review…\n(Clear Flag)\n---\nArchive…"),
        "{}",
        menu("Decks")
    );
    for name in ["Deck: Flag for Review…", "View: Show Flagged Decks", "Agent: Review Flagged Decks"] {
        assert!(crate::commands::COMMANDS.iter().any(|c| c.name == name && c.applies(&state)), "{name}");
    }
    // The palette offers the same, none of a set's.
    let offered: Vec<&str> =
        crate::commands::COMMANDS.iter().filter(|c| c.applies(&state)).map(|command| command.name).collect();
    assert!(offered.contains(&"Deck: Draw Seven") && offered.contains(&"Pane: Split Right"));
    for of in ["Set:", "Card: Dup", "Lore:", "Keyword:", "File: Print", "File: Import", "Agent: Fix"] {
        assert!(!offered.iter().any(|name| name.starts_with(of)), "{of}: {offered:?}");
    }
    // ⌘N makes a deck here, not a card.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
    draw(cx);
    assert!(matches!(
        view.read_with(cx, |this, _| this
            .palette
            .as_ref()
            .map(|p| matches!(p.kind, super::super::palette::PaletteKind::NewDeck(_)))),
        Some(true)
    ));
    assert!(!library.root().join("card").exists());
    cx.simulate_keystrokes("escape");
    cx.dispatch_action(NewDeck);
    assert!(view.read_with(cx, |this, _| this.palette.is_some()));
}

#[gpui_kit::test]
fn the_tabs_splits_and_folders_come_back(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    {
        let (view, cx) = window(cx, &library);
        view.update_in(cx, |this, window, cx| {
            this.open_format_cards("ALP", window, cx);
            this.open_format_file("ALP", window, cx);
            this.split(SplitDirection::Right, window, cx);
            this.open_deck(&key, window, cx);
        });
        settle(cx);
        assert!(view.update(cx, |this, cx| this.may_close(cx)));
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    let (view, cx) = open(cx, &library);
    view.read_with(cx, |this, cx| {
        let tabs: Vec<Vec<String>> = this
            .panes
            .iter()
            .map(|pane| pane.items().map(|tab| card::paths::rel(&library_collections(this), tab.path(cx))).collect())
            .collect();
        assert_eq!(tabs, [vec!["ALP/.mtg/cards", "ALP/format.toml"], vec!["ALP/format.toml", "ALP/decks/Burn.toml"]]);
        assert!(this.active_deck(cx).is_some());
    });
    assert_eq!(rows(&view, cx).len(), 6);
}

fn library_collections(this: &Workspace) -> std::path::PathBuf {
    this.library().unwrap().collections_dir()
}

#[gpui_kit::test]
fn the_ways_to_play_modes_other_pages_are_told(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let (view, cx) = window(cx, &library);
    let went = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = went.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &super::ConstructedEvent, _| {
            if let super::ConstructedEvent::Go(page) = event {
                log.borrow_mut().push(*page);
            }
        })
        .detach()
    });
    cx.dispatch_action(OpenPlayStart);
    cx.dispatch_action(super::OpenConstructedGames);
    cx.dispatch_action(super::super::OpenPlayLimited);
    assert_eq!(*went.borrow(), [PlayPage::Start, PlayPage::Games, PlayPage::Limited]);
    // By mouse, from the name in the title bar: its menu opens, and the
    // keys pick its second item, Constructed Games.
    cx.update(|window, cx| window.click("titlebar-switch-set", cx));
    draw(cx);
    assert!(cx.debug_bounds("play-menu").is_some());
    cx.simulate_keystrokes("down down enter");
    draw(cx);
    assert_eq!(went.borrow().last(), Some(&PlayPage::Games));
    assert_eq!(went.borrow().len(), 4);
    assert!(cx.debug_bounds("play-menu").is_none(), "closed once picked");
}

/// The same shell: every bar and panel of Constructed is where the
/// editor's is, and as large, in a window of one size.
#[gpui_kit::test]
fn constructed_and_an_editor_window_have_the_same_layout(cx: &mut TestAppContext) {
    const PARTS: [&str; 7] =
        ["title-bar", "tree-heading", "tree-search", "tree-archive", "tab-bar", "agent-panel", "status-bar"];
    let measure = |cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1440.), gpui_kit::px(900.)));
        draw(cx);
        PARTS.map(|part| cx.debug_bounds(part).unwrap_or_else(|| panic!("{part} isn't drawn")))
    };
    let editor = {
        let (_, cx, _dir) = super::super::tests::workspace(&["alpha"], cx);
        measure(cx)
    };
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = open(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    assert_eq!(measure(cx), editor);
}

/// The land icons (`deck_sections::land_icons`) in the window itself, with
/// the tab's row of views and the sidebar around them.
#[gpui_kit::test]
fn the_land_icons_work_in_a_deck_tab(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1400.)));
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    let deck = preview(&view, &key, cx);
    let added = |cx: &mut VisualTestContext| {
        deck.read_with(cx, |p, _| Part::ALL.map(|part| p.open.as_ref().unwrap().deck.basics_of(part).counts()))
    };
    // A double-click: one to the main deck.
    cx.update(|window, cx| window.double_click(("land-icon", 3usize), cx));
    settle(cx);
    assert_eq!(added(cx), [[0, 0, 0, 1, 0], [0; 5], [0; 5]]);
    // Dragged to the Sideboard and to the Cards of Interest.
    let icon = |cx: &mut VisualTestContext| cx.update(|window, _| window.find(("land-icon", 0usize)).bounds().center());
    for area in ["side", "interest"] {
        let (from, to) = (icon(cx), at(cx, format!("deck-area {area}")));
        drag(cx, from, to);
        settle(cx);
    }
    assert_eq!(added(cx), [[0, 0, 0, 1, 0], [1, 0, 0, 0, 0], [1, 0, 0, 0, 0]]);
    // Its menu: Add 5.
    cx.update(|window, cx| window.right_click(("land-icon", 1usize), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    settle(cx);
    assert_eq!(added(cx)[0], [0, 5, 0, 1, 0]);
    // The old rows of − and + are gone from every section.
    for part in ["main", "side", "interest"] {
        let id = gpui_kit::SharedString::from(format!("basic-plus-{part}"));
        assert!(cx.update(|window, _| window.try_find((id, 0usize)).is_none()));
    }
}

/// The main deck's top row at the default window: both side panels open,
/// the sidebar closed, and in a split.
#[gpui_kit::test]
fn a_decks_top_row_is_one_line_at_the_default_window(cx: &mut TestAppContext) {
    use crate::deck_sections::test_row::main_row;
    let (_dir, library) = library();
    let collection = library.new_collection(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1440.), gpui_kit::px(900.)));
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck(&key, window, cx);
    });
    settle(cx);
    let row = main_row(cx);
    let pane = cx.update(|window, _| window.find("main-area").bounds().size.width);
    assert!(row.one_line, "in a section {pane:?} wide");
    assert!(row.height <= gpui_kit::px(32.), "{:?}", row.height);
    // Beside its overview in a split: nothing overlaps or is cut off
    // (`main_row`).
    view.update_in(cx, |this, window, cx| {
        this.open_format_cards("ALP", window, cx);
        this.split(SplitDirection::Right, window, cx);
        this.open_deck(&key, window, cx);
    });
    settle(cx);
    let split = cx.update(|window, _| window.find("main-area").bounds().size.width);
    assert!(split < pane);
    let row = main_row(cx);
    assert!(
        row.one_line && row.sort.size.width > gpui_kit::px(60.),
        "the sort by its name in {split:?}: {:?}",
        row.sort
    );
    // With the agent panel closed the split has room for one line.
    view.update_in(cx, |this, _, cx| {
        this.right_open = false;
        cx.notify();
    });
    settle(cx);
    let wider = cx.update(|window, _| window.find("main-area").bounds().size.width);
    assert!(main_row(cx).one_line, "a split without the agent panel, a section {wider:?} wide after {split:?}");
}
