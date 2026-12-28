//! A section that fills the window, by the mouse and the keys: how it is
//! laid out, that everything in it works as in the page, the drop spots of
//! the other sections, Escape's order, and the page as it was after.
use super::copies::{BOLT, MOUNTAIN, burn, copy};
use super::select::{bounds, click_held, press, pull, release, select, selected};
use super::window::{click, draw, open};
use super::*;
use crate::deck_sections::eye::Eye;
use crate::deck_sections::test_row::{main_row, pick_free, pick_sort};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollDelta, ScrollWheelEvent, SharedString, TouchPhase, VisualTestContext, WindowHandle, point, px, size,
};

const BEAR: &str = "ALP:bear";
const PEAK: &str = "ALP:peak";
const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn filling(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Option<Part> {
    window.update(cx, |v, _, _| v.eyes.expanded()).unwrap()
}

fn eye(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> Eye {
    window.update(cx, |v, _, _| v.eyes.of(part)).unwrap()
}

fn look(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part, eye: Eye) {
    window
        .update(cx, |v, _, cx| {
            v.eyes.set(part, eye);
            cx.notify();
        })
        .unwrap();
}

/// The page, to `y`.
fn scroll(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, y: f32) {
    window
        .update(cx, |v, _, cx| {
            v.deck_scroll.set_offset(point(px(0.), px(y)));
            cx.notify();
        })
        .unwrap();
}

fn there(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

/// Presses the button of `part`, and draws until it is measured.
fn expand(cx: &mut VisualTestContext, part: &str) {
    click(cx, SharedString::from(format!("{part}-expand")));
    draw(cx);
    draw(cx);
}

fn near(a: Point<Pixels>, b: Point<Pixels>, by: f32) -> bool {
    (a.x - b.x).abs() <= px(by) && (a.y - b.y).abs() <= px(by)
}

fn window_of(cx: &mut TestAppContext, fixture: &Fixture) -> (WindowHandle<DeckView>, VisualTestContext) {
    let (window, mut vcx, _) = burn(cx, fixture);
    vcx.simulate_resize(size(px(1600.), px(900.)));
    draw(&mut vcx);
    draw(&mut vcx);
    (window, vcx)
}

#[gpui_kit::test]
fn a_section_fills_the_window_and_the_page_comes_back_as_it_was(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    let page = Eye { pan: (-40., 10.), zoom: 0.8 };
    window
        .update(cx, |v, _, cx| {
            v.eyes.set(Part::Main, page);
            v.deck_scroll.set_offset(point(px(0.), px(-30.)));
            cx.notify();
        })
        .unwrap();
    draw(cx);
    draw(cx);
    let (was, text) = (bounds(cx, copy("main", BEAR, 1)), open(window, cx).to_toml());
    expand(cx, "main");
    assert_eq!(filling(window, cx), Some(Part::Main));
    assert!(!there(cx, "side-area") && !there(cx, "interest-area"), "it alone");
    let (area, frame) = (bounds(cx, "main-area"), bounds(cx, "main-frame"));
    assert!(area.left() <= px(17.) && area.right() >= px(1583.), "{area:?}");
    assert!(area.top() < px(50.) && area.bottom() >= px(880.), "{area:?}");
    assert!(frame.bottom() <= area.bottom() && frame.bottom() > area.bottom() - px(20.), "{frame:?} in {area:?}");
    // The deck's name over it; its own top row on one line, with the lands.
    let title = cx.debug_bounds("expanded-title").unwrap();
    assert!(title.bottom() <= area.top());
    assert!(main_row(cx).one_line);
    // Every card is in sight, no larger than at 100%.
    assert!(eye(window, cx, Part::Main).zoom <= 1.);
    for (key, nth) in [(BOLT, 0), (BOLT, 3), (BEAR, 1), (PEAK, 2), (MOUNTAIN, 13)] {
        let card = bounds(cx, copy("main", key, nth));
        assert!(frame.contains(&card.origin) && frame.contains(&card.bottom_right()), "{key} {nth}: {card:?}");
    }
    // Empty columns to the right edge, empty rows to the lower one.
    let empty = |cx: &mut VisualTestContext, r: usize, c: usize| {
        cx.update(|window, _| {
            window.try_find(SharedString::from(format!("main-empty-{r}-{c}"))).map(|zone| zone.bounds())
        })
    };
    let right = (0..40).filter_map(|c| empty(cx, 0, c)).map(|b| b.right()).fold(px(0.), |a, b| a.max(b));
    let low = (0..32).filter_map(|r| empty(cx, r, 6)).map(|b| b.bottom()).fold(px(0.), |a, b| a.max(b));
    assert!(right > frame.right() - was.size.width && low > frame.bottom() - px(20.), "{right:?} {low:?} {frame:?}");
    // The button goes back.
    expand(cx, "main");
    assert_eq!((filling(window, cx), eye(window, cx, Part::Main)), (None, page));
    assert_eq!(bounds(cx, copy("main", BEAR, 1)), was);
    // Every section has one.
    for (id, part) in [("side", Part::Sideboard), ("interest", Part::Interest)] {
        scroll(window, cx, -9000.);
        draw(cx);
        expand(cx, id);
        assert_eq!(filling(window, cx), Some(part));
        assert!(bounds(cx, SharedString::from(format!("{id}-area"))).size.height > px(800.));
        press(cx, "escape");
        assert_eq!(filling(window, cx), None);
    }
    // Nothing of it is in the file, nor a step to undo.
    assert_eq!(open(window, cx).to_toml(), text);
    press(cx, "secondary-z");
    assert_eq!(open(window, cx).to_toml(), text);
}

#[gpui_kit::test]
fn everything_in_it_works_as_in_the_page(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    // The page scrolled, which it no longer is.
    scroll(window, cx, -60.);
    draw(cx);
    expand(cx, "main");
    for app in [100, 125] {
        cx.update(|_, cx| crate::zoom::set(app, cx));
        draw(cx);
        draw(cx);
        // Clicks; the group; the card under the pointer, its popup, + and −.
        select(cx, &[copy("main", BOLT, 3), copy("main", BEAR, 1)]);
        assert_eq!(selected(window, cx).len(), 2);
        press(cx, "escape");
        let bolt = bounds(cx, copy("main", BOLT, 3)).center();
        cx.simulate_mouse_move(bolt, None, NONE);
        draw(cx);
        draw(cx);
        let pointed = window.update(cx, |v, _, _| v.pointed.copy()).unwrap();
        assert_eq!(pointed, Some((Part::Main, Slot::Card(BOLT.into()), 3)));
        assert!(cx.debug_bounds("card-popup").is_some(), "no sidebar shows it");
        let plus = cx.update(|window, _| window.within(copy("main", BOLT, 3)).find("plus").bounds()).center();
        cx.simulate_click(plus, NONE);
        draw(cx);
        assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 5);
        press(cx, "secondary-z");
        assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 4);
        press(cx, "secondary-shift-z");
        press(cx, "secondary-z");
        // A box, up to the lower edge: nothing scrolls.
        let bolt = bounds(cx, copy("main", BOLT, 3));
        let from = point(bolt.left() + px(4.), bolt.bottom() + px(5.));
        pull(cx, from, point(bolt.left() + px(9.), bolt.bottom() - px(6.)), NONE);
        cx.executor().advance_clock(crate::deck_sections::select::TICK * 5);
        draw(cx);
        assert_eq!(bounds(cx, copy("main", BOLT, 3)), bolt);
        release(cx, point(bolt.left() + px(9.), bolt.bottom() - px(6.)), NONE);
        assert_eq!(selected(window, cx), ["main ALP:bolt 3"]);
        press(cx, "escape");
        assert_eq!(filling(window, cx), Some(Part::Main));
        // Right-click ▸ a menu over it.
        cx.simulate_mouse_down(bolt.center(), MouseButton::Right, NONE);
        draw(cx);
        assert!(there(cx, "popup-menu"));
        press(cx, "escape");
        press(cx, "escape");
    }
    cx.update(|_, cx| crate::zoom::set(100, cx));
    draw(cx);
    // Space drags it along; the buttons zoom; find shows all again.
    let all = eye(window, cx, Part::Main);
    let bolt = bounds(cx, copy("main", BOLT, 3));
    cx.simulate_mouse_move(bolt.center(), None, NONE);
    draw(cx);
    let keystroke = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    draw(cx);
    pull(cx, bolt.center(), bolt.center() + point(px(50.), px(20.)), NONE);
    release(cx, bolt.center() + point(px(50.), px(20.)), NONE);
    cx.simulate_event(KeyUpEvent { keystroke });
    draw(cx);
    assert!(near(bounds(cx, copy("main", BOLT, 3)).origin, bolt.origin + point(px(50.), px(20.)), 0.6));
    click(cx, SharedString::from("main-in"));
    assert!(eye(window, cx, Part::Main).zoom > all.zoom);
    click(cx, SharedString::from("main-find"));
    assert_eq!(eye(window, cx, Part::Main), all);
    // The land icons and Suggest Lands.
    let mountains = open(window, cx).basics.mountain;
    cx.update(|window, cx| window.double_click(("land-icon", 3usize), cx));
    draw(cx);
    assert_eq!(open(window, cx).basics.mountain, mountains + 1);
    click(cx, "suggest-lands");
    assert!(open(window, cx).basics.mountain > mountains + 1);
    assert_eq!(filling(window, cx), Some(Part::Main));
}

#[gpui_kit::test]
fn a_card_lands_in_the_empty_row_and_column_it_is_dropped_on(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(1400.)));
    expand(cx, "main");
    // The third row from the top, its fifth column.
    let id = SharedString::from("main-empty-2-4");
    let zone = bounds(cx, id);
    let from = bounds(cx, copy("main", BEAR, 1)).center();
    pull(cx, from, zone.center(), NONE);
    release(cx, zone.center(), NONE);
    let layout = open(window, cx).layout.main.clone();
    assert_eq!((layout.sort, layout.rows.as_ref().map(Vec::len)), (Sort::Custom, Some(3)), "{:?}", layout.rows);
    // Seen anew, since it is another layout; the empty row is there.
    draw(cx);
    let card = bounds(cx, copy("main", BEAR, 1));
    assert!(zone.contains(&card.center()) && filling(window, cx).is_some(), "{card:?} not in {zone:?}");
    // The page has the same rows.
    press(cx, "escape");
    assert_eq!(open(window, cx).layout.main, layout);
}

