//! Decks and folders moved and copied by the agent: the tabs, the status
//! bar's offers and the chat as when a person does it, the question before
//! a shared collection loses a deck answered by the person alone, and Undo
//! and Redo under the answer.
use card::play::Library;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::agent_redo_tests::press_button;
use super::agent_sort_tests::ask;
use super::folder_tests::{keys, notice};
use super::sync_tests::{share, sign_in};
use super::tests::{active, click, draw, preview, settle, window};
use super::transfer_tests::{comment, two};

fn chat(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, cx| this.agent.read(cx).chat_text())
}

/// The last answer's lines in the chat.
fn last(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    let chat = chat(view, cx).replace("The move waits for your answer to the app's question.", "Done.");
    chat.rsplit("Done.").next().unwrap_or_default().to_owned()
}

fn asked(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<[String; 3]> {
    view.read_with(cx, |this, _| this.leaving_words())
}

fn opened<'a>(
    library: &Library,
    key: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = window(cx, library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck(key, window, cx)
    });
    settle(cx);
    (view, cx)
}

fn held(library: &Library, keys: &[&str]) -> Vec<bool> {
    keys.iter().map(|key| library.deck(key).is_ok()).collect()
}

#[gpui_kit::test]
fn a_deck_moves_with_its_tab_and_the_answer_says_where(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    comment(&library, "Both/Owls", "Hoot?");
    let before = keys(&library);
    let (view, cx) = opened(&library, "Both/Owls", cx);
    ask(&view, "add 1 Bear; move it to ALP", cx);
    assert_eq!(active(&view, cx), "ALP/decks/Owls.toml");
    assert_eq!(library.deck("ALP/Owls").unwrap().main.len(), 2, "changed, then moved");
    assert_eq!(library.deck_thread("ALP/Owls").len(), 1);
    let said = last(&view, cx);
    assert!(said.contains("Moved Owls to ALP."), "{said}");
    assert!(said.contains("lacks sets its cards are from (BET): the status bar offers to add them"), "{said}");
    draw(cx);
    assert!(cx.debug_bounds("transfer-add-sets").is_some(), "{}", notice(&view, cx));
    // The deck goes on where it is.
    preview(&view, "ALP/Owls", cx).update(cx, |deck, cx| {
        deck.add_card("ALP:bolt", card::decks::Part::Main, cx).unwrap();
        deck.save_now(cx);
    });
    assert_eq!(library.deck("ALP/Owls").unwrap().main.len(), 3);
    press_button("undo", cx);
    assert_eq!(keys(&library), before);
    assert_eq!(library.deck("Both/Owls").unwrap().main, ["4 BET:owl"]);
    assert_eq!(active(&view, cx), "Both/decks/Owls.toml");
    press_button("redo", cx);
    assert!(library.deck("ALP/Owls").is_ok() && library.deck("Both/Owls").is_err());
    assert_eq!(library.deck("ALP/Owls").unwrap().main.len(), 3, "{:?}", library.deck("ALP/Owls").unwrap().main);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

/// The sets offered are added, which renames the collection: Undo under the
/// answer takes the deck and the sets back, and Redo the deck there.
#[gpui_kit::test]
fn undo_takes_the_sets_added_for_it_back_too(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let before = keys(&library);
    let (view, cx) = opened(&library, "Both/Owls", cx);
    ask(&view, "flytta den till ALP", cx);
    click(cx, "transfer-add-sets".to_owned());
    settle(cx);
    assert!(library.deck("ALP + BET/Owls").is_ok());
    press_button("undo", cx);
    assert_eq!(keys(&library), before, "{}", notice(&view, cx));
    assert_eq!(library.collection("ALP").unwrap().format.sets, ["ALP"]);
    press_button("redo", cx);
    assert!(library.deck("ALP/Owls").is_ok(), "{:?} {}", keys(&library), last(&view, cx));
}

#[gpui_kit::test]
fn folders_and_copies_go_where_they_are_told(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let before = keys(&library);
    let (view, cx) = opened(&library, "ALP/Burn", cx);
    ask(&view, "copy it to the folder Old in Both; copy it to Both; move the folder Aggro to Both", cx);
    let after = ["ALP/Burn", "Both/Aggro/Rush", "Both/Old/Burn", "Both/Old/Tired", "Both/Burn", "Both/Owls"];
    assert_eq!(keys(&library), after);
    assert_eq!(active(&view, cx), "ALP/decks/Burn.toml", "a copy leaves the tab where it is");
    let said = last(&view, cx);
    assert!(said.contains("Copied Burn to Old in Both.") && said.contains("Moved Aggro/ to Both."), "{said}");
    press_button("undo", cx);
    assert_eq!(keys(&library), before);
    press_button("redo", cx);
    assert_eq!(keys(&library), after);
    // Again, where the name is taken; into a folder there isn't yet.
    ask(&view, "copy it to Both", cx);
    assert!(library.deck("Both/Burn 2").is_ok() && last(&view, cx).contains("as Burn 2"), "{}", last(&view, cx));
    ask(&view, "move it to the folder Quick", cx);
    assert_eq!(active(&view, cx), "ALP/decks/Quick/Burn.toml", "{}", last(&view, cx));
    press_button("undo", cx);
    assert!(library.deck("ALP/Burn").is_ok(), "{} | {} | {:?}", last(&view, cx), notice(&view, cx), keys(&library));
    assert!(!library.folder_path("ALP/Quick").unwrap().exists(), "the folder made for it goes too");
    // There already, and nowhere there is.
    ask(&view, "move Burn to ALP", cx);
    ask(&view, "move Owls to the collection Nowhere", cx);
    let chat = chat(&view, cx);
    assert!(chat.contains("Burn is in ALP already."), "{chat}");
    assert!(chat.contains("there is no collection Nowhere (there are: ALP, Both)"), "{chat}");
}

/// Out of a shared collection: nothing happens, and nothing is said to
/// have, before the person clicks.
#[gpui_kit::test]
fn the_person_answers_for_a_shared_collection(cx: &mut TestAppContext) {
    let (dir, library) = two();
    let (view, cx) = opened(&library, "Both/Owls", cx);
    sign_in(cx);
    share(&view, "Both", dir.path(), cx);
    let there = ["Both/Owls", "ALP/Owls"];
    ask(&view, "move it to ALP", cx);
    let [title, what, _] = asked(&view, cx).expect("the app asks");
    assert!(title == "Others will lose this deck" && what.contains("everyone in Both loses the deck"), "{what}");
    assert_eq!(held(&library, &there), [true, false]);
    let waiting = last(&view, cx);
    assert!(waiting.contains("not written") && !waiting.contains("Moved Owls"), "{waiting}");
    assert!(!chat(&view, cx).contains("Done."), "{}", chat(&view, cx));
    draw(cx);
    let undo =
        |cx: &mut VisualTestContext| (0..40).any(|ix| cx.debug_bounds(leak(format!("agent-undo {ix}"))).is_some());
    assert!(!undo(cx), "nothing to undo yet");
    // An Enter, meant for a message or not, is no answer; nor is a click
    // beside the question; a message sent meanwhile waits.
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(asked(&view, cx).is_some());
    cx.simulate_click(gpui_kit::point(gpui_kit::px(5.), gpui_kit::px(300.)), Default::default());
    settle(cx);
    assert!(asked(&view, cx).is_some() && held(&library, &there) == [true, false]);
    // Cancel.
    click(cx, "leaving-cancel".to_owned());
    settle(cx);
    assert_eq!((asked(&view, cx), held(&library, &there)), (None, vec![true, false]));
    let said = last(&view, cx);
    assert!(said.contains("You cancelled the move: Owls stays in Both."), "{said}");
    assert!(!undo(cx), "it did nothing");
    // Copy instead: a copy, and said so.
    ask(&view, "move it to ALP", cx);
    assert!(asked(&view, cx).is_some(), "asked again");
    click(cx, "leaving-copy".to_owned());
    settle(cx);
    assert_eq!(held(&library, &there), [true, true], "{} {}", chat(&view, cx), notice(&view, cx));
    assert!(last(&view, cx).contains("Copied Owls to ALP."), "{}", last(&view, cx));
    press_button("undo", cx);
    assert_eq!(held(&library, &there), [true, false]);
    // Move; with the rest of the answer around it.
    ask(&view, "add 1 Bear; move it to ALP; create a deck named Night with 4 Owl, 56 Island", cx);
    assert!(asked(&view, cx).is_some());
    assert_eq!(library.deck("Both/Owls").unwrap().main.len(), 2, "what comes before it is made");
    assert!(library.deck("Both/Night").is_err(), "what comes after waits");
    click(cx, "leaving-move".to_owned());
    settle(cx);
    assert_eq!(held(&library, &there), [false, true]);
    assert!(library.deck("Both/Night").is_ok());
    assert!(last(&view, cx).contains("Moved Owls to ALP."), "{}", last(&view, cx));
    press_button("undo", cx);
    assert_eq!(held(&library, &["Both/Owls", "ALP/Owls", "Both/Night"]), [true, false, false]);
    assert_eq!(library.deck("Both/Owls").unwrap().main, ["4 BET:owl"]);
    assert!(asked(&view, cx).is_none(), "the person's own click asks nothing");
    press_button("redo", cx);
    assert_eq!(held(&library, &["Both/Owls", "ALP/Owls", "Both/Night"]), [false, true, true]);
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Several moves in one answer ask one after another, and keys typed in the
/// chat meanwhile stay there.
#[gpui_kit::test]
fn each_move_is_asked_about_and_what_is_typed_stays(cx: &mut TestAppContext) {
    let (dir, library) = two();
    let (view, cx) = opened(&library, "Both/Owls", cx);
    sign_in(cx);
    share(&view, "Both", dir.path(), cx);
    let composer = view.read_with(cx, |this, cx| this.agent.read(cx).composer_for_tests());
    composer.update_in(cx, |input, window, cx| {
        input.set_value("And then", window, cx);
        input.focus(window, cx);
    });
    ask(&view, "move it to ALP; move Tired to ALP", cx);
    assert!(asked(&view, cx).unwrap()[1].contains("move Owls"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(asked(&view, cx).is_some(), "the keys are the composer's");
    click(cx, "leaving-move".to_owned());
    settle(cx);
    assert!(asked(&view, cx).unwrap()[1].contains("move Tired"));
    assert!(!last(&view, cx).contains("Moved Owls"), "not done before all of it is: {}", last(&view, cx));
    click(cx, "leaving-cancel".to_owned());
    settle(cx);
    assert_eq!(held(&library, &["ALP/Owls", "ALP/Tired", "Both/Old/Tired"]), [true, false, true]);
    let said = last(&view, cx);
    assert!(said.contains("Moved Owls to ALP.") && said.contains("Tired stays in Old in Both."), "{said}");
    press_button("undo", cx);
    assert_eq!(held(&library, &["Both/Owls", "ALP/Owls"]), [true, false]);
}

/// Reopened before the question was answered: the answer says it wasn't
/// made, and nothing was.
#[gpui_kit::test]
fn closed_before_the_answer_nothing_moved(cx: &mut TestAppContext) {
    let (dir, library) = two();
    let (view, cx) = opened(&library, "Both/Owls", cx);
    sign_in(cx);
    share(&view, "Both", dir.path(), cx);
    ask(&view, "move it to ALP", cx);
    assert!(asked(&view, cx).is_some());
    let chats = crate::agent::threads::list(&view.read_with(cx, |this, cx| this.root(cx)));
    let kept = crate::agent::threads::load(&view.read_with(cx, |this, cx| this.root(cx)), &chats[0].id).unwrap();
    let answer = kept.messages.last().unwrap();
    assert_eq!(answer.review[0].status, crate::agent::review::ReviewStatus::Pending);
    assert!(answer.applied.is_empty() && library.deck("Both/Owls").is_ok());
}

/// Folders made, renamed and removed, and a collection renamed: the open
/// tab follows, and Undo and Redo take it there and back.
#[gpui_kit::test]
fn folders_and_a_collections_name_change_under_an_open_deck(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let before = keys(&library);
    let (view, cx) = opened(&library, "ALP/Aggro/Rush", cx);
    ask(&view, "döp om mappen Aggro till Fast; rename the collection to Mine; make a folder Later; add 1 Bolt", cx);
    assert_eq!(active(&view, cx), "Mine/decks/Fast/Rush.toml", "{}", last(&view, cx));
    assert_eq!(library.deck("Mine/Fast/Rush").unwrap().main.len(), 2);
    assert!(library.folder_path("Mine/Later").unwrap().is_dir());
    press_button("undo", cx);
    assert_eq!(keys(&library), before, "{}", notice(&view, cx));
    assert_eq!(active(&view, cx), "ALP/decks/Aggro/Rush.toml");
    assert_eq!(library.deck("ALP/Aggro/Rush").unwrap().main.len(), 1);
    assert!(!library.folder_path("ALP/Later").unwrap().exists());
    press_button("redo", cx);
    assert_eq!(active(&view, cx), "Mine/decks/Fast/Rush.toml");
    assert!(library.folder_path("Mine/Later").unwrap().is_dir());
    // Removed while empty; with a deck in it, it stays and that is said.
    ask(&view, "ta bort mappen Later", cx);
    assert!(!library.folder_path("Mine/Later").unwrap().exists());
    ask(&view, "remove the folder Fast", cx);
    assert!(chat(&view, cx).contains("the folder Fast has 1 deck, so it stays"), "{}", last(&view, cx));
    assert!(library.deck("Mine/Fast/Rush").is_ok());
}

/// Shared, the new name is everyone's: in its file, as the app's own
/// Rename Collection has it.
#[gpui_kit::test]
fn a_shared_collection_is_renamed_for_everyone(cx: &mut TestAppContext) {
    let (dir, library) = two();
    let (view, cx) = opened(&library, "Both/Owls", cx);
    sign_in(cx);
    share(&view, "Both", dir.path(), cx);
    ask(&view, "rename the collection to Ours", cx);
    assert_eq!(library.collection("Ours").unwrap().written_name(), "Ours", "{}", last(&view, cx));
    assert!(library.is_shared("Ours") && library.deck("Ours/Owls").is_ok());
    assert!(asked(&view, cx).is_none(), "nobody loses anything");
    press_button("undo", cx);
    assert!(library.is_shared("Both") && library.deck("Both/Owls").is_ok(), "{}", notice(&view, cx));
}

/// The button's lands in the open deck, one Undo with the answer's other
/// changes, and the deck's own ⌘Z never brings back a deck from before it.
#[gpui_kit::test]
fn suggested_lands_are_what_the_button_gives(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    let (view, cx) = opened(&library, "ALP/Burn", cx);
    let deck = preview(&view, "ALP/Burn", cx);
    let before = library.deck("ALP/Burn").unwrap();
    deck.update(cx, |deck, cx| {
        deck.suggest_lands(cx).unwrap();
        deck.save_now(cx);
    });
    let by_hand = library.deck("ALP/Burn").unwrap();
    assert_eq!(by_hand.main_count(), 60);
    deck.update(cx, |deck, cx| {
        deck.step_back(false, cx);
        deck.save_now(cx);
    });
    assert_eq!(library.deck("ALP/Burn").unwrap().basics, before.basics);
    ask(&view, "föreslå länder", cx);
    assert_eq!(library.deck("ALP/Burn").unwrap().basics, by_hand.basics);
    press_button("undo", cx);
    assert_eq!(library.deck("ALP/Burn").unwrap().basics, before.basics);
    press_button("redo", cx);
    assert_eq!(library.deck("ALP/Burn").unwrap().basics, by_hand.basics);
    // To the total asked for, which the check doesn't call too small.
    ask(&view, "suggest lands to 40 cards", cx);
    cx.executor().advance_clock(std::time::Duration::from_secs(5));
    settle(cx);
    assert_eq!(library.deck("ALP/Burn").unwrap().main_count(), 40, "{}", last(&view, cx));
    assert!(!chat(&view, cx).contains("asking the agent to fix"), "{}", chat(&view, cx));
    // A deck that isn't open, with a change before it.
    ask(&view, "suggest lands for Owls to 40 cards", cx);
    assert_eq!(library.deck("Both/Owls").unwrap().main_count(), 40);
}

/// Found by its name, asked about when two fit, shown once it is back; Undo
/// puts it in the archive again.
#[gpui_kit::test]
fn a_deleted_deck_comes_back_when_asked_for(cx: &mut TestAppContext) {
    let (_dir, library) = two();
    library.new_deck("Both", "Burn").unwrap();
    library.delete_deck("Both/Burn").unwrap();
    library.delete_deck("ALP/Burn").unwrap();
    library.delete_deck("Both/Owls").unwrap();
    let (view, cx) = opened(&library, "ALP/Aggro/Rush", cx);
    ask(&view, "återställ Owls", cx);
    assert_eq!(active(&view, cx), "Both/decks/Owls.toml");
    assert!(last(&view, cx).contains("Restored Owls to Both."), "{}", last(&view, cx));
    press_button("undo", cx);
    assert!(library.deck("Both/Owls").is_err() && library.deleted_decks().len() == 3);
    press_button("redo", cx);
    assert!(library.deck("Both/Owls").is_ok() && library.deleted_decks().len() == 2);
    ask(&view, "restore the deck Burn", cx);
    let said = chat(&view, cx);
    assert!(said.contains("The archive has 2 decks called Burn. Which one?"), "{said}");
    assert!(said.contains("from ALP, archived ") && !said.contains("deleted"), "{said}");
    assert_eq!(library.deleted_decks().len(), 2, "nothing before it is said which");
    // Answered as a person does; then the other by its place in the list.
    ask(&view, "den från Both", cx);
    assert!(library.deck("Both/Burn").is_ok() && library.deck("ALP/Burn").is_err(), "{}", last(&view, cx));
    press_button("undo", cx);
    ask(&view, "restore the deck Burn", cx);
    let first = chat(&view, cx).rsplit("Which one?").next().unwrap().contains("1. from Both");
    ask(&view, if first { "the first" } else { "the second one" }, cx);
    assert!(library.deck("Both/Burn").is_ok() && library.deck("ALP/Burn").is_err(), "{}", last(&view, cx));
    press_button("undo", cx);
    ask(&view, "restore Burn from ALP; move Rush to Both", cx);
    assert!(library.deck("ALP/Burn").is_ok() && library.deck("Both/Rush").is_ok(), "{}", last(&view, cx));
    press_button("undo", cx);
    assert!(library.deck("ALP/Burn").is_err() && library.deck("ALP/Aggro/Rush").is_ok());
}
