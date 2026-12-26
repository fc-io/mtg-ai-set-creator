//! An answer's changes written as it arrives, with no Accept, in a real
//! workspace on a set in a temporary folder; the answer's Undo.

use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::run::Request;
use crate::agent::review::{ReviewKind, ReviewStatus, WARNING};
use crate::agent::{AgentAction, AgentBackend, AgentReply, AgentRequest, Role};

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

fn reply(text: &str, actions: Vec<AgentAction>) -> AgentReply {
    AgentReply { text: text.into(), actions, ..Default::default() }
}

/// Sends `message` in the agent panel and lets the answer land and be
/// written; the answer's message index. Without checking the changes:
/// these answers' cards are bare on purpose (`repair_tests` checks).
fn ask(agent: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) -> usize {
    agent.update(cx, |panel, _| panel.set_checks(false));
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new(message), window, cx));
    cx.run_until_parked();
    agent.read_with(cx, |panel, _| panel.chat.messages.iter().rposition(|m| m.role == Role::Agent).unwrap())
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The file less its `collector_number` line: the set numbers its cards
/// in the background once it's still, which may land at any point here.
fn unnumbered(path: &Path) -> String {
    read(path).lines().filter(|line| !line.starts_with("collector_number")).map(|line| format!("{line}\n")).collect()
}

const BOLT: &str = "name = \"Bolt\"\ntype_line = \"Creature\"\n";

#[gpui_kit::test]
fn an_answers_card_update_lands_on_disk_at_once_and_undo_restores_it(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let path = dir.path().join("card/Bolt.toml");
    assert_eq!(unnumbered(&path), BOLT);
    let text = format!("{BOLT}flavor_text = \"Quick.\"\n");
    replies
        .0
        .lock()
        .unwrap()
        .push_back(reply("Gave it flavor.", vec![AgentAction::UpdateCard { path: path.clone(), text }]));

    let ix = ask(&agent, "Flavor for Bolt", cx);
    assert!(read(&path).contains("Quick."), "written without an Accept");
    agent.read_with(cx, |panel, _| {
        let message = &panel.chat.messages[ix];
        assert_eq!(message.review.len(), 1);
        assert_eq!((message.review[0].kind, message.review[0].status), (ReviewKind::Update, ReviewStatus::Accepted));
        assert!(message.applied.iter().any(|chip| chip.verb == "Updated"));
    });

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert_eq!(unnumbered(&path), BOLT, "the answer's Undo");
    agent.read_with(cx, |panel, _| assert!(panel.chat.messages[ix].undone));
}

#[gpui_kit::test]
fn an_archive_applies_at_once_and_undo_brings_the_file_back(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let run = dir.path().join("print runs/proxies.toml");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    std::fs::write(&run, "name = \"Proxies\"\n").unwrap();
    let change = crate::agent::print::PrintChange {
        title: "Archive print run: Proxies".into(),
        summary: vec!["Archive print runs/proxies.toml".into()],
        writes: vec![(run.clone(), None)],
    };
    replies.0.lock().unwrap().push_back(reply("Archived it.", vec![AgentAction::PrintFiles(change)]));

    let ix = ask(&agent, "Archive the proxies run", cx);
    assert!(!run.exists(), "archived without an Accept");
    agent.read_with(cx, |panel, _| {
        let message = &panel.chat.messages[ix];
        assert_eq!(message.review[0].status, ReviewStatus::Accepted);
        let archived: Vec<_> = message.applied.iter().filter(|chip| chip.verb == "Archived").collect();
        assert_eq!(archived.len(), 1);
        assert_eq!(archived[0].path, run);
    });

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert_eq!(read(&run), "name = \"Proxies\"\n", "Undo brings it back");
}

