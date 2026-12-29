//! Quick add, by the mouse and the keys: the field in each section's row,
//! wide and narrow, what is typed finds and shows, where Enter and its
//! modifiers add, undo, Escape, and the section that fills the window.
use super::copies::{BOLT, MOUNTAIN, burn, copy};
use super::select::{bounds, press, selected};
use super::window::{click, draw, open};
use super::*;
use crate::deck_sections::test_row::main_row;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, ElementId, Focusable as _, Modifiers, MouseButton, Pixels, SharedString, VisualTestContext, WindowHandle,
    point, px, size,
};

const BEAR: &str = "ALP:bear";
const GIANT: &str = "ALP:giant";

pub(super) fn field(part: &str) -> SharedString {
    format!("quick-add-{part}").into()
}

fn there(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

/// Types in the focused field.
pub(super) fn write(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    draw(cx);
    draw(cx);
}

/// What `part`'s field has.
fn text(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> String {
    window.update(cx, |v, _, cx| v.quick_text(part, cx)).unwrap()
}

fn typed_in(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Option<Part> {
    window.update(cx, |v, window, cx| v.quick_part(window, cx)).unwrap()
}

/// The card shown, and its lines: how many are held, which of them it is,
/// its set, what Enter did.
fn shown(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> (Option<Slot>, Vec<String>) {
    window.update(cx, |v, window, cx| v.quick_shown(window, cx)).unwrap()
}

fn count(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, key: &str) -> [u32; 3] {
    let deck = open(window, cx);
    Part::ALL.map(|part| deck.count_of(part, key))
}

fn deck_of(cx: &mut TestAppContext, fixture: &Fixture) -> (WindowHandle<DeckView>, VisualTestContext) {
    let (window, mut vcx, _) = burn(cx, fixture);
    vcx.simulate_resize(size(px(1600.), px(1100.)));
    draw(&mut vcx);
    draw(&mut vcx);
    (window, vcx)
}

fn inside(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer.contains(&inner.origin) && inner.right() <= outer.right() && inner.bottom() <= outer.bottom()
}

#[gpui_kit::test]
fn typing_finds_a_card_and_enter_adds_it_to_the_section(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(2400.)));
    draw(cx);
    for (id, part, ix) in [("main", Part::Main, 0), ("side", Part::Sideboard, 1), ("interest", Part::Interest, 2)] {
        let before = count(window, cx, GIANT);
        click(cx, field(id));
        assert_eq!(typed_in(window, cx), Some(part));
        assert!(!there(cx, "quick-preview"), "nothing is typed");
        write(cx, "gia");
        let (slot, lines) = shown(window, cx);
        assert_eq!(slot, Some(Slot::Card(GIANT.into())));
        let name = ["main deck", "sideboard", "cards of interest"][ix];
        assert!(lines[0].starts_with(&format!("{} in {name}", before[ix])), "{lines:?}");
        assert_eq!(lines[1], "1 of 1");
        assert!(there(cx, "quick-preview"));
        press(cx, "enter");
        press(cx, "enter");
        let mut now = before;
        now[ix] += 2;
        assert_eq!(count(window, cx, GIANT), now, "{id}");
        assert!(shown(window, cx).1[0].starts_with(&format!("{} in {name}", now[ix])));
        // The text is there, selected: typing starts anew.
        assert_eq!(text(window, cx, part), "gia");
        write(cx, "x");
        assert_eq!(text(window, cx, part), "x");
        assert_eq!(shown(window, cx).0, None);
        press(cx, "enter");
        assert_eq!(count(window, cx, GIANT), now, "nothing found, nothing added");
        press(cx, "escape");
        press(cx, "escape");
        assert_eq!(typed_in(window, cx), None);
    }
    // Where a new card goes: drawn, saved.
    assert!(there(cx, copy("main", GIANT, 1)) && there(cx, copy("interest", GIANT, 1)));
}

#[gpui_kit::test]
fn a_key_held_adds_to_a_certain_section_from_any(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(2400.)));
    draw(cx);
    let mut want = count(window, cx, GIANT);
    for (id, own) in [("main", 0), ("side", 1), ("interest", 2)] {
        click(cx, field(id));
        write(cx, "giant");
        for (key, to) in [("shift-enter", 1), ("alt-enter", 2), ("ctrl-enter", 0), ("secondary-enter", 0)] {
            press(cx, key);
            want[to] += 1;
            assert_eq!(count(window, cx, GIANT), want, "{key} in {id}");
            // Said when it isn't this section.
            let said = shown(window, cx).1.into_iter().find(|line| line.starts_with("Added"));
            let name = ["main deck", "sideboard", "cards of interest"][to];
            assert_eq!(said, (own != to).then(|| format!("Added to {name}")), "{key} in {id}");
        }
        press(cx, "escape");
        press(cx, "escape");
    }
}

