//! Any deck read, several compared and all of them listed.
use card::decks::DeckFile;
use serde_json::{Value, json};

use super::super::tests::{BURN, context, library};
use crate::agent::prompt;
use crate::agent::tools::calls::{Scope, call_in};

/// [`library`] with a second collection of Gamma, its deck Wurms in a
/// folder, and a deck Birds beside Burn.
fn two() -> (tempfile::TempDir, card::play::Library) {
    let (dir, library) = library();
    library.new_collection(&["GAM".into()], Some("Big")).unwrap();
    let mut deck = DeckFile::named("Wurms");
    deck.main = vec!["4 GAM:wyrm".into()];
    deck.basics.forest = 20;
    deck.notes = "Ramp, then stomp.".into();
    let new = card::play::PlayChange::NewDeck {
        folder: "Big".into(),
        dir: "Fat".into(),
        name: "Wurms".into(),
        text: deck.to_toml(),
    };
    library.apply(&[new]).unwrap();
    library.commit(None).unwrap();
    let mut deck = DeckFile::named("Birds");
    deck.main = vec!["4 BET:owl".into(), "2 ALP:bolt".into()];
    deck.sideboard = vec!["1 ALP:bear".into()];
    library.new_deck_from("ALP + BET", "Birds", &deck).unwrap();
    (dir, library)
}

fn ask(library: &card::play::Library, args: Value) -> anyhow::Result<String> {
    let scope = Scope::Collection { library: library.root().into(), folder: Some("ALP + BET".into()) };
    call_in(&scope, "read_decks", &args)
}

#[test]
fn a_deck_of_another_collection_is_read_whole_without_being_open() {
    let (_dir, library) = two();
    for name in ["Wurms", "fat/wurms", "Big/Fat/Wurms"] {
        let text = ask(&library, json!({"decks": [name]})).unwrap();
        assert!(text.starts_with("# The deck: Wurms (collection Big, key Big/Fat/Wurms)"), "{text}");
        // Its cards' text, from its own collection's sets, and its facts.
        assert!(text.contains("4 GAM:wyrm | Old Wyrm {6}{G} · Creature — Wurm"), "{text}");
        assert!(text.contains("24 cards: 20 lands, 4 creatures, 0 other spells"), "{text}");
        assert!(text.contains("Ramp, then stomp.") && text.contains("has 24 cards"), "{text}");
    }
    let err = ask(&library, json!({"decks": ["Elves"]})).unwrap_err().to_string();
    assert!(err.contains("there is no deck Elves (there are:") && err.contains("Fat/Wurms"), "{err}");
    assert_eq!(library.pending().unwrap(), Vec::<String>::new(), "only read");
}

#[test]
fn several_decks_are_compared_by_the_apps_own_counts() {
    let (_dir, library) = two();
    let args = json!({"decks": ["Burn", "Birds", "Wurms", "Burn", "Nope"]});
    let text = ask(&library, args).unwrap();
    // The numbers side by side come first, then what is shared, then the rest.
    for row in [
        "| | Burn | Birds | Wurms |",
        "| Cards | 60 | 6 | 24 |",
        "| Lands | 52 | 0 | 20 |",
        "| Average mana value | 1.50 | 1.67 | 7.00 |",
        "| Mana value 1 | 4 | 2 | 0 |",
        "| Mana value 6+ | 0 | 0 | 4 |",
        "| Red | 4 | 2 | 0 |",
        "| Creatures | 4 | 4 | 4 |",
        "| Other spells | 4 | 2 | 0 |",
        "| Sideboard | 0 | 1 | 0 |",
    ] {
        assert!(text.contains(row), "{row}: {text}");
    }
    assert!(!text.contains("| Mana value 0 |") && !text.contains("| White |"), "none has any: {text}");
    // Copies in main deck and sideboard together, in the decks' order.
    assert!(
        text.contains(
            "**In more than one** (Burn / Birds / Wurms): ALP:bear Runeclaw Bear (4 / 1 / 0), ALP:bolt Bolt (4 / 2 / 0)"
        ),
        "{text}"
    );
    assert!(
        text.contains("**Only in Wurms:** 4 GAM:wyrm Old Wyrm") && text.contains("**Only in Burn:** nothing."),
        "{text}"
    );
    assert_eq!(text.matches("\n# Burn ").count(), 1, "named twice, read once: {text}");
    assert!(text.find("| Cards |") < text.find("**In more") && text.find("**Only in Wurms") < text.find("\n# Burn"));
    assert!(text.contains("Not read: there is no deck Nope"), "{text}");
    let nine: Vec<String> = (0..9).map(|n| n.to_string()).collect();
    assert!(ask(&library, json!({"decks": nine})).unwrap_err().to_string().contains("at most 8"));
}

#[test]
fn every_deck_is_a_line_with_its_checks() {
    let (_dir, library) = two();
    library
        .apply(&[card::play::PlayChange::EditDeck {
            key: BURN.into(),
            rename: None,
            ops: vec![card::play::DeckOp::Flag { note: Some("Slow?".into()) }],
        }])
        .unwrap();
    let text = ask(&library, json!({})).unwrap();
    assert!(text.starts_with("3 decks"), "{text}");
    assert!(text.contains("| Burn in ALP + BET | 60 | 0 | 52 | 4 red, 4 green | FLAGGED for review; "), "{text}");
    assert!(text.contains("| Fat/Wurms in Big | 24 |") && text.contains("has 24 cards"), "{text}");
    let one = ask(&library, json!({"collection": "big"})).unwrap();
    assert!(one.starts_with("1 deck\n") && !one.contains("Burn"), "{one}");
    assert!(ask(&library, json!({"collection": "Nope"})).is_err());
}

