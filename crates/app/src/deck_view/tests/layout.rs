//! Sort and Layout as two dropdowns, worked with the mouse and the keys in
//! every combination: what is drawn where before and after, a drag in a
//! sorted free section, one step of undo each, and a window that gets wider
//! or narrower.
use super::copies::{BOLT, MOUNTAIN, burn, columns, copy, save};
use super::select::{bounds, click_held, press, pull, release, selected};
use super::window::{click, draw, open};
use super::*;
use crate::deck_sections::eye::Eye;
use crate::deck_sections::test_row::{pick_layout, pick_sort};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, VisualTestContext, WindowHandle, point, px,
    size,
};

const COST: usize = 0;
const COLOR: usize = 1;
const CUSTOM: usize = 2;
const COLUMNS: usize = 0;
const FREE: usize = 1;
const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
const CARDS: [(&str, usize); 4] = [(BOLT, 4), ("ALP:bear", 2), ("ALP:peak", 3), (MOUNTAIN, 14)];

fn is(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> (Sort, Spread) {
    let main = open(window, cx).layout.main;
    (main.sort, main.spread)
}

fn resize(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(size(px(width), px(4000.)));
    draw(cx);
    draw(cx);
}

/// Where the top left of every card of the main deck is on the screen.
fn drawn(cx: &mut VisualTestContext) -> Vec<(String, Point<Pixels>)> {
    let ids = CARDS.into_iter().flat_map(|(key, n)| (0..n).map(move |nth| copy("main", key, nth)));
    // One out of sight, in a narrow window, isn't drawn.
    let place = |id: gpui_kit::SharedString| {
        let at = cx.update(|window, _| window.try_find(id.clone()).map(|tile| tile.bounds().origin))?;
        Some((id.to_string(), at))
    };
    ids.filter_map(place).collect()
}

/// Drags what is `at` by `by`, as a hand does: a little first, which is when
/// it is taken up.
fn carry(cx: &mut VisualTestContext, at: Point<Pixels>, by: Point<Pixels>) {
    let first = point(px(3.), px(0.));
    let button = MouseButton::Left;
    let down = MouseDownEvent { button, position: at, modifiers: NONE, click_count: 1, first_mouse: false };
    cx.simulate_event(down);
    for position in [at + first, at + first + by * 0.5, at + first + by] {
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers: NONE });
        draw(cx);
    }
    release(cx, at + first + by, NONE);
}

#[track_caller]
fn same(a: &[(String, Point<Pixels>)], b: &[(String, Point<Pixels>)]) {
    assert_eq!(a.len(), b.len());
    for ((id, a), (other, b)) in a.iter().zip(b) {
        let near = (a.x - b.x).abs() <= px(1.) && (a.y - b.y).abs() <= px(1.);
        assert!(id == other && near, "{id} was at {a:?}, is at {b:?}");
    }
}

/// No column of cards lies on another: cards that meet are one's pile.
fn apart(cx: &mut VisualTestContext) {
    let ids = CARDS.into_iter().flat_map(|(key, n)| (0..n).map(move |nth| copy("main", key, nth)));
    let shown = |id| cx.update(|window, _| window.try_find(id).map(|tile| tile.bounds()));
    let cards: Vec<_> = ids.filter_map(shown).collect();
    for (i, a) in cards.iter().enumerate() {
        for b in &cards[i + 1..] {
            let beside = (a.left() - b.left()).abs() > px(1.);
            assert!(!beside || !a.intersects(b), "{a:?} {b:?}");
        }
    }
}

fn undo(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, keys: &str) {
    window.update(cx, |v, window, cx| gpui_kit::Focusable::focus_handle(v, cx).focus(window, cx)).unwrap();
    press(cx, keys);
}