#[gpui_kit::test]
fn a_count_and_a_basic_land(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    click(cx, field("side"));
    write(cx, "3x giant");
    assert!(shown(window, cx).1.contains(&"Enter adds 3".to_owned()));
    press(cx, "enter");
    assert_eq!(count(window, cx, GIANT)[1], 3);
    // One step.
    press(cx, "secondary-z");
    assert_eq!(count(window, cx, GIANT)[1], 0);
    press(cx, "secondary-a");
    write(cx, "2 mount");
    let before = open(window, cx);
    assert_eq!(shown(window, cx).0, Some(Slot::Basic(3)));
    press(cx, "enter");
    press(cx, "ctrl-enter");
    let deck = open(window, cx);
    assert_eq!(deck.side_basics.mountain, before.side_basics.mountain + 2);
    assert_eq!(deck.basics.mountain, before.basics.mountain + 2);
    // Too many: said, and nothing added.
    press(cx, "secondary-a");
    write(cx, "250 mountain");
    press(cx, "enter");
    assert!(window.update(cx, |v, _, _| v.error.is_some()).unwrap());
    assert!(open(window, cx) == deck);
}

#[gpui_kit::test]
fn the_arrows_step_through_the_matches(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    click(cx, field("main"));
    write(cx, "b");
    let slot = |key: &str| Some(Slot::Card(key.into()));
    assert_eq!((shown(window, cx).0, shown(window, cx).1[1].clone()), (slot(BEAR), "1 of 2".into()));
    press(cx, "up");
    assert_eq!(shown(window, cx).0, slot(BEAR));
    press(cx, "down");
    assert_eq!((shown(window, cx).0, shown(window, cx).1[1].clone()), (slot(BOLT), "2 of 2".into()));
    press(cx, "down");
    assert_eq!(shown(window, cx).0, slot(BOLT));
    // Never one's picture over the other's lines while it is drawn.
    let picture = |key: &str| crate::deck_view::quick_add::image_slot(&Slot::Card(key.into()), 0);
    assert_ne!(picture(BEAR), picture(BOLT));
    press(cx, "enter");
    assert_eq!(count(window, cx, BOLT)[0], 5);
    assert_eq!(shown(window, cx).0, slot(BOLT), "it stays after Enter");
}

#[gpui_kit::test]
fn undo_takes_back_what_enter_added_then_the_text_then_the_decks_steps(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    let first = count(window, cx, GIANT)[0];
    click(cx, field("main"));
    write(cx, "giant");
    press(cx, "enter");
    press(cx, "enter");
    assert_eq!(count(window, cx, GIANT)[0], first + 2);
    press(cx, "secondary-z");
    assert_eq!((count(window, cx, GIANT)[0], text(window, cx, Part::Main)), (first + 1, "giant".into()));
    press(cx, "secondary-shift-z");
    assert_eq!(count(window, cx, GIANT)[0], first + 2);
    press(cx, "secondary-z");
    press(cx, "secondary-z");
    assert_eq!((count(window, cx, GIANT)[0], text(window, cx, Part::Main)), (first, "giant".into()));
    // Now the text's, until it has none.
    press(cx, "enter");
    write(cx, "bear");
    press(cx, "secondary-z");
    assert_ne!(text(window, cx, Part::Main), "bear");
    assert_eq!(count(window, cx, GIANT)[0], first + 1, "the deck is as it was");
    for _ in 0..12 {
        press(cx, "secondary-z");
    }
    assert_eq!(text(window, cx, Part::Main), "");
    assert_eq!(count(window, cx, GIANT)[0], first, "and then the deck's");
}

