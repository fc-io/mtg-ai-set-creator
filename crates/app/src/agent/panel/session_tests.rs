//! A chat's CLI session in the panel: what each request carries of it,
//! what the chat keeps of an answer's, and the notice under the answer.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::TestAppContext;

use super::tests::{panel_with, send, texts};
use crate::agent::session::{ChatSession, ChatState, Compaction, SessionOutcome};
use crate::agent::threads;
use crate::agent::{AgentBackend, AgentReply, AgentRequest, Role};

/// Answers every message in a session of its own, a new one (with a
/// notice and a summary) for the first, and keeps the chats it was given.
#[derive(Default)]
struct Sessions {
    got: Mutex<Vec<(Option<ChatState>, usize)>>,
}

impl AgentBackend for Sessions {
    fn name(&self) -> &str {
        "sessions"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let first = request.chat.as_ref().is_none_or(|chat| chat.session.is_none());
        let seen = request.history.len();
        self.got.lock().unwrap().push((request.chat, seen));
        let session = ChatSession { backend: "codex".into(), id: "t-1".into(), seen, ..Default::default() };
        let outcome = SessionOutcome {
            session,
            compaction: first.then(|| Compaction { upto: 0, summary: "s".into(), time: 1, backend: "codex".into() }),
            notice: first.then(|| "New Codex session, continued from this chat".to_string()),
        };
        let reply = AgentReply { session: Some(outcome), ..AgentReply::text(format!("answer to {}", request.message)) };
        async move { Ok(reply) }.boxed()
    }
}

#[gpui_kit::test]
fn a_chat_keeps_its_session_and_sends_it_with_the_next_message(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let backend = Arc::new(Sessions::default());
    let (panel, cx) = panel_with(backend.clone(), root, cx);

    let id = send(&panel, "first", cx);
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["first", "answer to first"]);
    // Kept, having seen the message and its answer; the notice under it.
    let stored = threads::load(root, &id).unwrap();
    let session = stored.session.clone().expect("kept in the chat's file");
    assert_eq!((session.id.as_str(), session.seen), ("t-1", 2));
    assert_eq!(stored.compaction.as_ref().map(|kept| kept.summary.as_str()), Some("s"));
    assert_eq!(stored.messages[1].note.as_deref(), Some("New Codex session, continued from this chat"));
    assert_eq!(stored.messages[1].role, "agent");

    send(&panel, "second", cx);
    cx.run_until_parked();
    let got = backend.got.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    let (first, _) = &got[0];
    assert_eq!(first.as_ref().map(|chat| (chat.id.as_str(), chat.session.is_none())), Some((id.as_str(), true)));
    let (second, history) = &got[1];
    let second = second.as_ref().expect("the chat");
    assert_eq!(second.session.as_ref().map(|session| (session.id.as_str(), session.seen)), Some(("t-1", 2)));
    assert!(second.compaction.is_some());
    assert_eq!(*history, 2, "the history counts as the session does");
    // The second answer has no notice; the session has seen four messages.
    let stored = threads::load(root, &id).unwrap();
    assert_eq!(stored.messages[3].note, None);
    assert_eq!(stored.session.map(|session| session.seen), Some(4));
    // Reopened, the chat goes on in the same session.
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    panel.update(cx, |panel, cx| panel.open_chat(&id, cx));
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.chat.session.as_ref().map(|session| session.seen), Some(4));
        assert!(panel.chat.messages.iter().any(|message| message.role == Role::Agent && message.note.is_some()));
    });
}

#[gpui_kit::test]
fn a_local_message_between_keeps_the_answer_unseen(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let backend = Arc::new(Sessions::default());
    let (panel, cx) = panel_with(backend.clone(), root, cx);
    let id = send(&panel, "first", cx);
    // A note the app adds while the answer is on its way (an Undo of an
    // earlier reply): the session sees the message, not the answer after it.
    panel.update(cx, |panel, _| panel.chat.messages.push(super::Message::new(Role::Agent, "Undid that reply.")));
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["first", "Undid that reply.", "answer to first"]);
    assert_eq!(threads::load(root, &id).unwrap().session.map(|session| session.seen), Some(1));
}
