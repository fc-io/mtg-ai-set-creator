//! The agent in Constructed, in a window: asked in its panel, answered by
//! the stub (its actions read as a model's are), the changes written to
//! the library with the open tabs following, one history step an answer,
//! Undo, the repair round, and an open deck's unsaved edits.
use std::fs;

use card::decks::Part;
use card::play::{Library, deck_rel};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::tests::{library, preview, settle, window};
use crate::agent::AgentAction;
use crate::agent::actions::parse_reply;

const BURN: &str = "ALP + BET/Burn";

/// The collection ALP + BET with the deck Burn (4 Bolt, 56 Mountain).
fn with_deck() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], None).unwrap();
    let mut deck = card::decks::DeckFile::named("Burn");
    deck.main = vec!["4 ALP:bolt".into()];
    deck.basics.mountain = 56;
    library.new_deck_from("ALP + BET", "Burn", &deck).unwrap();
    (dir, library)
}

fn ask(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
    settle(cx);
}

/// The history's messages, newest first, with whether each is the agent's.
fn history(library: &Library) -> Vec<(String, bool)> {
    crate::deck_view::tests::all_commits(library)
        .into_iter()
        .map(|e| (e.entry.message, e.entry.author == card::history::Author::Agent))
        .collect()
}

fn chat(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, cx| this.agent.read(cx).chat_text())
}

fn undo(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let agent = view.read_with(cx, |this, _| this.agent.clone());
    agent.update_in(cx, |agent, window, cx| agent.undo_last(window, cx));
    settle(cx);
}

/// Follow a real request from the panel to the files: the deck changes in
/// its open preview, as one step of the history with who asked and which
/// AI, and Undo puts it back, as a step of the person's.
#[gpui_kit::test]
fn an_answer_changes_the_open_deck_in_one_step_and_undoes(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    let before = fs::read_to_string(library.root().join(deck_rel(BURN))).unwrap();
    let steps = history(&library).len();
    ask(&view, "remove 1 Bolt; add 1 Owl; add 2 Owl to the sideboard; notes: Race.", cx);
    let deck = library.deck(BURN).unwrap();
    assert_eq!((deck.main_count(), deck.sideboard_count(), deck.notes.as_str()), (60, 2, "Race."));
    let shown = preview(&view, BURN, cx).read_with(cx, |deck, _| deck.open.as_ref().unwrap().deck.clone());
    assert_eq!(shown, deck, "the preview follows");
    let log = history(&library);
    assert_eq!(log.len(), steps + 1, "{log:?}");
    assert_eq!(log[0], ("Agent: updated collections/ALP + BET/decks/Burn.toml".into(), true));
    let text = chat(&view, cx);
    assert!(text.contains("Deck: Burn") && text.contains("Main Deck: Bolt: 4 → 3"), "{text}");
    undo(&view, cx);
    assert_eq!(fs::read_to_string(library.root().join(deck_rel(BURN))).unwrap(), before);
    let shown = preview(&view, BURN, cx).read_with(cx, |deck, _| deck.open.as_ref().unwrap().deck.clone());
    assert_eq!(shown.main_count(), 60);
    assert!(shown.notes.is_empty());
    let log = history(&library);
    assert_eq!((log.len(), log[0].1), (steps + 2, false));
    assert!(log[0].0.starts_with("Undo Agent: "), "{log:?}");
}

/// A new deck opens, a renamed one's tab follows it, one archived closes
/// its tab; undone, the archived deck is back from the archive.
#[gpui_kit::test]
fn decks_are_made_renamed_and_archived_with_their_tabs(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    ask(&view, "create a deck named Skies with 4 Owl, 56 Island", cx);
    let active = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| this.active_deck(cx).and_then(|deck| deck.read(cx).key().map(str::to_owned)))
    };
    assert_eq!(active(&view, cx).as_deref(), Some("ALP + BET/Skies"));
    ask(&view, "rename it to Birds; add 1 Bolt", cx);
    assert_eq!(active(&view, cx).as_deref(), Some("ALP + BET/Birds"));
    assert_eq!(library.deck("ALP + BET/Birds").unwrap().count_of(Part::Main, "ALP:bolt"), 1);
    let shown = preview(&view, "ALP + BET/Birds", cx).read_with(cx, |deck, _| deck.deck_name());
    assert_eq!(shown, "Birds");
    undo(&view, cx);
    assert_eq!(active(&view, cx).as_deref(), Some("ALP + BET/Skies"));
    assert_eq!(library.deck("ALP + BET/Skies").unwrap().count_of(Part::Main, "ALP:bolt"), 0);
    ask(&view, "archive it", cx);
    assert!(library.deck("ALP + BET/Skies").is_err());
    assert_eq!(library.deleted_decks().len(), 1);
    assert_eq!(active(&view, cx), None, "its tab closed");
    undo(&view, cx);
    assert_eq!(library.deck("ALP + BET/Skies").unwrap().main_count(), 60);
    assert_eq!(library.deleted_decks().len(), 0);
    let listed = view.read_with(cx, |this, _| this.decks_of("ALP + BET").len());
    assert_eq!(listed, 2, "the tree has it again");
}

