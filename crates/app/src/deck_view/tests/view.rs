//! A section panned and zoomed: Space and the middle button, the buttons
//! in its corner, `⌘`-scroll; and that everything done to a card hits it
//! wherever it is drawn.
use super::copies::{BOLT, MOUNTAIN, burn, copy, save};
use super::select::{bounds, click_held, press, pull, release};
use super::window::{click, drag, draw, open};
use super::*;
use crate::deck_sections::eye::Eye;
use crate::deck_sections::test_row::pick_free;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Focusable as _, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent, SharedString, TouchPhase, VisualTestContext,
    WindowHandle, point, px, size,
};

const BEAR: &str = "ALP:bear";
const PEAK: &str = "ALP:peak";
const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn space(cx: &mut VisualTestContext, down: bool) {
    let keystroke = Keystroke::parse("space").unwrap();
    match down {
        true => cx.simulate_event(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }),
        false => cx.simulate_event(KeyUpEvent { keystroke }),
    }
    draw(cx);
}

/// Drags with `button` from `from` by `by`.
fn sweep(cx: &mut VisualTestContext, button: MouseButton, from: Point<Pixels>, by: Point<Pixels>) {
    cx.simulate_event(MouseDownEvent { button, position: from, modifiers: NONE, click_count: 1, first_mouse: false });
    for step in 1..=5 {
        let position = from + by * (step as f32 / 5.);
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers: NONE });
    }
    draw(cx);
    cx.simulate_event(MouseUpEvent { button, position: from + by, modifiers: NONE, click_count: 1 });
    draw(cx);
}

