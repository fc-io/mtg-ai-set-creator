//! Questions about decks asked in the agent's composer, typed and sent with
//! Enter: any deck compared, odds and sample hands, without a tab opened or
//! a file changed.
use card::decks::DeckFile;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::agent_redo_tests::press_button;
use super::folder_tests::keys;
use super::tests::{active, settle, window};
use super::transfer_tests::{comment, two};

/// Types `message` into the composer and sends it with Enter.
pub(super) fn say(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| {
        let agent = this.agent.clone();
        agent.update(cx, |agent, cx| agent.focus(window, cx));
    });
    cx.simulate_input(message);
    cx.simulate_keystrokes("enter");
    settle(cx);
}

/// The last answer's text in the chat.
pub(super) fn answered(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) -> String {
    let chat = view.read_with(cx, |this, cx| this.agent.read(cx).chat_text());
    let (_, answer) = chat.rsplit_once(message).unwrap_or_else(|| panic!("{message} wasn't sent: {chat}"));
    answer.trim().to_owned()
}

#[gpui_kit::test]
fn typed_questions_read_any_deck_and_change_nothing(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let mut deck = DeckFile::named("Bears");
    deck.main = vec!["4 ALP:bear".into()];
    deck.basics.forest = 36;
    library.new_deck_from("ALP", "Bears", &deck).unwrap();
    library.commit(None).unwrap();
    let before = keys(&library);
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("Both/Owls", window, cx)
    });
    settle(cx);

    say(&view, "compare it with Bears", cx);
    let text = answered(&view, "compare it with Bears", cx);
    assert!(
        text.contains("| | Owls | Bears |")
            && text.contains("| Cards | 4 | 40 |")
            && text.contains("**Only in Bears:** 4 Bear"),
        "{text}"
    );
    say(&view, "odds of two lands by turn two on the play in Bears", cx);
    let text = answered(&view, "odds of two lands by turn two on the play in Bears", cx);
    // One land or none of 8 cards can't be: only four cards aren't lands.
    assert!(text.starts_with("**By turn 2: 100% on the play**") && !text.contains("on the draw"), "{text}");
    say(&view, "draw 2 hands of Bears", cx);
    let text = answered(&view, "draw 2 hands of Bears", cx);
    assert!(text.contains("2 opening hands") && text.contains("Forest"), "{text}");
    say(&view, "jämför Owls med Älvor", cx);
    assert!(answered(&view, "jämför Owls med Älvor", cx).contains("there is no deck Älvor"));

    assert_eq!(active(&view, cx), "Both/decks/Owls.toml", "no tab opened");
    assert_eq!(keys(&library), before);
    assert!(library.pending().unwrap().is_empty());
    assert!(cx.debug_bounds("agent-undo 0").is_none(), "nothing to undo");
}

/// A reply typed for the open deck's review is posted as the agent's, its
/// flag left; Undo takes it out and Redo puts it back.
#[gpui_kit::test]
fn a_reply_to_a_review_is_posted_undone_and_redone(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    comment(&library, "Both/Owls", "Hoot?");
    library.flag_deck("Both/Owls", true).unwrap();
    library.commit(None).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("Both/Owls", window, cx)
    });
    settle(cx);
    say(&view, "show the comments", cx);
    let text = answered(&view, "show the comments", cx);
    assert!(text.contains("The review of Owls in Both** (flagged for review)") && text.contains("Hoot?"), "{text}");

    say(&view, "reply: Four owls are enough", cx);
    let says = || library.deck_thread("Both/Owls").iter().map(|c| (c.author(), c.text.clone())).collect::<Vec<_>>();
    assert_eq!(says()[1], ("Agent".to_owned(), "Four owls are enough".to_owned()));
    let text = answered(&view, "reply: Four owls are enough", cx);
    assert!(text.contains("Posted in the review of Owls in Both. Its flag is as it was."), "{text}");
    assert!(library.deck("Both/Owls").unwrap().is_flagged());
    assert!(library.pending().unwrap().is_empty(), "in the history");
    press_button("undo", cx);
    assert_eq!(says().len(), 1);
    press_button("redo", cx);
    assert_eq!(says().len(), 2);
    assert!(library.pending().unwrap().is_empty());
}

/// A list pasted under the request becomes a deck, what the format lacks
/// said and kept by name, no repair round after it; Undo takes it away.
#[gpui_kit::test]
fn a_pasted_list_becomes_a_deck(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let before = keys(&library);
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("Both/Owls", window, cx)
    });
    settle(cx);
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
        "Make a deck named Pasted of this list:\n4 Owl\n2 Nobody Knows\n20 Island".into(),
    ));
    view.update_in(cx, |this, window, cx| {
        this.agent.clone().update(cx, |agent, cx| agent.focus(window, cx));
    });
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-v enter" } else { "ctrl-v enter" });
    settle(cx);
    let text = answered(&view, "20 Island", cx);
    assert!(text.contains("Pasted: 26 cards of the list."), "{text}");
    assert!(text.contains("kept by name: Nobody Knows"), "{text}");
    let deck = library.deck("Both/Pasted").unwrap();
    assert_eq!((deck.main_count(), deck.basics.island, deck.name_only().len()), (26, 20, 1));
    assert_eq!(active(&view, cx), "Both/decks/Pasted.toml", "shown, as any new deck");
    press_button("undo", cx);
    assert_eq!(keys(&library), before);
    press_button("redo", cx);
    assert!(library.deck("Both/Pasted").is_ok());
}

