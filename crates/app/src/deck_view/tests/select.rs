//! Several cards selected, by the mouse and the keys, and what is done to
//! them together: dragged, moved by the menu, removed, copied, cut and
//! pasted, each one step to undo.
use super::copies::{BOLT, MOUNTAIN, burn, columns, copy, save};
use super::window::{click, deck_window, drag, draw, open};
use super::*;
use crate::deck_sections::test_row::pick_free;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, ClipboardItem, ElementId, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, SharedString, VisualTestContext, WindowHandle, point, px, size,
};

const BEAR: &str = "ALP:bear";
const PEAK: &str = "ALP:peak";

pub(super) fn bounds(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    cx.update(|window, _| window.find(id).bounds())
}

/// A click on the part of a card that shows, with keys held.
pub(super) fn click_held(cx: &mut VisualTestContext, id: SharedString, held: Modifiers) {
    let at = bounds(cx, id).origin + point(px(20.), px(3.));
    cx.simulate_click(at, held);
    draw(cx);
}

pub(super) fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

/// The cards selected, as "main ALP:bolt 0".
pub(super) fn selected(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Vec<String> {
    let group = window.update(cx, |v, _, _| v.group()).unwrap();
    let name = |slot: Slot| match slot {
        Slot::Card(key) => key,
        Slot::Basic(index) => decks::basic_name(index).to_owned(),
    };
    group.into_iter().map(|(part, slot, nth)| format!("{} {} {nth}", part.key(), name(slot))).collect()
}

pub(super) fn select(cx: &mut VisualTestContext, ids: &[SharedString]) {
    for (i, id) in ids.iter().enumerate() {
        let held = if i == 0 { Modifiers::default() } else { Modifiers::secondary_key() };
        click_held(cx, id.clone(), held);
    }
}

/// The left button down at `from`, along the way to `to`, without letting go.
pub(super) fn pull(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>, held: Modifiers) {
    let button = MouseButton::Left;
    cx.simulate_event(MouseDownEvent { button, position: from, modifiers: held, click_count: 1, first_mouse: false });
    for step in 1..=6 {
        let position = from + (to - from) * (step as f32 / 6.);
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers: held });
    }
    draw(cx);
}

pub(super) fn release(cx: &mut VisualTestContext, at: Point<Pixels>, held: Modifiers) {
    cx.simulate_event(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: held, click_count: 1 });
    draw(cx);
}

/// Four Bolts, two Bears, three Peaks and 14 Mountains; a Bolt and two
/// Mountains in the sideboard; a Giant of interest.
#[gpui_kit::test]
fn clicks_and_keys_select(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let (none, add, range) = (Modifiers::default(), Modifiers::secondary_key(), Modifiers::shift());
    let before = (open(window, cx), bounds(cx, copy("main", PEAK, 0)));
    click_held(cx, copy("main", BOLT, 1), none);
    assert_eq!(selected(window, cx), ["main ALP:bolt 1"], "that copy alone");
    assert!(cx.debug_bounds("cards-selected").is_some());
    click_held(cx, copy("main", BOLT, 3), none);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3"]);
    // Across sections, and off again.
    click_held(cx, copy("side", MOUNTAIN, 1), add);
    click_held(cx, copy("interest", "ALP:giant", 0), add);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3", "sideboard Mountain 1", "interest ALP:giant 0"]);
    click_held(cx, copy("side", MOUNTAIN, 1), add);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3", "interest ALP:giant 0"]);
    // A range in reading order, down the columns; either way.
    click_held(cx, copy("main", BOLT, 2), none);
    click_held(cx, copy("main", PEAK, 0), range);
    let reading = ["main ALP:bolt 2", "main ALP:bolt 3", "main ALP:bear 0", "main ALP:bear 1", "main ALP:peak 0"];
    assert_eq!(selected(window, cx), reading);
    click_held(cx, copy("main", BOLT, 0), range);
    assert_eq!(selected(window, cx), ["main ALP:bolt 0", "main ALP:bolt 1", "main ALP:bolt 2"], "from the same card");
    // Nothing of the deck changed, and nothing moved.
    assert_eq!((open(window, cx), bounds(cx, copy("main", PEAK, 0))), before);
    // ⌘A: the section clicked last. Escape: none.
    click_held(cx, copy("side", BOLT, 0), none);
    press(cx, "secondary-a");
    assert_eq!(selected(window, cx), ["sideboard ALP:bolt 0", "sideboard Mountain 0", "sideboard Mountain 1"]);
    press(cx, "escape");
    assert!(selected(window, cx).is_empty() && cx.debug_bounds("cards-selected").is_none());
    // A click between the cards selects none; with ⌘ it changes nothing.
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 0)]);
    let empty = bounds(cx, ("main-end", 0usize)).center();
    cx.simulate_click(empty, add);
    draw(cx);
    assert_eq!(selected(window, cx).len(), 2);
    // Nor does one on the section's top row.
    let title = bounds(cx, "main-title").center();
    cx.simulate_click(title, none);
    draw(cx);
    assert_eq!(selected(window, cx).len(), 2);
    cx.simulate_click(empty, none);
    draw(cx);
    assert!(selected(window, cx).is_empty());
}