#[gpui_kit::test]
fn every_sort_goes_with_either_layout_and_each_pick_is_one_step(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let mut steps = vec![open(window, cx).layout];
    let sorts = [(COLOR, Sort::Color), (COST, Sort::Cost), (CUSTOM, Sort::Custom), (COLOR, Sort::Color)];
    for (layout, spread) in [(FREE, Spread::Free), (COLUMNS, Spread::Columns), (FREE, Spread::Free)] {
        let (before, held) = (drawn(cx), open(window, cx));
        let sort = is(window, cx).0;
        pick_layout(cx, "main", layout);
        assert_eq!(is(window, cx), (sort, spread), "the layout alone");
        same(&before, &drawn(cx));
        steps.push(open(window, cx).layout);
        for (item, sort) in sorts {
            pick_sort(cx, "main", item);
            assert_eq!(is(window, cx), (sort, spread), "the sort alone");
            apart(cx);
            steps.push(open(window, cx).layout);
        }
        assert_eq!(open(window, cx).part_count(Part::Main), held.part_count(Part::Main));
    }
    steps.dedup();
    let last = steps.len() - 1;
    for step in (0..last).rev() {
        undo(window, cx, "secondary-z");
        assert!(open(window, cx).layout == steps[step], "back to {step}");
    }
    for step in &steps[1..] {
        undo(window, cx, "secondary-shift-z");
        assert!(open(window, cx).layout == *step);
    }
}

#[gpui_kit::test]
fn cards_stay_where_they_are_drawn_from_columns_to_free_and_back(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "main", CUSTOM);
    // A gap in the row, and a card two rows down.
    let cell = |row, column| To::Cell(card::deck_rows::Cell { row, column, index: 0, per_row: 8 });
    for (nth, to) in [(3, cell(0, 7)), (2, cell(3, 1))] {
        let bolt = decks::CopyAt { part: Part::Main, slot: Slot::Card(BOLT.into()), nth };
        window
            .update(cx, |v, _, cx| v.edit(cx, |deck, cards| deck.move_copies(&[bolt], Part::Main, to, cards).map(drop)))
            .unwrap()
            .unwrap();
        draw(cx);
    }
    for (width, zoom) in [(1600., 100), (1100., 100), (700., 100), (520., 100), (1300., 125), (1300., 80)] {
        cx.update(|_, cx| crate::zoom::set(zoom, cx));
        resize(cx, width);
        let (before, was) = (drawn(cx), open(window, cx).layout);
        pick_layout(cx, "main", FREE);
        same(&before, &drawn(cx));
        apart(cx);
        save(cx);
        assert_eq!(fixture.deck_file(&key).layout, open(window, cx).layout, "as the file has it");
        // Wider or narrower, the cards lie to each other as they did.
        resize(cx, 900.);
        apart(cx);
        resize(cx, width);
        same(&before, &drawn(cx));
        pick_layout(cx, "main", COLUMNS);
        same(&before, &drawn(cx));
        assert!(open(window, cx).layout == was, "exactly as it was, at {width} and {zoom}%");
    }
}

#[gpui_kit::test]
fn a_card_dragged_in_a_sorted_free_section_stays_there_and_no_other_moves(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    resize(cx, 1100.);
    pick_sort(cx, "main", COLOR);
    pick_layout(cx, "main", FREE);
    // Panned and zoomed, as in any free section.
    let eye = Eye { pan: (30., 10.), zoom: 0.9 };
    window
        .update(cx, |v, _, cx| {
            v.eyes.set(Part::Main, eye);
            cx.notify();
        })
        .unwrap();
    draw(cx);
    let before = drawn(cx);
    let id = copy("main", BOLT, 3);
    let from = bounds(cx, id.clone()).origin + point(px(20.), px(8.));
    let by = point(px(217.), px(93.));
    carry(cx, from, by);
    assert_eq!(is(window, cx), (Sort::Custom, Spread::Free), "Custom, and free as it was");
    assert_eq!(window.update(cx, |v, _, _| v.eyes.of(Part::Main)).unwrap(), eye);
    let mut want = before.clone();
    want[3].1 = before[3].1 + by;
    same(&want, &drawn(cx));
    // One step back is sorted again, all where it lay.
    undo(window, cx, "secondary-z");
    assert_eq!(is(window, cx), (Sort::Color, Spread::Free));
    window
        .update(cx, |v, _, cx| {
            v.eyes.set(Part::Main, eye);
            cx.notify();
        })
        .unwrap();
    draw(cx);
    same(&before, &drawn(cx));
    undo(window, cx, "secondary-shift-z");
    // Sorted again, in the layout one is in.
    pick_sort(cx, "main", COLOR);
    assert_eq!(is(window, cx), (Sort::Color, Spread::Free));
}

