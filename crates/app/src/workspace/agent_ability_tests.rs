//! What a set's agent does beside writing cards, asked for as a person does:
//! typed in its composer and sent with Enter, undone and redone with the
//! mouse.
use std::path::Path;
use std::sync::Arc;

use card::reviews::{self, Author, Kind, thread_of};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use super::tests::workspace_and_agent;
use crate::agent::stub::StubBackend;

/// Lets what waits happen: edits saved, background work done.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.executor().advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Types `message` in the agent's composer and sends it; the last answer.
fn say(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) -> String {
    let agent = view.read_with(cx, |this, _| this.agent.clone());
    agent.update_in(cx, |agent, window, cx| agent.focus(window, cx));
    cx.simulate_input(message);
    cx.simulate_keystrokes("enter");
    settle(cx);
    let chat = agent.read_with(cx, |agent, _| agent.chat_text());
    let (_, answer) = chat.rsplit_once(message).unwrap_or_else(|| panic!("{message} wasn't sent: {chat}"));
    answer.trim().to_owned()
}

/// Clicks `agent-undo` or `agent-redo` under the last answer that has it.
fn press(what: &str, cx: &mut VisualTestContext) {
    let id = |ix: usize| -> &'static str { Box::leak(format!("agent-{what} {ix}").into_boxed_str()) };
    let bounds = (0..40).rev().find_map(|ix| cx.debug_bounds(id(ix))).unwrap_or_else(|| panic!("no {what}"));
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    settle(cx);
}

fn open<'a>(
    cards: &[&str],
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext, tempfile::TempDir) {
    let (view, _, cx, dir) = workspace_and_agent(cards, Arc::new(StubBackend), cx);
    let first = dir.path().join(format!("card/{}.toml", cards[0]));
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_path(first, window, cx);
    });
    settle(cx);
    (view, cx, dir)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[gpui_kit::test]
fn a_reply_to_a_cards_review_is_posted_undone_and_redone(cx: &mut TestAppContext) {
    let (view, cx, dir) = open(&["Bolt", "Bear"], cx);
    let path = dir.path().join("card/Bolt.toml");
    let anna = Author { login: Some("anna".into()), name: None };
    reviews::write(dir.path(), &path, &anna, "Too strong?", 1_796_558_400, Kind::Comment).unwrap();
    let text = say(&view, "show the comments", cx);
    assert!(text.contains("The review of Bolt") && text.contains("Too strong?"), "{text}");
    let before = read(&path);
    say(&view, "reply: One more mana then", cx);
    let says = || thread_of(dir.path(), &path).into_iter().map(|c| (c.author(), c.text)).collect::<Vec<_>>();
    assert_eq!(says()[1], ("Agent".to_owned(), "One more mana then".to_owned()));
    assert_eq!(read(&path), before, "neither flagged nor changed");
    press("undo", cx);
    assert_eq!(says().len(), 1);
    press("redo", cx);
    assert_eq!(says().len(), 2);
}

/// The app's own fixes on every card, one step of the history, and Undo and
/// Redo of them all.
#[gpui_kit::test]
fn lints_are_fixed_on_every_card_undone_and_redone(cx: &mut TestAppContext) {
    let (view, cx, dir) = open(&["Bolt", "Bear", "Owl"], cx);
    let paths = ["Bolt", "Bear", "Owl"].map(|name| dir.path().join(format!("card/{name}.toml")));
    for path in &paths[..2] {
        let text = "name = \"Hound\"\ntype_line = \"Creature - Dog\"\npower = \"2\"\ntoughness = \"2\"\n";
        std::fs::write(path, text).unwrap();
    }
    view.update_in(cx, |this, window, cx| this.files_changed(paths.iter().cloned().collect(), window, cx));
    settle(cx);
    let hyphens = || paths.iter().filter(|path| read(path).contains("Creature - Dog")).count();
    let text = say(&view, "list type-line-hyphen", cx);
    assert!(text.contains("2 problems on 2 of 3 cards") && hyphens() == 2, "{text}");
    let text = say(&view, "fix the type lines", cx);
    assert!(text.contains("Fixed 2 problems on 2 cards: Hyphen instead of an em dash in the type line (2)."), "{text}");
    assert_eq!(hyphens(), 0);
    press("undo", cx);
    assert_eq!(hyphens(), 2);
    press("redo", cx);
    assert_eq!(hyphens(), 0);
}