fn eye(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> Eye {
    window.update(cx, |v, _, _| v.eyes.of(part)).unwrap()
}

fn look(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part, x: f32, y: f32, zoom: f32) {
    window
        .update(cx, |v, _, cx| {
            v.eyes.set(part, Eye { pan: (x, y), zoom });
            cx.notify();
        })
        .unwrap();
    draw(cx);
    draw(cx);
}

fn near(a: Point<Pixels>, b: Point<Pixels>, by: f32) -> bool {
    (a.x - b.x).abs() <= px(by) && (a.y - b.y).abs() <= px(by)
}

#[gpui_kit::test]
fn space_and_the_middle_button_drag_a_section_along(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let deck = open(window, cx);
    let bolt = |cx: &mut VisualTestContext| bounds(cx, copy("main", BOLT, 0)).origin;
    let side = |cx: &mut VisualTestContext| bounds(cx, copy("side", BOLT, 0)).origin;
    let (was, side_was) = (bolt(cx), side(cx));
    // The pointer is on a card: held, Space drags the section, not it.
    let from = bounds(cx, copy("main", BOLT, 3)).center();
    cx.simulate_mouse_move(from, None, NONE);
    draw(cx);
    space(cx, true);
    sweep(cx, MouseButton::Left, from, point(px(60.), px(35.)));
    assert!(near(bolt(cx), was + point(px(60.), px(35.)), 0.6), "{:?} from {was:?}", bolt(cx));
    assert_eq!(side(cx), side_was, "that section alone");
    assert!(open(window, cx) == deck && window.update(cx, |v, _, _| v.group().is_empty()).unwrap());
    // Again while it is held, and let go: a drag is the card's.
    sweep(cx, MouseButton::Left, from, point(px(-30.), px(0.)));
    assert!(near(bolt(cx), was + point(px(30.), px(35.)), 0.6));
    space(cx, false);
    assert!(!window.update(cx, |v, _, _| v.eyes.is_held()).unwrap());
    drag(cx, copy("main", BOLT, 0), "main-new");
    assert!(open(window, cx) != deck, "a card's drag again");
    press(cx, "secondary-z");
    // The middle button needs no Space. The page never scrolled.
    let from = bounds(cx, copy("side", BOLT, 0)).center();
    sweep(cx, MouseButton::Middle, from, point(px(25.), px(10.)));
    assert!(near(side(cx), side_was + point(px(25.), px(10.)), 0.6));
    assert_eq!(window.update(cx, |v, _, _| v.deck_scroll.offset()).unwrap(), point(px(0.), px(0.)));
    // No farther than a little past the cards.
    let area = bounds(cx, "main-frame");
    for by in [point(px(9000.), px(0.)), point(px(-19000.), px(0.))] {
        sweep(cx, MouseButton::Middle, area.center(), by);
        let some = [(BOLT, 0), (BEAR, 0), (PEAK, 0), (MOUNTAIN, 13)].into_iter().any(|(key, nth)| {
            let card = cx.update(|window, _| window.try_find(copy("main", key, nth)).map(|card| card.bounds()));
            card.is_some_and(|card| card.intersects(&area))
        });
        assert!(some, "some card stays in sight: {:?}", eye(window, cx, Part::Main));
    }
    // It is no step to undo, nor anything in the file.
    let text = open(window, cx).to_toml();
    look(window, cx, Part::Main, -40., 10., 1.5);
    assert_eq!(open(window, cx).to_toml(), text);
}

#[gpui_kit::test]
fn space_never_sticks_and_only_over_a_section(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let held = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| v.eyes.is_held()).unwrap();
    let over = bounds(cx, copy("main", BEAR, 1)).center();
    // Off the sections it is nobody's.
    let there = bounds(cx, "main-title").center();
    cx.simulate_mouse_move(there, None, NONE);
    draw(cx);
    space(cx, true);
    assert!(!held(cx));
    space(cx, false);
    cx.simulate_mouse_move(over, None, NONE);
    draw(cx);
    // The window is left while it is held.
    cx.update(|window, _| window.activate_window());
    draw(cx);
    cx.simulate_mouse_move(over, None, NONE);
    draw(cx);
    space(cx, true);
    assert!(held(cx));
    cx.deactivate_window();
    draw(cx);
    assert!(!held(cx));
    cx.update(|window, _| window.activate_window());
    draw(cx);
    cx.simulate_mouse_move(over, None, NONE);
    draw(cx);
    // The focus goes elsewhere while it is held and dragging.
    space(cx, true);
    cx.simulate_mouse_down(over, MouseButton::Left, NONE);
    assert!(held(cx));
    cx.update(|window, cx| window.blur(cx));
    draw(cx);
    draw(cx);
    assert!(!held(cx));
    cx.simulate_mouse_up(over, MouseButton::Left, NONE);
    // The button is let go outside the window.
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Middle,
        position: over,
        modifiers: NONE,
        click_count: 1,
        first_mouse: false,
    });
    assert!(held(cx));
    cx.simulate_mouse_move(over + point(px(9.), px(0.)), None, NONE);
    assert!(!held(cx));
    // A focused button isn't pressed by it, over a section.
    let before = eye(window, cx, Part::Main);
    cx.update(|window, cx| window.click(SharedString::from("main-in"), cx));
    draw(cx);
    let zoomed = eye(window, cx, Part::Main);
    assert!(zoomed.zoom > before.zoom);
    let there = bounds(cx, copy("main", BEAR, 1)).center();
    cx.simulate_mouse_move(there, None, NONE);
    draw(cx);
    space(cx, true);
    space(cx, false);
    assert_eq!(eye(window, cx, Part::Main).zoom, zoomed.zoom);
}

