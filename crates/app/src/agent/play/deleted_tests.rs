//! Deleted decks brought back by name: the one meant, the question when
//! several fit, and what a request lists.
use card::play::Library;
use serde_json::json;

use super::super::tests::{BURN, answer, context, edits, library, written};
use super::request;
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
    assert!(reply.errors[0].contains("no deleted deck Nope in the archive (it has: Rush"), "{:?}", reply.errors);
    assert!(reply.errors[1].contains("no deck named"), "{:?}", reply.errors);
}

#[test]
fn when_several_fit_it_asks_which() {
    let (_dir, library) = deleted();
    let reply = answer(&library, r#"{"type": "restore_deck", "name": "Rush"}"#);
    assert!(reply.actions.is_empty() && reply.errors.is_empty(), "a question, not an error: {reply:?}");
    assert!(reply.text.contains("The archive has 2 called Rush. Which one?"), "{}", reply.text);
    assert!(
        reply.text.contains("- from Big, deleted 2") && reply.text.contains("- from Aggro in ALP + BET, deleted 2")
    );
    assert!(library.deck("Big/Rush").is_err());
    // Said by its collection, its folder, or as the question gives it.
    written(&library, r#"{"type": "restore_deck", "name": "Rush", "collection": "big"}"#);
    assert!(library.deck("Big/Rush").is_ok());
    library.delete_deck("Big/Rush").unwrap();
    written(&library, r#"{"type": "restore_deck", "name": "Aggro/Rush"}"#);
    assert!(library.deck("ALP + BET/Aggro/Rush").is_ok());
    let id = library.deleted_decks().into_iter().find(|entry| entry.original.contains("Big/decks/Rush")).unwrap().id;
    written(&library, &format!(r#"{{"type": "restore_deck", "id": "{id}"}}"#));
    assert!(library.deck("Big/Rush").is_ok());
}

#[test]
fn a_request_lists_them_only_when_it_is_about_them() {
    let (_dir, library) = deleted();
    let context = context(&library, Some(BURN));
    let plain = prompt::user_prompt(&context, &[], "Is it any good?");
    assert!(!plain.contains("Deleted decks") && !plain.contains("Lone Wolf"));
    let asked = prompt::user_prompt(&context, &[], "restore the deleted Lone Wolf");
    let at = asked.find("# Deleted decks in the archive (4)").expect("listed");
    let first = asked[at..].lines().nth(1).unwrap();
    assert!(first.contains(" | Lone Wolf | Big | 2"), "the one named first: {first}");
    assert!(asked.contains(" | Old (a folder) | ALP + BET | 2"), "{asked}");
    // Many of them stay short.
    for n in 0..60 {
        let key = library.new_deck("Big", &format!("Gone {n}")).unwrap();
        card::archive::Archive::new(library.root())
            .archive(&card::play::deck_rel(&key), Some(format!("Gone {n}")), Vec::new())
            .unwrap();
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
        ("restore 20261228-061500-1", Some(json!({"type": "restore_deck", "id": "20261228-061500-1"}))),
        ("restore the deck", None),
        ("what can be restored?", None),
        ("", None),
    ] {
        assert_eq!(request(message), wanted, "{message}");
    }
}
