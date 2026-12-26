//! The Constructed view in a window: the sidebar's formats and decks (the
//! decks folder's plus, New Format), a format's card overview, dragging its cards onto a
//! deck in the sidebar or into a deck's preview in another pane, the
//! overview's Decks menu, tabs and splits, renames that open decks follow.
// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use super::{ConstructedView, Naming, SetsDialog, Tab, decks_folder};
use crate::workspace::pane_group::SplitDirection;
use card::decks::Part;
use card::play::{Candidate, Library};
use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext, WindowHandle,
};
use std::fs;

const BOLT: &str = "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrarity='common'\ncollector_number='1'";

/// A library knowing Alpha (ALP) and Beta (BET), with no formats.
fn library() -> (tempfile::TempDir, Library) {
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

/// The view in a window, drawn.
fn window(cx: &mut TestAppContext, library: &Library) -> (WindowHandle<ConstructedView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let library = library.clone();
    let window = cx.add_window(|_, cx| ConstructedView::new(library, cx));
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.run_until_parked();
    draw(&mut vcx);
    (window, vcx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn view(window: WindowHandle<ConstructedView>, cx: &mut VisualTestContext) -> gpui_kit::Entity<ConstructedView> {
    window.update(cx, |_, _, cx| cx.entity()).unwrap()
}

/// The middle of what `selector` (a debug selector) drew.
fn at(cx: &mut VisualTestContext, selector: String) -> Point<Pixels> {
    let selector: &'static str = Box::leak(selector.into_boxed_str());
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn")).center()
}

fn click(cx: &mut VisualTestContext, selector: String) {
    let point = at(cx, selector);
    cx.simulate_click(point, Modifiers::default());
    draw(cx);
}

/// Drags from `from` to `to` with the left button, as a person does.
fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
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
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        draw(cx);
    }
}

#[gpui_kit::test]
fn the_sidebar_shows_formats_as_folders_and_the_decks_folders_plus_names_a_new_deck(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let alpha = library.new_format(&["ALP".into()], None).unwrap();
    let both = library.new_format(&["ALP".into(), "BET".into()], None).unwrap();
    library.new_deck(&both.folder, "Birds").unwrap();
    let (window, mut cx) = window(cx, &library);
    // Each format: its card overview, its format.toml and its decks folder.
    for folder in [&alpha.folder, &both.folder] {
        for row in ["format-row", "overview-row", "format-toml-row", "decks-row", "decks-plus"] {
            at(&mut cx, format!("{row} {folder}"));
        }
    }
    at(&mut cx, "deck-row ALP + BET/Birds".to_owned());
    // The + is on the decks folder: a name box, Enter makes the deck.
    click(&mut cx, "decks-plus ALP".to_owned());
    let view = view(window, &mut cx);
    assert_eq!(view.read_with(&cx, |v, _| v.naming.clone()), Some(Naming::NewDeck("ALP".into())));
    at(&mut cx, "constructed-naming".to_owned());
    view.update(&mut cx, |v, cx| v.finish_naming("Burn", cx).unwrap());
    draw(&mut cx);
    assert!(library.deck("ALP/Burn").is_ok(), "{:?}", library.all_deck_keys());
    at(&mut cx, "deck-row ALP/Burn".to_owned());
    view.read_with(&cx, |v, cx| {
        assert!(matches!(v.active_tab(), Some(Tab::Deck(deck)) if deck.read(cx).key() == Some("ALP/Burn")));
        assert_eq!(v.decks_of("ALP").len(), 1);
    });
    // A click on a folder folds it.
    click(&mut cx, "decks-row ALP".to_owned());
    assert!(cx.debug_bounds("deck-row ALP/Burn").is_none());
    assert!(!view.read_with(&cx, |v, _| v.expanded.contains(&decks_folder("ALP"))));
}

#[gpui_kit::test]
fn new_format_picks_sets_and_is_named_after_them(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    view.update(&mut cx, |v, cx| {
        v.dialog = Some(SetsDialog::default());
        cx.notify();
    });
    draw(&mut cx);
    at(&mut cx, "sets-dialog".to_owned());
    view.update(&mut cx, |v, cx| {
        let codes = vec!["BET".to_owned(), "ALP".to_owned()];
        v.new_format(&codes, None, cx).unwrap();
    });
    draw(&mut cx);
    let (formats, _) = library.formats();
    assert_eq!(formats.list[0].name, "BET + ALP");
    assert!(library.format_dir("BET + ALP").join("format.toml").is_file());
    at(&mut cx, "format-row BET + ALP".to_owned());
    // Its overview opened.
    view.read_with(&cx, |v, cx| {
        assert!(matches!(v.active_tab(), Some(Tab::Overview(o)) if o.read(cx).folder() == "BET + ALP"))
    });
    // Renamed: the folder follows, and the sidebar with it.
    view.update(&mut cx, |v, cx| v.rename_format("BET + ALP", "Birds and Bolts", cx).unwrap());
    draw(&mut cx);
    assert!(library.format_dir("Birds and Bolts").join("format.toml").is_file());
    assert!(!library.format_dir("BET + ALP").exists());
    at(&mut cx, "format-row Birds and Bolts".to_owned());
}

#[gpui_kit::test]
fn each_format_has_a_card_overview_of_its_own_sets_cards(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_format(&["ALP".into()], None).unwrap();
    library.new_format(&["BET".into(), "ALP".into()], Some("Both")).unwrap();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    click(&mut cx, "overview-row ALP".to_owned());
    settle(&mut cx);
    let alpha = view.update(&mut cx, |v, cx| v.overview("ALP", cx));
    alpha.read_with(&cx, |o, _| {
        assert!(o.loaded());
        assert_eq!(o.shown, ["ALP:bolt", "ALP:bear"], "collector-number order, tokens left out");
    });
    // The grid draws a tile per card.
    at(&mut cx, "format-card ALP:bolt".to_owned());
    at(&mut cx, "format-card ALP:bear".to_owned());
    // The other format's overview: its own cards, its sets' order.
    click(&mut cx, "overview-row Both".to_owned());
    settle(&mut cx);
    let both = view.update(&mut cx, |v, cx| v.overview("Both", cx));
    both.read_with(&cx, |o, _| assert_eq!(o.shown, ["BET:owl", "ALP:bolt", "ALP:bear"]));
    at(&mut cx, "format-card BET:owl".to_owned());
    // The filter narrows it, as the set editor's Cards overview's does.
    both.update(&mut cx, |o, cx| {
        o.filters.update(cx, |f, cx| f.change(|filter| filter.colors = "U".into(), cx));
    });
    settle(&mut cx);
    both.read_with(&cx, |o, _| assert_eq!(o.shown, ["BET:owl"]));
    // Each tab is a tab of the view: two now.
    view.read_with(&cx, |v, _| assert_eq!(v.panes[0].len(), 2));
}

#[gpui_kit::test]
fn a_card_dragged_from_the_overview_onto_a_deck_in_the_sidebar_joins_its_main_deck(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let format = library.new_format(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&format.folder, "Burn").unwrap();
    let (window, mut cx) = window(cx, &library);
    click(&mut cx, "overview-row ALP".to_owned());
    settle(&mut cx);
    let (from, to) = (at(&mut cx, "format-card ALP:bolt".to_owned()), at(&mut cx, format!("deck-row {key}")));
    drag(&mut cx, from, to);
    settle(&mut cx);
    let deck = library.deck(&key).unwrap();
    assert_eq!(deck.count_of(Part::Main, "ALP:bolt"), 1, "{deck:?}");
    let view = view(window, &mut cx);
    view.read_with(&cx, |v, _| assert!(v.notice.as_deref().is_some_and(|n| n.contains("Burn")), "{:?}", v.notice));
}

#[gpui_kit::test]
fn the_overviews_decks_menu_adds_a_card_to_the_section_chosen(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let format = library.new_format(&["ALP".into()], None).unwrap();
    let burn = library.new_deck(&format.folder, "Burn").unwrap();
    library.new_deck(&format.folder, "Green").unwrap();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    click(&mut cx, "overview-row ALP".to_owned());
    settle(&mut cx);
    let overview = view.update(&mut cx, |v, cx| v.overview("ALP", cx));
    // Decks ▸ each deck of the format ▸ its three sections.
    let decks = overview.read_with(&cx, |o, _| o.menu_decks());
    assert_eq!(decks.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Burn", "Green"]);
    for part in Part::ALL {
        overview.update(&mut cx, |o, cx| o.choose_deck(&burn, "ALP:bear", part, cx));
    }
    settle(&mut cx);
    let deck = library.deck(&burn).unwrap();
    assert_eq!(Part::ALL.map(|part| deck.count_of(part, "ALP:bear")), [1, 1, 1]);
    // A deck open in a tab takes it through its preview.
    view.update(&mut cx, |v, cx| v.open_deck(&burn, cx));
    overview.update(&mut cx, |o, cx| o.choose_deck(&burn, "ALP:bolt", Part::Interest, cx));
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&burn].clone());
    assert_eq!(preview.read_with(&cx, |p, _| p.open.as_ref().unwrap().deck.count_of(Part::Interest, "ALP:bolt")), 1);
}