#[gpui_kit::test]
fn a_drag_of_one_selected_takes_all_and_undoes_in_one(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    // To another column, together, in reading order.
    let group = [copy("main", MOUNTAIN, 5), copy("main", BOLT, 1), copy("main", BOLT, 2)];
    select(cx, &group);
    drag(cx, copy("main", BOLT, 2), ("main-end", 1usize));
    let want = [
        vec!["2 ALP:bolt"],
        vec!["2 ALP:bear", "2 ALP:bolt", "1 Mountain"],
        vec!["3 ALP:peak"],
        vec!["7 Mountain"],
        vec!["6 Mountain"],
    ];
    assert_eq!(columns(window, cx, Part::Main), want);
    assert_eq!(selected(window, cx), ["main ALP:bolt 2", "main ALP:bolt 3", "main Mountain 0"], "still those");
    // On to another section, a new column there.
    drag(cx, copy("main", BOLT, 3), "side-new");
    assert_eq!(columns(window, cx, Part::Sideboard).last().unwrap(), &["2 ALP:bolt", "1 Mountain"]);
    assert_eq!(open(window, cx).part_count(Part::Main), 20);
    // A card that isn't selected goes alone.
    drag(cx, copy("main", BEAR, 0), "interest-new");
    assert_eq!(open(window, cx).part_count(Part::Interest), 2);
    assert!(selected(window, cx).is_empty());
    for _ in 0..3 {
        press(cx, "secondary-z");
    }
    assert!(open(window, cx).cards() == first.cards(), "three steps");
    save(cx);
    assert_eq!(fixture.deck_file(&key).to_toml(), first.to_toml());
    // Into a free section: as they lay to each other. There a click and a
    // right-click are the top card's alone.
    pick_free(cx, "main");
    let top = bounds(cx, copy("main", BOLT, 3)).center();
    cx.simulate_mouse_down(top, MouseButton::Right, Modifiers::default());
    draw(cx);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3"]);
    press(cx, "escape");
    let two = [copy("main", BOLT, 3), copy("main", BEAR, 1)];
    select(cx, &two);
    assert_eq!(selected(window, cx), ["main ALP:bear 1", "main ALP:bolt 3"], "from the top");
    let lie = |cx: &mut VisualTestContext, a: &SharedString, b: &SharedString| {
        bounds(cx, b.clone()).origin - bounds(cx, a.clone()).origin
    };
    let was = lie(cx, &two[0], &two[1]);
    let from = bounds(cx, two[1].clone()).center();
    cx.update(|window, cx| window.drag(from, from + point(px(400.), px(120.)), cx));
    draw(cx);
    assert_eq!(selected(window, cx), ["main ALP:bear 1", "main ALP:bolt 3"], "from the top");
    let now = lie(cx, &two[0], &two[1]);
    assert!((now.x - was.x).abs() < px(1.) && (now.y - was.y).abs() < px(1.), "{was:?} {now:?}");
    assert_eq!(open(window, cx).part_count(Part::Main), first.part_count(Part::Main));
}

#[gpui_kit::test]
fn the_pointer_shows_a_stack_with_the_count(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (_, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 0), copy("side", MOUNTAIN, 0)]);
    let from = bounds(cx, copy("main", BEAR, 0)).center();
    let to = from + point(px(200.), px(60.));
    pull(cx, from, to, Modifiers::default());
    assert!(cx.debug_bounds("dragging 3").is_some());
    release(cx, to, Modifiers::default());
}

