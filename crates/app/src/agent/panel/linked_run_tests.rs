//! A request sent through the agent panel in a real workspace on a set
//! with links out of it nobody allowed: what the backend gets holds
//! nothing behind them (`crate::agent::linked`, hooked in `run.rs`).
#![cfg(unix)]

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::TestAppContext;

use super::run::Request;
use crate::agent::{AgentBackend, AgentContext, AgentReply, AgentRequest, refs};

/// Keeps each request's context and answers with nothing.
#[derive(Default)]
struct Capture(Mutex<Vec<AgentContext>>);

impl AgentBackend for Capture {
    fn name(&self) -> &str {
        "capture"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.0.lock().unwrap().push(request.context);
        async move { Ok(AgentReply::text("Noted.")) }.boxed()
    }
}

#[gpui_kit::test]
fn a_request_through_the_panel_carries_nothing_behind_a_link_nobody_allowed(cx: &mut TestAppContext) {
    let capture = Arc::new(Capture::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], capture.clone(), cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (cards, notes) = (elsewhere.path().join("cards"), elsewhere.path().join("notes"));
    std::fs::create_dir_all(&cards).unwrap();
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(cards.join("bear.toml"), "name = \"Bear\"\nrules_text = \"SECRET-CARD\"\n").unwrap();
    std::fs::write(notes.join("world.md"), "# World\n\nSECRET-LORE\n").unwrap();
    std::os::unix::fs::symlink(&cards, dir.path().join("card/shared")).unwrap();
    std::os::unix::fs::symlink(&notes, dir.path().join("lore")).unwrap();
    // As the set's watcher reports them (`workspace::links`): forgotten.
    for made in [dir.path().join("card/shared"), dir.path().join("lore")] {
        card::links::forget(&made);
    }

    let references = vec!["card/shared/bear.toml".to_string(), "lore/world.md".to_string()];
    agent.update(cx, |panel, _| panel.set_checks(false));
    agent.update_in(cx, |panel, window, cx| {
        panel.start(None, Request { references, ..Request::new("Make one like these") }, window, cx)
    });
    cx.run_until_parked();

    let got = capture.0.lock().unwrap().clone();
    let context = got.first().expect("a request");
    assert!(context.cards.iter().all(|(path, _)| !path.starts_with(dir.path().join("card/shared"))));
    assert!(context.cards.iter().any(|(_, card)| card.name == "Bolt"), "the set's own card goes");
    let bodies: Vec<&refs::Body> = context.references.iter().map(|attachment| &attachment.body).collect();
    assert_eq!(bodies, [&refs::Body::NotSent, &refs::Body::NotSent]);
    assert_eq!(context.not_sent, ["card/shared", "lore"]);
    let prompt: String = crate::agent::prompt::sections(context, "Make one like these", false)
        .into_iter()
        .map(|section| section.text)
        .collect();
    assert!(!prompt.contains("SECRET-CARD") && !prompt.contains("SECRET-LORE"), "{prompt}");
}