#[gpui_kit::test]
fn the_buttons_zoom_and_find_and_work_by_keyboard(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let wide = |cx: &mut VisualTestContext| bounds(cx, copy("main", BOLT, 0)).size.width;
    let (one, frame) = (wide(cx), bounds(cx, "main-frame"));
    click(cx, SharedString::from("main-out"));
    assert!((wide(cx) - one * 0.9).abs() < px(1.), "{:?} of {one:?}", wide(cx));
    click(cx, SharedString::from("main-out"));
    assert!((wide(cx) - one * 0.8).abs() < px(1.));
    assert_eq!(bounds(cx, "main-frame"), frame, "the section stays as large");
    assert_eq!(bounds(cx, copy("side", BOLT, 0)).size.width, one, "each its own");
    // Zoomed out, there are more places to drop on, to the right edge.
    let last = |cx: &mut VisualTestContext| {
        let mut there = |c: usize| {
            cx.update(|window, _| window.try_find(SharedString::from(format!("main-empty-0-{c}"))).is_some())
        };
        (6..40usize).take_while(|&c| there(c)).count()
    };
    let more = last(cx);
    click(cx, SharedString::from("main-find"));
    assert_eq!((wide(cx), eye(window, cx, Part::Main)), (one, Eye::default()));
    assert!(last(cx) < more);
    // With the app's zoom: 125% and 80% are 100%.
    cx.update(|_, cx| crate::zoom::set(125, cx));
    draw(cx);
    draw(cx);
    let larger = wide(cx);
    assert!((larger - one * 1.25).abs() < px(1.5), "{larger:?} {one:?}");
    look(window, cx, Part::Main, 0., 0., 0.8);
    assert!((wide(cx) - one).abs() <= px(1.), "{:?} {one:?}", wide(cx));
    // The app's keys are the app's alone.
    let eye_was = eye(window, cx, Part::Main);
    cx.update(|_, cx| crate::zoom::step(crate::zoom::Step::Out, cx));
    draw(cx);
    assert_eq!(eye(window, cx, Part::Main).zoom, eye_was.zoom);
    cx.update(|_, cx| crate::zoom::set(100, cx));
    draw(cx);
    // The focus goes to them (Tab, in the app's window), Enter presses.
    look(window, cx, Part::Main, 0., 0., 1.);
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    cx.simulate_mouse_move(point(px(2.), px(2.)), None, NONE);
    let mut zooms = Vec::new();
    for _ in 0..60 {
        cx.update(|window, cx| window.focus_next(cx));
        draw(cx);
        press(cx, "enter");
        cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
        draw(cx);
        // A menu closes; Quick add's field would give the keys back to the deck.
        if window.update(cx, |v, window, cx| v.quick_part(window, cx)).unwrap().is_none() {
            press(cx, "escape");
        }
        zooms.push(eye(window, cx, Part::Main).zoom);
    }
    assert!(zooms.iter().any(|&zoom| zoom != 1.), "{zooms:?}");
}

#[gpui_kit::test]
fn a_scroll_zooms_with_the_key_and_scrolls_the_page_without(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(600.)));
    draw(cx);
    draw(cx);
    let at = bounds(cx, copy("main", PEAK, 2)).center();
    let scroll = |cx: &mut VisualTestContext, y: f32, modifiers: Modifiers| {
        let delta = ScrollDelta::Pixels(point(px(0.), px(y)));
        cx.simulate_event(ScrollWheelEvent { position: at, delta, modifiers, touch_phase: TouchPhase::Moved });
        draw(cx);
        draw(cx);
    };
    cx.simulate_mouse_move(at, None, NONE);
    let on = |cx: &mut VisualTestContext, at: Point<Pixels>| {
        let card = bounds(cx, copy("main", PEAK, 2));
        let from = at - card.origin;
        (from.x / card.size.width, from.y / card.size.width)
    };
    let was = on(cx, at);
    for y in [60., 60., -200., 30.] {
        scroll(cx, y, Modifiers::secondary_key());
        let now = on(cx, at);
        assert!((now.0 - was.0).abs() < 0.03 && (now.1 - was.1).abs() < 0.03, "{y}: {was:?} {now:?}");
    }
    assert!(eye(window, cx, Part::Main).zoom < 0.95);
    let offset = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| v.deck_scroll.offset().y).unwrap();
    assert_eq!(offset(cx), px(0.));
    let zoom = eye(window, cx, Part::Main);
    scroll(cx, -90., NONE);
    assert_eq!((offset(cx), eye(window, cx, Part::Main)), (px(-90.), zoom), "the page");
}

/// Where the top left of the card `id` is in the section, in its points.
fn place(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, key: &str, nth: usize) -> (f32, f32) {
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    let places = open(window, cx).shown_layout(&pool.cards).main.places;
    let slot = Slot::Card(key.into());
    places.into_iter().filter(|place| place.0 == slot).nth(nth).map(|(_, x, y)| (x, y)).unwrap()
}