#[gpui_kit::test]
fn escape_clears_then_leaves_then_does_what_it_does(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    click(cx, SharedString::from("main-expand"));
    draw(cx);
    draw(cx);
    let filling = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| v.eyes.expanded()).unwrap();
    click(cx, field("main"));
    write(cx, "giant");
    assert!(there(cx, "quick-preview"));
    let preview = bounds(cx, "quick-preview");
    assert!(preview.top() >= px(0.) && preview.bottom() <= px(1100.) && preview.right() <= px(1600.));
    press(cx, "enter");
    assert_eq!(selected(window, cx).len(), 1, "what was added is selected, as what is dropped");
    press(cx, "escape");
    assert_eq!((text(window, cx, Part::Main), typed_in(window, cx)), ("".into(), Some(Part::Main)));
    assert!(!there(cx, "quick-preview"));
    press(cx, "escape");
    assert_eq!((typed_in(window, cx), selected(window, cx).len()), (None, 1));
    press(cx, "escape");
    assert_eq!((selected(window, cx).len(), filling(cx)), (0, Some(Part::Main)));
    press(cx, "escape");
    assert_eq!(filling(cx), None);
    // A click elsewhere leaves it too; its text stays.
    click(cx, field("main"));
    write(cx, "gi");
    let empty = bounds(cx, "main-frame").bottom_right() - point(px(200.), px(40.));
    cx.simulate_click(empty, Modifiers::default());
    draw(cx);
    assert_eq!((typed_in(window, cx), text(window, cx, Part::Main)), (None, "gi".into()));
    assert!(!there(cx, "quick-preview"));
}

