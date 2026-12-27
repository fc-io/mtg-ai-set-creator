//! ↶ Undo this reply and ↷ Redo under an answer in a set's editor, by
//! clicks: every file as it was, there and back any number of times, also
//! in a chat opened again, and never over what changed since the Undo.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::run::Request;
use crate::agent::{AgentAction, AgentBackend, AgentReply, AgentRequest, Role};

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

/// The set's files but the app's own and the cards' numbers, which the app
/// keeps in order in the background.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|name| name == ".mtg") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let bytes = match String::from_utf8(bytes) {
                Ok(text) => {
                    let lines = text.lines().filter(|line| !line.starts_with("collector_number"));
                    lines.collect::<Vec<_>>().join("\n").into_bytes()
                }
                Err(err) => err.into_bytes(),
            };
            out.insert(card::paths::rel(root, &path), bytes);
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn ask(agent: &Entity<AgentPanel>, replies: &Replies, actions: Vec<AgentAction>, cx: &mut VisualTestContext) -> usize {
    replies.0.lock().unwrap().push_back(AgentReply { text: "Done.".into(), actions, ..Default::default() });
    agent.update(cx, |panel, _| panel.set_checks(false));
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new("Do it"), window, cx));
    draw(cx);
    agent.read_with(cx, |panel, _| panel.chat.messages.iter().rposition(|m| m.role == Role::Agent).unwrap())
}

fn shown(what: &str, ix: usize, cx: &mut VisualTestContext) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.debug_bounds(Box::leak(format!("agent-{what} {ix}").into_boxed_str()))
}

fn click(what: &str, ix: usize, cx: &mut VisualTestContext) {
    draw(cx);
    let at = shown(what, ix, cx).unwrap_or_else(|| panic!("no {what} under {ix}")).center();
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
}