#[gpui_kit::test]
fn restore_archived_brings_a_card_back_and_undo_archives_it_again(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (workspace, agent, cx, dir) =
        crate::workspace::tests::workspace_and_agent(&["Bolt", "Shock"], replies.clone(), cx);
    let path = dir.path().join("card/Shock.toml");
    let archive = card::archive::Archive::new(dir.path());
    let entry = archive.archive("card/Shock.toml", Some("Shock".into()), vec![]).unwrap();
    let text = read(&archive.file_path(&entry));
    // What the agent is told: the archived card isn't one of the set's.
    let context = workspace.read_with(cx, |workspace, cx| workspace.agent_context(cx));
    let names: Vec<_> = context.cards.iter().map(|(_, card)| card.name.as_str()).collect();
    assert_eq!(names, ["Bolt"]);
    let prompt = crate::agent::prompt::user_prompt(&context, &[], "Make a dragon");
    assert!(prompt.contains("# Cards (1)") && !prompt.contains("Shock"), "{prompt}");
    let action = AgentAction::RestoreArchived { id: entry.id.clone(), original: entry.original.clone() };
    replies.0.lock().unwrap().push_back(reply("Brought it back.", vec![action]));

    let ix = ask(&agent, "Restore Shock from the archive", cx);
    assert_eq!(read(&path), text, "restored");
    assert!(archive.list().is_empty());
    agent.read_with(cx, |panel, _| {
        let chips = &panel.chat.messages[ix].applied;
        assert!(chips.iter().any(|chip| chip.verb == "Restored" && chip.path == path), "{chips:?}");
    });

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert!(!path.exists(), "Undo archives it again");
    assert_eq!(archive.list(), std::slice::from_ref(&entry), "as the same entry");
    assert_eq!(read(&archive.file_path(&entry)), text);
}

#[gpui_kit::test]
fn an_answers_errors_and_warnings_still_show(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let path = dir.path().join("card/Bolt.toml");
    let text = format!("{BOLT}art_prompt = \"En liten röd drake som sover på en hög av guld i en mörk grotta\"\n");
    let mut answer = reply("Here.", vec![AgentAction::UpdateCard { path: path.clone(), text }]);
    answer.errors = vec!["card/Nope.toml isn't in the set".into()];
    replies.0.lock().unwrap().push_back(answer);

    let ix = ask(&agent, "An art prompt for Bolt", cx);
    assert!(read(&path).contains("art_prompt"), "written");
    agent.read_with(cx, |panel, _| {
        let warned = panel.chat.messages[ix].review[0].changes.iter().any(|change| change.field == WARNING);
        assert!(warned, "the art prompt's warning stays on its change");
        let errors: Vec<_> =
            panel.chat.messages.iter().filter(|m| m.role == Role::Error).map(|m| m.text.to_string()).collect();
        assert_eq!(errors, ["card/Nope.toml isn't in the set"]);
    });
}

#[gpui_kit::test]
fn new_cards_in_every_round_and_chat_get_their_own_numbers(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&[], replies.clone(), cx);
    std::fs::write(dir.path().join("card/old.toml"), "name = \"Old\"\ncollector_number = \"035\"\n").unwrap();
    // Every answer numbers its cards after the set's highest: 036.
    replies.0.lock().unwrap().extend([
        super::tests::numbered_reply(&["A", "B"], "036", Some(1)),
        super::tests::numbered_reply(&["C"], "036", None),
        super::tests::numbered_reply(&["D"], "036", None),
    ]);
    let numbers = |cx: &mut VisualTestContext| -> Vec<String> {
        super::tests::waiting_numbers(&agent, cx).into_iter().map(|(number, _)| number).collect()
    };
    ask(&agent, "Add three cards", cx);
    assert_eq!(numbers(cx), ["036", "037", "038"], "a later round counts the first's, written");
    assert!(read(&dir.path().join("card/c.toml")).contains("\"038\""));
    // Another chat counts the first chat's cards, on disk now.
    agent.update(cx, |panel, cx| panel.new_chat(cx));
    ask(&agent, "One more", cx);
    assert_eq!(numbers(cx), ["039"]);
}

