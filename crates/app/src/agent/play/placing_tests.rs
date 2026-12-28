//! `place_cards`: what an answer may ask, what the request tells of the
//! columns, and the stub's words in English and Swedish.
use card::decks::{Slot, Sort, basic_name};
use card::play::Library;
use serde_json::{Value, json};

use super::super::tests::{BURN, answer, context, edits, library, written};
use super::super::*;
use super::request;
use crate::agent::prompt;

/// The main deck of Burn: rows by " / ", columns by " | ".
fn main(library: &Library) -> String {
    let play = context(library, Some(BURN)).play.unwrap();
    let rows = library.deck(BURN).unwrap().rows_shown(Part::Main, None, &play.pool.cards);
    let pile = |pile: &[Slot]| match &pile[0] {
        Slot::Card(key) => format!("{} {key}", pile.len()),
        Slot::Basic(index) => format!("{} {}", pile.len(), basic_name(*index)),
    };
    let column = |col: &Vec<Slot>| col.chunk_by(|a, b| a == b).map(pile).collect::<Vec<_>>().join(", ");
    let row = |row: &Vec<Vec<Slot>>| row.iter().map(column).collect::<Vec<_>>().join(" | ");
    rows.iter().map(row).collect::<Vec<_>>().join(" / ")
}

#[test]
fn an_answer_puts_cards_in_columns_and_rows() {
    let (_dir, library) = library();
    let mountains = [vec!["8 Mountain"; 6], vec!["4 Mountain"]].concat().join(" | ");
    assert_eq!(main(&library), format!("4 ALP:bolt | 4 ALP:bear | {mountains}"));
    let actions = r#"{"type": "place_cards", "places": [{"column": 5, "cards": ["2 Runeclaw Bear"]},
        {"row": 2, "cards": ["Mountain"]}]},
        {"type": "place_cards", "column": "4", "cards": "2 ALP:bear"},
        {"type": "add_cards", "cards": ["1 BET:owl"]}"#;
    let reply = answer(&library, actions);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let edit = edits(&reply)[0];
    assert!(edit.refused.is_empty(), "{:?}", edit.refused);
    let lines: Vec<String> = (edit.changes.iter())
        .map(|c| format!("{}: {}", c.field, c.after.as_deref().unwrap_or_default()))
        .filter(|line| line.contains("olumn") || line.contains(" sort: "))
        .collect();
    assert_eq!(
        lines,
        [
            "Main Deck sort: Custom",
            "Main Deck: row 1, column 5: 2 Runeclaw Bear",
            "Main Deck: row 2, column 1: Mountain",
            "Main Deck: row 1, column 4: 2 Runeclaw Bear",
        ]
    );
    assert!(
        edit.changes
            .iter()
            .filter(|change| change.field.contains(": "))
            .any(|change| { super::is_spot(change.field.split_once(": ").unwrap().1) })
    );
    assert!(super::is_spot("column 5") && !super::is_spot("Night Owl") && !super::is_spot("column of fire"));
    written(&library, actions);
    // The owl, which wasn't placed, where a new card goes.
    let now = main(&library);
    assert!(now.starts_with("4 ALP:bolt |  |  | 2 ALP:bear | 2 ALP:bear"), "{now}");
    assert!(now.contains("/ 52 Mountain") && now.contains("1 BET:owl"), "asked for one column, one it is: {now}");
}

