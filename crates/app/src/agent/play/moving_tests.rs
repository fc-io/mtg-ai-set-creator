//! Moves and copies read from an answer, and the stub's words for them.
use card::play::{Library, PlayChange};
use serde_json::{Value, json};

use super::super::tests::{BURN, answer, context, edits, library, written};
use super::super::*;
use super::request;
use crate::agent::{AgentAction, prompt};

/// Burn's collection with a deck Rush in Aggro and one more, Big.
fn two() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_deck_in("ALP + BET", "Aggro", "Rush").unwrap();
    library.new_collection(&["GAM".into(), "ALP".into()], Some("Big")).unwrap();
    (dir, library)
}

fn keys(library: &Library) -> Vec<String> {
    library.all_deck_keys().into_iter().map(|(_, key)| key).collect()
}

#[test]
fn an_answer_moves_and_copies_decks_and_folders() {
    let (_dir, library) = two();
    let actions = r#"{"type": "move_deck", "to_collection": "big", "to_folder": "Red/Hot"},
        {"type": "add_cards", "deck": "Burn", "cards": ["1 GAM:wyrm"]},
        {"type": "copy_deck", "deck": "Rush", "to_folder": ""},
        {"type": "move_folder", "folder": "aggro", "to_collection": "Big", "to_folder": "Red"},
        {"type": "create_deck", "collection": "Big", "folder": "Red/Aggro", "name": "New"}"#;
    let reply = answer(&library, actions);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let edits = edits(&reply);
    let line = |edit: &PlayEdit| {
        let place = edit.changes.iter().find(|change| change.field == PLACE);
        let place = place.map(|c| format!(" {} → {}", c.before.as_deref().unwrap_or("-"), c.after.as_deref().unwrap()));
        format!("{} {}{}", label(&edit.change), edit.title, place.unwrap_or_default())
    };
    assert_eq!(
        edits.iter().map(|edit| line(edit)).collect::<Vec<_>>(),
        [
            // The wyrm is of the set of where it goes.
            "Deck Burn",
            "New deck New",
            "New folder Red - → Big",
            "New folder Red/Hot - → Big",
            "Move deck Burn ALP + BET → Red/Hot in Big",
            "Copy deck Rush Aggro in ALP + BET → ALP + BET",
            "Move folder Aggro ALP + BET → Red in Big",
        ]
    );
    assert!(edits.iter().all(|edit| edit.refused.is_empty()), "{edits:?}");
    written(&library, actions);
    let mut keys = keys(&library);
    keys.sort();
    assert_eq!(keys, ["ALP + BET/Rush", "Big/Red/Aggro/New", "Big/Red/Aggro/Rush", "Big/Red/Hot/Burn"]);
    assert_eq!(library.deck("Big/Red/Hot/Burn").unwrap().count_of(Part::Main, "GAM:wyrm"), 1);
}

#[test]
fn a_deck_not_made_yet_is_made_where_it_goes() {
    let (_dir, library) = two();
    written(
        &library,
        r#"{"type": "duplicate_deck", "deck": "Burn", "name": "Slow Burn"},
           {"type": "move_deck", "deck": "Slow Burn", "to_collection": "Big"},
           {"type": "copy_deck", "deck": "Slow Burn", "to_folder": "Old"}"#,
    );
    let mut keys = keys(&library);
    keys.sort();
    assert_eq!(keys, ["ALP + BET/Aggro/Rush", BURN, "Big/Old/Slow Burn", "Big/Slow Burn"]);
}

#[test]
fn what_cant_go_there_is_said() {
    let (_dir, library) = two();
    for (action, why) in [
        (r#"{"type": "move_deck", "to_collection": "Nope"}"#, "there is no collection Nope"),
        (r#"{"type": "move_deck", "deck": "Nope", "to_collection": "Big"}"#, "there is no deck Nope"),
        (r#"{"type": "move_deck"}"#, "no collection or folder given"),
        (r#"{"type": "move_deck", "to_folder": "../../x"}"#, "can't be a folder"),
        (
            r#"{"type": "move_folder", "folder": "Nope", "to_collection": "Big"}"#,
            "there is no folder Nope in ALP + BET (there are: Aggro)",
        ),
        (r#"{"type": "move_folder", "folder": "Aggro", "to_folder": "Aggro/In"}"#, "can't go into itself"),
        (r#"{"type": "copy_folder", "to_collection": "Big"}"#, "no folder given"),
    ] {
        let reply = answer(&library, action);
        assert!(reply.errors.len() == 1 && reply.errors[0].contains(why), "{action}: {:?}", reply.errors);
        assert!(
            reply.actions.iter().all(|action| {
                matches!(action, AgentAction::Play(edit) if matches!(edit.change, PlayChange::NewFolder { .. }))
            }),
            "{:?}",
            reply.actions
        );
    }
    let reply = answer(&library, r#"{"type": "move_folder", "folder": "Aggro", "to_folder": ""}"#);
    assert_eq!(reply.text, "Done.\n\nThe folder Aggro is in ALP + BET already.");
}

#[test]
fn the_request_marks_shared_collections() {
    let (_dir, library) = two();
    let mut context = context(&library, Some(BURN));
    context.play.as_mut().unwrap().shared.insert("Big".into());
    let text = prompt::user_prompt(&context, &[], "Hello");
    assert!(
        text.contains("- Big (shared): GAM, ALP") && text.contains("- ALP + BET (the open collection): "),
        "{text}"
    );
}

#[test]
fn everyday_words_move_and_copy() {
    let (_dir, library) = two();
    let play = context(&library, Some(BURN)).play.unwrap();
    let deck = |kind: &str, deck: Value, collection: Value, folder: Value| {
        Some(json!({"type": kind, "deck": deck, "to_collection": collection, "to_folder": folder}))
    };
    let dir = |kind: &str, dir: &str, collection: Value, folder: Value| {
        Some(json!({"type": kind, "folder": dir, "to_collection": collection, "to_folder": folder}))
    };
    let none = Value::Null;
    for (message, wanted) in [
        ("move it to Big", deck("move_deck", none.clone(), json!("Big"), none.clone())),
        ("Can you move this deck to the collection Big?", deck("move_deck", none.clone(), json!("Big"), none.clone())),
        ("flytta den till samlingen Big", deck("move_deck", none.clone(), json!("Big"), none.clone())),
        ("copy Rush to Big", deck("copy_deck", json!("Rush"), json!("Big"), none.clone())),
        ("kopiera leken Rush till Big", deck("copy_deck", json!("Rush"), json!("Big"), none.clone())),
        ("move Burn into Aggro", deck("move_deck", json!("Burn"), none.clone(), json!("Aggro"))),
        ("flytta den till mappen Ny idé", deck("move_deck", none.clone(), none.clone(), json!("Ny idé"))),
        ("move it to the folder Old in Big", deck("move_deck", none.clone(), json!("Big"), json!("Old"))),
        ("move the folder Aggro to Big", dir("move_folder", "Aggro", json!("Big"), none.clone())),
        ("kopiera mappen Aggro till Big", dir("copy_folder", "Aggro", json!("Big"), none.clone())),
        ("move Aggro to Big", dir("move_folder", "Aggro", json!("Big"), none.clone())),
    ] {
        assert_eq!(request(&play, message), wanted, "{message}");
    }
    for other in ["move 2 Bolt to the sideboard", "move Bolt to column 3", "copy that", "move on", "Is it to Big?", ""]
    {
        assert_eq!(request(&play, other), None, "{other}");
    }
}