/// Suggest Lands, + and −, a paste, a double-click and Quick add in a sorted free
/// section: the sort says where, as in columns, and it stays sorted.
#[gpui_kit::test]
fn what_is_added_to_a_sorted_free_section_goes_where_its_sort_puts_it(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_layout(cx, "main", FREE);
    let check = |cx: &mut VisualTestContext, what: &str| {
        assert_eq!(is(window, cx), (Sort::Cost, Spread::Free), "{what}");
        let (free, columns_now) = (drawn(cx), columns(window, cx, Part::Main));
        pick_layout(cx, "main", COLUMNS);
        assert_eq!(columns(window, cx, Part::Main), columns_now, "{what}");
        same(&free, &drawn(cx));
        pick_layout(cx, "main", FREE);
    };
    click(cx, "suggest-lands");
    assert_eq!(open(window, cx).part_count(Part::Main), 60);
    check(cx, "Suggest Lands");
    window.update(cx, |v, _, cx| deck_sections_step(v, true, cx)).unwrap();
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 5);
    check(cx, "+");
    window.update(cx, |v, _, cx| deck_sections_step(v, false, cx)).unwrap();
    draw(cx);
    check(cx, "−");
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("2 Giant".into()));
    undo(window, cx, "secondary-a");
    press(cx, "secondary-v");
    check(cx, "a paste");
    cx.update(|window, cx| window.double_click(copy("side", BOLT, 0), cx));
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 5);
    check(cx, "a double-click");
    click(cx, super::quick_add::field("main"));
    super::quick_add::write(cx, "4 gia");
    press(cx, "enter");
    assert_eq!(open(window, cx).count_of(Part::Main, "ALP:giant"), 6);
    check(cx, "Quick add");
    // A card of the overview is dropped at a place: by hand from then on.
    let before = drawn(cx);
    let at = card::decks::To::Free {
        x: 1000.,
        y: 60.,
        held: 0,
        drawn: window.update(cx, |v, _, _| v.drawn(Part::Main)).unwrap(),
    };
    let keys: Rc<[String]> = vec!["ALP:giant".to_owned()].into();
    let drag = PoolDrag { keys, cards: Vec::new(), grab: Default::default() };
    window.update(cx, |v, _, cx| v.drop_pool(&drag, Part::Main, at, cx)).unwrap().unwrap();
    draw(cx);
    assert_eq!(is(window, cx), (Sort::Custom, Spread::Free));
    same(&before, &drawn(cx));
}

fn deck_sections_step(v: &mut DeckView, more: bool, cx: &mut gpui_kit::Context<DeckView>) {
    crate::deck_sections::Sections::step(v, Part::Main, &Slot::Card(BOLT.into()), 1, more, cx).unwrap();
}

