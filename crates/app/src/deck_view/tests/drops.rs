//! A card dropped in a free section lies where its ghost was, to the pixel;
//! and what the right-click menus say and don't have over them.
use super::copies::{BOLT, MOUNTAIN, burn, copy};
use super::select::{bounds, press, pull, release, select};
use super::window::{draw, open};
use super::*;
use crate::deck_sections::Grab;
use crate::deck_sections::test_row::pick_sort;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, ElementId, Modifiers, MouseButton, Pixels, Point, SharedString, VisualTestContext, WindowHandle, point, px,
};

const BEAR: &str = "ALP:bear";

/// Drags from `from` to `to`; where the ghost was in the free section
/// `part` as it was let go.
fn drop_at(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>, part: &str) -> Bounds<Pixels> {
    pull(cx, from, to, Modifiers::default());
    let field = bounds(cx, SharedString::from(format!("{part}-free"))).origin;
    let ghost = cx.debug_bounds("deck-ghost").expect("a ghost") - field;
    release(cx, to, Modifiers::default());
    ghost
}

/// The card `id` lies where the ghost was, as large.
fn assert_there(cx: &mut VisualTestContext, id: SharedString, part: &str, ghost: Bounds<Pixels>) {
    let card = bounds(cx, id) - bounds(cx, SharedString::from(format!("{part}-free"))).origin;
    let off = card.origin - ghost.origin;
    assert!(off.x.abs() <= px(0.2) && off.y.abs() <= px(0.2), "{card:?} is not at {ghost:?}");
}

#[gpui_kit::test]
fn a_card_lands_where_its_ghost_was(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    for (n, zoom) in [100, 125, 80].into_iter().enumerate() {
        cx.update(|_, cx| crate::zoom::set(zoom, cx));
        draw(cx);
        pick_sort(cx, "main", 3);
        draw(cx);
        let scale = zoom as f32 / 100.;
        // Within the section, held at any spot of it.
        let field = bounds(cx, "main-free");
        for (x, y) in [(10., 8.), (80., 150.), (61., 33.)] {
            let tile = bounds(cx, copy("main", BOLT, 3));
            let to = field.origin + point(px(700. + x + 0.5), px(180. + y));
            let ghost = drop_at(cx, tile.origin + point(px(x * scale), px(y * scale)), to, "main");
            assert!((ghost.size.width - tile.size.width).abs() <= px(0.5), "{ghost:?} {tile:?}");
            // The one dropped lies over the others: the last.
            let last = open(window, cx).count_of(Part::Main, BOLT) as usize - 1;
            assert_there(cx, copy("main", BOLT, last), "main", ghost);
        }
        // A land from its icon.
        let mountains = open(window, cx).basics.mountain as usize;
        let icon = bounds(cx, ("land-icon", 3usize)).center();
        let ghost = drop_at(cx, icon, field.origin + point(px(500.), px(260.)), "main");
        assert_there(cx, copy("main", MOUNTAIN, mountains), "main", ghost);
        // From another section, whose cards lie in columns.
        if n == 0 {
            let from = bounds(cx, copy("side", BOLT, 0)).origin + point(px(33.), px(9.));
            let ghost = drop_at(cx, from, field.origin + point(px(300.), px(220.)), "main");
            assert_there(cx, copy("main", BOLT, 4), "main", ghost);
        }
    }
    // Saved and read again, it lies there still.
    let was = bounds(cx, copy("main", BOLT, 4));
    super::copies::save(cx);
    window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
    draw(cx);
    assert_eq!(bounds(cx, copy("main", BOLT, 4)), was);
    let _ = key;
}

#[gpui_kit::test]
fn of_several_the_held_one_lands_there_and_the_others_as_they_lay(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (_, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "main", 3);
    let two = [copy("main", BOLT, 3), copy("main", BEAR, 1)];
    select(cx, &two);
    let lie = |cx: &mut VisualTestContext| {
        bounds(cx, copy("main", BOLT, 3)).origin - bounds(cx, copy("main", BEAR, 1)).origin
    };
    let was = lie(cx);
    let bear = bounds(cx, copy("main", BEAR, 1));
    let to = bounds(cx, "main-free").origin + point(px(600.), px(200.));
    // The stack's first card is the one held, where it was held.
    let ghost = drop_at(cx, bear.origin + point(px(40.), px(90.)), to, "main");
    assert_there(cx, copy("main", BEAR, 1), "main", ghost);
    let now = lie(cx);
    assert!((now.x - was.x).abs() < px(0.2) && (now.y - was.y).abs() < px(0.2), "{was:?} {now:?}");
}

