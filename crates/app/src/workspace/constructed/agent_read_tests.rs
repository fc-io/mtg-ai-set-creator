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
    assert!(text.contains("Owls in Both") && text.contains("Bears in ALP | 40 | 0 | 36 | 4 | 0 | 2.00"), "{text}");
    say(&view, "odds of two lands by turn two on the play in Bears", cx);
    let text = answered(&view, "odds of two lands by turn two on the play in Bears", cx);
    // One land or none of 8 cards can't be: only four cards aren't lands.
    assert!(text.contains("by turn 2: on the play (8 cards) 100%") && !text.contains("on the draw"), "{text}");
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
    assert!(text.contains("The review of Owls in Both (flagged for review)") && text.contains("Hoot?"), "{text}");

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