#[gpui_kit::test]
fn a_sorted_free_section_wraps_to_the_window_and_shows_every_card(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (_, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_layout(cx, "main", FREE);
    for width in [1600., 480., 700., 1600.] {
        resize(cx, width);
        let field = bounds(cx, "main-free");
        for (id, at) in drawn(cx) {
            assert!(at.x >= field.left() - px(1.) && at.x < field.right(), "{id} at {width}");
        }
        let last = CARDS.map(|(key, n)| bounds(cx, copy("main", key, n - 1)));
        assert!(last.iter().all(|card| card.right() <= field.right() + px(1.)), "{width}: {last:?} {field:?}");
        assert!(last.iter().all(|card| card.bottom() <= field.bottom()), "{width}: {last:?} {field:?}");
        apart(cx);
    }
}

#[gpui_kit::test]
fn a_box_selects_in_a_sorted_free_section_and_the_same_cards_stay_selected(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_layout(cx, "main", FREE);
    // Around the Bolts, from the empty strip over them.
    let (first, last) = (bounds(cx, copy("main", BOLT, 0)), bounds(cx, copy("main", BOLT, 3)));
    let (from, to) = (first.origin + point(px(3.), px(-12.)), point(last.right() - px(10.), last.top() + px(40.)));
    pull(cx, from, to, NONE);
    release(cx, to, NONE);
    let bolts = selected(window, cx);
    assert_eq!(bolts.len(), 4, "{bolts:?}");
    assert!(bolts.iter().all(|copy| copy.contains(BOLT)));
    // Dragged together, they lie to each other as they did.
    let at = first.origin + point(px(20.), px(4.));
    let by = point(px(950.), px(60.));
    carry(cx, at, by);
    let gap =
        (last.top() - first.top(), bounds(cx, copy("main", BOLT, 3)).top() - bounds(cx, copy("main", BOLT, 0)).top());
    assert!((gap.0 - gap.1).abs() <= px(1.), "{gap:?}");
    assert_eq!(selected(window, cx).len(), 4);
    // One of them alone, put first of all: in columns it is still that one.
    undo(window, cx, "escape");
    let bolt = bounds(cx, copy("main", BOLT, 3)).origin + point(px(20.), px(4.));
    let to = bounds(cx, "main-free").origin + point(px(25.), px(200.));
    pull(cx, bolt, to, NONE);
    release(cx, to, NONE);
    click_held(cx, copy("main", BOLT, 3), NONE);
    let at = bounds(cx, copy("main", BOLT, 3)).left();
    pick_layout(cx, "main", COLUMNS);
    let [one] = &selected(window, cx)[..] else { panic!("one is selected") };
    let nth: usize = one.rsplit(' ').next().unwrap().parse().unwrap();
    assert!((bounds(cx, copy("main", BOLT, nth)).left() - at).abs() < px(80.), "{one}");
}

#[gpui_kit::test]
fn a_sorted_free_section_that_fills_the_window_takes_a_drop_where_it_is(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1500.), px(900.)));
    pick_layout(cx, "main", FREE);
    click(cx, "main-expand");
    draw(cx);
    draw(cx);
    let before = drawn(cx);
    let from = bounds(cx, copy("main", BOLT, 3)).origin + point(px(20.), px(8.));
    let by = point(px(33.), px(260.));
    carry(cx, from, by);
    assert_eq!(is(window, cx), (Sort::Custom, Spread::Free));
    let mut want = before;
    want[3].1 += by;
    same(&want, &drawn(cx));
    pick_layout(cx, "main", COLUMNS);
    assert_eq!(is(window, cx), (Sort::Custom, Spread::Columns));
    pick_sort(cx, "main", COST);
    assert_eq!(is(window, cx), (Sort::Cost, Spread::Columns));
}

/// How long drawing a deck of 100 cards takes, sorted and free, beside its
/// columns: `-- --ignored --nocapture a_hundred_cards_free_are_measured`.
#[gpui_kit::test]
#[ignore = "prints times"]
fn a_hundred_cards_free_are_measured(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    window
        .update(cx, |v, _, cx| {
            v.edit_added(cx, |deck, _| {
                deck.basics.island = 77;
                Ok(())
            })
        })
        .unwrap()
        .unwrap();
    assert_eq!(open(window, cx).part_count(Part::Main), 100);
    for (what, layout) in [("columns", COLUMNS), ("free", FREE)] {
        pick_layout(cx, "main", layout);
        let mut times: Vec<_> = (0..200)
            .map(|_| {
                window.update(cx, |_, _, cx| cx.notify()).unwrap();
                let clock = std::time::Instant::now();
                cx.update(|window, cx| window.render_frame(cx));
                clock.elapsed()
            })
            .collect();
        times.sort();
        println!("sorted, {what}: median {:?}, 95% {:?}", times[100], times[190]);
    }
}