/// The goals and the set's own settings, changed in their files, undone and
/// redone; the set's page follows.
#[gpui_kit::test]
fn goals_and_settings_change_and_go_back(cx: &mut TestAppContext) {
    let (view, cx, dir) = open(&["Bolt"], cx);
    let (goals, set) = (dir.path().join("goals.toml"), dir.path().join("set.toml"));
    let before = read(&goals);
    say(&view, "aim for 77 commons", cx);
    let after = read(&goals);
    assert!(after.contains("common = 77"), "{after}");
    let commons = |cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| {
            this.project.read(cx).set.targets.clone().unwrap_or_default().resolve().rarities[0]
        })
    };
    assert_eq!(commons(cx), 77);
    press("undo", cx);
    assert_ne!(read(&goals), after);
    assert!(!goals.exists() || read(&goals) == before);
    assert_ne!(commons(cx), 77);
    press("redo", cx);
    assert_eq!(read(&goals), after);

    say(&view, "name the set Dusk", cx);
    assert!(read(&set).starts_with("name = \"Dusk\"\n"), "{}", read(&set));
    assert_eq!(view.read_with(cx, |this, cx| this.project.read(cx).set.name.clone()), "Dusk");
    press("undo", cx);
    assert!(read(&set).starts_with("name = \"Test\"\n"), "{}", read(&set));
}

/// Cards, a page and a keyword archived by name, with what goes with them,
/// and back; more than ten only after a typed yes.
#[gpui_kit::test]
fn files_are_archived_and_many_wait_for_a_yes(cx: &mut TestAppContext) {
    let names: Vec<String> = (1..=14).map(|n| format!("Card{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (view, cx, dir) = open(&names, cx);
    let root = dir.path();
    std::fs::create_dir_all(root.join("lore")).unwrap();
    std::fs::create_dir_all(root.join("keywords")).unwrap();
    std::fs::write(root.join("lore/bog.md"), "# The Bog\n").unwrap();
    std::fs::write(root.join("keywords/swarm.toml"), "name = \"Swarm\"\n").unwrap();
    let path = root.join("card/Card1.toml");
    let anna = Author { login: Some("anna".into()), name: None };
    reviews::write(root, &path, &anna, "Hm", 1_796_558_400, Kind::Comment).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.files_changed([root.join("keywords/swarm.toml")].into(), window, cx);
        this.commit_history_now(None);
    });
    settle(cx);
    let there = |file: &str| root.join(file).is_file();
    let few = ["card/Card1.toml", "card/Card2.toml", "lore/bog.md", "keywords/swarm.toml"];
    let text = say(&view, "archive it", cx);
    assert!(!there(few[0]) && thread_of(root, &path).is_empty(), "{text}");
    assert!(view.read_with(cx, |this, cx| this.card_tab_for(&path, cx).is_none()), "its tab is closed");
    for round in 0..2 {
        press("undo", cx);
        assert!(there(few[0]) && thread_of(root, &path).len() == 1, "undone {round}");
        press("redo", cx);
        assert!(!there(few[0]), "redone {round}");
    }
    press("undo", cx);
    say(&view, "archive Card2, bog.md and Swarm", cx);
    assert_eq!(few.map(there), [true, false, false, false]);
    assert!(view.read_with(cx, |this, cx| this.project.read(cx).set.keywords.is_empty()));
    press("undo", cx);
    assert_eq!(few.map(there), [true; 4]);
    assert_eq!(view.read_with(cx, |this, cx| this.project.read(cx).set.keywords.len()), 1);

    // Twelve: said how many, and nothing done until the yes.
    let many: Vec<String> = (2..=13).map(|n| format!("Card{n}")).collect();
    let left = || (1..=14).filter(|n| there(&format!("card/Card{n}.toml"))).count();
    let ask = format!("archive {}", many.join(", "));
    let text = say(&view, &ask, cx);
    assert!(text.contains("that is 12 cards") && text.contains("Archive them all?"), "{text}");
    assert_eq!(left(), 14);
    assert!(say(&view, "no", cx).contains("Nothing is archived."));
    assert_eq!(left(), 14);
    say(&view, &ask, cx);
    say(&view, "yes", cx);
    assert_eq!(left(), 2);
    press("undo", cx);
    assert_eq!(left(), 14);
}