/// The check finds the deck the answer left short and asks once to fix it;
/// a card the collection doesn't have goes there too.
#[gpui_kit::test]
fn problems_an_answer_brings_get_one_repair_round(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    ask(&view, "remove 3 Bolt; add 4 Lightning Helix", cx);
    // The stub rests a moment before a repair, so its status shows.
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    settle(cx);
    let text = chat(&view, cx);
    assert!(text.contains("Checked the changes: 2 problems"), "{text}");
    assert!(text.contains("no card Lightning Helix"), "{text}");
    assert_eq!(library.deck(BURN).unwrap().main_count(), 60, "the repair added lands");
    assert!(text.contains("Fixed 2 problems"), "{text}");
    let agents = history(&library).into_iter().filter(|(_, agent)| *agent).count();
    assert_eq!(agents, 2, "a step for the answer and one for its repair");
}

/// Edits not saved yet are saved first, as the person's own step, and the
/// answer's are made on top of them, also when they came while it was
/// answering.
#[gpui_kit::test]
fn unsaved_edits_stay_under_the_answers(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
    let reply = parse_reply(&context, "```actions\n[{\"type\": \"add_cards\", \"cards\": [\"1 BET:owl\"]}]\n```");
    let steps = history(&library).len();
    // Edited after the answer was asked for; not on disk yet.
    preview(&view, BURN, cx).update(cx, |deck, cx| deck.add_card("ALP:bear", Part::Main, cx)).unwrap();
    assert_eq!(library.deck(BURN).unwrap().count_of(Part::Main, "ALP:bear"), 0);
    let mark = card::attribution::AgentMark::new("codex", "m", "Ann");
    view.update_in(cx, |this, window, cx| this.apply_agent_batch(reply.actions, true, &mark, window, cx)).unwrap();
    settle(cx);
    let deck = library.deck(BURN).unwrap();
    assert_eq!((deck.count_of(Part::Main, "ALP:bear"), deck.count_of(Part::Main, "BET:owl")), (1, 1));
    let log = history(&library);
    assert_eq!(log.len(), steps + 2, "{log:?}");
    assert!(log[0].1 && !log[1].1, "the person's step, then the agent's: {log:?}");
}

/// Another window saved the deck while it had unsaved edits here: by the
/// preview's rule they become a deck of their own, which the tab shows, and
/// the answer changes that one; the other window's deck stays as it saved it.
#[gpui_kit::test]
fn an_answer_follows_edits_kept_apart(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
    let reply = parse_reply(&context, "```actions\n[{\"type\": \"add_cards\", \"cards\": [\"1 BET:owl\"]}]\n```");
    preview(&view, BURN, cx).update(cx, |deck, cx| deck.add_card("ALP:bear", Part::Main, cx)).unwrap();
    let mut theirs = library.deck(BURN).unwrap();
    theirs.notes = "Saved elsewhere.".into();
    library.save_deck(BURN, &theirs).unwrap();
    let mark = card::attribution::AgentMark::default();
    view.update_in(cx, |this, window, cx| this.apply_agent_batch(reply.actions, true, &mark, window, cx)).unwrap();
    settle(cx);
    assert!(library.deck(BURN).unwrap().same_file(&theirs), "left as it was saved there");
    let own = library.deck("ALP + BET/Burn (your version)").unwrap();
    assert_eq!((own.count_of(Part::Main, "ALP:bear"), own.count_of(Part::Main, "BET:owl")), (1, 1));
}

/// Text in the TOML editor that doesn't read as a deck is never written
/// over: the answer is refused whole and says why.
#[gpui_kit::test]
fn an_answer_never_writes_over_text_that_doesnt_read(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
    let reply = parse_reply(&context, "```actions\n[{\"type\": \"add_cards\", \"cards\": [\"1 BET:owl\"]}]\n```");
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bu", window, cx));
    let mark = card::attribution::AgentMark::default();
    let result = view.update_in(cx, |this, window, cx| this.apply_agent_batch(reply.actions, true, &mark, window, cx));
    let err = format!("{:#}", result.unwrap_err());
    assert!(err.contains("nothing of it was written") && err.contains("doesn't read"), "{err}");
    assert_eq!(library.deck(BURN).unwrap().main_count(), 60);
}

/// A set's actions are refused here and a deck's in a set's editor, before
/// anything is written.
#[gpui_kit::test]
fn a_sets_actions_are_refused(cx: &mut TestAppContext) {
    let (dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    let bolt = dir.path().join("Alpha/card/bolt.toml");
    let before = fs::read_to_string(&bolt).unwrap();
    let mark = card::attribution::AgentMark::default();
    for action in [
        AgentAction::Open(library.root().join("sets.toml")),
        AgentAction::UpdateCard { path: bolt.clone(), text: "name = 'X'\n".into() },
        AgentAction::WriteLore { path: library.root().join("lore/x.md"), text: "x".into() },
    ] {
        let result =
            view.update_in(cx, |this, window, cx| this.apply_agent_batch(vec![action], true, &mark, window, cx));
        assert!(result.is_err());
    }
    assert_eq!(fs::read_to_string(&bolt).unwrap(), before);
    assert!(!library.root().join("lore").exists());
}

/// A question is answered without a change, in the library's own chats.
#[gpui_kit::test]
fn a_question_changes_nothing(cx: &mut TestAppContext) {
    let (_dir, library) = with_deck();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(BURN, window, cx));
    settle(cx);
    let steps = history(&library);
    ask(&view, "How does it look?", cx);
    let text = chat(&view, cx);
    assert!(text.contains("collection ALP + BET; deck Burn") && text.contains("3 cards"), "{text}");
    assert_eq!(history(&library), steps);
    assert!(library.root().join(".mtg/agent/chats").is_dir());
}
