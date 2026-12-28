//! Deleted decks brought back by name: the one meant, the question when
//! several fit, and what a request lists.
use card::play::{Library, PlayChange};
use serde_json::json;

use super::super::tests::{BURN, answer, context, edits, library, written};
use super::{Question, answered, request};
use crate::agent::prompt;

/// Two deleted decks called Rush, of Aggro and of the collection Big, and a
/// deleted folder Old with one deck.
fn deleted() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["GAM".into()], Some("Big")).unwrap();
    for (collection, folder, name) in
        [("ALP + BET", "Aggro", "Rush"), ("Big", "", "Rush"), ("ALP + BET", "Old", "Tired"), ("Big", "", "Lone Wolf")]
    {
        library.new_deck_in(collection, folder, name).unwrap();
    }
    library.delete_deck("ALP + BET/Aggro/Rush").unwrap();
    library.delete_deck("Big/Rush").unwrap();
    library.delete_deck("Big/Lone Wolf").unwrap();
    library.archive_folder("ALP + BET/Old").unwrap();
    (dir, library)
}

#[test]
fn a_deck_comes_back_by_its_name() {
    let (_dir, library) = deleted();
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "lone wolf"}"#);
    let edit = edits(&reply)[0];
    assert_eq!((super::super::label(&edit.change), edit.title.as_str()), ("From the archive", "Lone Wolf"));
    written(&library, r#"{"type": "restore_deck", "name": "Lone Wolf.toml"}, {"type": "restore_deck", "name": "Old"}"#);
    assert!(library.deck("Big/Lone Wolf").is_ok() && library.deck("ALP + BET/Old/Tired").is_ok());
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "Nope"}, {"type": "restore_deck"}"#);
    assert!(reply.errors[0].contains("the archive has no such deck Nope (it has: Rush)"), "{:?}", reply.errors);
    assert!(reply.errors[1].contains("no deck named"), "{:?}", reply.errors);
}

