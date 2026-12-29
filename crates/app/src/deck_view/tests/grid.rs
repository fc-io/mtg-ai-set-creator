//! The grid of empty places that goes on in every direction: what shows of
//! it wherever a section is panned and zoomed to, and that a card dropped
//! left of or above all others lies there, with nothing else moved.
use super::copies::{BOLT, burn, copy, save};
use super::select::{bounds, press, pull, release};
use super::window::{drag, draw, open};
use super::*;
use crate::deck_sections::eye::Eye;
use crate::deck_sections::{Sections as _, test_row::pick_sort};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Modifiers, Pixels, SharedString, VisualTestContext, WindowHandle, px, size};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
const BEAR: &str = "ALP:bear";
const PEAK: &str = "ALP:peak";

type Window = WindowHandle<DeckView>;
/// A card and where its top left is.
type Lying = (String, i32, i32);

fn place(part: &str, row: i32, column: i32) -> SharedString {
    format!("{part}-empty-{row}-{column}").into()
}

fn find(cx: &mut VisualTestContext, id: SharedString) -> Option<Bounds<Pixels>> {
    cx.update(|window, _| window.try_find(id).map(|el| el.bounds()))
}

pub(super) fn look(window: Window, cx: &mut VisualTestContext, part: Part, pan: (f32, f32), zoom: f32) {
    window
        .update(cx, |v, window, cx| {
            v.eyes.set(part, Eye { pan, zoom });
            v.keys.clone().focus(window, cx);
            cx.notify();
        })
        .unwrap();
    draw(cx);
    draw(cx);
}

/// Every card of the main deck in sight: which, and where.
fn cards(window: Window, cx: &mut VisualTestContext) -> Vec<Lying> {
    draw(cx);
    let copies = window.update(cx, |v, _, _| v.copies_shown(Part::Main)).unwrap();
    let mut out: Vec<_> = copies
        .into_iter()
        .filter_map(|(_, slot, nth)| {
            let key = DeckView::slot_key(&slot);
            let at = find(cx, copy("main", &key, nth))?.origin;
            Some((key, f32::from(at.x).round() as i32, f32::from(at.y).round() as i32))
        })
        .collect();
    out.sort();
    out
}

/// Those of `before` that aren't in `after`, and the other way around.
fn moved(before: &[Lying], after: &[Lying]) -> (Vec<Lying>, Vec<Lying>) {
    let without = |from: &[Lying], other: &[Lying]| {
        let mut left = from.to_vec();
        for card in other {
            // To a pixel.
            let same = |c: &Lying| c.0 == card.0 && (c.1 - card.1).abs() < 2 && (c.2 - card.2).abs() < 2;
            if let Some(i) = left.iter().position(same) {
                left.remove(i);
            }
        }
        left
    };
    (without(before, after), without(after, before))
}

fn rows(window: Window, cx: &mut VisualTestContext) -> Option<Vec<usize>> {
    open(window, cx).layout.main.rows
}

#[gpui_kit::test]
fn the_grid_covers_the_section_wherever_it_is_looked_at(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1311.), px(2777.)));
    draw(cx);
    for sort in [0, 1, 2] {
        pick_sort(cx, "main", sort);
        for (pan, zoom) in [((0., 0.), 1.), ((410., 300.), 1.), ((90., 60.), 0.5), ((900., 500.), 0.25)] {
            look(window, cx, Part::Main, pan, zoom);
            let frame = bounds(cx, "main-frame");
            let new = find(cx, "main-new".into());
            let grid: Vec<_> = (-24..40)
                .flat_map(|row| (-24..40).map(move |column| (row, column)))
                .filter_map(|(row, column)| find(cx, place("main", row, column)))
                .chain(new)
                .collect();
            let around = grid.iter().copied().reduce(|a, b| a.union(&b)).unwrap();
            let gap = px(9.);
            assert!(around.right() >= frame.right() - gap && around.bottom() >= frame.bottom() - gap, "{pan:?}");
            if pan != (0., 0.) {
                assert!(around.left() <= frame.left() + gap && around.top() <= frame.top() + gap, "{pan:?} {zoom}");
            }
            // In line with the cards.
            let card = bounds(cx, copy("main", BOLT, 0));
            assert!(grid.iter().any(|at| (at.left() - card.left()).abs() < px(1.)), "{pan:?} {zoom}");
        }
    }
}