#[test]
fn what_cant_be_placed_is_said_and_the_rest_is() {
    let (_dir, library) = library();
    let reply = answer(
        &library,
        r#"{"type": "place_cards", "column": 3, "cards": ["5 ALP:bolt", "0 ALP:bolt", "BET:owl", "Lightning", "1 ALP:bolt"]},
           {"type": "place_cards", "column": 65, "cards": ["ALP:bear"]},
           {"type": "place_cards", "row": 9, "column": 1, "cards": ["ALP:bear"]}"#,
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(
        reply.text, "Done.\n\nThe Main Deck had 1 row, so what was meant for row 9 is on row 2.",
        "what the player asked and what was done"
    );
    let refused = edits(&reply)[0].refused.join("\n");
    for why in ["has 4 ALP:bolt, not 5", "at least 1", "has no BET:owl", "no card Lightning", "at most 64 columns"] {
        assert!(refused.contains(why), "{why} in\n{refused}");
    }
    for (action, why) in [
        (r#"{"type": "place_cards", "column": 0, "cards": ["ALP:bolt"]}"#, "counted from 1"),
        (r#"{"type": "place_cards", "column": "left", "cards": ["ALP:bolt"]}"#, "isn't a whole number"),
        (r#"{"type": "place_cards", "cards": ["ALP:bolt"]}"#, "no column or row"),
        (r#"{"type": "place_cards", "column": 2}"#, "no cards given"),
        (r#"{"type": "place_cards", "section": "all", "column": 2, "cards": ["ALP:bolt"]}"#, "one section"),
        (r#"{"type": "place_cards", "places": [], "cards": ["ALP:bolt"]}"#, "isn't a list of places"),
    ] {
        let reply = answer(&library, action);
        assert!(reply.actions.is_empty() && reply.errors[0].contains(why), "{action}: {:?}", reply.errors);
    }
    // There already.
    let reply = answer(&library, r#"{"type": "place_cards", "column": 1, "cards": ["ALP:bolt"]}"#);
    assert!(reply.actions.is_empty() && reply.errors.is_empty());
    assert_eq!(reply.text, "Done.\n\nThose cards are in that place in the Main Deck of Burn already.");
}

#[test]
fn a_free_section_is_left_alone_unless_it_is_made_columns_first() {
    let (_dir, library) = library();
    written(&library, r#"{"type": "sort_deck", "sort": "custom", "layout": "free"}"#);
    let before = library.deck(BURN).unwrap();
    let place = r#"{"type": "place_cards", "column": 12, "cards": ["ALP:bolt"]}"#;
    let reply = answer(&library, place);
    assert!(reply.actions.is_empty() && reply.errors.is_empty(), "{reply:?}");
    assert!(
        reply.text.contains("arranged freely, without columns, so its cards stay where they are"),
        "{}",
        reply.text
    );
    let text = prompt::user_prompt(&context(&library, Some(BURN)), &[], "Hello");
    assert!(!text.contains("for place_cards"), "it has none to tell of");
    assert_eq!(library.deck(BURN).unwrap(), before);
    written(&library, &format!(r#"{{"type": "sort_deck", "sort": "custom"}}, {place}"#));
    assert_eq!(library.deck(BURN).unwrap().layout.main.sort, Sort::Custom);
    assert!(main(&library).contains(" |  | 4 ALP:bolt / 8 Mountain"), "{}", main(&library));
}

#[test]
fn a_new_deck_is_arranged_as_it_is_made_and_a_rename_between_places_stays() {
    let (_dir, library) = library();
    written(
        &library,
        r#"{"type": "create_deck", "name": "Skies", "main": ["4 BET:owl", "4 ALP:angel"], "basics": {"island": 52}},
           {"type": "place_cards", "deck": "Skies", "column": 1, "cards": ["Island"]},
           {"type": "rename_deck", "deck": "Skies", "name": "Sky"},
           {"type": "place_cards", "deck": "Sky", "column": 2, "cards": ["Night Owl"]}"#,
    );
    let deck = library.deck("ALP + BET/Sky").unwrap();
    assert_eq!((deck.name.as_str(), deck.layout.main.sort, deck.main_count()), ("Sky", Sort::Custom, 60));
}

#[test]
fn the_request_tells_each_column_by_number() {
    let (_dir, library) = library();
    let text = prompt::user_prompt(&context(&library, Some(BURN)), &[], "Hello");
    let facts =
        "## Its columns, for place_cards\nMain Deck, row 1: 1 (1): ALP:bolt; 2 (2): ALP:bear; 3 (Lands): 8 Mountain; ";
    assert!(text.contains(facts) && text.contains("; 9 (Lands): 4 Mountain\n"), "{text}");
    written(&library, r#"{"type": "place_cards", "column": 11, "cards": ["1 ALP:bolt"]}"#);
    let mut context = context(&library, Some(BURN));
    let text = prompt::user_prompt(&context, &[], "Hello");
    let row = "Main Deck, row 1: 1: 3 ALP:bolt; 2: ALP:bear; 3: 8 Mountain; ";
    assert!(text.contains(row) && text.contains("; 9: 4 Mountain; 10: empty; 11: 1 ALP:bolt\n"), "{text}");
    // Sorted, by the rows it is drawn in.
    let play = context.play.as_mut().unwrap();
    let open = play.open.as_mut().unwrap();
    open.deck.sort_area(Part::Main, Sort::Cost, &play.pool.cards);
    open.across = [Some(2), None, None];
    let text = prompt::user_prompt(&context, &[], "Hello");
    assert!(
        text.contains(
            "row 1: 1 (1): ALP:bolt; 2 (2): ALP:bear\nMain Deck, row 2: 1 (Lands): 8 Mountain; 2 (Lands): 8 Mountain\n"
        ),
        "{text}"
    );
}

#[test]
fn everyday_words_say_where_cards_go() {
    let (_dir, library) = library();
    written(
        &library,
        r#"{"type": "add_cards", "cards": ["1 BET:owl"]}, {"type": "add_cards", "section": "sideboard", "cards": ["2 BET:owl"]}"#,
    );
    let play = context(&library, Some(BURN)).play.unwrap();
    let main = |places: Value| Some(json!({"type": "place_cards", "section": "main", "places": places}));
    let bolts = |row: Value, column: Value| json!({"row": row, "column": column, "cards": ["all ALP:bolt"]});
    let none = Value::Null;
    for message in [
        "put Bolt in column 3",
        "Put the Bolts in the third column.",
        "can you move all Bolts to column 3?",
        "lägg Bolt i kolumn 3",
        "Lägg alla Bolt i tredje kolumnen",
        "kan du flytta Bolt till den 3:e kolumnen?",
        "bolt in 3rd column",
    ] {
        assert_eq!(request(&play, message), main(json!([bolts(none.clone(), json!(3))])), "{message}");
    }
    let lands = json!([{"row": 2, "column": none, "cards": ["all Mountain"]}]);
    for message in
        ["lands on the second row", "put the lands on row 2", "länderna på andra raden", "Ställ länderna på rad 2"]
    {
        assert_eq!(request(&play, message), main(lands.clone()), "{message}");
    }
    let creatures = ["all BET:owl", "all ALP:bear"];
    let sides = json!([{"row": none, "column": 1, "cards": creatures}, bolts(none.clone(), json!(2))]);
    for message in [
        "creatures left, spells right",
        "put creatures to the left and spells to the right",
        "varelser till vänster, trollformler till höger",
        "lägg varelserna till vänster och besvärjelserna till höger",
    ] {
        assert_eq!(request(&play, message), main(sides.clone()), "{message}");
    }
    // Several of each, a number, a row and a column.
    assert_eq!(
        request(&play, "put 2 Bolts, Night Owl in column 2 on row 2, lands in column 5"),
        main(json!([
            {"row": 2, "column": 2, "cards": ["2 ALP:bolt", "all BET:owl"]},
            {"row": none, "column": 5, "cards": ["all Mountain"]}
        ]))
    );
    assert_eq!(
        request(&play, "put Night Owl in column 4 of the sideboard"),
        Some(
            json!({"type": "place_cards", "section": "sideboard", "places": [{"row": none, "column": 4, "cards": ["all BET:owl"]}]})
        )
    );
    // A card it hasn't is asked for as said, for the app to say so.
    assert_eq!(request(&play, "put Wyrm in column 3").unwrap()["places"][0]["cards"][0], "all Wyrm");
    for other in [
        "What is in column 3?",
        "move 2 Bolt to the sideboard",
        "is the second row too full?",
        "sort by columns",
        "add 2 Bolt",
        "which cards are left?",
        "are the lands right?",
        "",
    ] {
        assert_eq!(request(&play, other), None, "{other}");
    }
}
