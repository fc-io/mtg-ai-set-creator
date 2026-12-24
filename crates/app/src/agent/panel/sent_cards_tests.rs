//! What a message sent from the panel carries of the set: every card that
//! parses, as its file is when the message is sent.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::TestAppContext;

use super::tests::send;
use crate::agent::{AgentBackend, AgentReply, AgentRequest};

/// Answers "ok" and keeps the names of the cards each request carried.
#[derive(Default)]
struct Keeps {
    got: Mutex<Vec<Vec<String>>>,
}

impl AgentBackend for Keeps {
    fn name(&self) -> &str {
        "keeps"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let mut names: Vec<String> = request.context.cards.iter().map(|(_, card)| card.name.clone()).collect();
        names.sort();
        self.got.lock().unwrap().push(names);
        async { Ok(AgentReply::text("ok".to_string())) }.boxed()
    }
}

#[gpui_kit::test]
fn a_message_carries_the_cards_as_their_files_are_when_it_is_sent(cx: &mut TestAppContext) {
    let backend = Arc::new(Keeps::default());
    let (_workspace, panel, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["alpha", "beta"], backend.clone(), cx);
    let cards = dir.path().join("card");
    send(&panel, "first", cx);
    cx.run_until_parked();
    // Changed outside the app just before the next message (the tests have
    // no watcher, so nothing else has read them): a new card, a renamed
    // one, and a file that doesn't parse.
    std::fs::write(cards.join("gamma.toml"), "name = \"gamma\"\ntype_line = \"Creature\"\n").unwrap();
    std::fs::write(cards.join("beta.toml"), "name = \"Beta Prime\"\ntype_line = \"Creature\"\n").unwrap();
    std::fs::write(cards.join("broken.toml"), "name = ").unwrap();
    send(&panel, "second", cx);
    cx.run_until_parked();
    let got = backend.got.lock().unwrap().clone();
    assert_eq!(got, [vec!["alpha", "beta"], vec!["Beta Prime", "alpha", "gamma"]]);
}