#[gpui_kit::test]
fn a_free_card_lands_where_its_ghost_was_and_shows_in_the_page(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    let wide = bounds(cx, copy("main", BEAR, 0)).size.width;
    expand(cx, "main");
    assert_eq!(bounds(cx, copy("main", BEAR, 0)).size.width, wide, "they lie to each other as in the page");
    let frame = bounds(cx, "main-frame");
    for (zoom, x, y) in [(1., 1200., 640.), (0.67, 300., 200.), (1.5, 300., 250.)] {
        look(window, cx, Part::Main, Eye { pan: (0., 0.), zoom });
        draw(cx);
        let tile = bounds(cx, copy("main", BEAR, 1));
        let held = point(px(30.), px(12.));
        let to = frame.origin + point(px(x), px(y));
        pull(cx, tile.origin + held, to, NONE);
        let ghost = cx.debug_bounds("deck-ghost").expect("a ghost");
        release(cx, to, NONE);
        let card = bounds(cx, copy("main", BEAR, 1));
        assert!(near(card.origin, ghost.origin, 0.6), "{zoom}: {card:?} is not at {ghost:?}");
    }
    // One low down: the page grows for it, rather than hide it.
    look(window, cx, Part::Main, Eye::default());
    draw(cx);
    let tile = bounds(cx, copy("main", BEAR, 1));
    let to = frame.origin + point(px(500.), px(560.));
    pull(cx, tile.origin + point(px(30.), px(12.)), to, NONE);
    release(cx, to, NONE);
    press(cx, "escape");
    press(cx, "escape");
    draw(cx);
    assert_eq!(filling(window, cx), None);
    let (card, frame) = (bounds(cx, copy("main", BEAR, 1)), bounds(cx, "main-frame"));
    assert!(card.bottom() <= frame.bottom(), "{card:?} in {frame:?}");
}

