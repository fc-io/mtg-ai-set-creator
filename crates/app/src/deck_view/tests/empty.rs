//! A section without cards is as large in columns as it is free: measured
//! before and after its Layout dropdown, in panes of several widths, when its
//! last card was just taken out, and when it fills the window.
use super::copies::{BOLT, burn, copy};
use super::grid::look;
use super::select::{bounds, click_held, press};
use super::window::{drag, draw, open};
use super::*;
use crate::deck_sections::test_row::{pick_free, pick_layout, pick_sort};
use gpui_kit::{Bounds, Modifiers, Pixels, VisualTestContext, WindowHandle, px, size};

const PARTS: [(Part, &str); 3] = [(Part::Main, "main"), (Part::Sideboard, "side"), (Part::Interest, "interest")];
const COLUMNS: usize = 0;
const FREE: usize = 1;

/// The section and the frame in it.
fn measured(cx: &mut VisualTestContext, id: &str) -> [Bounds<Pixels>; 2] {
    [bounds(cx, format!("{id}-area")), bounds(cx, format!("{id}-frame"))]
}

/// Where every section is, to see that none is moved by another.
fn page(cx: &mut VisualTestContext) -> Vec<[Bounds<Pixels>; 2]> {
    PARTS.iter().map(|(_, id)| measured(cx, id)).collect()
}

fn assert_same(before: &[[Bounds<Pixels>; 2]], after: &[[Bounds<Pixels>; 2]], what: &str) {
    for (before, after) in before.iter().flatten().zip(after.iter().flatten()) {
        let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.1);
        let same = near(before.left(), after.left())
            && near(before.top(), after.top())
            && near(before.right(), after.right())
            && near(before.bottom(), after.bottom());
        assert!(same, "{what}: {before:?}, then {after:?}");
    }
}

/// Nothing in any of `parts`.
fn empty(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, parts: &[Part]) {
    window
        .update(cx, |v, _, cx| {
            v.edit(cx, |deck, _| {
                for part in parts {
                    match part {
                        Part::Main => (deck.main, deck.basics) = Default::default(),
                        Part::Sideboard => (deck.sideboard, deck.side_basics) = Default::default(),
                        Part::Interest => deck.interest = Default::default(),
                    }
                }
                Ok(())
            })
            .unwrap();
        })
        .unwrap();
    draw(cx);
}

#[gpui_kit::test]
fn an_empty_section_is_as_large_in_either_layout(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // Sorted, the main deck with cards; then all of them empty, by hand.
    let some: &[Part] = &[Part::Sideboard, Part::Interest];
    for (parts, sort, widths) in [(some, 0, &[900.][..]), (&Part::ALL, 2, &[1600., 480.])] {
        empty(window, cx, parts);
        for &wide in widths {
            cx.simulate_resize(size(px(wide), px(4000.)));
            draw(cx);
            for (part, id) in PARTS.into_iter().filter(|(part, _)| parts.contains(part)) {
                pick_sort(cx, id, sort);
                let what = format!("{id} sorted by {sort} at {wide}");
                let columns = page(cx);
                pick_layout(cx, id, FREE);
                assert!(open(window, cx).layout.area(part).is_free(), "{what}");
                assert_same(&columns, &page(cx), &what);
                pick_layout(cx, id, COLUMNS);
                assert_same(&columns, &page(cx), &what);
            }
        }
    }
}

#[gpui_kit::test]
fn a_section_just_emptied_is_as_large_in_either_layout(cx: &mut TestAppContext) {
    for free in [false, true] {
        let fixture = Fixture::new();
        let (window, mut cx, _) = burn(cx, &fixture);
        let cx = &mut cx;
        if free {
            pick_free(cx, "interest");
        }
        // Its cards keep the size they were placed at; an empty section goes
        // by the window as the columns do.
        cx.simulate_resize(size(px(700.), px(4000.)));
        draw(cx);
        click_held(cx, copy("interest", "ALP:giant", 0), Modifiers::default());
        press(cx, "backspace");
        assert_eq!(open(window, cx).part_count(Part::Interest), 0);
        let was = page(cx);
        for layout in [1 - usize::from(free), usize::from(free)] {
            pick_layout(cx, "interest", layout);
            assert_same(&was, &page(cx), &format!("emptied free: {free}, now {layout}"));
        }
    }
}

#[gpui_kit::test]
fn it_is_so_after_a_drop_kept_the_cards_size(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(900.), px(4000.)));
    empty(window, cx, &[Part::Sideboard]);
    look(window, cx, Part::Main, (300., 0.), 1.);
    // The row is longer now, and its cards would be smaller laid out anew.
    drag(cx, copy("main", BOLT, 3), "main-empty-0--2");
    let was = page(cx);
    for layout in [FREE, COLUMNS] {
        pick_layout(cx, "side", layout);
        assert_same(&was, &page(cx), &format!("{layout}"));
    }
}

#[gpui_kit::test]
fn it_is_so_when_it_fills_the_window(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    empty(window, cx, &Part::ALL);
    for (part, id) in PARTS {
        for (wide, high) in [(1500., 1000.), (700., 600.)] {
            cx.simulate_resize(size(px(wide), px(high)));
            window
                .update(cx, |v, _, cx| {
                    v.eyes.expand(part);
                    cx.notify();
                })
                .unwrap();
            // Its room is measured for the next frame.
            draw(cx);
            draw(cx);
            let was = [measured(cx, id)];
            for layout in [FREE, COLUMNS] {
                pick_layout(cx, id, layout);
                assert_same(&was, &[measured(cx, id)], &format!("{id} {layout} at {wide}"));
            }
            window.update(cx, |v, _, _| v.eyes.collapse()).unwrap();
        }
    }
}
