//! The odds of a draw and sample hands, asked for as a model does.
use serde_json::json;

use super::*;
use crate::agent::tools::calls::{Scope, call_in};

/// Burn: 4 Bolt (red, mana value 1), 4 Runeclaw Bear (green, 2), 52
/// Mountain.
fn ask(tool: &str, args: Value) -> anyhow::Result<String> {
    let (_dir, library) = crate::agent::play::tests::library();
    call_in(&Scope::Collection { library: library.root().into(), folder: None }, tool, &args)
}

#[test]
fn odds_are_given_on_the_play_and_on_the_draw() {
    let text = ask("draw_odds", json!({"deck": "Burn", "want": [{"cards": ["Bolt"]}], "by_turn": 2})).unwrap();
    // 1 − C(56, n) / C(60, n) for 7, 8 and 9 cards.
    assert!(text.contains("The chance of 1 or more: Bolt (4 in the deck)"), "{text}");
    assert!(text.contains("- in the opening hand of 7: 39.9%"), "{text}");
    assert!(text.contains("- by turn 1: on the play (7 cards) 39.9%, on the draw (8 cards) 44.5%"), "{text}");
    assert!(text.contains("- by turn 2: on the play (8 cards) 44.5%, on the draw (9 cards) 48.8%"), "{text}");
    let play = json!({"deck": "Burn", "want": {"cards": ["ALP:bolt"]}, "by_turn": "2", "on_the_draw": false});
    let text = ask("draw_odds", play).unwrap();
    assert!(text.contains("by turn 2: on the play (8 cards) 44.5%") && !text.contains("on the draw"), "{text}");
}

#[test]
fn wants_are_met_together_and_a_drop_is_never_a_land() {
    let both = json!({"deck": "Burn", "by_turn": 2,
        "want": [{"type": "land", "at_least": 2}, {"mana_value": 2, "at_least": 1}]});
    let text = ask("draw_odds", both).unwrap();
    assert!(
        text.contains("2 or more: type land (52 in the deck), and 1 or more: mana value 2 (4 in the deck)"),
        "{text}"
    );
    let none = ask("draw_odds", json!({"deck": "Burn", "want": [{"mana_value": 0}]})).unwrap();
    assert!(none.contains("(0 in the deck)") && none.contains("opening hand of 7: 0%"), "{none}");
    let few = ask("draw_odds", json!({"deck": "Burn", "want": [{"type": "land", "at_most": 7}]})).unwrap();
    assert!(few.contains("0 to 7: type land") && few.contains("7: 100%"), "{few}");
    let mountains = ask("draw_odds", json!({"deck": "Burn", "want": [{"cards": ["mountain"]}]})).unwrap();
    assert!(mountains.contains("(52 in the deck)"), "{mountains}");
}

#[test]
fn what_cant_be_counted_is_said() {
    let err = |args: Value| ask("draw_odds", args).unwrap_err().to_string();
    assert!(err(json!({"want": []})).contains("Give a deck"));
    assert!(err(json!({"deck": "Burn"})).contains("Give what is wanted"));
    assert!(err(json!({"deck": "Burn", "want": [{"cards": ["Owl"]}]})).contains("has no Owl"));
    assert!(err(json!({"deck": "Burn", "want": [{"at_least": 3, "at_most": 1}]})).contains("less than"));
    assert!(err(json!({"deck": "Burn", "want": [{"type": "land"}], "by_turn": 99})).contains("at most 30"));
    assert_eq!([percent(0.0), percent(1.0)], ["0%", "100%"]);
    assert_eq!([percent(0.0001), percent(0.99999)], ["less than 0.1%", "more than 99.9%"]);
}

#[test]
fn hands_are_seven_of_the_decks_cards_with_their_lands_counted() {
    let text = ask("sample_hands", json!({"deck": "Burn", "hands": 10})).unwrap();
    let hands: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(hands.len(), 10, "{text}");
    for hand in hands {
        let (cards, lands) = hand.split_once(". ").unwrap().1.rsplit_once(" (").unwrap();
        let count = |part: &str| part.split(' ').next().unwrap().parse::<usize>().unwrap_or(1);
        assert_eq!(cards.split(", ").map(count).sum::<usize>(), 7, "{hand}");
        let mountains = cards.split(", ").find(|part| part.ends_with("Mountain")).map_or(0, count);
        assert_eq!(lands.split(' ').next().unwrap().parse::<usize>().unwrap(), mountains, "{hand}");
    }
}

/// A topic is found by its name or an action of it, and holds what the
/// instructions leave out.
#[test]
fn how_to_gives_the_topics_the_instructions_name() {
    let text = ask("how_to", json!({"topics": ["organize", "place_cards", "move_deck"]})).unwrap();
    assert!(
        text.contains("\"to_collection\"") && text.contains("\"places\"") && text.matches("# organize").count() == 1
    );
    assert!(ask("how_to", json!({"topics": ["cooking"]})).unwrap_err().to_string().contains("places, organize"));
    let short = crate::agent::play::system_prompt(true);
    for topic in crate::agent::play::guide::TOPICS {
        assert!(short.contains(&format!("- {}: {}", topic.name, topic.about)), "{}", topic.name);
        assert!(!short.contains(topic.text), "{}", topic.name);
        assert!(crate::agent::play::system_prompt(false).contains(topic.text), "{}", topic.name);
    }
}