#[gpui_kit::test]
fn the_other_sections_are_drop_spots_while_a_card_is_dragged(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    expand(cx, "main");
    assert!(!there(cx, "side-spot") && !there(cx, "interest-spot"));
    let area = bounds(cx, "main-area");
    let whole = bounds(cx, "main-frame");
    let bolt = bounds(cx, copy("main", BOLT, 3));
    let middle = bolt.center() + point(px(30.), px(-60.));
    pull(cx, bolt.center(), middle, NONE);
    draw(cx);
    let (side, interest) = (bounds(cx, "side-spot"), bounds(cx, "interest-spot"));
    // Along the lower edge, low; the cards end over them, where they were.
    assert!(side.bottom() <= area.bottom() && side.top() > area.bottom() - px(60.), "{side:?} in {area:?}");
    assert!(side.right() < interest.left() && side.size.height <= px(40.));
    let frame = bounds(cx, "main-frame");
    assert!(frame.bottom() <= side.top() && frame.top() == whole.top());
    for (key, nth) in [(BOLT, 0), (BEAR, 1), (MOUNTAIN, 13)] {
        assert!(bounds(cx, copy("main", key, nth)).bottom() <= side.top(), "{key} isn't under them");
    }
    assert!(!there(cx, "main-spot"), "not itself");
    let to = |cx: &mut VisualTestContext, at: Point<Pixels>| {
        cx.simulate_event(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), modifiers: NONE });
        draw(cx);
        release(cx, at, NONE);
    };
    to(cx, side.center());
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, BOLT), deck.count_of(Part::Sideboard, BOLT)), (3, 2));
    assert!(!there(cx, "side-spot"));
    // As a drop on that section's panel: where the section puts it.
    press(cx, "secondary-z");
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 4);
    // Several together, to the cards of interest.
    select(cx, &[copy("main", BOLT, 3), copy("main", BEAR, 1), copy("main", BEAR, 0)]);
    let bear = bounds(cx, copy("main", BEAR, 1)).center();
    pull(cx, bear, bear + point(px(20.), px(-20.)), NONE);
    draw(cx);
    let interest = bounds(cx, "interest-spot").center();
    to(cx, interest);
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Interest, BOLT), deck.count_of(Part::Interest, BEAR)), (1, 2));
    assert_eq!(filling(window, cx), Some(Part::Main));
    // A land icon, too.
    let icon = cx.update(|window, _| window.find(("land-icon", 3usize)).bounds()).center();
    pull(cx, icon, icon + point(px(20.), px(90.)), NONE);
    draw(cx);
    let side = bounds(cx, "side-spot").center();
    to(cx, side);
    assert_eq!(open(window, cx).side_basics.mountain, 3);
}

