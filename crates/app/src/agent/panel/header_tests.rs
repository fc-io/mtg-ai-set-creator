//! The panel's header at every width a dock gets: nothing in it overlaps
//! or leaves the panel.

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};

use super::AgentPanel;
use super::tests::{Gate, panel, send};
use crate::agent::models::{Available, Choice, Engine};
use crate::workspace::resize::{MAX_WIDTH, MIN_WIDTH, RIGHT_DOCK_DEFAULT};

/// What the header can show, left to right.
const PARTS: [&str; 5] = ["agent-title", "agent-chats", "agent-new-chat", "agent-model", "agent-effort"];
/// The ones it always shows.
const BUTTONS: [&str; 4] = ["agent-chats", "agent-new-chat", "agent-model", "agent-effort"];

/// Draws the panel `width` wide and returns the parts shown, after
/// checking that they are in the header, in order, and don't overlap.
fn check(width: f32, note: &str, cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    cx.simulate_resize(size(px(width), px(700.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let header = cx.debug_bounds("agent-header").expect("the header is drawn");
    assert_eq!((header.size.width, header.size.height), (px(width), px(32.)), "{note}");
    let shown: Vec<_> = PARTS.iter().filter_map(|part| Some((*part, cx.debug_bounds(part)?))).collect();
    for button in BUTTONS {
        assert!(shown.iter().any(|(part, _)| *part == button), "{note}, {width} wide: {button} isn't drawn");
    }
    let mut end = header.left();
    for (part, bounds) in &shown {
        assert!(bounds.left() >= end, "{note}, {width} wide: {part} starts at {:?}, before {end:?}", bounds.left());
        assert!(bounds.size.width >= px(12.), "{note}, {width} wide: {part} is {:?} wide", bounds.size.width);
        assert!(bounds.top() >= header.top() && bounds.bottom() <= header.bottom(), "{note}, {width} wide: {part}");
        end = bounds.right();
    }
    assert!(end <= header.right(), "{note}, {width} wide: the header ends at {end:?}");
    shown
}

/// Shows `model` as the default, with `gate` still answering: a pick of the
/// chat's own ([`AgentPanel::pick_model`]) would ask the real CLI.
fn show_model(panel: &Entity<AgentPanel>, gate: &Arc<Gate>, model: &str, effort: &str, cx: &mut VisualTestContext) {
    let choice = Choice::new(Engine::Codex, model).with_effort(effort);
    panel.update(cx, |panel, cx| {
        panel.set_backend(gate.clone(), Some(choice), cx);
        // No looking for installed CLIs, so the effort shows everywhere.
        panel.models = Some(Available::fallback(true, true));
    });
}

#[gpui_kit::test]
fn nothing_in_the_header_overlaps_at_any_width(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let widths = || {
        let steps = (0..).map(|n| MIN_WIDTH + 10. * n as f32).take_while(|width| *width <= MAX_WIDTH);
        [RIGHT_DOCK_DEFAULT, MIN_WIDTH].into_iter().chain(steps)
    };
    let check_all = |note: &str, cx: &mut VisualTestContext| {
        for (model, effort) in [("gpt-6.3-astra", "xhigh"), ("a-custom-model-with-a-very-long-name", "medium")] {
            show_model(&panel, &gate, model, effort, cx);
            for width in widths() {
                check(width, &format!("{note}, {model}"), cx);
            }
        }
    };
    check_all("one chat", cx);

    // "Chats" also says how many other chats are thinking, or that one
    // has an answer to read.
    send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    check_all("another chat thinking", cx);
    gate.answer("first");
    cx.run_until_parked();
    panel.read_with(cx, |panel, _| assert!(!panel.unread.is_empty()));
    check_all("another chat unread", cx);
}

#[gpui_kit::test]
fn a_wide_header_shows_everything_and_a_narrow_ones_buttons_work(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    show_model(&panel, &gate, "gpt-6.3-astra", "xhigh", cx);
    let width = |shown: &[(&'static str, Bounds<Pixels>)], name: &str| {
        shown.iter().find(|(part, _)| *part == name).map(|(_, bounds)| bounds.size.width)
    };
    let wide = check(MAX_WIDTH, "wide", cx);
    assert_eq!(wide.len(), PARTS.len());

    // The model gives way first, then "+ New chat"; the effort stays whole.
    let mut last = wide.clone();
    let mut model_cut_alone = false;
    for step in 0..=((MAX_WIDTH - MIN_WIDTH) / 4.) as usize {
        let shown = check(MAX_WIDTH - 4. * step as f32, "narrowing", cx);
        let model_cut = width(&shown, "agent-model") < width(&wide, "agent-model");
        let new_chat_short = width(&shown, "agent-new-chat") < width(&wide, "agent-new-chat");
        model_cut_alone |= model_cut && !new_chat_short;
        assert!(model_cut_alone || !new_chat_short, "+ New chat was shortened before the model");
        last = shown;
    }
    assert!(model_cut_alone);
    assert!(width(&last, "agent-new-chat") < width(&wide, "agent-new-chat"));

    // At the narrowest, the short buttons still do their job.
    let click = |name: &str, cx: &mut VisualTestContext| {
        let at = last.iter().find(|(part, _)| *part == name).unwrap().1.center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    };
    let first = send(&panel, "first", cx);
    cx.run_until_parked();
    gate.answer("first");
    cx.run_until_parked();
    check(MIN_WIDTH, "narrow", cx);
    click("agent-new-chat", cx);
    panel.read_with(cx, |panel, _| assert!(!panel.chat.is(&first)));
    click("agent-chats", cx);
    panel.read_with(cx, |panel, _| assert!(panel.chat_list.is_some()));
    for menu in ["agent-model", "agent-effort"] {
        click(menu, cx);
        cx.update(|window, _| window.find("popup-menu"));
        cx.simulate_keystrokes("escape");
    }
}

#[test]
fn the_narrow_headers_icon_is_in_the_app() {
    use gpui_kit::AssetSource as _;
    let path = gpui_kit::assets::IconName::MessagesSquare.path();
    assert!(crate::icons::Assets.load(&path).unwrap().is_some());
}