/// The deleted decks archived at these seconds, by their original file.
fn archived_at(library: &Library, times: &[(&str, i64)]) {
    let dir = library.root().join(".mtg/archive");
    for entry in library.deleted_decks() {
        let Some((_, at)) = times.iter().find(|(file, _)| entry.original.ends_with(file)) else { continue };
        let file = dir.join(&entry.id).join("entry.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let old = format!("deleted_at = {}", entry.deleted_at);
        assert!(text.contains(&old), "{text}");
        std::fs::write(&file, text.replace(&old, &format!("deleted_at = {at}"))).unwrap();
    }
}

/// `at` on this computer's clock, as `format` says.
fn local(at: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(at, 0).unwrap().with_timezone(&chrono::Local).format(format).to_string()
}

/// Noon in UTC, days ago.
const NOON: i64 = 1_798_023_600;

#[test]
fn when_several_fit_it_asks_which() {
    let (_dir, library) = deleted();
    // A minute apart: the day alone wouldn't tell them apart.
    archived_at(&library, &[("Big/decks/Rush.toml", NOON + 60), ("Aggro/Rush.toml", NOON)]);
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "Rush"}"#);
    assert!(reply.actions.is_empty() && reply.errors.is_empty(), "a question, not an error: {reply:?}");
    let timed = |at| local(at, "%b %-d, %Y at %H:%M");
    let asked = format!(
        "The archive has 2 decks called Rush. Which one?\n1. from Big, archived {}\n2. from Aggro in ALP + BET, archived {}",
        timed(NOON + 60),
        timed(NOON)
    );
    assert_eq!(reply.text, format!("Done.\n\n{asked}"));
    // Days apart, the day is enough; and never the archive's own ids.
    archived_at(&library, &[("Aggro/Rush.toml", NOON - 3 * 86_400)]);
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "Rush"}"#);
    assert!(reply.text.ends_with(&format!("archived {}", local(NOON - 3 * 86_400, "%b %-d, %Y"))), "{}", reply.text);
    assert!(library.deleted_decks().iter().all(|entry| !reply.text.contains(&entry.id)));
    // Said by its collection, its folder, or its number.
    written(&library, r#"{"type": "restore_deck", "name": "Rush", "collection": "big"}"#);
    assert!(library.deck("Big/Rush").is_ok());
    library.delete_deck("Big/Rush").unwrap();
    written(&library, r#"{"type": "restore_deck", "name": "Rush", "folder": "Aggro"}"#);
    assert!(library.deck("ALP + BET/Aggro/Rush").is_ok());
    library.delete_deck("ALP + BET/Aggro/Rush").unwrap();
    written(&library, r#"{"type": "restore_deck", "name": "Rush", "number": 2}"#);
    assert!(library.deck("Big/Rush").is_ok(), "the older");
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "Rush", "number": 5}"#);
    assert!(reply.errors[0].contains("there is no number 5: the archive has 1 deck called Rush"), "{:?}", reply.errors);
}

/// What a person says to the question, in the stub's words; one archived
/// since it was asked doesn't change what "the first" is.
#[test]
fn the_question_is_answered_as_a_person_does() {
    let (_dir, library) = deleted();
    archived_at(&library, &[("Big/decks/Rush.toml", NOON + 60), ("Aggro/Rush.toml", NOON)]);
    let text = answer(&library, r#"{"type": "restore_deck", "name": "Rush"}"#).text;
    let mut context = context(&library, Some(BURN));
    assert_eq!(Question::in_answer("Done.", NOON), None);
    let question = Question::in_answer(&text, NOON + 100).unwrap();
    assert_eq!(question.name, "Rush");
    context.play.as_mut().unwrap().question = Some(question);
    let play = context.play.as_ref().unwrap();
    let asked = |key: &str, value: serde_json::Value| Some(json!({"type": "restore_deck", "name": "Rush", key: value}));
    for (message, wanted) in [
        ("the first", asked("number", json!(1))),
        ("The second one, please.", asked("number", json!(2))),
        ("2", asked("number", json!(2))),
        ("den första", asked("number", json!(1))),
        ("nummer 2", asked("number", json!(2))),
        ("the last one", asked("number", json!(2))),
        ("den nyaste", asked("number", json!(1))),
        ("the one from Big", asked("collection", json!("Big"))),
        ("den från Big", asked("collection", json!("Big"))),
        ("Big", asked("collection", json!("Big"))),
        ("the one in Aggro", asked("folder", json!("Aggro"))),
        ("add 2 Shock", None),
        ("never mind", None),
    ] {
        assert_eq!(answered(play, message), wanted, "{message}");
    }
    // A model is told the question again: its session never saw it.
    let request = prompt::user_prompt(&context, &[], "the first");
    assert!(
        request.contains("The archive has 2 decks called Rush. Which one?\n1. from Big")
            && request.contains("\"number\"")
    );
    let later = library.new_deck("Big", "Rush").unwrap();
    library.delete_deck(&later).unwrap();
    let newest =
        library.deleted_decks().into_iter().find(|entry| entry.original.ends_with("Big/decks/Rush.toml")).unwrap();
    assert!(newest.deleted_at != NOON + 60);
    let reply = crate::agent::play::stub::reply(&context, context.play.as_ref().unwrap(), "the first");
    let PlayChange::RestoreDeck { id } = &edits(&reply)[0].change else { panic!("{reply:?}") };
    let meant = library.deleted_decks().into_iter().find(|entry| entry.id == *id).unwrap();
    assert_eq!(meant.deleted_at, NOON + 60);
}

#[test]
fn a_request_lists_them_only_when_it_is_about_them() {
    let (_dir, library) = deleted();
    let context = context(&library, Some(BURN));
    let plain = prompt::user_prompt(&context, &[], "Is it any good?");
    assert!(!plain.contains("Decks in the archive") && !plain.contains("Lone Wolf"));
    let asked = prompt::user_prompt(&context, &[], "restore the deleted Lone Wolf");
    let at = asked.find("# Decks in the archive (4)").expect("listed");
    let first = asked[at..].lines().nth(1).unwrap();
    assert!(first.starts_with("Lone Wolf | Big | "), "the one named first: {first}");
    assert!(asked.contains("Old (a folder) | ALP + BET | "), "{asked}");
    assert!(library.deleted_decks().iter().all(|entry| !asked.contains(&entry.id)), "no ids to repeat");
    // Many of them stay short.
    let archive = card::archive::Archive::new(library.root());
    for n in 0..60 {
        let key = library.new_deck("Big", &format!("Gone {n}")).unwrap();
        archive.archive(&card::play::deck_rel(&key), Some(format!("Gone {n}")), Vec::new()).unwrap();
    }
    let asked = prompt::user_prompt(&context, &[], "what is in the archive?");
    assert!(asked.contains("... and 24 more") && asked.len() < plain.len() + 5_000, "{}", asked.len() - plain.len());
}

#[test]
fn everyday_words_restore_a_deck() {
    let named = |name: &str, collection: serde_json::Value| {
        Some(json!({"type": "restore_deck", "name": name, "collection": collection}))
    };
    for (message, wanted) in [
        ("restore Burn", named("Burn", json!(null))),
        ("Restore the deck Lone Wolf from the archive.", named("Lone Wolf", json!(null))),
        ("bring back Burn from Modern", named("Burn", json!("Modern"))),
        ("återställ leken Burn från arkivet", named("Burn", json!(null))),
        ("återställ Burn från Modern", named("Burn", json!("Modern"))),
        ("restore the folder Aggro", named("Aggro", json!(null))),
        ("restore the deck", None),
        ("what can be restored?", None),
        ("", None),
    ] {
        assert_eq!(request(message), wanted, "{message}");
    }
}