#[gpui_kit::test]
fn a_free_card_lands_where_its_ghost_was_at_any_pan_and_zoom(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    let looks =
        [(100, 0., 0., 1.), (100, -150., 40., 0.6), (125, 60., -30., 0.8), (80, -90., 20., 2.3), (150, 30., 30., 0.33)];
    for (app, x, y, zoom) in looks {
        cx.update(|_, cx| crate::zoom::set(app, cx));
        look(window, cx, Part::Main, x, y, zoom);
        // The page scrolled too.
        window
            .update(cx, |v, _, cx| {
                v.deck_scroll.set_offset(point(px(0.), px(-20.)));
                cx.notify();
            })
            .unwrap();
        draw(cx);
        // One in sight.
        let scale = app as f32 / 100. * zoom;
        let there = ((90. / scale - x).round(), (40. / scale - y).round());
        window
            .update(cx, |v, _, cx| {
                let bolt = Slot::Card(BOLT.into());
                v.edit(cx, |deck, cards| deck.place_free(Some(Part::Main), (&bolt, 0), Part::Main, there, cards))
                    .unwrap();
            })
            .unwrap();
        draw(cx);
        draw(cx);
        let last = open(window, cx).count_of(Part::Main, BOLT) as usize - 1;
        let tile = bounds(cx, copy("main", BOLT, last));
        let frame = bounds(cx, "main-frame");
        let from = tile.origin + point(tile.size.width * 0.3, tile.size.height * 0.4);
        let to = point(frame.left() + px(430.3), frame.top() + px(170.7));
        pull(cx, from, to, NONE);
        let ghost = cx.debug_bounds("deck-ghost").expect("a ghost");
        release(cx, to, NONE);
        let card = bounds(cx, copy("main", BOLT, last));
        assert!(near(card.origin, ghost.origin, 0.6), "{app}% {zoom}: {card:?} is not at {ghost:?}");
        assert!((card.size.width - ghost.size.width).abs() <= px(0.6), "{app}% {zoom}: {card:?} {ghost:?}");
        // From the sideboard's columns, at another zoom than theirs.
        let from = bounds(cx, copy("side", MOUNTAIN, 0)).origin + point(px(40.), px(8.));
        let to = point(frame.left() + px(620.), frame.top() + px(150.));
        pull(cx, from, to, NONE);
        let ghost = cx.debug_bounds("deck-ghost").expect("a ghost");
        release(cx, to, NONE);
        let nth = open(window, cx).basics.mountain as usize - 1;
        let card = bounds(cx, copy("main", MOUNTAIN, nth));
        assert!(near(card.origin, ghost.origin, 0.6), "{app}% {zoom}: {card:?} is not at {ghost:?}");
        press(cx, "secondary-z");
    }
}

#[gpui_kit::test]
fn a_card_partly_outside_stays_there_cut_off_and_is_found(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    let frame = bounds(cx, "main-frame");
    let last = 3;
    // Half out to the left and above, then below the lower edge.
    let low = f32::from(frame.size.height) - 60.;
    for (key, last, x, y, held) in [(BOLT, last, -60., -110., (100., 150.)), (BEAR, 1, 300., low, (80., 20.))] {
        let tile = bounds(cx, copy("main", key, last));
        let held = point(px(held.0), px(held.1));
        let to = frame.origin + point(px(x), px(y)) + held;
        pull(cx, tile.origin + held, to, NONE);
        let ghost = cx.debug_bounds("deck-ghost").unwrap();
        release(cx, to, NONE);
        assert!(near(bounds(cx, copy("main", key, last)).origin, ghost.origin, 0.6), "not nudged");
        assert_eq!(bounds(cx, "main-frame"), frame, "nor does the section grow");
        if x < 0. {
            let at = place(window, cx, BOLT, last);
            assert!(at.0 < -30. && at.1 < -60., "{at:?}");
            // What is cut off can't be pointed at: the top row's title is.
            let title = bounds(cx, "main-title").center();
            cx.simulate_click(title, NONE);
            draw(cx);
            assert!(window.update(cx, |v, _, _| v.group().is_empty()).unwrap());
            save(cx);
            window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
            draw(cx);
            assert_eq!(place(window, cx, BOLT, last), at, "as the file has it");
            // The button finds it whole; again, back.
            click(cx, SharedString::from("main-find"));
            let whole = bounds(cx, copy("main", BOLT, last));
            assert!(whole.left() >= frame.left() && whole.top() >= frame.top(), "{whole:?} in {frame:?}");
            click(cx, SharedString::from("main-find"));
            assert_eq!(eye(window, cx, Part::Main), Eye::default());
        }
    }
    // One very far away, too.
    window
        .update(cx, |v, _, cx| {
            let bear = Slot::Card(BEAR.into());
            v.edit(cx, |deck, cards| deck.place_free(Some(Part::Main), (&bear, 0), Part::Main, (-9000., 7000.), cards))
                .unwrap();
        })
        .unwrap();
    draw(cx);
    assert!(cx.update(|window, _| window.try_find(copy("main", BEAR, 1)).is_none()), "not drawn");
    click(cx, SharedString::from("main-find"));
    let found = bounds(cx, copy("main", BEAR, 1));
    assert!(frame.contains(&found.center()), "{found:?} in {frame:?}");
    assert_eq!(open(window, cx).part_count(Part::Main), fixture.deck_file(&key).part_count(Part::Main));
}