#[gpui_kit::test]
fn update_dictionary_writes_its_keys_reloads_the_locale_and_undo_restores_the_file(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\nlanguage = \"sv\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("locales")).unwrap();
    let path = dir.path().join("locales/sv.toml");
    let before = "# The set's words.\n[subtypes]\nElk = \"Alg\" # to fix\n";
    std::fs::write(&path, before).unwrap();
    let context = workspace.read_with(cx, |workspace, cx| workspace.agent_context(cx));
    let json = serde_json::json!({"type": "update_dictionary", "lang": "sv",
        "set": {"subtypes": {"Elk": "Älg"}, "glossary": {"enters tapped": "kommer in tappat", "if the kicker cost was paid": "om kickerkostnaden betalades"}}});
    let mut actions = Vec::new();
    crate::agent::dictionary::add(&context, &json, &mut actions).unwrap();
    replies.0.lock().unwrap().push_back(reply("Recorded.", actions));

    let ix = ask(&agent, "Record the wording page's words", cx);
    let text = read(&path);
    assert!(text.starts_with("# The set's words.\n[subtypes]\nElk = \"Älg\" # to fix\n"), "{text}");
    assert!(text.contains("\"enters tapped\" = \"kommer in tappat\""), "{text}");
    agent.read_with(cx, |panel, _| {
        let chips = &panel.chat.messages[ix].applied;
        let chip = chips.iter().find(|chip| chip.path == path).expect("a chip");
        assert_eq!(
            (chip.verb, chip.changes.as_slice()),
            ("Updated", ["1 subtype, 2 glossary terms".to_string()].as_slice())
        );
        assert_eq!(panel.chat.messages[ix].review[0].kind, ReviewKind::Print);
    });
    let context = workspace.read_with(cx, |workspace, cx| workspace.agent_context(cx));
    assert_eq!(context.set.locale.dict.type_line("Creature — Elk"), "Varelse — Älg", "the locale reloaded");

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert_eq!(read(&path), before, "Undo restores the file");
}

#[gpui_kit::test]
fn a_new_card_showing_another_cards_art_gets_its_own_copy_and_undo_archives_both(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let root = dir.path();
    let art_dir = card::folders::art_dir_name(root).to_string();
    let image = root.join(&art_dir).join("Bolt-2.png");
    card::art::write_placeholder(&image, "bolt", card::Frame::Red).unwrap();
    // As parse_reply makes it from create_card and a set_fields or copy_art.
    let mut tower = card::Card::named("The Leaning Tower of Norrbärke");
    tower.art = Some(format!("{art_dir}/Bolt-2.png"));
    let action = AgentAction::CreateCard { card: Box::new(tower), art: vec![], folder: String::new(), from: None };
    replies.0.lock().unwrap().push_back(reply("Made it.", vec![action]));

    let ix = ask(&agent, "Copy Bolt's image to a new enchantment", cx);
    let path = root.join("card/the_leaning_tower_of_norrbarke.toml");
    let copy = root.join(&art_dir).join("the_leaning_tower_of_norrbarke.png");
    assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&image).unwrap(), "the image, copied");
    assert!(
        read(&path).contains(&format!("art = \"{art_dir}/the_leaning_tower_of_norrbarke.png\"")),
        "{}",
        read(&path)
    );
    agent.read_with(cx, |panel, _| {
        let chips: Vec<_> = panel.chat.messages[ix].applied.iter().map(|chip| (chip.verb, chip.path.clone())).collect();
        assert_eq!(chips, [("Created", path.clone()), ("Copied", copy.clone())]);
    });

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert!(!path.exists() && !copy.exists(), "Undo archives the card and its copy");
    assert!(image.exists(), "Bolt keeps its art");
}

