//! ↷ Redo under an answer in Constructed: decks and collections as they
//! were, there and back; beside the deck's own ⌘Z and ⌘⇧Z; in another
//! session; and never over a deck changed since.
use std::collections::BTreeMap;
use std::path::Path;

use card::decks::{Part, Sort};
use card::play::Library;
use gpui_kit::{Entity, Focusable as _, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::tests::{click, library, open, preview, settle, window};
use crate::agent::actions::parse_reply;

const BURN: &str = "Red/Burn";

fn with_deck() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Red")).unwrap();
    let mut deck = card::decks::DeckFile::named("Burn");
    deck.main = vec!["2 ALP:bear".into(), "4 ALP:bolt".into()];
    deck.basics.mountain = 54;
    library.new_deck_from("Red", "Burn", &deck).unwrap();
    (dir, library)
}

/// The library's files but the app's own and the histories.
pub(super) fn files(library: &Library) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            if name == ".mtg" || name.to_string_lossy().starts_with(".git") {
                continue;
            }
            match path.is_dir() {
                true => walk(root, &path, out),
                false => {
                    out.insert(card::paths::rel(root, &path), std::fs::read_to_string(&path).unwrap());
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(library.root(), &library.collections_dir(), &mut out);
    out
}

fn ask(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
    // The check's repair round, if any, done.
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    settle(cx);
}

/// Clicks Undo or Redo under the last answer that has it.
pub(super) fn press_button(what: &str, cx: &mut VisualTestContext) {
    settle(cx);
    let shown = |ix: &usize| cx.debug_bounds(Box::leak(format!("agent-{what} {ix}").into_boxed_str())).is_some();
    let ix = (0..60).rev().find(shown).unwrap_or_else(|| panic!("no {what}"));
    click(cx, format!("agent-{what} {ix}"));
    settle(cx);
}

fn keys(view: &Entity<Workspace>, key: &str, keys: &str, cx: &mut VisualTestContext) {
    let deck = preview(view, key, cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes(keys);
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
}

fn sort(library: &Library) -> Sort {
    library.deck(BURN).unwrap().layout.main.sort
}

fn chat(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, cx| this.agent.read(cx).chat_text())
}

#[gpui_kit::test]
fn decks_changed_made_renamed_and_archived_go_back_and_forth(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    // Room for the whole chat over the box to write in.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(3000.)));
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    for message in [
        "add 1 Owl; sort by color; notes: Race.",
        "rename it to Fire; remove 1 Bolt; add 1 Mountain",
        "duplicate it as Copy",
        "archive it",
    ] {
        let before = files(&library);
        ask(&view, message, cx);
        let after = files(&library);
        assert_ne!(before, after, "{message}");
        for round in 0..2 {
            press_button("undo", cx);
            let notice = super::import_tests::notice(&view, cx);
            assert_eq!(files(&library), before, "{message}: undone {round}: {notice}\n{}", chat(&view, cx));
            press_button("redo", cx);
            assert_eq!(files(&library), after, "{message}: redone {round}\n{}", chat(&view, cx));
        }
        press_button("undo", cx);
        assert_eq!(files(&library), before);
        if view.read_with(cx, |this, cx| this.active_deck(cx).is_none()) {
            view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
            settle(cx);
        }
    }
    let log: Vec<String> =
        crate::deck_view::tests::all_commits(&library).into_iter().map(|commit| commit.entry.message).collect();
    assert!(log.iter().any(|message| message.starts_with("Redo Agent: updated")), "{log:?}");
}

/// A collection made with a deck in it, and one whose sets (and so its
/// folder) change.
#[gpui_kit::test]
fn collections_go_back_and_forth(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_deck("ALP", "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/Burn", window, cx));
    settle(cx);
    for actions in [
        r#"[{"type": "create_collection", "sets": ["BET"], "name": "Birds"},
            {"type": "create_deck", "collection": "Birds", "name": "Owls", "main": ["4 BET:owl"]}]"#,
        r#"[{"type": "set_format_sets", "collection": "ALP", "sets": ["ALP", "BET"]},
            {"type": "add_cards", "deck": "Burn", "cards": ["1 BET:owl"]}]"#,
    ] {
        let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
        let reply = parse_reply(&context, &format!("```actions\n{actions}\n```"));
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        let before = files(&library);
        let mark = card::attribution::AgentMark::default();
        let mut applied = view
            .update_in(cx, |this, window, cx| this.apply_agent_batch(reply.actions, true, &mark, window, cx))
            .unwrap();
        settle(cx);
        let after = files(&library);
        for round in 0..2 {
            view.update_in(cx, |this, window, cx| this.undo_agent_reply(&mut applied, window, cx));
            settle(cx);
            assert_eq!(files(&library), before, "undone {round}");
            let redone = view.update_in(cx, |this, window, cx| this.redo_agent_reply(&mut applied, window, cx));
            settle(cx);
            assert_eq!(redone.unwrap().left, Vec::<String>::new());
            assert_eq!(files(&library), after, "redone {round}");
        }
    }
}

/// The agent's sort by the buttons under the answer and by the deck's own
/// keys: one step, whichever takes it back or makes it again.
#[gpui_kit::test]
fn the_buttons_and_the_decks_keys_share_the_step(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    ask(&view, "sort by color", cx);
    assert_eq!(sort(&library), Sort::Color);
    // Button, then keys.
    press_button("undo", cx);
    assert_eq!(sort(&library), Sort::Cost);
    keys(&view, BURN, "secondary-shift-z", cx);
    assert_eq!(sort(&library), Sort::Color);
    press_button("redo", cx);
    assert_eq!(sort(&library), Sort::Color, "made again already");
    keys(&view, BURN, "secondary-z", cx);
    assert_eq!(sort(&library), Sort::Cost, "and one step, not two");
    // Taken back by the keys first: Undo has nothing left to do, and Redo
    // makes the sort again.
    press_button("undo", cx);
    assert_eq!(sort(&library), Sort::Cost);
    press_button("redo", cx);
    assert_eq!(sort(&library), Sort::Color);
    keys(&view, BURN, "secondary-z", cx);
    assert_eq!(sort(&library), Sort::Cost);
    keys(&view, BURN, "secondary-z", cx);
    assert_eq!(sort(&library), Sort::Cost, "no step before it");
    keys(&view, BURN, "secondary-shift-z", cx);
    assert_eq!(sort(&library), Sort::Color);
}

#[gpui_kit::test]
fn a_deck_changed_since_stays_and_another_session_can_redo(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    {
        let (view, cx) = window(cx, &library);
        view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
        settle(cx);
        ask(&view, "sort by color", cx);
        press_button("undo", cx);
        // A card added by hand, not saved yet.
        preview(&view, BURN, cx).update(cx, |deck, cx| deck.add_card("BET:owl", Part::Main, cx)).unwrap();
        press_button("redo", cx);
        let deck = library.deck(BURN).unwrap();
        assert_eq!((deck.count_of(Part::Main, "BET:owl"), deck.layout.main.sort), (1, Sort::Cost));
        let text = chat(&view, cx);
        assert!(
            text.contains("Couldn't redo that reply: collections/Red/decks/Burn.toml (it changed since the undo)."),
            "{text}"
        );
        // Taken out again, the deck is as the Undo left it.
        keys(&view, BURN, "secondary-z", cx);
    }
    let (view, cx) = open(cx, &library);
    settle(cx);
    press_button("redo", cx);
    assert_eq!(sort(&library), Sort::Color, "{}", chat(&view, cx));
}
