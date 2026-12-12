//! Queued prompts ([`super::queue`]) in the panel, with the backend that
//! answers only when the test says so.

use std::path::Path;
use std::sync::Arc;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::tests::{Gate, panel, review_item, send, stored, texts};
use crate::agent::{Role, threads};

/// Types `message` in the composer and presses Send.
fn type_and_send(panel: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) {
    panel.update_in(cx, |panel, window, cx| {
        panel.composer.update(cx, |composer, cx| composer.set_value(message, window, cx));
        panel.send(window, cx);
    });
    cx.run_until_parked();
}

fn queued(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| panel.chat.queue.iter().map(|queued| queued.text.clone()).collect())
}

fn composer(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string())
}

fn stored_queue(root: &Path, id: &str) -> Vec<String> {
    threads::load(root, id).unwrap().queue.into_iter().map(|queued| queued.text).collect()
}

#[gpui_kit::test]
fn send_while_busy_queues_and_each_starts_in_order_when_the_last_is_done(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    send(&panel, "first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "second", cx);
    type_and_send(&panel, "third", cx);
    // Queued, not sent; the composer is free for the next one.
    assert_eq!(queued(&panel, cx), ["second", "third"]);
    assert_eq!(composer(&panel, cx), "");
    assert!(!gate.waits("second"));
    assert_eq!(texts(&panel, cx), ["first"]);
    panel.read_with(cx, |panel, _| {
        let run = panel.chat.run.as_ref().unwrap();
        assert!(panel.pending_status(run, "Thinking").ends_with(" · 2 queued"));
    });

    gate.answer("first");
    cx.run_until_parked();
    assert!(gate.waits("second"));
    assert_eq!(queued(&panel, cx), ["third"]);
    assert_eq!(texts(&panel, cx), ["first", "answer to first", "second"]);

    gate.answer("second");
    cx.run_until_parked();
    gate.answer("third");
    cx.run_until_parked();
    assert_eq!(
        texts(&panel, cx),
        ["first", "answer to first", "second", "answer to second", "third", "answer to third"]
    );
    assert!(queued(&panel, cx).is_empty());
    panel.read_with(cx, |panel, _| assert!(!panel.is_busy()));
}

#[gpui_kit::test]
fn a_queued_prompt_is_removed_or_edited_back_into_the_composer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    send(&panel, "first", cx);
    cx.run_until_parked();
    for message in ["a", "b", "c"] {
        type_and_send(&panel, message, cx);
    }
    panel.update(cx, |panel, cx| panel.unqueue(1, cx));
    assert_eq!(queued(&panel, cx), ["a", "c"]);

    // ✎ with an empty composer moves it there.
    panel.update_in(cx, |panel, window, cx| panel.edit_queued(0, window, cx));
    assert_eq!(composer(&panel, cx), "a");
    assert_eq!(queued(&panel, cx), ["c"]);

    // With text in the composer, that text takes its place.
    panel.update_in(cx, |panel, window, cx| panel.edit_queued(0, window, cx));
    assert_eq!(composer(&panel, cx), "c");
    assert_eq!(queued(&panel, cx), ["a"]);
}