/// Without the tools the request has the decks its message names; with them
/// it is only told how to read them.
#[test]
fn a_named_deck_comes_along_only_without_the_tools() {
    let (_dir, library) = two();
    let mut context = context(&library, Some(BURN));
    let request = |context: &crate::agent::AgentContext, message: &str| prompt::user_prompt(context, &[], message);
    assert!(!request(&context, "Is Wurms better than Burn?").contains("# A deck the message names"));
    context.play.as_mut().unwrap().no_tools = true;
    let text = request(&context, "Is Wurms better than Burn?");
    assert!(
        text.contains("# A deck the message names: Wurms (collection Big") && text.contains("4 GAM:wyrm"),
        "{text}"
    );
    assert_eq!(text.matches("# A deck the message names").count(), 1, "Burn is open: {text}");
    assert!(!request(&context, "Is this any good?").contains("# A deck the message names"));
}

/// The stub's words for the same questions, in English and Swedish.
#[test]
fn the_stub_answers_questions_about_decks() {
    let (_dir, library) = two();
    let context = context(&library, Some(BURN));
    let play = context.play.as_deref().unwrap();
    let ask = |message: &str| match crate::agent::play::asking::answer(play, message) {
        Some(answer) => answer.unwrap(),
        None => panic!("{message}"),
    };
    assert!(ask("show Wurms").contains("**Fat/Wurms in Big**"));
    assert!(ask("jämför den med Birds").contains("| | Burn | Birds |"));
    assert!(ask("vilka lekar behöver ses över?").starts_with("3 decks"));
    let odds = ask("odds of two lands and a two-drop by turn 2 on the draw");
    assert!(
        odds.starts_with("**By turn 2: ") && odds.contains("% on the draw**") && !odds.contains("on the play"),
        "{odds}"
    );
    let what = "For at least 2 lands (the deck has 52) and at least 1 two-drop (the deck has 4) in Burn";
    assert!(odds.contains(what) && odds.contains("- Opening hand: ") && odds.contains("- By turn 1: "), "{odds}");
    let swedish = ask("chansen för två länder på tur två");
    assert!(swedish.starts_with("**By turn 2: ") && swedish.contains("% on the play, "), "{swedish}");
    assert!(
        ask("odds of 2 Bolt").contains("**In the opening hand: ")
            && ask("odds of 2 Bolt").contains("at least 2 Bolt (the deck has 4)")
    );
    assert!(ask("visa tre starthänder").contains("3 opening hands"));
    for other in ["show me the sideboard", "add 2 Bolt", "draw a picture", "move it to Big"] {
        assert!(crate::agent::play::asking::answer(play, other).is_none(), "{other}");
    }
}

/// What the built-in helper shows a person has no key, file or reading text of
/// the model's, and a comparison starts with the numbers.
#[test]
fn a_person_reads_names_and_the_differences_first() {
    let (_dir, library) = two();
    library
        .apply(&[card::play::PlayChange::EditDeck {
            key: BURN.into(),
            rename: None,
            ops: vec![card::play::DeckOp::Flag { note: Some("Slow?".into()) }],
        }])
        .unwrap();
    library.commit(None).unwrap();
    let context = context(&library, Some(BURN));
    let play = context.play.as_deref().unwrap();
    for message in [
        "compare Burn with Wurms",
        "compare Burn with Birds",
        "show Wurms",
        "which decks need work?",
        "odds of a two-drop by turn 3",
        "draw 2 hands",
        "what could replace Bolt",
        "show the comments",
        "which decks have comments",
        "what changed here",
        "what changed in the collection",
    ] {
        let text = crate::agent::play::asking::answer(play, message).expect(message).expect(message);
        crate::agent::tools::tests::assert_for_a_person(&text);
    }
    let text = crate::agent::play::asking::answer(play, "compare Burn with Birds").unwrap().unwrap();
    assert!(text.starts_with("| | Burn | Birds |\n|---|---|---|\n| Cards | 60 | 6 |\n| Lands | 52 | 0 |\n"), "{text}");
    assert!(text.contains("**In both** (Burn / Birds): Bolt (4 / 2), Runeclaw Bear (4 / 1)"), "{text}");
    assert!(text.contains("**Only in Birds:** 4 Night Owl"), "{text}");
    // Three or more: a short line each, no table wider than the chat.
    let text = crate::agent::play::asking::answer(play, "compare Burn, Birds and Wurms").unwrap().unwrap();
    assert!(!text.contains('|'), "{text}");
    let line = "- **Burn:** 60 cards, 52 lands, average mana value 1.50 (4 at 1, 4 at 2), 4 red, 4 green, 4 creatures, 4 other spells";
    assert!(text.starts_with(line), "{text}");
    // A yes to nothing.
    let reply = crate::agent::play::stub::reply(&context, play, "yes");
    assert_eq!(reply.text, "Nothing is waiting for an answer.");
    let seen = crate::agent::play::stub::reply(&context, play, "hello there").text;
    crate::agent::tools::tests::assert_for_a_person(&seen);
}