fn last(agent: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> String {
    agent.read_with(cx, |panel, _| panel.chat.messages.last().unwrap().text.to_string())
}

fn write(root: &Path, rel: &str, text: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn update(root: &Path, name: &str, line: &str) -> AgentAction {
    let path = root.join(format!("card/{name}.toml"));
    AgentAction::UpdateCard { path, text: format!("name = \"{name}\"\ntype_line = \"Creature\"\n{line}\n") }
}

#[gpui_kit::test]
fn every_kind_of_change_goes_back_and_forth(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt", "Shock", "Gone"], replies.clone(), cx);
    let root = dir.path();
    let shock = "name = \"Shock\"\ntype_line = \"Instant\"\nart = \"card art/Shock.png\"\nprinted_art = [2]\n";
    write(root, "card/Shock.toml", shock.as_bytes());
    write(root, "card art/Shock.png", b"\x89PNG one");
    write(root, "card art/Shock-2.png", b"\x89PNG two");
    write(root, "print runs/proxies.toml", b"name = \"Proxies\"\n");
    let entry = card::archive::Archive::new(root).archive("card/Gone.toml", Some("Gone".into()), vec![]).unwrap();
    draw(cx);
    let before = files(root);
    let run = root.join("print runs/proxies.toml");
    let ix = ask(
        &agent,
        &replies,
        vec![
            update(root, "Bolt", "flavor_text = \"Quick.\""),
            AgentAction::UpdateCard {
                path: root.join("card/Sveda.toml"),
                text: shock.replace("\"Shock\"", "\"Sveda\""),
            },
            AgentAction::Rename { from: root.join("card/Shock.toml"), to: root.join("card/Sveda.toml") },
            AgentAction::CreateCard {
                card: Box::new(card::Card::from_toml("name = \"Ember\"\ntype_line = \"Creature\"\n").unwrap()),
                art: Vec::new(),
                folder: String::new(),
                from: None,
            },
            AgentAction::WriteLore { path: root.join("lore/world.md"), text: "# World\n".into() },
            AgentAction::RestoreArchived { id: entry.id.clone(), original: entry.original.clone() },
            AgentAction::PrintFiles(crate::agent::print::PrintChange {
                title: "Archive".into(),
                summary: Vec::new(),
                writes: vec![(run.clone(), None)],
            }),
        ],
        cx,
    );
    let mut after = files(root);
    for file in ["card/Sveda.toml", "card art/Sveda-2.png", "card/ember.toml", "lore/world.md", "card/Gone.toml"] {
        assert!(after.contains_key(file), "{file}: {:?}", after.keys());
    }
    assert!(!after.contains_key("print runs/proxies.toml") && !after.contains_key("card/Shock.toml"));
    // Its placeholder art, drawn for the new card, is no change of the answer's.
    let own = |mut files: BTreeMap<String, Vec<u8>>| {
        files.retain(|file, _| !file.to_lowercase().contains("ember") || file.starts_with("card/"));
        files
    };
    after = own(after);
    for round in 0..3 {
        assert!(shown("redo", ix, cx).is_none());
        click("undo", ix, cx);
        assert_eq!(own(files(root)), before, "undone, round {round}");
        assert!(shown("undo", ix, cx).is_none(), "Redo is in its place");
        if round == 1 {
            // The chat opened again, from its file.
            agent.update(cx, |panel, cx| {
                let id = panel.chat.id.clone().unwrap();
                let greeting = super::Message::new(Role::Agent, "Hi!");
                panel.chat = super::Chat::new(greeting);
                panel.open_chat(&id, cx);
            });
        }
        click("redo", ix, cx);
        assert_eq!(own(files(root)), after, "redone, round {round}: {}", last(&agent, cx));
        assert!(last(&agent, cx).starts_with("Redid that reply ("), "{}", last(&agent, cx));
    }
    let history = card::history::History::open(root).unwrap();
    let log: Vec<String> = history.log(0, 20).unwrap().into_iter().map(|commit| commit.entry.message).collect();
    for start in ["Agent: ", "Undo Agent: ", "Redo Agent: "] {
        assert!(log.iter().any(|message| message.starts_with(start)), "{start}: {log:?}");
    }
}

#[gpui_kit::test]
fn a_redo_never_writes_over_what_changed_since(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt", "Shock"], replies.clone(), cx);
    let root = dir.path();
    let read = |name: &str| std::fs::read_to_string(root.join(format!("card/{name}.toml"))).unwrap();
    let flavor = |text: &str| format!("flavor_text = \"{text}\"");
    let ix =
        ask(&agent, &replies, vec![update(root, "Bolt", &flavor("One")), update(root, "Shock", &flavor("One"))], cx);
    click("undo", ix, cx);
    let mine = "name = \"Bolt\"\ntype_line = \"Creature\"\nflavor_text = \"Mine\"\n";
    write(root, "card/Bolt.toml", mine.as_bytes());
    // Nobody told the app yet: the file is looked at, not the memory of it.
    click("redo", ix, cx);
    assert!(read("Bolt").contains("Mine"), "{}", read("Bolt"));
    assert!(read("Shock").contains("One"));
    assert_eq!(
        last(&agent, cx),
        "Redid that reply (1 file). Left as it is now: card/Bolt.toml (it changed since the undo)."
    );
    // Undone again: only what was put back.
    click("undo", ix, cx);
    assert!(read("Bolt").contains("Mine") && !read("Shock").contains("flavor_text"));
}

#[gpui_kit::test]
fn answers_undone_are_redone_in_their_own_order(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let root = dir.path();
    let read = || std::fs::read_to_string(root.join("card/Bolt.toml")).unwrap();
    let one = ask(&agent, &replies, vec![update(root, "Bolt", "flavor_text = \"One\"")], cx);
    let two = ask(&agent, &replies, vec![update(root, "Bolt", "flavor_text = \"Two\"")], cx);
    click("undo", two, cx);
    click("undo", one, cx);
    assert!(!read().contains("flavor_text"));
    // The second first: the card isn't what it changed.
    click("redo", two, cx);
    assert!(!read().contains("flavor_text"));
    assert_eq!(last(&agent, cx), "Couldn't redo that reply: card/Bolt.toml (it changed since the undo).");
    assert!(shown("redo", two, cx).is_some(), "it can be tried again");
    click("redo", one, cx);
    assert!(read().contains("One"));
    click("redo", two, cx);
    assert!(read().contains("Two"));
}

/// Two commands on one card in a message, to the built-in helper: both on
/// the card, one change, and one Undo and Redo for both.
#[gpui_kit::test]
fn several_commands_on_a_card_are_one_change_there_and_back(cx: &mut TestAppContext) {
    let (workspace, agent, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt"], Arc::new(crate::agent::stub::StubBackend), cx);
    let path = dir.path().join("card/Bolt.toml");
    let text = "name = \"Bolt\"\ntype_line = \"Creature\"\npower = \"4\"\ntoughness = \"4\"\n";
    write(dir.path(), "card/Bolt.toml", text.as_bytes());
    workspace.update_in(cx, |this, window, cx| this.open_set_file("card/Bolt.toml", window, cx));
    draw(cx);
    agent.update(cx, |panel, _| panel.set_checks(false));
    let message = "set power to 7; flavor: She came back for more.";
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new(message), window, cx));
    draw(cx);
    let on_card = || {
        let card = card::Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        (card.power.unwrap_or_default(), card.flavor_text.unwrap_or_default())
    };
    let both = ("7".to_owned(), "She came back for more.".to_owned());
    let neither = ("4".to_owned(), String::new());
    assert_eq!(on_card(), both);
    let ix = agent.read_with(cx, |panel, _| {
        let ix = panel.chat.messages.iter().rposition(|m| m.role == Role::Agent).unwrap();
        assert_eq!(panel.chat.messages[ix].review.len(), 1);
        ix
    });
    click("undo", ix, cx);
    assert_eq!(on_card(), neither);
    click("redo", ix, cx);
    assert_eq!(on_card(), both);
    click("undo", ix, cx);
    assert_eq!(on_card(), neither);
}