#[gpui_kit::test]
fn a_queue_stays_with_its_chat_and_goes_on_there_in_the_background(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let first = send(&panel, "first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "next", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    assert!(queued(&panel, cx).is_empty());

    gate.answer("first");
    cx.run_until_parked();
    assert!(gate.waits("next"), "the queued one starts in its own chat");
    gate.answer("next");
    cx.run_until_parked();
    assert_eq!(stored(root, &first), ["first", "answer to first", "next", "answer to next"]);
    assert!(texts(&panel, cx).is_empty());
    panel.read_with(cx, |panel, _| assert!(panel.background.is_empty() && !panel.is_busy()));
}

#[gpui_kit::test]
fn a_failed_request_shows_its_error_and_the_queue_goes_on(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    send(&panel, "fail first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "second", cx);
    gate.answer("fail first");
    cx.run_until_parked();
    let roles: Vec<Role> = panel.read_with(cx, |panel, _| panel.chat.messages.iter().map(|m| m.role).collect());
    assert!(roles.contains(&Role::Error));
    assert!(gate.waits("second"));
}

#[gpui_kit::test]
fn stop_pauses_the_queue_until_resume(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    send(&panel, "first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "second", cx);
    panel.update(cx, |panel, cx| panel.stop(cx));
    cx.run_until_parked();
    assert!(!gate.waits("first") && !gate.waits("second"));
    panel.read_with(cx, |panel, _| assert!(panel.chat.queue_paused));

    panel.update_in(cx, |panel, window, cx| panel.resume_queue(window, cx));
    cx.run_until_parked();
    assert!(gate.waits("second"));
}

#[gpui_kit::test]
fn the_queue_is_saved_with_the_chat_and_waits_for_resume_when_reopened(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let id = send(&panel, "first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "second", cx);
    type_and_send(&panel, "third", cx);
    assert_eq!(stored_queue(root, &id), ["second", "third"]);

    // Away (as quitting does) and back: the queue is there, paused.
    let away = other.path().to_path_buf();
    panel.update(cx, |panel, cx| panel.set_project(away, cx));
    let back = root.to_path_buf();
    panel.update(cx, |panel, cx| panel.set_project(back, cx));
    cx.run_until_parked();
    assert_eq!(queued(&panel, cx), ["second", "third"]);
    assert!(!gate.waits("second"));
    panel.read_with(cx, |panel, _| assert!(panel.chat.queue_paused && !panel.is_busy()));

    panel.update_in(cx, |panel, window, cx| panel.resume_queue(window, cx));
    cx.run_until_parked();
    assert!(gate.waits("second"));
    assert_eq!(stored_queue(root, &id), ["third"]);
}

#[gpui_kit::test]
fn a_queued_prompt_starts_with_no_note_about_changes_waiting(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    send(&panel, "first", cx);
    cx.run_until_parked();
    type_and_send(&panel, "second", cx);
    // The first message's answer has three changes (even unwritten ones
    // say nothing: no change waits for anyone).
    panel.update(cx, |panel, _| {
        panel.chat.messages[1].review = vec![review_item("a"), review_item("b"), review_item("c")];
    });
    gate.answer("first");
    cx.run_until_parked();
    assert!(gate.waits("second"));
    let note = panel.read_with(cx, |panel, _| panel.chat.messages.last().unwrap().note.clone());
    assert_eq!(note, None);
}

#[gpui_kit::test]
fn a_message_too_long_is_not_sent_queued_or_kept(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let said =
        |panel: &Entity<AgentPanel>, cx: &mut VisualTestContext| panel.read_with(cx, |panel, _| panel.too_long.clone());
    let long = "x".repeat(threads::MESSAGE_CHARS + 1);

    // Refused: the text stays, and nothing is in the chat or on disk.
    type_and_send(&panel, &long, cx);
    assert_eq!(composer(&panel, cx), long);
    assert!(said(&panel, cx).is_some_and(|note| note.starts_with("Too long to send: 100,001 characters")));
    assert!(texts(&panel, cx).is_empty() && threads::list(dir.path()).is_empty());
    panel.read_with(cx, |panel, _| assert!(panel.chat.id.is_none() && !panel.is_busy()));
    assert!(!gate.waits(&long));

    // At the limit it goes, and the composer says nothing.
    let fits = "y".repeat(threads::MESSAGE_CHARS);
    type_and_send(&panel, &fits, cx);
    assert_eq!(composer(&panel, cx), "");
    assert_eq!(said(&panel, cx), None);
    assert_eq!(texts(&panel, cx), [fits.as_str()]);
    assert!(gate.waits(&fits));

    // While that is answered: not queued, and not swapped into the queue.
    type_and_send(&panel, "next", cx);
    type_and_send(&panel, &long, cx);
    panel.update_in(cx, |panel, window, cx| panel.edit_queued(0, window, cx));
    assert_eq!(queued(&panel, cx), ["next"]);
    assert_eq!(composer(&panel, cx), long);
    assert!(said(&panel, cx).is_some());
}