#[gpui_kit::test]
fn a_deck_beside_its_overview_in_a_split_takes_cards_dragged_into_a_section(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let format = library.new_format(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&format.folder, "Burn").unwrap();
    let (window, mut cx) = window(cx, &library);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1000.)));
    let view = view(window, &mut cx);
    // The deck in one tab, its format's overview in a split beside it.
    view.update(&mut cx, |v, cx| v.open_deck(&key, cx));
    view.update(&mut cx, |v, cx| {
        v.split(SplitDirection::Right, cx);
        v.open_overview("ALP", cx);
    });
    settle(&mut cx);
    view.read_with(&cx, |v, _| {
        assert_eq!(v.panes.len(), 2);
        assert!(matches!(v.pane(v.panes[0].id).unwrap().active_item(), Some(Tab::Deck(_))));
        assert!(matches!(v.pane(v.panes[1].id).unwrap().active_item(), Some(Tab::Overview(_))));
    });
    at(&mut cx, "constructed-pane 0".to_owned());
    // Dragged onto the sideboard's area in the other pane: one copy there.
    let from = at(&mut cx, "format-card ALP:bolt".to_owned());
    let to = at(&mut cx, "deck-area side".to_owned());
    drag(&mut cx, from, to);
    settle(&mut cx);
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&key].clone());
    let held = |cx: &mut VisualTestContext, part| {
        preview.read_with(cx, |p, _| p.open.as_ref().unwrap().deck.count_of(part, "ALP:bolt"))
    };
    assert_eq!(held(&mut cx, Part::Sideboard), 1);
    // And onto the main deck's empty column.
    let from = at(&mut cx, "format-card ALP:bolt".to_owned());
    let to = at(&mut cx, "deck-area main".to_owned());
    drag(&mut cx, from, to);
    settle(&mut cx);
    assert_eq!(held(&mut cx, Part::Main), 1);
    // The file follows, half a second later.
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(&mut cx);
    let deck = library.deck(&key).unwrap();
    assert_eq!((deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Sideboard, "ALP:bolt")), (1, 1));
    // A tab dragged to the other pane moves there; closing the last tab of
    // a pane closes the pane.
    let tab = at(&mut cx, "constructed-tab 0 Burn".to_owned());
    let end = at(&mut cx, "constructed-tab 1 ALP · Cards".to_owned());
    drag(&mut cx, tab, end);
    view.read_with(&cx, |v, _| {
        assert_eq!(v.panes.len(), 1, "the emptied pane closed");
        assert_eq!(v.panes[0].len(), 2);
    });
}