/// What changed is told, and the version before brought back as a new save.
#[gpui_kit::test]
fn an_earlier_version_of_a_card_comes_back(cx: &mut TestAppContext) {
    let (view, cx, dir) = open(&["Bolt"], cx);
    let path = dir.path().join("card/Bolt.toml");
    view.update_in(cx, |this, _, _| this.commit_history_now(None));
    say(&view, "rename it to Shock", cx);
    let later = read(&path);
    assert!(later.contains("name = \"Shock\""), "{later}");
    let text = say(&view, "what changed here?", cx);
    assert!(text.contains("name: Bolt → Shock") && text.contains("by the agent: “rename it to Shock”"), "{text}");
    let text = say(&view, "restore the previous version", cx);
    assert!(text.contains("again, as a new save"), "{text}");
    assert!(read(&path).contains("name = \"Bolt\""));
    press("undo", cx);
    assert!(read(&path).contains("name = \"Shock\""));
    press("redo", cx);
    assert!(read(&path).contains("name = \"Bolt\""));
}

/// A version brought back stays as it was then, lints and all: the check after
/// the answer doesn't "repair" what was asked for.
#[gpui_kit::test]
fn a_restored_version_isnt_repaired(cx: &mut TestAppContext) {
    let (view, cx, dir) = open(&["Bolt", "Bear"], cx);
    let path = dir.path().join("card/Bolt.toml");
    let old = "name = \"Bolt\"\ntype_line = \"Creature - Dog\"\npower = \"2\"\ntoughness = \"2\"\n";
    std::fs::write(&path, old).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.files_changed([path.clone()].into(), window, cx);
        this.commit_history_now(None);
    });
    settle(cx);
    let undos = |cx: &mut VisualTestContext| {
        (0..60).filter(|ix| cx.debug_bounds(Box::leak(format!("agent-undo {ix}").into_boxed_str())).is_some()).count()
    };
    say(&view, "fix the type lines", cx);
    assert!(read(&path).contains("Creature — Dog"));
    let text = say(&view, "restore the previous version", cx);
    let hyphen = |cx: &mut VisualTestContext| {
        settle(cx);
        read(&path).contains("Creature - Dog")
    };
    assert!(hyphen(cx), "{text}\n{}", read(&path));
    assert!(
        text.contains("mark: Hyphen instead of an em dash in the type line") && text.contains("It is left as it was."),
        "{text}"
    );
    assert!(!text.contains("asking the agent to fix"), "{text}");
    assert_eq!(undos(cx), 2, "one Undo for each of the two requests, none for a repair");
    // Undone and made again it is the same, still not repaired.
    press("undo", cx);
    assert!(!hyphen(cx));
    press("redo", cx);
    assert!(hyphen(cx));

    // Out of the archive too, and its Redo.
    say(&view, "archive it", cx);
    let id = card::archive::Archive::new(dir.path()).list().remove(0).id;
    let action = serde_json::json!({"actions": [{"type": "restore_archived", "id": id}]});
    let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
    let reply = crate::agent::actions::parse_reply(&context, &format!("Back.\n```actions\n{action}\n```"));
    view.update_in(cx, |this, window, cx| {
        this.apply_agent_actions(reply.actions, &Default::default(), window, cx).unwrap();
    });
    assert!(hyphen(cx), "{}", read(&path));

    // No two cards have a number.
    let number = |name: &str| {
        let text = read(&dir.path().join(format!("card/{name}.toml")));
        card::Card::from_toml(&text).unwrap().collector_number
    };
    assert!(number("Bolt").is_none() || number("Bolt") != number("Bear"), "{:?}", number("Bolt"));
}

/// "Done" is never said of a change that was so already, and an error names no
/// action.
#[gpui_kit::test]
fn a_change_that_isnt_one_is_said_to_be_none(cx: &mut TestAppContext) {
    let (view, cx, _dir) = open(&["Bolt"], cx);
    say(&view, "add the archetype UR Spells", cx);
    let again = say(&view, "add the archetype UR Spells", cx);
    assert!(again.contains("The name of the archetype UR is Spells already.") && !again.contains("Done"), "{again}");
    let odd = say(&view, "add the archetype XY Odd", cx);
    assert!(
        odd.contains("Nothing was changed.") && odd.contains("Couldn't change the set's settings: XY isn't"),
        "{odd}"
    );
    assert!(!odd.contains("update_set") && !odd.contains("Done"), "{odd}");
}