#[gpui_kit::test]
fn a_card_dropped_left_or_above_lies_there_and_nothing_else_moves(cx: &mut TestAppContext) {
    // From a sorted section and one arranged by hand, near and zoomed out.
    for (sorted, zoom) in [(true, 1.), (false, 1.), (true, 0.5), (false, 0.33)] {
        let fixture = Fixture::new();
        let (window, mut cx, key) = burn(cx, &fixture);
        let cx = &mut cx;
        if !sorted {
            pick_sort(cx, "main", 2);
        }
        for (row, column) in [(0, -2), (-1, 0), (-1, -1), (-1, 3), (1, -1)] {
            look(window, cx, Part::Main, (430., if row > 0 { 0. } else { 330. }), zoom);
            let what = format!("{row}, {column} sorted {sorted} at {zoom}");
            let deck = open(window, cx);
            let before = cards(window, cx);
            let to = bounds(cx, place("main", row, column));
            // The last Bear: no card lies on it.
            drag(cx, copy("main", BEAR, 1), place("main", row, column));
            let after = cards(window, cx);
            let (gone, new) = moved(&before, &after);
            assert_eq!((gone.len(), new.len()), (1, 1), "{what}: {gone:?} {new:?}");
            assert_eq!((gone[0].0.as_str(), new[0].0.as_str()), (BEAR, BEAR), "{what}");
            assert!((new[0].1 - f32::from(to.left()).round() as i32).abs() < 2, "{what}: {new:?} in {to:?}");
            let heading = new[0].2 as f32 - f32::from(to.top());
            assert!((-1.0..=25.).contains(&heading), "{what}: {new:?} in {to:?}");
            // The file has it with no more than empty columns and rows.
            save(cx);
            let read = fixture.deck_file(&key);
            assert_eq!((&read.layout, read.cards()), (&open(window, cx).layout, open(window, cx).cards()), "{what}");
            // Undone, done again and undone, nothing else moves either.
            for (keys, want) in [("secondary-z", &before), ("secondary-shift-z", &after), ("secondary-z", &before)] {
                press(cx, keys);
                let now = cards(window, cx);
                assert_eq!(moved(want, &now), (vec![], vec![]), "{what} {keys}");
            }
            assert!(open(window, cx).cards() == deck.cards());
        }
    }
}

#[gpui_kit::test]
fn several_dropped_above_keep_the_rest_in_place(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    look(window, cx, Part::Main, (400., 330.), 1.);
    let three: Vec<_> = (0..3).map(|nth| (Part::Main, Slot::Card(PEAK.into()), nth)).collect();
    window
        .update(cx, |v, _, cx| {
            v.selecting.set(three);
            cx.notify();
        })
        .unwrap();
    let before = cards(window, cx);
    drag(cx, copy("main", PEAK, 2), place("main", -1, -2));
    let (gone, new) = moved(&before, &cards(window, cx));
    assert_eq!((gone.len(), new.len()), (3, 3), "{gone:?} {new:?}");
    assert!(gone.iter().chain(&new).all(|card| card.0 == PEAK));
    assert_eq!(rows(window, cx).unwrap()[0], 1);
}

#[gpui_kit::test]
fn a_land_from_its_icon_goes_left_of_and_above_the_cards(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    look(window, cx, Part::Main, (430., 330.), 1.);
    let before = cards(window, cx);
    let to = bounds(cx, place("main", -1, -2));
    drag(cx, ("land-icon", 0usize), place("main", -1, -2));
    let after = cards(window, cx);
    let (gone, new) = moved(&before, &after);
    assert_eq!((gone.len(), new.len()), (0, 1), "{gone:?} {new:?}");
    assert_eq!(new[0].0, DeckView::slot_key(&Slot::Basic(0)));
    assert!((new[0].1 - f32::from(to.left()).round() as i32).abs() < 2, "{new:?} in {to:?}");
    press(cx, "secondary-z");
    assert_eq!(moved(&before, &cards(window, cx)), (vec![], vec![]), "undone");
}

