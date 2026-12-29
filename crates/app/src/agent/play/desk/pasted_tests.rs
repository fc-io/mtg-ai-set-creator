//! A list pasted in the chat as a deck.
use card::decks::{Part, Slot};

use super::*;
use crate::agent::AgentReply;
use crate::agent::actions::parse_reply;
use crate::agent::apply_files::apply;
use crate::agent::play::tests::{BURN, context, library};

const LIST: &str = "Make a deck of this list:\n\n4 Bolt (ALP) 1\n3 Runeclaw Bear\n1 Old Wyrm\n2 Dragon Lord\n20 \
                    Mountain\n\nSideboard\n2 Night Owl\n\nThanks!";

fn answer(library: &card::play::Library, message: &str, action: Value) -> AgentReply {
    let mut context = context(library, Some(BURN));
    context.play.as_mut().unwrap().message = message.to_owned();
    parse_reply(&context, &format!("Done.\n```actions\n{}\n```", serde_json::json!({ "actions": [action] })))
}

#[test]
fn the_list_is_read_from_the_message_and_what_is_missing_kept_by_name() {
    let (_dir, library) = library();
    let reply = answer(&library, LIST, serde_json::json!({"type": "deck_from_list", "name": "Pasted"}));
    assert_eq!(reply.errors, Vec::<String>::new());
    assert!(reply.text.contains("Pasted: 32 cards of the list."), "{}", reply.text);
    assert!(
        reply
            .text
            .contains("ALP + BET doesn't have these, so they are kept by name: Old Wyrm (it is in Gamma), Dragon Lord"),
        "{}",
        reply.text
    );
    let out = apply(library.root(), reply.actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let deck = library.deck("ALP + BET/Pasted").unwrap();
    assert_eq!((deck.main_count(), deck.sideboard_count(), deck.basics.mountain), (30, 2, 20));
    // Its lands in piles, sorted as a new deck is.
    let shown = deck.shown_layout(&context(&library, None).play.unwrap().pool.cards).main;
    let mountains = shown.columns.iter().map(|column| column.iter().filter(|s| **s == Slot::Basic(3)).count());
    assert_eq!(mountains.filter(|&n| n > 0).collect::<Vec<_>>(), [8, 8, 4]);
    let keys: Vec<(u32, String)> = deck.lines(Part::Main).0.iter().map(|line| (line.count, line.key())).collect();
    assert!(keys.contains(&(4, "ALP:bolt".into())) && keys.contains(&(3, "ALP:bear".into())), "{keys:?}");
    assert_eq!(deck.name_only().len(), 2, "{keys:?}");
}

#[test]
fn a_lists_basic_lands_are_the_formats_own_where_a_set_has_them() {
    let (dir, library) = library();
    let land = "name = 'Mountain'\ntype_line = 'Basic Land — Mountain'\n";
    std::fs::write(dir.path().join("Beta/card/mountain.toml"), land).unwrap();
    let list = "40 Mountain\n20 Island\n\nSideboard\n2 Mountain";
    let reply = answer(&library, list, serde_json::json!({"type": "deck_from_list", "name": "Pasted"}));
    assert_eq!(reply.errors, Vec::<String>::new());
    apply(library.root(), reply.actions);
    let deck = library.deck("ALP + BET/Pasted").unwrap();
    assert_eq!((deck.main, deck.sideboard), (vec!["40 BET:mountain".to_owned()], vec!["2 BET:mountain".to_owned()]));
    assert_eq!((deck.basics.island, deck.basics.total()), (20, 20), "no set has an Island");
}

#[test]
fn a_name_of_several_cards_waits_for_which_and_takes_the_choice() {
    let (_dir, library) = library();
    let list = "4 Bolt\n56 Mountain";
    let reply = answer(&library, list, serde_json::json!({"type": "deck_from_list"}));
    assert!(
        reply.text.contains(
            "Several cards have these names, so they are kept by name until you say which: Bolt (in Alpha and Beta)."
        ),
        "{}",
        reply.text
    );
    let action =
        serde_json::json!({"type": "deck_from_list", "name": "B", "list": list, "choices": {"bolt": "BET:bolt"}});
    let reply = answer(&library, "", action);
    assert!(!reply.text.contains("Several cards"), "{}", reply.text);
    apply(library.root(), reply.actions);
    assert_eq!(library.deck("ALP + BET/B").unwrap().main, ["4 BET:bolt"]);
}

/// The size and the cards by name are the player's list, no mistakes to
/// repair.
#[test]
fn the_check_leaves_a_list_as_it_is() {
    let (_dir, library) = library();
    let reply = answer(&library, LIST, serde_json::json!({"type": "deck_from_list"}));
    let (_, review) = crate::agent::review::split(reply.actions.clone(), library.root(), |_| String::new());
    apply(library.root(), reply.actions);
    let text = std::fs::read_to_string(library.root().join(&review[0].file)).unwrap();
    let problems = crate::agent::play::check::problems(library.root(), &review[0].file, &text, None);
    assert!(problems.iter().any(|problem| problem.id == "only-a-name"), "{problems:?}");
    let found = crate::agent::check::FileProblems {
        file: review[0].file.clone(),
        name: None,
        problems,
        user_written: Vec::new(),
    };
    assert!(crate::agent::play::check::sized(vec![found], &review).is_empty());
}

#[test]
fn a_message_without_a_list_has_none() {
    assert_eq!(list_in("Make a deck of 60 cards, please"), None);
    assert_eq!(list_in("Is Burn any good? 4 of my friends say no"), None);
    assert_eq!(list_in(LIST).unwrap().lines().count(), 8);
    assert_eq!(list_in("Deck\n4x Shock\n\nSB: 2 Owl").unwrap(), "Deck\n4x Shock\n\nSB: 2 Owl");
    let (_dir, library) = library();
    let reply = answer(&library, "Make a deck of it", serde_json::json!({"type": "deck_from_list"}));
    assert!(reply.errors[0].contains("has no deck list"), "{:?}", reply.errors);
    assert_eq!(request(LIST).unwrap()["name"], Value::Null);
    assert_eq!(request("Gör en lek som heter Eld av den här listan:\n4 Bolt").unwrap()["name"], "Eld");
    assert!(request("Make a deck of this list").is_none());
}
