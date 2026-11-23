//! The panel in a headless window, with a backend that answers only when
//! the test says so.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, WeakEntity};

use super::AgentPanel;
use super::run::Request;
use crate::agent::review::{FieldChange, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::threads;
use crate::agent::{AgentBackend, AgentReply, AgentRequest, Role};

/// Answers a message with "answer to <message>" when [`Gate::answer`] lets it.
#[derive(Default)]
struct Gate {
    waiting: Mutex<HashMap<String, oneshot::Sender<()>>>,
}

impl Gate {
    fn answer(&self, message: &str) {
        let sender = self.waiting.lock().unwrap().remove(message).expect("no such message waits");
        sender.send(()).unwrap();
    }

    fn waits(&self, message: &str) -> bool {
        self.waiting.lock().unwrap().get(message).is_some_and(|sender| !sender.is_canceled())
    }
}

impl AgentBackend for Gate {
    fn name(&self) -> &str {
        "gate"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let (sender, receiver) = oneshot::channel();
        self.waiting.lock().unwrap().insert(request.message.clone(), sender);
        let message = request.message;
        async move {
            receiver.await?;
            Ok(AgentReply::text(format!("answer to {message}")))
        }
        .boxed()
    }
}

fn panel<'a>(
    gate: &Arc<Gate>,
    root: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<AgentPanel>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let backend = gate.clone();
    let (panel, cx) = cx.add_window_view(|window, cx| AgentPanel::new(backend, WeakEntity::new_invalid(), window, cx));
    let root = root.to_path_buf();
    panel.update(cx, |panel, cx| panel.set_project(root, cx));
    (panel, cx)
}

fn send(panel: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) -> String {
    panel.update_in(cx, |panel, window, cx| {
        panel.start(None, Request::new(message), window, cx);
        panel.chat.id.clone().unwrap()
    })
}

fn texts(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| panel.chat.messages.iter().skip(1).map(|m| m.text.to_string()).collect())
}

fn stored(root: &Path, id: &str) -> Vec<String> {
    threads::load(root, id).unwrap().messages.into_iter().map(|message| message.text).collect()
}

#[gpui_kit::test]
fn switching_chats_keeps_each_answer_running_in_its_chat(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    let second = send(&panel, "second", cx);
    cx.run_until_parked();
    assert_ne!(first, second);
    // Both run at once: switching didn't cancel the first.
    assert!(gate.waits("first") && gate.waits("second"));
    panel.read_with(cx, |panel, _| {
        assert!(panel.is_running(&first) && panel.is_running(&second));
        assert!(panel.chat.is(&second));
    });

    // The second's answer lands in the chat shown.
    gate.answer("second");
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["second", "answer to second"]);

    // The first's lands in its own chat, on disk, while the second shows.
    gate.answer("first");
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["second", "answer to second"]);
    assert_eq!(stored(root, &first), ["first", "answer to first"]);
    assert_eq!(stored(root, &second), ["second", "answer to second"]);
    panel.read_with(cx, |panel, _| {
        assert!(!panel.is_busy());
        assert!(panel.unread.contains(&first));
        assert!(panel.background.is_empty());
    });

    // Opening it shows the answer and marks it read.
    panel.update(cx, |panel, cx| panel.open_chat(&first, cx));
    assert_eq!(texts(&panel, cx), ["first", "answer to first"]);
    panel.read_with(cx, |panel, _| assert!(panel.unread.is_empty()));
}

#[gpui_kit::test]
fn a_running_chat_shown_again_is_the_one_in_memory_and_stop_cancels_only_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    let second = send(&panel, "second", cx);
    cx.run_until_parked();

    // Back to the first while both wait: it still waits, the second too.
    panel.update(cx, |panel, cx| panel.open_chat(&first, cx));
    panel.read_with(cx, |panel, _| {
        assert!(panel.chat.is(&first) && panel.chat.run.is_some());
        assert!(panel.is_running(&second));
    });

    // Stop cancels the shown chat's answer only.
    panel.update(cx, |panel, cx| panel.stop(cx));
    cx.run_until_parked();
    assert!(!gate.waits("first"));
    assert!(gate.waits("second"));
    assert_eq!(texts(&panel, cx), ["first", "Stopped."]);

    gate.answer("second");
    cx.run_until_parked();
    assert_eq!(stored(root, &second), ["second", "answer to second"]);
    assert_eq!(texts(&panel, cx), ["first", "Stopped."]);
}

#[gpui_kit::test]
fn switching_sets_stops_every_answer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    send(&panel, "second", cx);
    cx.run_until_parked();
    let root = other.path().to_path_buf();
    panel.update(cx, |panel, cx| panel.set_project(root, cx));
    cx.run_until_parked();
    assert!(!gate.waits("first") && !gate.waits("second"));
    panel.read_with(cx, |panel, _| assert!(!panel.is_busy()));
    assert_eq!(stored(dir.path(), &first), ["first", "Stopped."]);
}

fn review_item(title: &str) -> ReviewItem {
    ReviewItem {
        kind: ReviewKind::Update,
        title: title.into(),
        file: format!("card/{title}.toml"),
        changes: vec![FieldChange { field: "power".into(), before: Some("2".into()), after: Some("3".into()) }],
        art: 0,
        actions: Vec::new(),
        status: ReviewStatus::Pending,
    }
}

#[gpui_kit::test]
fn bulk_review_buttons_head_and_end_a_list_of_several(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let ix = panel.update(cx, |panel, cx| {
        let mut message = super::Message::new(Role::Agent, "Two changes");
        message.review = vec![review_item("a"), review_item("b")];
        panel.chat.messages.push(message);
        cx.notify();
        panel.chat.messages.len() - 1
    });
    cx.update(|window, cx| window.render_frame(cx));
    let top = cx.update(|window, _| window.find(("review-accept-all", ix)));
    let bottom = cx.update(|window, _| window.find(("review-accept-all-bottom", ix)));
    assert!(top.bounds().origin.y < bottom.bounds().origin.y);
    for id in ["review-reject-all", "review-reject-all-bottom"] {
        cx.update(|window, _| window.find((id, ix)));
    }

    // Reject all at the bottom decides both; the buttons go.
    cx.update(|window, cx| window.click(("review-reject-all-bottom", ix), cx));
    cx.update(|window, cx| window.render_frame(cx));
    panel.read_with(cx, |panel, _| {
        assert!(panel.chat.messages[ix].review.iter().all(|item| item.status == ReviewStatus::Rejected));
    });
    assert!(cx.update(|window, _| window.try_find(("review-accept-all-bottom", ix))).is_none());

    // With one pending, neither shows.
    panel.update(cx, |panel, cx| {
        panel.chat.messages[ix].review = vec![review_item("c")];
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find(("review-accept-all", ix))).is_none());
    assert!(cx.update(|window, _| window.try_find(("review-accept-all-bottom", ix))).is_none());
}