#[gpui_kit::test]
fn a_press_in_the_field_is_the_texts(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    click(cx, field("main"));
    write(cx, "giant");
    // Keys the deck has too.
    write(cx, "h ");
    assert_eq!(text(window, cx, Part::Main), "gianth ");
    assert!(window.update(cx, |v, _, _| v.hand.is_empty()).unwrap());
    press(cx, "backspace");
    press(cx, "backspace");
    assert_eq!(text(window, cx, Part::Main), "giant");
    let before = open(window, cx);
    // Pulled across the text, and off it: no box over the cards.
    let at = bounds(cx, field("main"));
    cx.simulate_mouse_down(at.center(), MouseButton::Left, Modifiers::default());
    let card = bounds(cx, copy("main", BOLT, 3)).center();
    cx.simulate_mouse_move(card, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(card, MouseButton::Left, Modifiers::default());
    draw(cx);
    assert_eq!(selected(window, cx), [""; 0]);
    // Over a card meanwhile: only the one found is shown, not that one too.
    cx.simulate_mouse_move(card, None, Modifiers::default());
    draw(cx);
    draw(cx);
    assert!(there(cx, "quick-preview") && cx.debug_bounds("card-popup").is_none());
    assert!(open(window, cx) == before);
}

#[gpui_kit::test]
fn the_field_gives_way_and_widens_when_typed_in(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    let mut kinds = [false; 3];
    for app in [100, 125] {
        cx.update(|_, cx| crate::zoom::set(app, cx));
        let z = app as f32 / 100.;
        for width in (400..1100).rev().step_by(25) {
            cx.simulate_resize(size(px(width as f32), px(1000.)));
            draw(cx);
            draw(cx);
            let row = main_row(cx);
            let place = bounds(cx, SharedString::from("quick-place-main"));
            let icon = there(cx, SharedString::from("quick-icon-main"));
            assert_eq!(icon, place.size.width < px(30. * z), "{width}: {place:?}");
            kinds[if icon { 2 } else { usize::from(place.size.width < px(150. * z)) }] = true;
            // Typed in: wide, in the section, and the row as high as before.
            click(cx, if icon { SharedString::from("quick-icon-main") } else { field("main") });
            draw(cx);
            assert_eq!(typed_in(window, cx), Some(Part::Main), "{width}");
            let (area, wide) = (bounds(cx, "main-area"), bounds(cx, field("main")));
            assert!(wide.size.width >= px(200. * z), "{width}: {wide:?}");
            assert!(inside(area, wide), "{width}: {wide:?} in {area:?}");
            assert_eq!(bounds(cx, "main-header").size.height, row.height, "{width}");
            write(cx, "gi");
            let preview = bounds(cx, "quick-preview");
            assert!(preview.left() >= px(0.) && preview.right() <= px(width as f32), "{width}: {preview:?}");
            assert!(preview.top() >= wide.bottom() && preview.bottom() <= px(1000.), "{width}: {preview:?}");
            press(cx, "escape");
            press(cx, "escape");
            assert_eq!(main_row(cx).height, row.height);
            assert_eq!(bounds(cx, SharedString::from("quick-place-main")), place, "{width}: back as it was");
        }
    }
    assert_eq!(kinds, [true; 3], "whole, narrower, an icon");
}

/// What is in `part`'s row but the field: where each is, and whether the
/// dropdowns and Suggest Lands are icons.
fn row_of(cx: &mut VisualTestContext, part: &str) -> Vec<(String, Option<Bounds<Pixels>>)> {
    let mut ids: Vec<(String, ElementId)> = ["{}-header", "{}-title", "sort-{}", "layout-{}", "quick-place-{}"]
        .map(|id| id.replace("{}", part))
        .map(|id| (id.clone(), SharedString::from(id).into()))
        .into();
    if part == "main" {
        ids.push(("suggest-lands".into(), "suggest-lands".into()));
        ids.extend((0..5usize).map(|i| (format!("land-icon {i}"), ("land-icon", i).into())));
    }
    let mut row: Vec<_> = cx.update(|window, _| {
        ids.into_iter().map(|(name, id)| (name, window.try_find(id).map(|it| it.bounds()))).collect()
    });
    for icon in [format!("sort-button-{part}-icon"), format!("layout-button-{part}-icon"), "suggest-icon".into()] {
        let at = cx.debug_bounds(Box::leak(icon.clone().into_boxed_str()));
        row.push((icon, at));
    }
    row
}

/// Every section, wide and narrow, zoomed, in columns and free: the field
/// typed in ends where the one not typed in, or its button, did, and grows to
/// the left over the row, which stays as it was.
#[gpui_kit::test]
fn the_field_typed_in_lies_over_the_row_to_the_left(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.51);
    let (mut over, mut capped, mut lines) = (false, false, [false; 2]);
    for (app, free) in [(100, false), (100, true), (125, false)] {
        cx.update(|_, cx| crate::zoom::set(app, cx));
        let z = app as f32 / 100.;
        if free {
            cx.simulate_resize(size(px(1600.), px(3000.)));
            for part in ["main", "side", "interest"] {
                draw(cx);
                crate::deck_sections::test_row::pick_layout(cx, part, 1);
            }
        }
        for width in [1580, 1000, 800, 700, 560, 510, 430, 380, 250, 200] {
            cx.simulate_resize(size(px(width as f32), px(8000.)));
            draw(cx);
            draw(cx);
            // There the main deck's land icons alone are wider than the pane.
            let parts = ["main", "side", "interest"].into_iter().skip(usize::from(width == 200));
            for part in parts {
                let at = format!("{part}, {width} at {app}%, free: {free}");
                let id = |what: &str| SharedString::from(format!("{what}-{part}"));
                let before = row_of(cx, part);
                assert!(before[..5].iter().all(|(_, it)| it.is_some()), "{at}: {before:?}");
                let (row, place) = (before[0].1.unwrap(), before[4].1.unwrap());
                let icon = there(cx, id("quick-icon"));
                let shut = if icon { id("quick-icon") } else { id("quick-add") };
                let was = bounds(cx, shut.clone());
                assert!(near(place.right(), was.right()), "{at}: {place:?} {was:?}");
                // Not typed in, it is over none of them.
                for (name, it) in &before[1..4] {
                    assert!(!it.unwrap().intersects(&was), "{at}: {name} {it:?} {was:?}");
                }
                click(cx, shut);
                draw(cx);
                assert!(typed_in(window, cx).is_some(), "{at}");
                let wide = bounds(cx, id("quick-add"));
                assert!(near(wide.right(), was.right()), "{at}: {was:?} grew to {wide:?}");
                assert!(wide.left() < was.left() && near(wide.top(), place.top()), "{at}: {was:?} {wide:?}");
                // As wide as it is to be, or from where the title begins.
                let begins = before[1].1.unwrap().left();
                assert!(wide.left() >= begins - px(1.), "{at}: {wide:?} past {begins:?}");
                let whole = near(wide.size.width, px(240. * z));
                // (On a line of its own by the room the section counts on, a little less than it has.)
                let two_lines = row.size.height > px(40. * z);
                let short = if two_lines && part != "main" { px(20.) } else { px(1.) };
                assert!(whole || wide.left() - begins < short, "{at}: {wide:?} from {begins:?}");
                capped |= !whole;
                lines[usize::from(two_lines)] = true;
                over |= before[1..4].iter().any(|(_, it)| it.unwrap().intersects(&wide));
                assert_eq!(row_of(cx, part), before, "{at}: the row stays");
                // Each is covered whole, or not at all.
                let cover = cx.debug_bounds(Box::leak(format!("quick-over-{part}").into_boxed_str())).unwrap();
                assert!(cover.left() <= wide.left() + px(0.51) && near(cover.right(), wide.right()), "{at}: {cover:?}");
                let parts = before.iter().filter(|(name, _)| !name.ends_with("header") && !name.contains("quick"));
                for (name, it) in parts.filter_map(|(name, it)| Some((name, (*it)?))) {
                    let beside = it.right() <= cover.left() + px(0.51) || !it.intersects(&cover);
                    let whole = it.left() >= cover.left() - px(0.51) && it.right() <= cover.right() + px(0.51);
                    assert!(beside || whole, "{at}: {name} {it:?} shows in part by {cover:?}");
                }
                write(cx, "gi");
                assert_eq!(row_of(cx, part), before, "{at}: and while typing");
                assert_eq!(bounds(cx, id("quick-add")), wide, "{at}");
                // The card ends where the field does, if the window has the room.
                let preview = bounds(cx, "quick-preview");
                assert!(
                    near(preview.right(), wide.right()) || near(preview.left(), px(8.)),
                    "{at}: {preview:?} by {wide:?}"
                );
                press(cx, "escape");
                press(cx, "escape");
                draw(cx);
                assert_eq!(row_of(cx, part), before, "{at}: and after");
            }
        }
    }
    assert!(over && capped, "over the dropdowns: {over}, up to the title's start: {capped}");
    assert_eq!(lines, [true; 2], "on one line, on two");
}

