//! Several cards at once between the parts of Constructed: from a deck's
//! preview and a collection's Cards overview to a deck in the sidebar, to
//! one in another pane, by the menus and the clipboard; and the overview's
//! own selection.
use card::decks::{DeckFile, Part};
use card::play::Library;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use super::super::Workspace;
use super::super::pane_group::SplitDirection;
use super::ConstructedEvent;
use super::folder_tests::notice;
use super::tests::{at, drag, draw, library, overview, preview, settle, window};
use crate::deck_sections::eye::Eye;

/// Alpha's collection with Burn (4 bolts and 4 cards with only a name; a bear
/// in the sideboard) and Bears (empty), and a set of 60 cards of its own.
fn decks() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    let root = dir.path().join("Many");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = 'Many'\ncode = 'MNY'\n").unwrap();
    for n in 1..=60 {
        let text = format!("name='Card {n}'\ntype_line='Instant'\nmana_cost='{{R}}'\ncollector_number='{n}'");
        std::fs::write(root.join(format!("card/c{n}.toml")), text).unwrap();
    }
    let many = card::play::Candidate { path: root, name: "Many".into(), code: "MNY".into() };
    library.register(&[many]).unwrap();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_collection(&["MNY".into()], None).unwrap();
    let main = vec!["4 ALP:bolt".into(), "4 \"Lightning Bolt\"".into()];
    let burn = DeckFile { main, sideboard: vec!["1 ALP:bear".into()], ..Default::default() };
    library.new_deck_from_in("ALP", "", "Burn", &burn).unwrap();
    library.new_deck_from_in("ALP", "", "Bears", &DeckFile::default()).unwrap();
    (dir, library)
}