#[gpui_kit::test]
fn renaming_or_moving_a_deck_keeps_its_open_tab_on_it(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let alpha = library.new_format(&["ALP".into()], None).unwrap();
    let both = library.new_format(&["ALP".into(), "BET".into()], None).unwrap();
    let key = library.new_deck(&alpha.folder, "Burn").unwrap();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    view.update(&mut cx, |v, cx| v.open_deck(&key, cx));
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&key].clone());
    preview.update(&mut cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    view.update(&mut cx, |v, cx| v.rename_deck(&key, "Sligh", cx).unwrap());
    assert_eq!(preview.read_with(&cx, |p, _| p.key().map(str::to_owned)), Some("ALP/Sligh".to_owned()));
    assert_eq!(library.deck("ALP/Sligh").unwrap().count_of(Part::Main, "ALP:bolt"), 1, "saved before the rename");
    view.update(&mut cx, |v, cx| v.move_deck("ALP/Sligh", &both.folder, cx).unwrap());
    assert_eq!(preview.read_with(&cx, |p, _| p.key().map(str::to_owned)), Some("ALP + BET/Sligh".to_owned()));
    // The format renamed: its folder, and the deck's key, follow.
    view.update(&mut cx, |v, cx| v.rename_format("ALP + BET", "Mixed", cx).unwrap());
    assert_eq!(preview.read_with(&cx, |p, _| p.key().map(str::to_owned)), Some("Mixed/Sligh".to_owned()));
    draw(&mut cx);
    at(&mut cx, "deck-row Mixed/Sligh".to_owned());
    // Duplicate and delete, from the sidebar's menu.
    view.update(&mut cx, |v, cx| {
        v.start_naming(Naming::Duplicate("Mixed/Sligh".into()), cx);
        v.finish_naming("Sligh Two", cx).unwrap();
        v.delete_deck("Mixed/Sligh", cx).unwrap();
    });
    assert!(library.deck("Mixed/Sligh Two").is_ok() && library.deck("Mixed/Sligh").is_err());
    view.read_with(&cx, |v, _| {
        assert_eq!(v.deleted.len(), 1, "Recently Deleted");
        assert!(!v.open_decks().contains_key("Mixed/Sligh"), "its tab closed");
    });
}