/// What the field typed in lies over isn't clicked through it, and works
/// again when it is left, by Escape or a click elsewhere.
#[gpui_kit::test]
fn what_is_under_the_field_typed_in_is_not_clicked(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    let suggest = bounds(cx, "suggest-lands").center();
    let before = open(window, cx);
    click(cx, field("main"));
    draw(cx);
    assert!(bounds(cx, field("main")).contains(&suggest));
    cx.simulate_click(suggest, Modifiers::default());
    draw(cx);
    assert!(open(window, cx) == before, "no lands suggested");
    assert_eq!(typed_in(window, cx), Some(Part::Main));
    // Nor by its edge, where the land icons, higher than it, are covered too.
    let edge = point(suggest.x, bounds(cx, field("main")).top() - px(2.));
    cx.simulate_click(edge, Modifiers::default());
    draw(cx);
    assert_eq!(typed_in(window, cx), Some(Part::Main));
    press(cx, "escape");
    draw(cx);
    assert_eq!(typed_in(window, cx), None);
    assert!(!bounds(cx, field("main")).contains(&suggest));
    // The sideboard's dropdowns, beside the field that isn't typed in.
    for width in [1600., 700., 500.] {
        cx.simulate_resize(size(px(width), px(3000.)));
        for part in ["main", "side"] {
            for what in ["sort", "layout"] {
                draw(cx);
                click(cx, SharedString::from(format!("{what}-{part}")));
                draw(cx);
                assert!(there(cx, "popup-menu"), "{what}-{part} at {width}");
                press(cx, "escape");
                draw(cx);
            }
        }
    }
    // A click on the row's title leaves it too.
    cx.simulate_resize(size(px(1600.), px(3000.)));
    draw(cx);
    draw(cx);
    click(cx, field("main"));
    draw(cx);
    assert_eq!(typed_in(window, cx), Some(Part::Main));
    click(cx, "main-title");
    draw(cx);
    assert_eq!(typed_in(window, cx), None);
}

#[gpui_kit::test]
fn low_in_the_window_the_card_is_over_the_field(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    let side = bounds(cx, field("side"));
    cx.simulate_resize(size(px(1600.), side.bottom() + px(40.)));
    draw(cx);
    click(cx, field("side"));
    write(cx, "giant");
    let (at, preview) = (bounds(cx, field("side")), bounds(cx, "quick-preview"));
    assert!(preview.bottom() <= at.top() && preview.top() >= px(0.), "{preview:?} by {at:?}");
    assert_eq!(shown(window, cx).0, Some(Slot::Card(GIANT.into())));
    assert!(cx.debug_bounds("quick-hint").is_some());
    // Where the keys add, but for the section one is in; not in a low window.
    let enter = |keys: &str| crate::keys::label(keys);
    let (side, interest, main) = (enter("shift-enter"), enter("alt-enter"), enter("ctrl-enter"));
    assert_eq!(DeckView::quick_hint_of(Part::Main), format!("{side} sideboard · {interest} interest"));
    assert_eq!(DeckView::quick_hint_of(Part::Sideboard), format!("{interest} interest · {main} main"));
    assert_eq!(DeckView::quick_hint_of(Part::Interest), format!("{side} sideboard · {main} main"));
    press(cx, "escape");
    press(cx, "escape");
    cx.simulate_resize(size(px(1600.), px(420.)));
    draw(cx);
    click(cx, field("main"));
    write(cx, "giant");
    assert!(cx.debug_bounds("quick-hint").is_none());
    let preview = bounds(cx, "quick-preview");
    assert!(preview.top() >= px(0.) && preview.bottom() <= px(420.), "{preview:?}");
}

