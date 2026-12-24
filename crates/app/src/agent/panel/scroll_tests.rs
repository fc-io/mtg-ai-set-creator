//! Scrolling a long chat: it opens at its latest message, an answer comes
//! into view, the wheel goes back to the first message, and a new chat
//! shows its greeting.

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;

use gpui_kit::{Bounds, Entity, Pixels, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point, px};

use super::tests::{panel_with, send};
use super::{AgentPanel, Message};
use crate::agent::Role;

/// Messages before the chat's greeting's answer: many screens of them.
const MESSAGES: usize = 120;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn message(ix: usize, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(format!("agent-message {ix}").into_boxed_str()))
}

/// Whether message `ix` is drawn inside the window.
fn in_view(ix: usize, cx: &mut VisualTestContext) -> bool {
    let height = cx.update(|window, _| window.viewport_size().height);
    message(ix, cx).is_some_and(|bounds| bounds.top() >= px(0.) && bounds.bottom() <= height)
}

fn count(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> usize {
    panel.read_with(cx, |panel, _| panel.chat.messages.len())
}

/// A panel whose chat has the greeting and [`MESSAGES`] more, shown as a
/// chat is opened: at its end.
fn long_chat(cx: &mut TestAppContext) -> (Entity<AgentPanel>, &mut VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let (panel, cx) = panel_with(Arc::new(crate::agent::stub::StubBackend), dir.path(), cx);
    panel.update(cx, |panel, cx| {
        for ix in 0..MESSAGES {
            let role = if ix % 2 == 0 { Role::User } else { Role::Agent };
            panel.chat.messages.push(Message::new(role, format!("Message {ix}: make a red dragon with flying.")));
        }
        panel.scroll_to_bottom();
        cx.notify();
    });
    draw(cx);
    draw(cx);
    (panel, cx, dir)
}

fn wheel(by: f32, cx: &mut VisualTestContext) {
    let size = cx.update(|window, _| window.viewport_size());
    cx.simulate_event(ScrollWheelEvent {
        position: point(size.width / 2., size.height / 3.),
        delta: ScrollDelta::Pixels(point(px(0.), px(by))),
        ..Default::default()
    });
    draw(cx);
}

#[gpui_kit::test]
fn a_long_chat_shows_its_latest_message(cx: &mut TestAppContext) {
    let (panel, cx, _dir) = long_chat(cx);
    let last = count(&panel, cx) - 1;
    assert!(in_view(last, cx), "the latest message");
    assert!(!in_view(0, cx), "not the greeting");
}

#[gpui_kit::test]
fn the_answer_in_a_long_chat_comes_into_view(cx: &mut TestAppContext) {
    let (panel, cx, _dir) = long_chat(cx);
    send(&panel, "help", cx);
    draw(cx);
    draw(cx);
    let last = count(&panel, cx) - 1;
    assert_eq!(last, MESSAGES + 2, "the message and its answer");
    assert!(in_view(last, cx), "the answer");
}

#[gpui_kit::test]
fn the_wheel_goes_back_to_the_first_message_and_down_again(cx: &mut TestAppContext) {
    let (panel, cx, _dir) = long_chat(cx);
    let last = count(&panel, cx) - 1;
    wheel(100_000., cx);
    assert!(in_view(0, cx), "the greeting, at the top");
    assert!(!in_view(last, cx));
    wheel(-100_000., cx);
    assert!(in_view(last, cx), "back at the end");
}

#[gpui_kit::test]
fn a_new_chat_shows_its_greeting(cx: &mut TestAppContext) {
    let (panel, cx, _dir) = long_chat(cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    draw(cx);
    draw(cx);
    assert_eq!(count(&panel, cx), 1);
    assert!(in_view(0, cx));
}

/// Only the messages in view (and a little around) are laid out and
/// painted: with every message drawn each frame, a chat of 144 messages
/// made every redraw of the window take 19 ms.
#[gpui_kit::test]
fn only_the_messages_in_view_are_drawn(cx: &mut TestAppContext) {
    let (panel, cx, _dir) = long_chat(cx);
    let all = count(&panel, cx);
    let drawn = (0..all).filter(|ix| message(*ix, cx).is_some()).count();
    assert!(drawn < all / 2, "{drawn} of {all} messages drawn");
    assert!(message(0, cx).is_none(), "not the greeting, far above");
}
