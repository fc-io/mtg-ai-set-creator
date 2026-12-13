//! Card names in answers and in an answer's changes open the card, in a
//! real workspace on a set in a temporary folder.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    ClickEvent, Entity, Modifiers, MouseButton, MouseClickEvent, MouseDownEvent, MouseUpEvent, SharedString,
    TestAppContext, VisualTestContext, point, px,
};

use super::AgentPanel;
use super::run::Request;
use crate::agent::{AgentAction, AgentBackend, AgentReply, AgentRequest, Role};
use crate::workspace::Workspace;

/// Answers each message at once with the next of its replies.
#[derive(Default)]
struct Replies(Mutex<std::collections::VecDeque<AgentReply>>);

impl AgentBackend for Replies {
    fn name(&self) -> &str {
        "replies"
    }

    fn reply(&self, _request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let reply = self.0.lock().unwrap().pop_front().unwrap_or_else(|| AgentReply::text("Nothing more."));
        async move { Ok(reply) }.boxed()
    }
}

fn answer(replies: &Replies, text: &str, actions: Vec<AgentAction>) {
    replies.0.lock().unwrap().push_back(AgentReply { text: text.into(), actions, ..Default::default() });
}

fn ask(agent: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) -> usize {
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new(message), window, cx));
    cx.run_until_parked();
    agent.read_with(cx, |panel, _| panel.chat.messages.iter().rposition(|m| m.role == Role::Agent).unwrap())
}

fn active_stem(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |this, cx| {
        this.active_path(cx).and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
    })
}

fn show_overview(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| this.open_overview(window, cx));
    cx.run_until_parked();
    assert_ne!(active_stem(workspace, cx).as_deref(), Some("Bolt"));
}

fn left_click() -> ClickEvent {
    let position = point(px(1.), px(1.));
    ClickEvent::Mouse(MouseClickEvent {
        down: MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        },
        up: MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1 },
    })
}

#[gpui_kit::test]
fn an_answers_card_names_are_links_and_a_click_opens_the_card(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (workspace, agent, cx, _dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt", "Shock"], replies.clone(), cx);
    answer(&replies, "Pair [[Bolt]] with Shock, not `Shock` or Nobody.", vec![]);
    let ix = ask(&agent, "What burns?", cx);
    let markdown = agent.read_with(cx, |panel, cx| panel.linked_markdown(ix, &panel.chat.messages[ix].text, cx));
    assert_eq!(
        markdown,
        "Pair [Bolt](<mtg-open:card/Bolt.toml>) with [Shock](<mtg-open:card/Shock.toml>), not `Shock` or Nobody."
    );

    show_overview(&workspace, cx);
    let handler = super::text::link_handler(workspace.downgrade());
    cx.update(|window, cx| handler(&SharedString::from("mtg-open:card/Bolt.toml"), &left_click(), window, cx));
    cx.run_until_parked();
    assert_eq!(active_stem(&workspace, cx).as_deref(), Some("Bolt"));
}

#[gpui_kit::test]
fn a_changed_cards_name_opens_the_card_and_the_row_still_opens_its_diff(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let path = dir.path().join("card/Bolt.toml");
    let text = "name = \"Bolt\"\ntype_line = \"Creature\"\nflavor_text = \"Quick.\"\n".to_string();
    answer(&replies, "Gave Bolt flavor.", vec![AgentAction::UpdateCard { path, text }]);
    let ix = ask(&agent, "Flavor for Bolt", cx);
    show_overview(&workspace, cx);

    let id = ix * 10_000;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("review-open", id), cx);
    });
    cx.run_until_parked();
    assert_eq!(active_stem(&workspace, cx).as_deref(), Some("Bolt"), "the name opens the card");
    agent.read_with(cx, |panel, _| assert!(panel.open_diffs.is_empty(), "and leaves the diff shut"));

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("review-title", id), cx);
    });
    cx.run_until_parked();
    agent.read_with(cx, |panel, _| assert!(panel.open_diffs.contains(&format!("item:{id}")), "the row opens it"));
}

#[gpui_kit::test]
fn an_archived_cards_link_opens_the_archive(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (workspace, _agent, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt", "Shock"], replies.clone(), cx);
    card::archive::Archive::new(dir.path()).archive("card/Shock.toml", Some("Shock".into()), vec![]).unwrap();
    let handler = super::text::link_handler(workspace.downgrade());
    cx.update(|window, cx| handler(&SharedString::from("mtg-open:card/Shock.toml"), &left_click(), window, cx));
    cx.run_until_parked();
    let archive = workspace.read_with(cx, |this, cx| this.active_path(cx));
    assert!(archive.is_some_and(|path| path.ends_with(crate::archive_view::TAB_FILE)));
}