#[test]
fn a_card_is_held_at_the_same_spot_at_any_width() {
    let grab = Grab::card(point(px(50.), px(80.)), 100.);
    assert_eq!(grab.held(100.), point(px(50.), px(80.)));
    assert_eq!(grab.held(150.), point(px(75.), px(120.)));
}

/// The right button down on `at`, and the menu drawn.
fn right_click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    draw(cx);
}

/// Waits as long as a tooltip does, the pointer trembling at `at`.
fn wait_there(cx: &mut VisualTestContext, at: Point<Pixels>) -> bool {
    cx.simulate_mouse_move(at + point(px(-1.), px(0.)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(700));
    draw(cx);
    cx.debug_bounds("deck-tip").is_some()
}

#[gpui_kit::test]
fn no_tooltip_lies_over_a_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (_, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let icon = bounds(cx, ("land-icon", 2usize)).center();
    assert!(wait_there(cx, icon), "it has one");
    // Shown, it goes with the right-click; and none comes over the menu.
    right_click(cx, icon);
    assert!(cx.debug_bounds("deck-tip").is_none() && !wait_there(cx, icon));
    let menu = |cx: &mut VisualTestContext| cx.update(|window, _| window.try_find("popup-menu").is_some());
    assert!(menu(cx));
    press(cx, "escape");
    assert!(!menu(cx));
    // Back on a new hover.
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, Modifiers::default());
    draw(cx);
    assert!(wait_there(cx, icon));
    // The Sort dropdown's button too.
    let sort = bounds(cx, "sort-main").center();
    cx.simulate_click(sort, Modifiers::default());
    draw(cx);
    assert!(menu(cx) && !wait_there(cx, sort));
}

fn is_there(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

fn choose(cx: &mut VisualTestContext, item: usize) {
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

fn error(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Option<String> {
    window.update(cx, |v, _, _| v.error.clone()).unwrap()
}

#[gpui_kit::test]
fn edit_card_is_first_and_gray_for_an_added_land(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let view = window.root(&mut cx).unwrap();
    let seen = events(&mut cx, &view);
    let cx = &mut cx;
    let edits = |seen: &Rc<RefCell<Vec<String>>>| {
        seen.borrow().iter().filter(|event| event.starts_with("edit")).cloned().collect::<Vec<_>>()
    };
    let at = |cx: &mut VisualTestContext, id: SharedString| bounds(cx, id).origin + point(px(20.), px(3.));
    // In any section, one of its own or of several copies.
    for (n, id) in
        [copy("main", BOLT, 2), copy("side", BOLT, 0), copy("interest", "ALP:giant", 0)].into_iter().enumerate()
    {
        let at = at(cx, id);
        right_click(cx, at);
        assert!(cx.debug_bounds("no-edit-card").is_none());
        choose(cx, 0);
        assert_eq!(edits(&seen).len(), n + 1);
    }
    assert_eq!(edits(&seen), ["edit bolt.toml", "edit bolt.toml", "edit giant.toml"]);
    // A land added with the icons: there, and does nothing.
    let mountain = at(cx, copy("main", MOUNTAIN, 0));
    right_click(cx, mountain);
    assert!(cx.debug_bounds("no-edit-card").is_some());
    choose(cx, 0);
    assert_eq!((edits(&seen).len(), error(window, cx)), (3, None));
    press(cx, "escape");
    // Of several selected, the card right-clicked's.
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 1), copy("main", MOUNTAIN, 0)]);
    let bear = at(cx, copy("main", BEAR, 1));
    right_click(cx, bear);
    choose(cx, 0);
    assert_eq!(edits(&seen).last().unwrap(), "edit bear.toml");
    let mountain = at(cx, copy("main", MOUNTAIN, 0));
    right_click(cx, mountain);
    assert!(cx.debug_bounds("no-edit-card").is_some());
    press(cx, "escape");
    // One with only a name keeps its own item.
    let name = Target { part: Part::Main, slot: Slot::Card("\"Lightning Bolt\"".into()), nth: 0 };
    let first = window.update(cx, |v, _, _| v.menu_items(&name)[0]).unwrap();
    assert_eq!(first, Some(("Find Sets With This Card…", CardAction::FindSets)));
    assert!(is_there(cx, "main-area"));
}