#[gpui_kit::test]
fn the_key_goes_to_the_section_last_used_and_brings_it_into_sight(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(400.)));
    draw(cx);
    let go = |cx: &mut VisualTestContext| {
        window.update(cx, |v, window, cx| v.go_to_quick_add(window, cx)).unwrap();
        draw(cx);
        draw(cx);
    };
    go(cx);
    assert_eq!(typed_in(window, cx), Some(Part::Main), "before any was clicked in");
    press(cx, "escape");
    window.update(cx, |v, _, _| v.selecting.focus = Some(Part::Interest)).unwrap();
    go(cx);
    assert_eq!(typed_in(window, cx), Some(Part::Interest));
    let at = bounds(cx, field("interest"));
    assert!(at.top() >= px(0.) && at.bottom() <= px(400.), "{at:?}");
    write(cx, "giant");
    // Again: the text selected.
    go(cx);
    write(cx, "b");
    assert_eq!(text(window, cx, Part::Interest), "b");
    // The window's own section.
    window.update(cx, |v, _, _| v.eyes.expand(Part::Sideboard)).unwrap();
    draw(cx);
    go(cx);
    assert_eq!(typed_in(window, cx), Some(Part::Sideboard));
}

#[gpui_kit::test]
fn a_basic_and_the_pool_read_again(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = deck_of(cx, &fixture);
    let cx = &mut cx;
    click(cx, field("main"));
    write(cx, "mountain");
    press(cx, "enter");
    assert!(there(cx, copy("main", MOUNTAIN, 14)));
    // A card made meanwhile is found without typing again; the one shown stays.
    press(cx, "secondary-a");
    write(cx, "gi");
    let card = "name='Gibbon'\nmana_cost='{G}'\ntype_line='Creature — Ape'\nrarity='common'";
    fs::write(fixture.dir.path().join("Alpha/card/gibbon.toml"), card).unwrap();
    window.update(cx, |v, _, cx| v.load_pool(cx)).unwrap();
    draw(cx);
    let (slot, lines) = shown(window, cx);
    assert_eq!((slot, lines[1].as_str()), (Some(Slot::Card(GIANT.into())), "1 of 2"));
    let handle = window.update(cx, |v, _, cx| v.focus_handle(cx)).unwrap();
    assert!(!cx.update(|window, _| handle.is_focused(window)), "it is still typed in");
}

#[gpui_kit::test]
fn cards_of_one_name_say_which_set_they_are_from(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    fs::write(fixture.dir.path().join("Beta/card/bolt.toml"), format!("collector_number='7'\n{}", super::BOLT))
        .unwrap();
    let both = fixture.library.new_collection(&["ALP".to_owned(), "BET".to_owned()], Some("Both")).unwrap();
    let key = fixture.library.new_deck(&both.folder, "Bolts").unwrap();
    let (window, mut cx) = super::window::deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    click(cx, field("main"));
    write(cx, "bolt");
    let set = |cx: &mut VisualTestContext| (shown(window, cx).0, shown(window, cx).1[2].clone());
    assert_eq!(set(cx), (Some(Slot::Card(BOLT.into())), "Alpha (ALP)".to_owned()));
    press(cx, "down");
    assert_eq!(set(cx), (Some(Slot::Card("BET:bolt".into())), "Beta (BET 7)".to_owned()));
    press(cx, "enter");
    assert_eq!((count(window, cx, BOLT)[0], count(window, cx, "BET:bolt")[0]), (0, 1));
    // The only one of its name says none.
    press(cx, "secondary-a");
    write(cx, "owl");
    assert_eq!(shown(window, cx).1.len(), 2);
}