#[gpui_kit::test]
fn a_card_copied_from_another_set_brings_its_art_and_keyword_and_undo_removes_them(cx: &mut TestAppContext) {
    use crate::agent::other_sets::{list, tests as other};
    let replies = Arc::new(Replies::default());
    let (workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let root = dir.path();
    let source = other::source();
    let before = other::snapshot(source.path());
    let mut context = workspace.read_with(cx, |workspace, cx| workspace.agent_context(cx));
    context.other_sets = list(root, &[source.path().to_path_buf()], None);
    let actions = serde_json::json!({"actions": [
        {"type": "copy_card_from_set", "set": "SMP", "card": "Divination"},
        {"type": "copy_card_from_set", "set": "SMP", "card": "giant_of_hesterslid", "with_keywords": true},
    ]});
    let parsed = crate::agent::actions::parse_reply(&context, &format!("Copied.\n```actions\n{actions}\n```"));
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    replies.0.lock().unwrap().push_back(reply("Copied.", parsed.actions));

    let ix = ask(&agent, "Copy Divination and the giant from SMP", cx);
    let art_dir = card::folders::art_dir_name(root);
    let (divination, giant) = (root.join("card/divination.toml"), root.join("card/giant_of_hesterslid.toml"));
    let art = root.join(art_dir).join("divination.jpg");
    let keyword = root.join("keywords/mechanics/stonecast.toml");
    assert!(divination.exists() && giant.exists() && keyword.exists());
    assert_eq!(std::fs::read(&art).unwrap(), std::fs::read(source.path().join("card art/divination-2.jpg")).unwrap());
    assert!(read(&divination).contains("[lang.sv]"), "{}", read(&divination));
    agent.read_with(cx, |panel, _| {
        let chips = &panel.chat.messages[ix].applied;
        let chip = |path: &Path| chips.iter().find(|chip| chip.path == path).unwrap_or_else(|| panic!("{chips:?}"));
        assert_eq!((chip(&divination).verb, chip(&divination).changes[0].as_str()), ("Copied", "Divination from SMP"));
        assert_eq!(chip(&art).verb, "Copied");
        assert_eq!(chip(&keyword).verb, "Created");
        assert_eq!(chip(&giant).changes[0], "Giant of Hesterslid from SMP");
        assert!(!chip(&giant).changes.iter().any(|change| change.contains("Stonecast")), "copied, not missing");
    });

    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    for path in [&divination, &giant, &art, &keyword] {
        assert!(!path.exists(), "Undo removes {}", path.display());
    }
    assert!(root.join("card/Bolt.toml").exists());
    assert_eq!(other::snapshot(source.path()), before, "the other set is never changed");
}

/// A first batch a failing write stops partway says why it stopped, not
/// only that it did: the panel applies a first batch of changes at once
/// when it has no set of its own to list them against. Its message showed
/// "Couldn't apply that: stopped partway (…)" and not the cause.
#[cfg(unix)]
#[gpui_kit::test]
fn a_first_batch_stopped_partway_says_why(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["alpha"], replies, cx);
    let alpha = dir.path().join("card/alpha.toml");
    let locked = dir.path().join("card/locked");
    std::fs::create_dir_all(&locked).unwrap();
    let gamma = locked.join("gamma.toml");
    std::fs::write(&gamma, "name = \"gamma\"\n").unwrap();
    let update = |path: &Path| AgentAction::UpdateCard { path: path.to_path_buf(), text: "name = \"x\"\n".into() };
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let delivered = agent.update_in(cx, |panel, window, cx| {
        panel.root = None;
        let message = crate::agent::panel::Message::new(Role::Agent, "Changed them.");
        panel.deliver(message, vec![update(&alpha), update(&gamma)], Vec::new(), &Default::default(), window, cx)
    });
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let said: Vec<String> = delivered.extra.iter().map(|message| message.text.to_string()).collect();
    assert!(said.iter().any(|text| text.contains("stopped partway") && text.contains("gamma.toml")), "{said:?}");
    assert_eq!(delivered.message.applied.len(), 1, "alpha's change, for Undo");
}
