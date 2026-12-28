//! The empty columns that fill a section and the empty row under its last:
//! there to drop on in every section, at any width, and what a card in them
//! does to the rest.
use super::copies::{BOLT, burn, copy, save};
use super::select::{bounds, press, pull, release};
use super::window::{drag, draw, open};
use super::*;
use crate::deck_sections::test_row::pick_sort;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Modifiers, SharedString, VisualTestContext, WindowHandle, point, px, size};

const BEAR: &str = "ALP:bear";
const PEAK: &str = "ALP:peak";

fn is_there(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

fn empty(part: &str, row: usize, column: usize) -> SharedString {
    format!("{part}-empty-{row}-{column}").into()
}

/// The rows of a section as the deck shows them, each column as "4
/// ALP:bolt" and so on.
fn rows(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> Vec<Vec<String>> {
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    let shown = open(window, cx).shown_layout(&pool.cards);
    let area = shown.area(part);
    let mut columns = super::window::keys(&area.columns).into_iter().map(|column| column.join(" + "));
    let rows = area.rows.clone().unwrap_or(vec![area.columns.len()]);
    rows.iter().map(|&n| columns.by_ref().take(n).collect()).collect()
}

#[gpui_kit::test]
fn every_section_is_ready_to_drop_on_to_its_right_edge_and_below(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    for width in [1600., 900., 2600.] {
        cx.simulate_resize(size(px(width), px(4000.)));
        draw(cx);
        draw(cx);
        for part in ["main", "side", "interest"] {
            let used = cx.update(|window, _| {
                (0usize..)
                    .take_while(|&c| window.try_find((SharedString::from(format!("{part}-end")), c)).is_some())
                    .count()
            });
            let frame = bounds(cx, SharedString::from(format!("{part}-frame")));
            let new = bounds(cx, SharedString::from(format!("{part}-new")));
            // The next ones, to the edge.
            let mut last = new;
            for column in used + 1.. {
                if !is_there(cx, empty(part, 0, column)) {
                    break;
                }
                let zone = bounds(cx, empty(part, 0, column));
                assert!(
                    (zone.left() - last.right() - px(8.)).abs() < px(1.),
                    "{part} {column}: {zone:?} after {last:?}"
                );
                last = zone;
            }
            let bare = frame.right() - last.right();
            assert!(bare < last.size.width * 0.5, "{part} at {width}: {bare:?} bare");
            // And a row under them, from the left.
            let below = bounds(cx, empty(part, 1, 0));
            assert!(below.top() > new.bottom() && (below.left() - frame.left()).abs() < px(1.));
            assert!(below.bottom() <= frame.bottom() + px(1.));
        }
        let height = |cx: &mut VisualTestContext, part: &str| bounds(cx, empty(part, 1, 0)).size.height;
        let (main, side, interest) = (height(cx, "main"), height(cx, "side"), height(cx, "interest"));
        assert!(side < main * 0.6 && side == interest, "{main:?} {side:?} {interest:?}");
    }
    let _ = window;
}

#[gpui_kit::test]
fn a_card_lands_in_the_empty_place_and_the_rest_stay(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    // Five columns by mana value: one to the eighth.
    let peak = bounds(cx, copy("main", PEAK, 0));
    drag(cx, copy("main", BOLT, 3), empty("main", 0, 7));
    assert_eq!(open(window, cx).layout.main.sort, Sort::Custom);
    let want = ["3 ALP:bolt", "2 ALP:bear", "3 ALP:peak", "8 Mountain", "6 Mountain", "", "", "1 ALP:bolt"];
    assert_eq!(rows(window, cx, Part::Main), [want]);
    let moved = bounds(cx, copy("main", PEAK, 0)).left() - peak.left();
    assert!(moved.abs() < px(4.), "it stays, a hair narrower: {moved:?}");
    // To the second row, in a free place of it.
    drag(cx, copy("main", BEAR, 1), empty("main", 1, 2));
    assert_eq!(rows(window, cx, Part::Main)[1], ["", "", "1 ALP:bear"]);
    // Then there is a third.
    assert!(is_there(cx, empty("main", 2, 0)));
    // It stays in the second at any width, and when read again.
    let was = rows(window, cx, Part::Main);
    cx.simulate_resize(size(px(700.), px(4000.)));
    draw(cx);
    draw(cx);
    assert!(bounds(cx, copy("main", BEAR, 1)).top() > bounds(cx, copy("main", BOLT, 0)).bottom());
    save(cx);
    window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
    draw(cx);
    assert_eq!(rows(window, cx, Part::Main), was);
    let text: String = fixture.deck_file(&key).to_toml().split_whitespace().collect();
    assert!(text.contains("rows=[8,3,]"), "{text}");
    // The other sections, and undo of it all.
    cx.simulate_resize(size(px(1600.), px(4000.)));
    draw(cx);
    draw(cx);
    let first = open(window, cx);
    window.update(cx, |v, window, cx| gpui_kit::Focusable::focus_handle(v, cx).focus(window, cx)).unwrap();
    drag(cx, copy("side", BOLT, 0), empty("side", 0, 4));
    drag(cx, copy("main", BOLT, 0), empty("interest", 1, 1));
    assert_eq!(rows(window, cx, Part::Sideboard)[0].len(), 5);
    assert_eq!(rows(window, cx, Part::Interest), [vec!["1 ALP:giant"], vec!["", "1 ALP:bolt"]]);
    // A land from its icon.
    drag(cx, ("land-icon", 0usize), empty("side", 1, 3));
    assert_eq!(rows(window, cx, Part::Sideboard)[1], ["", "", "", "1 Plains"]);
    for _ in 0..3 {
        press(cx, "secondary-z");
    }
    assert!(open(window, cx).cards() == first.cards());
}

#[gpui_kit::test]
fn a_wrapped_section_keeps_the_rows_it_is_drawn_in(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // Two columns to a row.
    cx.simulate_resize(size(px(330.), px(4000.)));
    draw(cx);
    draw(cx);
    let top = |cx: &mut VisualTestContext, key: &str| bounds(cx, copy("main", key, 0)).top();
    assert_eq!(top(cx, BOLT), top(cx, BEAR));
    assert!(top(cx, PEAK) > top(cx, BEAR), "it wraps");
    drag(cx, copy("main", BOLT, 3), "main-new");
    assert_eq!(
        rows(window, cx, Part::Main),
        [["3 ALP:bolt", "2 ALP:bear"], ["3 ALP:peak", "8 Mountain"], ["6 Mountain", "1 ALP:bolt"]]
    );
    // Columns from the dropdown: the same.
    press(cx, "escape");
    pick_sort(cx, "main", 0);
    pick_sort(cx, "main", 2);
    draw(cx);
    let want = [vec!["4 ALP:bolt", "2 ALP:bear"], vec!["3 ALP:peak", "8 Mountain"], vec!["6 Mountain"]];
    assert_eq!(rows(window, cx, Part::Main), want);
}

#[gpui_kit::test]
fn selecting_goes_by_the_rows(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    drag(cx, copy("main", BEAR, 1), empty("main", 1, 1));
    drag(cx, copy("main", BOLT, 3), empty("main", 1, 3));
    let selected = |cx: &mut VisualTestContext| {
        let group = window.update(cx, |v, _, _| v.group()).unwrap();
        group.into_iter().map(|(_, slot, nth)| (slot, nth)).collect::<Vec<_>>()
    };
    let card = |key: &str, nth: usize| (Slot::Card(key.into()), nth);
    // A range: along the first row, then the second.
    let none = Modifiers::default();
    super::select::click_held(cx, copy("main", PEAK, 0), none);
    super::select::click_held(cx, copy("main", BOLT, 3), Modifiers::shift());
    let all = selected(cx);
    assert_eq!((all.len(), &all[0], all.last().unwrap()), (3 + 14 + 2, &card(PEAK, 0), &card(BOLT, 3)));
    // A box around the second row's, from the empty place between them.
    let (bear, bolt) = (bounds(cx, copy("main", BEAR, 1)), bounds(cx, copy("main", BOLT, 3)));
    let from = point(bear.right() + px(3.), bear.bottom() + px(6.));
    pull(cx, from, point(bolt.left() + px(20.), bolt.top() + px(20.)), none);
    release(cx, from, none);
    assert_eq!(selected(cx), [card(BOLT, 3)]);
    // The group to the third row: one step.
    super::select::click_held(cx, copy("main", BEAR, 1), Modifiers::secondary_key());
    let before = open(window, cx);
    drag(cx, copy("main", BEAR, 1), empty("main", 2, 0));
    let now = rows(window, cx, Part::Main);
    assert_eq!((now.len(), now[1].len(), now[2].clone()), (3, 0, vec!["1 ALP:bear + 1 ALP:bolt".to_owned()]));
    assert_eq!(selected(cx).len(), 2);
    press(cx, "secondary-z");
    assert!(open(window, cx).cards() == before.cards());
}
