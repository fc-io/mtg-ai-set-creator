//! The start screen, clicked as a person would.
use super::super::tests::library;
use super::super::{limited, open_play_mode, play_mode};
use super::*;
use core::prelude::v1::test;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext};

fn open(cx: &mut TestAppContext) -> (Entity<PlayMode>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        open_play_mode(cx);
    });
    let (handle, play) = cx.update(|cx| play_mode(cx)).unwrap();
    (play, VisualTestContext::from_window(handle, cx))
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn shown(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

#[gpui_kit::test]
fn the_start_screen_offers_only_limited_and_constructed(cx: &mut TestAppContext) {
    let _library = library();
    let (play, mut cx) = open(cx);
    let cx = &mut cx;
    let mode = |cx: &mut VisualTestContext| play.read_with(cx, |play, _| play.mode());
    assert_eq!(mode(cx), None);
    click("mode-limited", cx);
    assert_eq!(mode(cx), Some(Mode::Limited));
    assert!(cx.update(|_, cx| limited::shown(cx)).is_some());
    assert!(!shown("mode-limited", cx) && !shown("mode-constructed", cx));
    // Back to the start, then Constructed.
    play.update_in(cx, |play, window, cx| play.open_start(window, cx));
    click("mode-constructed", cx);
    assert_eq!(mode(cx), Some(Mode::Constructed));
    assert!(cx.update(|_, cx| limited::shown(cx)).is_none());
    assert!(!shown("mode-limited", cx));
}

/// With nowhere to keep decks there is no Constructed, and it says so;
/// Limited works.
#[gpui_kit::test]
fn without_a_library_constructed_says_why_and_limited_opens(cx: &mut TestAppContext) {
    let (play, mut cx) = open(cx);
    let cx = &mut cx;
    click("mode-constructed", cx);
    assert!(play.read_with(cx, |play, _| play.constructed_workspace().is_none()));
    assert!(shown("no-library", cx) && shown("mode-limited", cx));
    click("mode-limited", cx);
    assert!(cx.update(|_, cx| limited::shown(cx)).is_some());
}