#[gpui_kit::test]
fn delete_and_double_click(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    select(cx, &[copy("main", BOLT, 0), copy("main", MOUNTAIN, 3), copy("side", BOLT, 0)]);
    press(cx, "delete");
    let deck = open(window, cx);
    let bolts = Part::ALL.map(|part| deck.count_of(part, BOLT));
    assert_eq!((bolts, deck.basics.mountain), ([3, 0, 0], 13));
    press(cx, "secondary-z");
    assert!(open(window, cx).cards() == first.cards());
    // − on a card of the selection leaves the others selected.
    select(cx, &[copy("main", BOLT, 0), copy("main", BOLT, 2), copy("main", BEAR, 0)]);
    let at = bounds(cx, copy("main", BOLT, 2)).origin + point(px(20.), px(3.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    draw(cx);
    cx.update(|window, cx| window.within(copy("main", BOLT, 2)).click("minus", cx));
    draw(cx);
    assert_eq!(selected(window, cx), ["main ALP:bolt 0", "main ALP:bear 0"]);
    // A double-click moves that copy, however many are selected.
    cx.update(|window, cx| window.double_click(copy("main", BEAR, 1), cx));
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Sideboard, BEAR), 1);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 3);
}

/// Opens the right-click menu on `id` and chooses its `item`th row.
fn menu(cx: &mut VisualTestContext, id: impl Into<ElementId>, item: usize) {
    let id = id.into();
    let at = bounds(cx, id).origin + point(px(20.), px(3.));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

#[gpui_kit::test]
fn the_menu_acts_on_all_selected(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let labels = |cx: &mut VisualTestContext| {
        let [moves, rest] = window.update(cx, |v, _, _| v.group_items()).unwrap();
        moves.into_iter().chain(rest).map(|(label, _)| label).collect::<Vec<_>>()
    };
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 1), copy("side", BOLT, 0)]);
    assert_eq!(
        labels(cx),
        [
            "Move 3 Cards to Main Deck",
            "Move 3 Cards to Sideboard",
            "Move 3 Cards to Cards of Interest",
            "Duplicate 3 Cards",
            "Copy",
            "Cut",
            "Remove 3 Cards"
        ]
    );
    menu(cx, copy("main", BEAR, 1), 3);
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Sideboard, BOLT), deck.count_of(Part::Sideboard, BEAR)), (2, 1));
    assert_eq!(selected(window, cx).len(), 3, "the one there already too");
    // On a card that isn't selected: that one is, alone. Its menu's Remove
    // This Copy.
    menu(cx, copy("main", BOLT, 1), 3);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 2);
    // A column's heading: Select Column.
    menu(cx, ("main-heading", 2usize), 0);
    let all = selected(window, cx);
    assert_eq!((all.len(), all[0].as_str(), all[16].as_str()), (17, "main ALP:peak 0", "main Mountain 13"));
    // Select All Copies: in that section.
    window
        .update(cx, |v, _, cx| {
            let bolt = Target { part: Part::Main, slot: Slot::Card(BOLT.into()), nth: 1 };
            v.act(&bolt, CardAction::SelectCopies, cx).unwrap();
        })
        .unwrap();
    assert_eq!(selected(window, cx), ["main ALP:bolt 0", "main ALP:bolt 1"]);
}

#[gpui_kit::test]
fn cards_are_copied_cut_and_pasted(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    window.update(cx, |v, _, cx| v.add_card("\"Lightning Bolt\"", Part::Main, cx).unwrap()).unwrap();
    draw(cx);
    select(
        cx,
        &[
            copy("main", BOLT, 0),
            copy("main", BOLT, 1),
            copy("main", "\"Lightning Bolt\"", 0),
            copy("side", MOUNTAIN, 0),
        ],
    );
    press(cx, "secondary-c");
    let text = cx.read_from_clipboard().unwrap().text().unwrap();
    assert_eq!(text, "Deck\n2 Bolt\n1 Lightning Bolt\n\nSideboard\n1 Mountain\n");
    // Pasted beside them: each to its section, and selected.
    press(cx, "secondary-v");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, BOLT), deck.side_basics.mountain), (6, 3));
    assert_eq!(deck.count_of(Part::Main, "\"Lightning Bolt\""), 2);
    assert_eq!(selected(window, cx).len(), 4);
    press(cx, "secondary-z");
    // Cut: one step, and the clipboard has them.
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 0)]);
    press(cx, "secondary-x");
    assert_eq!(open(window, cx).part_count(Part::Main), first.part_count(Part::Main) + 1 - 2);
    // From one section, they go to the section in focus.
    click_held(cx, copy("side", BOLT, 0), Modifiers::default());
    press(cx, "secondary-v");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Sideboard, BOLT), deck.count_of(Part::Sideboard, BEAR)), (2, 1));
    for _ in 0..2 {
        press(cx, "secondary-z");
    }
    press(cx, "escape");
    // A deck list from another program: known cards, a land and a name.
    let list = "4 Giant\n2 Island\n1 Counterspell\n\nSideboard\n1 Snowy Peak\n";
    cx.write_to_clipboard(ClipboardItem::new_string(list.into()));
    press(cx, "secondary-v");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "ALP:giant"), deck.basics.island), (4, 2));
    assert_eq!((deck.count_of(Part::Main, "\"Counterspell\""), deck.count_of(Part::Sideboard, PEAK)), (1, 1));
    let notice = window.update(cx, |v, _, _| v.notice.clone()).unwrap().unwrap();
    assert_eq!(notice, "1 card isn't in the collection's sets: kept by name.");
    // Other words, and what the sidebar copies, are no cards.
    let now = open(window, cx);
    for item in [
        ClipboardItem::new_string("Remember the milk".into()),
        ClipboardItem::new_string_with_json_metadata("Burn".into(), vec!["a deck"]),
    ] {
        cx.write_to_clipboard(item);
        press(cx, "secondary-v");
        assert_eq!(open(window, cx), now);
        assert!(window.update(cx, |v, _, _| v.error.is_some()).unwrap());
    }
}