/// A swap in every deck: first what changes where, made only after a typed
/// yes, as one step to undo; no leaves them.
#[gpui_kit::test]
fn a_swap_in_all_decks_waits_for_a_yes(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    for (folder, name) in [("ALP", "Bears"), ("Both", "Mixed")] {
        let mut deck = DeckFile::named(name);
        deck.main = vec!["3 ALP:bear".into()];
        library.new_deck_from(folder, name, &deck).unwrap();
    }
    library.commit(None).unwrap();
    let held = |key: &str| library.deck(key).unwrap().main;
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("Both/Mixed", window, cx)
    });
    settle(cx);
    let ask = "swap Bear for Bolt in all my decks";
    say(&view, ask, cx);
    let text = answered(&view, ask, cx);
    assert!(text.contains("- Bears in ALP: Main Deck: 3 Bear → 3 Bolt"), "{text}");
    assert!(text.contains("- Mixed in Both: Main Deck: 3 Bear → 3 Bolt"), "{text}");
    assert!(text.contains("Nothing is changed yet.") && text.contains("Make these swaps?"), "{text}");
    say(&view, "no", cx);
    assert_eq!([held("ALP/Bears"), held("Both/Mixed")], [["3 ALP:bear"], ["3 ALP:bear"]]);
    say(&view, ask, cx);
    say(&view, "yes", cx);
    assert_eq!([held("ALP/Bears"), held("Both/Mixed")], [["3 ALP:bolt"], ["3 ALP:bolt"]]);
    press_button("undo", cx);
    assert_eq!([held("ALP/Bears"), held("Both/Mixed")], [["3 ALP:bear"], ["3 ALP:bear"]]);
    press_button("redo", cx);
    assert_eq!([held("ALP/Bears"), held("Both/Mixed")], [["3 ALP:bolt"], ["3 ALP:bolt"]]);
}

/// A deck changed and moved in one answer is one change in what the history
/// says of it, and its earlier version comes back where it is now.
#[gpui_kit::test]
fn a_decks_history_is_explained_and_an_earlier_version_restored(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("Both/Owls", window, cx)
    });
    settle(cx);
    let before = library.deck("Both/Owls").unwrap().main;
    say(&view, "add 2 Bear; move it to the folder Fast", cx);
    let later = library.deck("Both/Fast/Owls").unwrap().main;
    assert_ne!(before, later);
    say(&view, "what changed here?", cx);
    let text = answered(&view, "what changed here?", cx);
    assert!(text.contains("**Fast/Owls in Both: 3 versions**"), "{text}");
    assert!(
        text.contains("**Version 2–3**") && text.contains("by the agent: “add 2 Bear; move it to the folder Fast”"),
        "{text}"
    );
    assert!(text.contains("Main Deck: Bear none → 2"), "{text}");
    // The move is the newest save, the two bears the one before it.
    say(&view, "restore the previous version", cx);
    assert!(answered(&view, "restore the previous version", cx).contains("already"));
    let ask = "restore version 1".to_owned();
    say(&view, &ask, cx);
    let text = answered(&view, &ask, cx);
    assert!(text.contains("Owls is as it was ") && text.contains("as a new save"), "{text}");
    assert_eq!(library.deck("Both/Fast/Owls").unwrap().main, before, "where it is now, as it was then");
    press_button("undo", cx);
    assert_eq!(library.deck("Both/Fast/Owls").unwrap().main, later);
    press_button("redo", cx);
    assert_eq!(library.deck("Both/Fast/Owls").unwrap().main, before);
}

/// A deck's version with faults (five of a card, too few in all) comes back as
/// it was, no repair after it; a deck out of the archive too.
#[gpui_kit::test]
fn a_restored_deck_isnt_repaired(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let mut deck = DeckFile::named("Odd");
    deck.main = vec!["5 ALP:bear".into()];
    library.new_deck_from("ALP", "Odd", &deck).unwrap();
    library.commit(None).unwrap();
    let odd = library.deck("ALP/Odd").unwrap().main;
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck("ALP/Odd", window, cx)
    });
    settle(cx);
    say(&view, "set Bear to 4; suggest lands", cx);
    assert_eq!(library.deck("ALP/Odd").unwrap().main_count(), 60);
    say(&view, "restore version 1", cx);
    let now = |library: &card::play::Library| {
        let deck = library.deck("ALP/Odd").unwrap();
        (deck.main.clone(), deck.basics.total())
    };
    assert_eq!(now(&library), (odd.clone(), 0));
    let text = answered(&view, "restore version 1", cx);
    assert!(!text.contains("asking the agent to fix"), "{text}");
    press_button("undo", cx);
    press_button("redo", cx);
    assert_eq!(now(&library), (odd.clone(), 0));
    say(&view, "archive it", cx);
    assert!(library.deck("ALP/Odd").is_err());
    say(&view, "restore Odd", cx);
    assert_eq!(now(&library), (odd, 0));
}