#[gpui_kit::test]
fn escape_ends_a_menu_and_a_drag_then_the_selection_then_goes_back(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    expand(cx, "main");
    let deck = open(window, cx);
    click_held(cx, copy("main", BEAR, 1), NONE);
    let bear = bounds(cx, copy("main", BEAR, 1)).center();
    // A menu.
    cx.simulate_mouse_down(bear, MouseButton::Right, NONE);
    draw(cx);
    press(cx, "escape");
    assert!(!there(cx, "popup-menu"));
    assert_eq!((selected(window, cx).len(), filling(window, cx)), (1, Some(Part::Main)));
    // A drag: let go after, nothing is dropped.
    pull(cx, bear, bear + point(px(0.), px(200.)), NONE);
    press(cx, "escape");
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    release(cx, bear + point(px(0.), px(200.)), NONE);
    assert_eq!((selected(window, cx).len(), filling(window, cx)), (1, Some(Part::Main)));
    assert!(open(window, cx) == deck);
    // Dragged along by the middle button.
    let button = MouseButton::Middle;
    cx.simulate_event(MouseDownEvent { button, position: bear, modifiers: NONE, click_count: 1, first_mouse: false });
    press(cx, "escape");
    assert!(!window.update(cx, |v, _, _| v.eyes.is_held()).unwrap());
    cx.simulate_event(MouseUpEvent { button, position: bear, modifiers: NONE, click_count: 1 });
    assert_eq!((selected(window, cx).len(), filling(window, cx)), (1, Some(Part::Main)));
    // The selection, then back; and then what it does in the page.
    press(cx, "escape");
    assert_eq!((selected(window, cx).len(), filling(window, cx)), (0, Some(Part::Main)));
    press(cx, "escape");
    assert_eq!(filling(window, cx), None);
}

#[gpui_kit::test]
fn sorted_anew_or_resized_every_card_shows_and_a_panned_one_stays(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(700.), px(400.)));
    draw(cx);
    draw(cx);
    // (Its button is out of the small window's sight.)
    window.update(cx, |v, window, cx| crate::deck_sections::expand::toggle(v, Part::Main, window, cx)).unwrap();
    draw(cx);
    draw(cx);
    let small = eye(window, cx, Part::Main).zoom;
    assert!(small < 1.);
    let shows = |cx: &mut VisualTestContext| {
        let frame = bounds(cx, "main-frame");
        [(BOLT, 3), (BEAR, 1), (PEAK, 2), (MOUNTAIN, 13)].into_iter().all(|(key, nth)| {
            let card = bounds(cx, copy("main", key, nth));
            frame.contains(&card.origin) && frame.contains(&card.bottom_right())
        })
    };
    assert!(shows(cx));
    cx.simulate_resize(size(px(1500.), px(1000.)));
    draw(cx);
    draw(cx);
    assert!(shows(cx) && eye(window, cx, Part::Main).zoom > small);
    let mine = Eye { pan: (-30., -20.), zoom: 1.5 };
    look(window, cx, Part::Main, mine);
    cx.simulate_resize(size(px(1400.), px(900.)));
    draw(cx);
    draw(cx);
    assert_eq!(eye(window, cx, Part::Main), mine);
    pick_sort(cx, "main", 1);
    draw(cx);
    assert!(shows(cx) && eye(window, cx, Part::Main).zoom <= 1.);
    // The page is seen as at first: it is another layout.
    press(cx, "escape");
    assert_eq!((filling(window, cx), eye(window, cx, Part::Main)), (None, Eye::default()));
}