#[gpui_kit::test]
fn a_box_selects_what_it_touches(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let none = Modifiers::default();
    // From under the first column, up over the last Bolt and to the Bears.
    let (bolt, bear) = (bounds(cx, copy("main", BOLT, 3)), bounds(cx, copy("main", BEAR, 1)));
    let from = point(bolt.left() + px(10.), bolt.bottom() + px(6.));
    let to = point(bear.left() + px(10.), bear.top() + px(20.));
    pull(cx, from, to, none);
    // The Bear is as high up as the second Bolt.
    let want = ["main ALP:bolt 1", "main ALP:bolt 2", "main ALP:bolt 3", "main ALP:bear 1"];
    assert_eq!(selected(window, cx), want);
    // Drawn smaller again, it lets go of them.
    cx.simulate_event(MouseMoveEvent {
        position: from + point(px(20.), px(-8.)),
        pressed_button: Some(MouseButton::Left),
        modifiers: none,
    });
    draw(cx);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3"]);
    release(cx, from, none);
    assert_eq!(selected(window, cx), ["main ALP:bolt 3"], "it stays when the box goes");
    // With Shift it adds.
    let side = bounds(cx, copy("side", MOUNTAIN, 1));
    let from = point(side.right() + px(2.), side.bottom() + px(4.));
    let to = side.center();
    pull(cx, from, to, Modifiers::shift());
    release(cx, to, Modifiers::shift());
    assert_eq!(selected(window, cx), ["main ALP:bolt 3", "sideboard Mountain 1"]);
    // One started on a card drags the card.
    let count = open(window, cx).part_count(Part::Main);
    drag(cx, copy("main", BEAR, 0), "main-new");
    assert_eq!(open(window, cx).part_count(Part::Main), count);
    click(cx, copy("main", BOLT, 3));
    assert_eq!(selected(window, cx).len(), 1);
}

#[gpui_kit::test]
fn a_box_held_at_the_edge_scrolls_on(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Tall").unwrap();
    let mut deck = fixture.deck_file(&key);
    deck.main = vec!["4 ALP:bolt".into(), "4 ALP:bear".into()];
    deck.sideboard = vec!["4 ALP:peak".into()];
    deck.interest = vec!["4 ALP:giant".into()];
    fixture.library.save_deck(&key, &deck).unwrap();
    let (window, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1000.), px(500.)));
    draw(cx);
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    let bolt = bounds(cx, copy("main", BOLT, 0));
    // Between the first two columns, down to the bottom edge, and held.
    let from = point(bolt.right() + px(3.), bolt.top() + px(2.));
    let to = point(bolt.left() + px(30.), px(495.));
    pull(cx, from, to, Modifiers::default());
    let offset = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| v.deck_scroll.offset().y).unwrap();
    let was = selected(window, cx).len();
    for _ in 0..200 {
        cx.executor().advance_clock(crate::deck_sections::select::TICK);
        draw(cx);
    }
    let bottom = window.update(cx, |v, _, _| -v.deck_scroll.max_offset().y).unwrap();
    assert!(offset(cx) == bottom && bottom < px(-100.), "to the end: {:?} of {bottom:?}", offset(cx));
    let all = selected(window, cx);
    assert!(all.len() > was, "{was} then {all:?}");
    assert!(all.contains(&"interest ALP:giant 3".to_owned()) && all.contains(&"main ALP:bolt 0".to_owned()));
    // Let go: it stops.
    release(cx, to, Modifiers::default());
    window.update(cx, |v, _, _| v.deck_scroll.set_offset(point(px(0.), px(0.)))).unwrap();
    for _ in 0..5 {
        cx.executor().advance_clock(crate::deck_sections::select::TICK);
        draw(cx);
    }
    assert_eq!((offset(cx), selected(window, cx).len()), (px(0.), all.len()));
}