#[gpui_kit::test]
fn everything_hits_the_card_where_it_is_drawn(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let selected = |cx: &mut VisualTestContext| {
        let group = window.update(cx, |v, _, _| v.group()).unwrap();
        group.into_iter().map(|copy| (copy.1, copy.2)).collect::<Vec<_>>()
    };
    let card = |key: &str, nth: usize| (Slot::Card(key.into()), nth);
    for (app, zoom) in [(100, 0.67), (125, 1.1), (80, 0.5)] {
        cx.update(|_, cx| crate::zoom::set(app, cx));
        look(window, cx, Part::Main, 70., 25., zoom);
        // A click; the pointer's card; − and +; a menu.
        click_held(cx, copy("main", BEAR, 1), NONE);
        assert_eq!(selected(cx), [card(BEAR, 1)]);
        press(cx, "escape");
        let bolt = bounds(cx, copy("main", BOLT, 3));
        cx.simulate_mouse_move(bolt.center(), None, NONE);
        draw(cx);
        draw(cx);
        assert_eq!(window.update(cx, |v, _, _| v.pointed.copy()).unwrap().map(|c| (c.1, c.2)), Some(card(BOLT, 3)));
        let plus = cx.update(|window, _| window.within(copy("main", BOLT, 3)).find("plus").bounds());
        assert!(plus.size.width >= px(12.), "large enough to hit: {plus:?}");
        cx.simulate_click(plus.center(), NONE);
        draw(cx);
        assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 5, "{app} {zoom}");
        press(cx, "secondary-z");
        let bear = bounds(cx, copy("main", BEAR, 1)).center();
        cx.simulate_mouse_down(bear, MouseButton::Right, NONE);
        draw(cx);
        assert_eq!(selected(cx), [card(BEAR, 1)]);
        press(cx, "escape");
        press(cx, "escape");
        // A box from under the first column to the second's last card.
        let (bolt, bear) = (bounds(cx, copy("main", BOLT, 3)), bounds(cx, copy("main", BEAR, 1)));
        let from = point(bolt.left() + px(4.), bolt.bottom() + px(5.));
        let to = point(bolt.left() + px(9.), bolt.bottom() - px(6.));
        pull(cx, from, to, NONE);
        release(cx, to, NONE);
        assert_eq!(selected(cx), [card(BOLT, 3)], "{bolt:?} {bear:?}");
        // To an empty place, and back.
        let before = open(window, cx);
        drag(cx, copy("main", BOLT, 3), "main-new");
        let layout = open(window, cx).layout.main.clone();
        assert_eq!((layout.sort, layout.rows), (Sort::Custom, Some(vec![6])));
        assert_eq!(eye(window, cx, Part::Main), Eye { pan: (70., 25.), zoom }, "a drag leaves the view as it is");
        press(cx, "secondary-z");
        assert!(open(window, cx).cards() == before.cards());
    }
}