#[gpui_kit::test]
fn a_deck_deleted_or_changed_elsewhere(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(900.)));
    draw(cx);
    expand(cx, "main");
    let again = |cx: &mut VisualTestContext| {
        window.update(cx, |v, _, cx| v.poll_now(cx)).unwrap();
        draw(cx);
        draw(cx);
    };
    // Changed: shown at once, still filling the window, and said there.
    let mut deck = fixture.deck_file(&key);
    deck.main.push("2 ALP:giant".into());
    fixture.library.save_deck(&key, &deck).unwrap();
    again(cx);
    assert!(there(cx, copy("main", "ALP:giant", 1)));
    assert_eq!(filling(window, cx), Some(Part::Main));
    assert!(window.update(cx, |v, _, _| v.notice.is_some()).unwrap());
    let (title, area) = (cx.debug_bounds("expanded-title").unwrap(), bounds(cx, "main-area"));
    assert!(area.top() - title.bottom() > px(20.), "the notice has its line: {title:?} {area:?}");
    assert!(area.bottom() <= px(900.));
    // Deleted: the page, which offers to restore it.
    fixture.library.delete_deck(&key).unwrap();
    again(cx);
    assert_eq!(filling(window, cx), None);
    assert!(there(cx, "main-area") && there(cx, "side-area"));
}

#[gpui_kit::test]
fn a_plain_scroll_moves_it_along_both_ways_and_the_page_scrolls_as_ever(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx) = window_of(cx, &fixture);
    let cx = &mut cx;
    let wheel = |cx: &mut VisualTestContext, x: f32, y: f32, modifiers: Modifiers| {
        let at = bounds(cx, "main-frame").center();
        let delta = ScrollDelta::Pixels(point(px(x), px(y)));
        cx.simulate_event(ScrollWheelEvent { position: at, delta, modifiers, touch_phase: TouchPhase::Moved });
        draw(cx);
    };
    // In the page: the page scrolls, the section's view stays.
    cx.simulate_resize(size(px(1600.), px(500.)));
    draw(cx);
    wheel(cx, 0., -40., NONE);
    let scrolled = window.update(cx, |v, _, _| v.deck_scroll.offset().y).unwrap();
    assert_eq!((scrolled, eye(window, cx, Part::Main)), (px(-40.), Eye::default()));
    cx.simulate_resize(size(px(1600.), px(900.)));
    scroll(window, cx, 0.);
    draw(cx);
    expand(cx, "main");
    for zoom in [1., 2.] {
        look(window, cx, Part::Main, Eye { pan: (0., 0.), zoom });
        draw(cx);
        let was = bounds(cx, copy("main", BOLT, 3)).origin;
        wheel(cx, -30., 20., NONE);
        let now = bounds(cx, copy("main", BOLT, 3)).origin;
        assert!(near(now, was + point(px(-30.), px(20.)), 0.6), "{zoom}: {was:?} {now:?}");
        // A mouse with one wheel goes across with Shift.
        wheel(cx, 0., 30., Modifiers { shift: true, ..NONE });
        let now = bounds(cx, copy("main", BOLT, 3)).origin;
        assert!(near(now, was + point(px(0.), px(20.)), 0.6), "{zoom}: {was:?} {now:?}");
    }
    // No farther than a drag with Space takes it: some cards stay in sight.
    for (x, y) in [(-1e5, 0.), (1e5, 0.), (0., -1e5), (0., 1e5)] {
        look(window, cx, Part::Main, Eye::default());
        draw(cx);
        wheel(cx, x, y, NONE);
        let frame = bounds(cx, "main-frame");
        let seen = [(BOLT, 0), (BOLT, 3), (BEAR, 1), (PEAK, 2), (MOUNTAIN, 13)].into_iter().any(|(key, nth)| {
            cx.update(|window, _| {
                window.try_find(copy("main", key, nth)).is_some_and(|c| c.bounds().intersects(&frame))
            })
        });
        assert!(seen, "{x} {y}");
    }
    // The page's own view and scroll are as they were.
    press(cx, "escape");
    assert_eq!((filling(window, cx), eye(window, cx, Part::Main)), (None, Eye::default()));
}