#[gpui_kit::test]
fn a_card_outside_the_formats_sets_is_flagged_in_the_preview(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let format = library.new_format(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&format.folder, "Mixed").unwrap();
    let mut deck = library.deck(&key).unwrap();
    deck.main = vec!["4 ALP:bolt".into(), "2 BET:owl".into()];
    library.save_deck(&key, &deck).unwrap();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    view.update(&mut cx, |v, cx| v.open_deck(&key, cx));
    settle(&mut cx);
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&key].clone());
    let facts = preview.read_with(&cx, |p, _| p.facts().unwrap());
    assert_eq!(facts.illegal.len(), 1);
    assert_eq!(
        facts.illegal[0].message,
        "Owl (BET:owl) in Main Deck isn't legal in ALP: BET isn't one of its sets (ALP)."
    );
    // Its card still draws (from its own set) and the deck still plays.
    preview.read_with(&cx, |p, _| assert!(p.pool.get("BET:owl").is_some()));
    // Given the set, the format allows it.
    view.update(&mut cx, |v, cx| v.set_format_sets("ALP", &["ALP".into(), "BET".into()], cx).unwrap());
    settle(&mut cx);
    let key = view.read_with(&cx, |v, _| v.open_decks().keys().next().cloned().unwrap());
    assert_eq!(key, "ALP + BET/Mixed", "named after its sets, it follows them");
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&key].clone());
    assert!(preview.read_with(&cx, |p, _| p.facts().unwrap().illegal.is_empty()));
}

#[gpui_kit::test]
fn a_decks_toml_and_its_preview_stay_in_step(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let format = library.new_format(&["ALP".into()], None).unwrap();
    let key = library.new_deck(&format.folder, "Burn").unwrap();
    let (window, mut cx) = window(cx, &library);
    let view = view(window, &mut cx);
    view.update(&mut cx, |v, cx| v.open_deck(&key, cx));
    let preview = view.read_with(&cx, |v, _| v.open_decks()[&key].clone());
    // TOML in the tab, then typed: the preview has it.
    click(&mut cx, "constructed-tab 0 Burn".to_owned());
    preview.update(&mut cx, |_, cx| cx.emit(crate::deck_view::DeckEvent::ShowToml));
    draw(&mut cx);
    let text = view.read_with(&cx, |v, _| match v.active_tab() {
        Some(Tab::Toml(text)) => text.clone(),
        _ => panic!("the TOML shows"),
    });
    text.update(&mut cx, |t, cx| t.typed("name = 'Burn'\nmain = ['3 ALP:bolt']\ninterest = ['ALP:bear']\n", cx));
    let deck = preview.read_with(&cx, |p, _| p.open.as_ref().unwrap().deck.clone());
    assert_eq!((deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Interest, "ALP:bear")), (3, 1));
    // Text that doesn't read leaves the deck as it was, and says why.
    text.update(&mut cx, |t, cx| t.typed("main = [", cx));
    assert!(text.read_with(&cx, |t, _| t.error.clone()).is_some_and(|e| e.contains("doesn't read as a deck")));
    assert_eq!(preview.read_with(&cx, |p, _| p.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bolt")), 3);
    // An edit in the preview shows in the text; the file has both.
    preview.update(&mut cx, |p, cx| p.add_card("ALP:bolt", Part::Main, cx).unwrap());
    draw(&mut cx);
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(&mut cx);
    assert_eq!(library.deck(&key).unwrap().count_of(Part::Main, "ALP:bolt"), 4);
    assert!(text.read_with(&cx, |t, _| t.error.is_none()), "the preview's edit replaced the broken text");
}
