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
    let text = say(&view, "fix type-line-hyphen", cx);
    assert!(text.contains("Fixed 2 problems on 2 cards: 2 type-line-hyphen."), "{text}");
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