#[gpui_kit::test]
fn the_only_card_moves_and_the_grid_stays(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    window
        .update(cx, |v, _, cx| {
            v.edit(cx, |deck, _| {
                (deck.main, deck.basics) = (vec!["1 ALP:bear".into()], Default::default());
                Ok(())
            })
            .unwrap();
        })
        .unwrap();
    draw(cx);
    look(window, cx, Part::Main, (420., 0.), 1.);
    let to = bounds(cx, place("main", 0, -2));
    drag(cx, copy("main", BEAR, 0), place("main", 0, -2));
    let bear = bounds(cx, copy("main", BEAR, 0));
    assert!((bear.left() - to.left()).abs() < px(2.), "{bear:?} in {to:?}");
}

#[gpui_kit::test]
fn a_place_too_far_out_says_so(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // A card in the sixtieth column: five more don't fit before it.
    window
        .update(cx, |v, _, cx| {
            let cell = card::deck_rows::Cell { row: 0, column: 59, index: 0, per_row: 8 };
            v.move_group(&[(Part::Main, Slot::Card(PEAK.into()), 0)], Part::Main, decks::To::Cell(cell), cx).unwrap();
        })
        .unwrap();
    draw(cx);
    look(window, cx, Part::Main, (900., 0.), 1.);
    let before = open(window, cx);
    drag(cx, copy("main", BOLT, 3), place("main", 0, -5));
    assert!(open(window, cx) == before);
    let error = window.update(cx, |v, _, _| v.error.clone()).unwrap().unwrap_or_default();
    assert!(error.contains("64 columns"), "{error}");
    drag(cx, copy("main", BOLT, 3), place("main", 0, -4));
    assert_eq!(rows(window, cx).unwrap()[0], 64);
}

#[gpui_kit::test]
fn a_section_that_fills_the_window_takes_drops_all_around(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1500.), px(1000.)));
    draw(cx);
    press(cx, "shift-escape");
    draw(cx);
    look(window, cx, Part::Main, (500., 400.), 0.75);
    let before = cards(window, cx);
    let (from, to) = (bounds(cx, copy("main", BEAR, 1)).center(), bounds(cx, place("main", -1, -1)).center());
    // While it is held there, nothing has moved.
    pull(cx, from, to, NONE);
    assert_eq!(moved(&before, &cards(window, cx)), (vec![], vec![]));
    release(cx, to, NONE);
    let (gone, new) = moved(&before, &cards(window, cx));
    assert_eq!((gone.len(), new.len()), (1, 1), "{gone:?} {new:?}");
}

#[gpui_kit::test]
fn cards_stay_as_large_after_a_drop_until_the_window_is_another(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(900.), px(4000.)));
    draw(cx);
    draw(cx);
    let wide = |cx: &mut VisualTestContext| bounds(cx, copy("main", BOLT, 0)).size.width;
    let was = wide(cx);
    look(window, cx, Part::Main, (300., 0.), 1.);
    drag(cx, copy("main", BEAR, 1), place("main", 0, -2));
    assert_eq!(wide(cx), was);
    press(cx, "secondary-z");
    assert_eq!(wide(cx), was);
    // Sorted anew it is seen as at first.
    drag(cx, copy("main", BEAR, 1), place("main", 0, -2));
    pick_sort(cx, "main", 1);
    assert_eq!(window.update(cx, |v, _, _| v.eyes.of(Part::Main)).unwrap(), Eye::default());
}