#[gpui_kit::test]
fn a_card_held_near_the_edge_moves_the_section_on(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // The Peaks in the thirtieth column, far past the edge.
    window
        .update(cx, |v, _, cx| {
            let cell = card::deck_rows::Cell { row: 0, column: 29, index: 0, per_row: 8 };
            let peak = [(Part::Main, Slot::Card(PEAK.into()), 0)];
            v.move_group(&peak, Part::Main, To::Cell(cell), cx).unwrap();
        })
        .unwrap();
    draw(cx);
    draw(cx);
    let frame = bounds(cx, "main-frame");
    let from = bounds(cx, copy("main", BOLT, 3)).center();
    let edge = point(frame.right() - px(6.), from.y);
    pull(cx, from, edge, NONE);
    let ticks = |cx: &mut VisualTestContext, n: usize| {
        for _ in 0..n {
            cx.executor().advance_clock(crate::deck_sections::select::TICK);
            draw(cx);
        }
    };
    ticks(cx, 5);
    let some = eye(window, cx, Part::Main).pan.0;
    assert!(some < -10., "{some}");
    ticks(cx, 400);
    let end = eye(window, cx, Part::Main).pan.0;
    ticks(cx, 20);
    assert_eq!(eye(window, cx, Part::Main).pan.0, end, "no farther than there are places");
    // Let go there: beside the Peak, or on it; and it stops.
    release(cx, edge, NONE);
    let rows = open(window, cx).layout.main.rows.clone().unwrap();
    assert!(rows[0] >= 30, "{rows:?}");
    ticks(cx, 5);
    assert!(window.update(cx, |v, _, cx| !cx.has_active_drag() && !v.eyes.is_held()).unwrap());
}

#[gpui_kit::test]
fn the_buttons_over_a_card_are_not_the_cards(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    // A Bolt under all three of them, whatever the zoom does to it.
    let frame = bounds(cx, "main-frame").size;
    let at = (f32::from(frame.width) - 150., f32::from(frame.height) - 200.);
    window
        .update(cx, |v, _, cx| {
            let bolt = Slot::Card(BOLT.into());
            v.edit(cx, |deck, cards| deck.place_free(Some(Part::Main), (&bolt, 0), Part::Main, at, cards)).unwrap();
        })
        .unwrap();
    draw(cx);
    let card = copy("main", BOLT, 3);
    let deck = open(window, cx);
    for name in ["find", "out", "in", "in", "in"] {
        let button = bounds(cx, SharedString::from(format!("main-{name}"))).center();
        assert!(bounds(cx, card.clone()).contains(&button), "{name} lies over the card");
        cx.simulate_mouse_move(button, None, NONE);
        draw(cx);
        draw(cx);
        let quiet = |cx: &mut VisualTestContext| {
            // (Zoomed in, the card may be out of the frame.)
            let steps = cx.update(|window, _| {
                window.try_find(card.clone()).is_some() && window.within(card.clone()).try_find("plus").is_some()
            });
            let pointed = window.update(cx, |v, _, _| v.pointed.copy()).unwrap();
            assert!(cx.debug_bounds("card-popup").is_none() && !steps && pointed.is_none(), "{name}: {pointed:?}");
        };
        quiet(cx);
        let was = eye(window, cx, Part::Main);
        // Pressed twice, quickly: no double-click of the card either.
        for click_count in [1, 2] {
            let (button_down, modifiers) = (MouseButton::Left, NONE);
            cx.simulate_event(MouseDownEvent {
                button: button_down,
                position: button,
                modifiers,
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(MouseUpEvent { button: button_down, position: button, modifiers, click_count });
            draw(cx);
        }
        quiet(cx);
        assert!(name == "find" || eye(window, cx, Part::Main) != was, "{name} did what it does");
        assert!(window.update(cx, |v, _, _| v.group().is_empty()).unwrap() && open(window, cx) == deck, "{name}");
        // Back, for the next.
        look(window, cx, Part::Main, 0., 0., 1.);
    }
    // Beside them the card has all of it.
    let beside = bounds(cx, card.clone()).origin + point(px(30.), px(30.));
    cx.simulate_mouse_move(beside, None, NONE);
    draw(cx);
    draw(cx);
    assert!(cx.debug_bounds("card-popup").is_some());
}