fn click(cx: &mut VisualTestContext, selector: &str, held: Modifiers) {
    let at = at(cx, selector.to_owned());
    cx.simulate_click(at, held);
    draw(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn count(library: &Library, key: &str, part: Part, card: &str) -> u32 {
    library.deck(key).unwrap().count_of(part, card)
}

/// Opens Burn with all of its main deck selected.
fn burn_selected(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Burn", window, cx));
    settle(cx);
    let deck = preview(view, "ALP/Burn", cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-a");
    assert_eq!(deck.read_with(cx, |deck, _| deck.group().len()), 8);
}

#[gpui_kit::test]
fn a_decks_cards_are_copied_to_a_deck_in_the_sidebar(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    burn_selected(&view, cx);
    // A closed deck: one change, one step of it. Burn keeps its cards.
    let area = cx.debug_bounds("deck-area main").unwrap();
    let from = cx.update(|window, _| {
        use gpui_kit::test::TestWindowExt as _;
        window.find(gpui_kit::SharedString::from("deck-tile-main-ALP:bolt")).bounds().center()
    });
    assert!(area.contains(&from));
    let to = at(cx, "deck-row ALP/Bears".to_owned());
    drag(cx, from, to);
    settle(cx);
    assert_eq!(notice(&view, cx), "Added 8 cards to Bears (Main Deck).");
    assert_eq!(library.deck("ALP/Bears").unwrap().main, ["4 ALP:bolt", "4 \"Lightning Bolt\""]);
    assert_eq!(count(&library, "ALP/Burn", Part::Main, "ALP:bolt"), 4);
    // Onto its own row: nothing.
    let own = at(cx, "deck-row ALP/Burn".to_owned());
    drag(cx, from, own);
    settle(cx);
    assert_eq!(preview(&view, "ALP/Burn", cx).read_with(cx, |deck, _| deck.group().len()), 8);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Bears", window, cx));
    settle(cx);
    let bears = preview(&view, "ALP/Bears", cx);
    cx.update(|window, cx| bears.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-z");
    bears.update(cx, |deck, cx| deck.save_now(cx));
    assert_eq!(library.deck("ALP/Bears").unwrap().main.len(), 0, "taken back in one step");
}

#[gpui_kit::test]
fn cards_go_between_decks_by_the_clipboard_and_the_sidebars_stays_its_own(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    burn_selected(&view, cx);
    press(cx, "secondary-c");
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Bears", window, cx));
    settle(cx);
    let bears = preview(&view, "ALP/Bears", cx);
    // In the sidebar the keys are the rows': cards aren't pasted as a deck.
    view.update_in(cx, |this, window, cx| {
        this.tree_selected = this.deck_file("ALP/Bears");
        this.tree_focus.focus(window, cx);
    });
    press(cx, "secondary-v");
    assert!(notice(&view, cx).starts_with("Copy a deck"), "{}", notice(&view, cx));
    assert_eq!(library.all_deck_keys().len(), 2);
    cx.update(|window, cx| bears.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-v");
    bears.update(cx, |deck, cx| deck.save_now(cx));
    assert_eq!(library.deck("ALP/Bears").unwrap().main, ["4 ALP:bolt", "4 \"Lightning Bolt\""]);
    // A row copied in the sidebar isn't cards, and pastes there still.
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    press(cx, "secondary-c");
    cx.update(|window, cx| bears.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-v");
    bears.update(cx, |deck, cx| deck.save_now(cx));
    assert_eq!(count(&library, "ALP/Bears", Part::Main, "ALP:bolt"), 4);
    assert_eq!(library.deck("ALP/Bears").unwrap().main.len(), 2);
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    press(cx, "secondary-v");
    assert_eq!(library.all_deck_keys().len(), 3, "a copy of the deck");
}

#[gpui_kit::test]
fn the_overview_selects_and_adds_together(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = opened.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &ConstructedEvent, _| {
            if let ConstructedEvent::Open(path) = event {
                log.borrow_mut().push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        })
        .detach()
    });
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Bears", window, cx));
    settle(cx);
    view.update_in(cx, |this, window, cx| {
        this.split(SplitDirection::Right, window, cx);
        this.open_format_cards("ALP", window, cx);
    });
    settle(cx);
    let cards = overview(&view, "ALP", cx);
    let selected = |cx: &mut VisualTestContext| cards.read_with(cx, |o, _| o.selected());
    // A click selects, a double-click opens.
    click(cx, "format-card ALP:bear", Modifiers::default());
    assert_eq!(selected(cx), ["ALP:bear"]);
    assert!(opened.borrow().is_empty());
    click(cx, "format-card ALP:bolt", Modifiers::secondary_key());
    assert_eq!(selected(cx), ["ALP:bolt", "ALP:bear"]);
    assert!(cx.debug_bounds("cards-selected").is_some());
    // Both to the sideboard of the deck in the other pane, one step.
    let (from, to) = (at(cx, "format-card ALP:bear".to_owned()), at(cx, "deck-area side".to_owned()));
    drag(cx, from, to);
    settle(cx);
    let bears = preview(&view, "ALP/Bears", cx);
    let held = |cx: &mut VisualTestContext| {
        let deck = bears.read_with(cx, |deck, _| DeckFile::parse(&deck.text().unwrap()).unwrap());
        Part::ALL.map(|part| deck.part_count(part))
    };
    assert_eq!(held(cx), [0, 2, 0]);
    bears.update(cx, |deck, cx| deck.step_back(false, cx));
    assert_eq!(held(cx), [0, 0, 0]);
    // On its row in the sidebar: the main deck.
    let (from, to) = (at(cx, "format-card ALP:bolt".to_owned()), at(cx, "deck-row ALP/Bears".to_owned()));
    drag(cx, from, to);
    settle(cx);
    assert_eq!(held(cx), [2, 0, 0]);
    // Add to Deck ▸ Bears ▸ Cards of Interest.
    cards.update(cx, |o, cx| o.choose_deck("ALP/Bears", Part::Interest, 1, cx));
    settle(cx);
    assert_eq!(held(cx), [2, 0, 2]);
    // Four of each into one section in a single undoable edit.
    cards.update(cx, |o, cx| o.choose_deck("ALP/Bears", Part::Sideboard, 4, cx));
    settle(cx);
    assert_eq!(held(cx), [2, 8, 2]);
    for key in ["ALP:bear", "ALP:bolt"] {
        let file = bears.read_with(cx, |deck, _| DeckFile::parse(&deck.text().unwrap()).unwrap());
        assert_eq!(file.count_of(Part::Sideboard, key), 4);
    }
    bears.update(cx, |deck, cx| deck.step_back(false, cx));
    assert_eq!(held(cx), [2, 0, 2]);
    // A double-click opens the card; so does Enter.
    let bolt = at(cx, "format-card ALP:bolt".to_owned());
    for click_count in [1, 2] {
        let (button, position, modifiers) = (MouseButton::Left, bolt, Modifiers::default());
        cx.simulate_event(gpui_kit::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        cx.simulate_event(gpui_kit::MouseUpEvent { button, position, modifiers, click_count });
    }
    press(cx, "enter");
    assert_eq!(*opened.borrow(), ["bolt.toml", "bolt.toml"]);
}

#[gpui_kit::test]
fn the_overviews_keys_and_box_reach_past_the_view(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    cx.simulate_resize(size(px(1500.), px(700.)));
    view.update_in(cx, |this, window, cx| this.open_format_cards("MNY", window, cx));
    settle(cx);
    let cards = overview(&view, "MNY", cx);
    let selected = |cx: &mut VisualTestContext| {
        let keys = cards.read_with(cx, |o, _| o.selected());
        keys.into_iter().map(|key| key.trim_start_matches("MNY:c").parse::<usize>().unwrap()).collect::<Vec<_>>()
    };
    let across = cards.read_with(cx, |o, _| o.columns_drawn());
    click(cx, "format-card MNY:c2", Modifiers::default());
    press(cx, "right");
    assert_eq!(selected(cx), [3]);
    press(cx, "down");
    assert_eq!(selected(cx), [3 + across]);
    press(cx, "up left shift-right shift-right");
    assert_eq!(selected(cx), [2, 3, 4]);
    press(cx, "up");
    assert_eq!(selected(cx), [4], "no row above");
    click(cx, "format-card MNY:c1", Modifiers::shift());
    assert_eq!(selected(cx), [1, 2, 3, 4]);
    press(cx, "secondary-a");
    assert_eq!(selected(cx).len(), 60);
    // Typing in the search box leaves the selection's keys alone, and what
    // it hides isn't selected.
    cards.update(cx, |o, cx| o.filters.update(cx, |f, cx| f.set_search("Card 5".into(), false, cx)));
    settle(cx);
    assert_eq!(selected(cx), [5, 15, 25, 35, 45, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59]);
    cards.update(cx, |o, cx| o.filters.update(cx, |f, cx| f.set_search(String::new(), false, cx)));
    settle(cx);
    press(cx, "escape");
    assert!(selected(cx).is_empty());
    // A box from between the first two columns to the bottom edge, held:
    // the first column to its end, rows that scrolled away too.
    let first = cx.debug_bounds("format-card MNY:c1").unwrap();
    let from = point(first.right() + px(4.), first.top() + px(20.));
    let to = point(first.left() + px(20.), px(690.));
    let button = MouseButton::Left;
    let none = Modifiers::default();
    cx.simulate_event(gpui_kit::MouseDownEvent {
        button,
        position: from,
        modifiers: none,
        click_count: 1,
        first_mouse: false,
    });
    for step in 1..=5 {
        let position = from + (to - from) * (step as f32 / 5.);
        cx.simulate_event(gpui_kit::MouseMoveEvent { position, pressed_button: Some(button), modifiers: none });
    }
    draw(cx);
    let some = selected(cx);
    assert!(!some.is_empty() && some.iter().all(|n| n % across == 1), "{some:?}");
    for _ in 0..600 {
        cx.executor().advance_clock(crate::deck_sections::select::TICK);
        draw(cx);
    }
    cx.simulate_event(gpui_kit::MouseUpEvent { button, position: to, modifiers: none, click_count: 1 });
    draw(cx);
    let column: Vec<usize> = (1..=60).filter(|n| n % across == 1).collect();
    assert_eq!(selected(cx), column);
    // A click beside the cards: none.
    let last = cx.debug_bounds(Box::leak(format!("format-card MNY:c{}", column.last().unwrap()).into_boxed_str()));
    let last = last.unwrap();
    cx.simulate_click(point(last.left() - px(8.), last.center().y), none);
    draw(cx);
    assert!(selected(cx).is_empty());
}

#[gpui_kit::test]
fn an_overviews_card_lands_in_a_free_section_where_its_ghost_was(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Bears", window, cx));
    settle(cx);
    // The deck in two panes, the overview in a third.
    view.update_in(cx, |this, window, cx| {
        this.split(SplitDirection::Right, window, cx);
        this.open_deck("ALP/Bears", window, cx);
        this.split(SplitDirection::Right, window, cx);
        this.open_format_cards("ALP", window, cx);
    });
    cx.simulate_resize(size(px(2400.), px(1300.)));
    settle(cx);
    let bears = preview(&view, "ALP/Bears", cx);
    bears.update(cx, |deck, cx| {
        for part in Part::ALL {
            deck.arrange(part, Some(card::decks::Sort::Custom), Some(card::decks::Spread::Free), cx).unwrap();
        }
    });
    settle(cx);
    // As the panes' ids are.
    let find = |cx: &mut VisualTestContext, pane: usize, id: gpui_kit::SharedString| {
        cx.update(|window, _| window.within(("pane", pane)).find(id).bounds())
    };
    for n in [0, 1] {
        // The second time panned and zoomed, which is the deck's, in both.
        if n == 1 {
            bears.update(cx, |deck, cx| {
                deck.eyes.set(Part::Main, Eye { pan: (40., 15.), zoom: 0.7 });
                cx.notify();
            });
            settle(cx);
        }
        let field = find(cx, n, "main-free".into());
        let from = at(cx, "format-card ALP:bolt".to_owned()) + point(px(20.), px(-30.));
        let to = field.origin + point(px(170.), px(120. + 20. * n as f32));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for step in 1..=5 {
            let way = from + (to - from) * (step as f32 / 5.);
            cx.simulate_mouse_move(way, Some(MouseButton::Left), Modifiers::default());
        }
        draw(cx);
        let ghost = cx.debug_bounds("deck-ghost").unwrap();
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        draw(cx);
        let nth = if n == 0 { String::new() } else { format!("#{}", n + 1) };
        let id = gpui_kit::SharedString::from(format!("deck-tile-main-ALP:bolt{nth}"));
        let tile = find(cx, n, id);
        let near = |a: gpui_kit::Pixels, b: gpui_kit::Pixels| (a - b).abs() < px(0.2);
        let there = near(tile.left(), ghost.left()) && near(tile.top(), ghost.top());
        assert!(there && near(tile.size.width, ghost.size.width), "{tile:?} is not at {ghost:?}");
    }
}

#[gpui_kit::test]
fn a_collection_without_sets_says_so(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let cards = overview(&view, "ALP", cx);
    cards.read_with(cx, |o, _| assert!(o.nothing_shown().starts_with("No card matches")));
    let file = library.collection_dir("ALP").join("format.toml");
    std::fs::write(&file, "sets = []\n").unwrap();
    cards.update(cx, |o, cx| o.collection_changed(cx));
    settle(cx);
    cards.read_with(cx, |o, _| {
        assert!(o.nothing_shown().starts_with("This collection has no sets"), "{}", o.nothing_shown())
    });
}

#[gpui_kit::test]
fn space_types_in_a_field_and_a_tab_keeps_its_view(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Burn", window, cx));
    settle(cx);
    let burn = preview(&view, "ALP/Burn", cx);
    let held = |cx: &mut VisualTestContext| burn.read_with(cx, |deck, _| deck.eyes.is_held());
    let over = cx.update(|window, _| window.find("main-frame").bounds()).center();
    // The search box has the focus, the pointer is over the main deck.
    view.update_in(cx, |this, window, cx| this.filter.focus_handle(cx).focus(window, cx));
    cx.simulate_mouse_move(over, None, Modifiers::default());
    draw(cx);
    cx.simulate_input("red rush");
    draw(cx);
    assert!(!held(cx));
    assert_eq!(view.read_with(cx, |this, cx| this.filter.read(cx).value().to_string()), "red rush");
    // With the focus on the sidebar it pans, and the focus goes back after.
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    draw(cx);
    let space = gpui_kit::Keystroke::parse("space").unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: space.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    draw(cx);
    assert!(held(cx));
    // Let go of before the button, it still pans until that is up.
    let pan = |cx: &mut VisualTestContext| burn.read_with(cx, |deck, _| deck.eyes.of(Part::Main).pan.0);
    let (left, step) = (Some(MouseButton::Left), point(px(20.), px(0.)));
    cx.simulate_mouse_down(over, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(over + step, left, Modifiers::default());
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: space });
    draw(cx);
    cx.simulate_mouse_move(over + step * 2., left, Modifiers::default());
    draw(cx);
    assert!(held(cx) && (pan(cx) - 40.).abs() < 0.5, "{}", pan(cx));
    cx.simulate_mouse_up(over + step * 2., MouseButton::Left, Modifiers::default());
    draw(cx);
    assert!(!held(cx) && view.update_in(cx, |this, window, _| this.tree_focus.is_focused(window)));
    // Another tab and back: as it was seen. Another view of the deck, later:
    // as at first.
    let eye = Eye { pan: (-30., 12.), zoom: 0.8 };
    burn.update(cx, |deck, _| deck.eyes.set(Part::Main, eye));
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Bears", window, cx));
    settle(cx);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Burn", window, cx));
    settle(cx);
    assert_eq!(preview(&view, "ALP/Burn", cx).read_with(cx, |deck, _| deck.eyes.of(Part::Main)), eye);
}
