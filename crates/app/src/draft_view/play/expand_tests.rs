//! Limited's main deck and sideboard filling Play Mode's window: by the
//! button and the key, with a card dragged to the other, and back by
//! itself where the deck area goes.
use super::super::{DraftView, Page};
use super::window_tests::{builder, click, draft, draw, tile};
use card::draft::layout::Slot;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, SharedString, TestAppContext,
    VisualTestContext, WindowHandle, point, px, size,
};

fn filling(window: WindowHandle<DraftView>, cx: &mut VisualTestContext) -> Option<bool> {
    draw(cx);
    draw(cx);
    let part = window.update(cx, |v, _, _| v.eyes.expanded()).unwrap();
    assert_eq!(cx.debug_bounds("deck-expanded").is_some(), part.is_some());
    part
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

#[gpui_kit::test]
fn limited_area_keys_follow_the_highlight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    cx.simulate_resize(size(px(1500.), px(4000.)));
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    draw(cx);
    assert!(cx.debug_bounds("active-deck-area-main").is_some());
    click(cx, SharedString::from("side-title"));
    draw(cx);
    assert!(cx.debug_bounds("active-deck-area-main").is_none());
    assert!(cx.debug_bounds("active-deck-area-side").is_some());
    let zooms = |cx: &mut VisualTestContext| {
        window.update(cx, |v, _, _| [true, false].map(|part| v.eyes.of(part).zoom)).unwrap()
    };
    press(cx, "secondary-1");
    assert_eq!(zooms(cx), [1., 0.9]);
    press(cx, "secondary-2");
    assert_eq!(zooms(cx), [1., 1.]);
    press(cx, "secondary-shift-enter");
    assert_eq!(filling(window, cx), Some(false));
    press(cx, "secondary-shift-enter");
    assert_eq!(filling(window, cx), None);
}

#[gpui_kit::test]
fn the_main_deck_and_the_sideboard_fill_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    cx.simulate_resize(size(px(1500.), px(900.)));
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    draw(cx);
    // The key: the main deck, before any is clicked in.
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), Some(true));
    let area = cx.update(|window, _| window.find("main-area").bounds());
    assert!(area.size.width > px(1450.) && area.bottom() > px(880.) && area.top() < px(60.), "{area:?}");
    assert!(cx.update(|window, _| window.try_find("side-area").is_none() && window.try_find("draft-rail").is_none()));
    // Every card is in sight.
    let frame = cx.update(|window, _| window.find("main-frame").bounds());
    let main = draft(window, cx).working.main.clone();
    for &id in &main {
        let card = cx.update(|window, _| window.find(tile(true, Slot::Card(id))).bounds());
        assert!(frame.contains(&card.origin) && frame.contains(&card.bottom_right()), "{card:?} in {frame:?}");
    }
    // Under the pointer it shows large, with no sidebar to.
    let card = cx.update(|window, _| window.find(tile(true, Slot::Card(main[0]))).bounds());
    let at = card.origin + point(px(20.), px(8.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    draw(cx);
    draw(cx);
    assert!(cx.debug_bounds("card-popup").is_some());
    // To the sideboard, by its drop spot.
    let (button, none) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(MouseDownEvent { button, position: at, modifiers: none, click_count: 1, first_mouse: false });
    for step in 1..=5 {
        let position = at + point(px(4. * step as f32), px(6. * step as f32));
        cx.simulate_event(MouseMoveEvent { position, pressed_button: Some(button), modifiers: none });
    }
    draw(cx);
    let spot = cx.update(|window, _| window.find("side-spot").bounds()).center();
    cx.simulate_event(MouseMoveEvent { position: spot, pressed_button: Some(button), modifiers: none });
    draw(cx);
    cx.simulate_event(MouseUpEvent { button, position: spot, modifiers: none, click_count: 1 });
    draw(cx);
    assert_eq!(draft(window, cx).working.main.len(), main.len() - 1);
    press(cx, "secondary-z");
    assert_eq!(draft(window, cx).working.main.len(), main.len());
    // Escape: the selection first.
    press(cx, "secondary-a");
    press(cx, "escape");
    assert_eq!(filling(window, cx), Some(true));
    press(cx, "escape");
    assert_eq!(filling(window, cx), None);
    assert!(cx.update(|window, _| window.try_find("side-area").is_some()));
    // The sideboard, by its button; the key goes back.
    cx.simulate_resize(size(px(1500.), px(4000.)));
    draw(cx);
    click(cx, SharedString::from("side-expand"));
    assert_eq!(filling(window, cx), Some(false));
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), None);
}

#[gpui_kit::test]
fn it_goes_back_with_the_deck_area(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), Some(true));
    // What went wrong is said over it.
    window
        .update(cx, |v, _, cx| {
            v.error = Some("Something went wrong".into());
            cx.notify();
        })
        .unwrap();
    draw(cx);
    draw(cx);
    let (title, area) =
        (cx.debug_bounds("expanded-title").unwrap(), cx.update(|window, _| window.find("main-area").bounds()));
    assert!(area.top() - title.bottom() > px(16.), "{title:?} {area:?}");
    // The lobby; and there is nothing to fill it with there.
    window
        .update(cx, |v, _, cx| {
            v.navigate(Page::Lobby);
            cx.notify();
        })
        .unwrap();
    assert_eq!(filling(window, cx), None);
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), None);
}

#[gpui_kit::test]
fn while_picking_the_packs_keys_go_back_and_pick_nothing_unseen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = card::draft::supply::deal(&sample, "draft-night", true, Some(7), 15).unwrap();
    window
        .update(cx, |v, window, cx| {
            v.navigate(Page::Lobby);
            v.preview = Some(deal);
            v.local = true;
            v.start(cx).unwrap();
            v.focus = v.current.as_ref().and_then(|d| d.turn(0)).map(|turn| turn.offered[0]);
            v.focus_handle(cx).focus(window, cx);
        })
        .unwrap();
    draw(cx);
    let picks = draft(window, cx).picks.len();
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), Some(true));
    press(cx, "enter");
    assert_eq!((filling(window, cx), draft(window, cx).picks.len()), (None, picks));
    // In sight, it picks.
    press(cx, "enter");
    assert!(draft(window, cx).picks.len() > picks);
    // Hiding the deck area.
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), Some(true));
    press(cx, "d");
    assert_eq!(filling(window, cx), None);
    assert!(window.update(cx, |v, _, _| v.collapsed).unwrap());
    press(cx, "shift-escape");
    assert_eq!(filling(window, cx), None);
}