/// A single stack, without other columns tall enough to mask a shrinking row.
fn stack(cx: &mut TestAppContext, fixture: &Fixture, n: usize) -> (Window, VisualTestContext) {
    let key = fixture.library.new_deck("Mixed", "Stack").unwrap();
    let mut deck = fixture.deck_file(&key);
    deck.main = vec![format!("{n} {BOLT}")];
    fixture.library.save_deck(&key, &deck).unwrap();
    super::window::deck_window(cx, fixture, &key)
}

#[gpui_kit::test]
fn splitting_two_cards_keeps_the_frame_and_view_through_undo(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = stack(cx, &fixture, 2);
    let cx = &mut cx;
    look(window, cx, Part::Main, (32., 12.), 0.9);
    let geometry = |cx: &mut VisualTestContext| {
        (
            bounds(cx, "main-frame"),
            bounds(cx, "side-area").top(),
            bounds(cx, copy("main", BOLT, 0)).origin,
            window.update(cx, |v, _, _| v.eyes.of(Part::Main)).unwrap(),
        )
    };
    let before = geometry(cx);
    drag(cx, copy("main", BOLT, 1), "main-new");
    assert_eq!(open(window, cx).layout.main.columns.len(), 2);
    assert_eq!(geometry(cx), before);
    for keys in ["secondary-z", "secondary-shift-z"] {
        press(cx, keys);
        assert_eq!(geometry(cx), before, "{keys}");
    }
    // A real resize fits the shorter columns again, even at the same width.
    cx.simulate_resize(size(px(1600.), px(3600.)));
    draw(cx);
    assert!(bounds(cx, "main-frame").size.height < before.0.size.height);
}

#[gpui_kit::test]
fn later_rows_stay_put_and_released_space_still_takes_drops(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = stack(cx, &fixture, 4);
    let cx = &mut cx;
    let first = bounds(cx, "main-frame");
    drag(cx, copy("main", BOLT, 3), place("main", 1, 0));
    let tall = bounds(cx, "main-frame");
    assert!(tall.size.height > first.size.height);
    let last = bounds(cx, copy("main", BOLT, 3)).origin;
    drag(cx, copy("main", BOLT, 2), place("main", 0, 1));
    assert_eq!(bounds(cx, copy("main", BOLT, 3)).origin, last);
    assert_eq!(bounds(cx, "main-frame"), tall);
    drag(cx, copy("main", BOLT, 2), ("main-end", 0usize));
    assert_eq!(open(window, cx).layout.main.columns[0].len(), 3);
    drag(cx, copy("main", BOLT, 3), "side-new");
    assert_eq!(open(window, cx).part_count(Part::Main), 3);
    assert_eq!(bounds(cx, "main-frame"), tall, "last row gone");
    pick_sort(cx, "main", 1);
    assert!(bounds(cx, "main-frame").size.height < tall.size.height);
}

#[gpui_kit::test]
fn a_drop_between_sections_keeps_each_sections_own_space(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = stack(cx, &fixture, 2);
    let cx = &mut cx;
    let height = |cx: &mut VisualTestContext, id: &str| bounds(cx, format!("{id}-frame")).size.height;
    let main = height(cx, "main");
    let empty = height(cx, "side");
    drag(cx, copy("main", BOLT, 1), "side-new");
    let side = height(cx, "side");
    assert!(side > empty && side < main);
    assert_eq!(height(cx, "main"), main);
    drag(cx, copy("side", BOLT, 0), "interest-new");
    draw(cx);
    assert_eq!(open(window, cx).part_count(Part::Interest), 1);
    assert_eq!(height(cx, "side"), side);
    assert_eq!(height(cx, "interest"), side);
    assert_eq!(height(cx, "main"), main);
}

#[gpui_kit::test]
fn a_free_section_has_no_grid(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    window.update(cx, |v, _, cx| v.arrange(Part::Main, None, Some(decks::Spread::Free), cx).unwrap()).unwrap();
    draw(cx);
    look(window, cx, Part::Main, (300., 200.), 0.5);
    let some = (-9..9).flat_map(|row| (-9..9).map(move |column| place("main", row, column)));
    assert!(some.chain(["main-new".into()]).all(|id| find(cx, id).is_none()));
}
