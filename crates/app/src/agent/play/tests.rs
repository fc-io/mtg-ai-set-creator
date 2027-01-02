//! Reading an answer's deck actions, what a request carries, the check and
//! the tools, without a window.
use std::fs;

use card::decks::{DeckFile, Part};
use card::play::{Candidate, Library, PlayChange};

use super::*;
use crate::agent::AgentContext;
use crate::agent::actions::parse_reply;
use crate::agent::apply_files::{Outcome, apply};
use crate::agent::{AgentAction, AgentReply, check as repair, prompt};

/// Alpha (Bolt, Bear, an Angel and a token), Beta (Owl, its own Bolt) and
/// Gamma (Wyrm), a collection of the first two with the deck Burn.
pub(crate) fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let set = |name: &str, code: &str, cards: &[(&str, &str)]| {
        let root = dir.path().join(name);
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
        for (id, text) in cards {
            fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
        }
        Candidate { path: root, name: name.into(), code: code.into() }
    };
    let card = |name: &str, cost: &str, types: &str, rules: &str| {
        format!(
            "name = \"{name}\"\nmana_cost = \"{cost}\"\ntype_line = \"{types}\"\nrules_text = \"{rules}\"\nrarity = \"common\"\n"
        )
    };
    let sets = [
        set(
            "Alpha",
            "ALP",
            &[
                ("bolt", &card("Bolt", "{R}", "Instant", "Bolt deals 3 damage to any target.")),
                ("bear", &card("Runeclaw Bear", "{1}{G}", "Creature — Bear", "")),
                ("angel", &card("Dawn Angel", "{3}{W}{W}", "Creature — Angel", "Flying, vigilance")),
                ("goblin", "name='Goblin'\ntype_line='Token Creature — Goblin'"),
            ],
        ),
        set(
            "Beta",
            "BET",
            &[
                ("owl", &card("Night Owl", "{1}{U}", "Creature — Bird", "Flying")),
                ("bolt", &card("Bolt", "{1}{R}", "Sorcery", "Bolt deals 4 damage to target creature.")),
            ],
        ),
        set("Gamma", "GAM", &[("wyrm", &card("Old Wyrm", "{6}{G}", "Creature — Wurm", "Trample"))]),
    ];
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&sets).unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], None).unwrap();
    let mut deck = DeckFile::named("Burn");
    deck.main = vec!["4 ALP:bolt".into(), "4 ALP:bear".into()];
    deck.basics.mountain = 52;
    library.new_deck_from("ALP + BET", "Burn", &deck).unwrap();
    (dir, library)
}

pub(super) const BURN: &str = "ALP + BET/Burn";

pub(super) fn context(library: &Library, open: Option<&str>) -> AgentContext {
    let play = PlayContext::of_library(library, open).unwrap();
    AgentContext { root: library.root().to_path_buf(), play: Some(Box::new(play)), ..Default::default() }
}

pub(super) fn answer(library: &Library, actions: &str) -> AgentReply {
    parse_reply(&context(library, Some(BURN)), &format!("Done.\n```actions\n{{\"actions\": [{actions}]}}\n```"))
}

pub(super) fn edits(reply: &AgentReply) -> Vec<&PlayEdit> {
    let edit = |action: &AgentAction| matches!(action, AgentAction::Play(_));
    assert!(reply.actions.iter().all(edit), "{:?}", reply.actions);
    reply
        .actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::Play(edit) => Some(&**edit),
            _ => None,
        })
        .collect()
}

/// `actions` written, every one of them.
pub(super) fn written(library: &Library, actions: &str) -> Outcome {
    let reply = answer(library, actions);
    assert_eq!(reply.errors, Vec::<String>::new());
    let out = apply(library.root(), reply.actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    out
}

#[test]
fn cards_are_added_taken_out_set_and_moved_as_one_change() {
    let (_dir, library) = library();
    let reply = answer(
        &library,
        r#"{"type": "add_cards", "cards": ["2 BET:owl", "1x night owl"]},
           {"type": "remove_cards", "deck": "burn", "cards": ["1 ALP:bolt", "all Runeclaw Bear"]},
           {"type": "set_cards", "deck": "ALP + BET/Burn", "section": "sideboard", "cards": {"ALP:angel": 2}},
           {"type": "move_cards", "from": "main", "to": "interest", "cards": ["ALP:bolt"]},
           {"type": "set_basics", "basics": {"mountain": 50, "Island": 4}},
           {"type": "set_deck_notes", "notes": "Fly over."}"#,
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let edits = edits(&reply);
    let [edit] = edits.as_slice() else { panic!("one change for the deck: {edits:?}") };
    assert!(edit.refused.is_empty(), "{:?}", edit.refused);
    assert_eq!((edit.title.as_str(), edit.file.as_str()), ("Burn", "collections/ALP + BET/decks/Burn.toml"));
    let line = |field: &str| {
        let change = edit.changes.iter().find(|change| change.field == field);
        let change = change.unwrap_or_else(|| panic!("{field}: {:?}", edit.changes));
        (change.before.clone().unwrap_or_default(), change.after.clone().unwrap_or_default())
    };
    assert_eq!(line("Main Deck: Night Owl"), (String::new(), "3".into()));
    assert_eq!(line("Main Deck: Bolt"), ("4".into(), "2".into()));
    assert_eq!(line("Main Deck: Mountain"), ("52".into(), "50".into()));
    assert_eq!(line("Main Deck"), ("60 cards".into(), "59 cards".into()));
    assert_eq!(line("notes"), (String::new(), "Fly over.".into()));
    // Nothing is written until it is applied.
    assert_eq!(library.deck(BURN).unwrap().main_count(), 60);
    let out = apply(library.root(), reply.actions.clone());
    assert!(out.failed.is_empty() && out.applied.len() == 1, "{out:?}");
    let deck = library.deck(BURN).unwrap();
    assert_eq!((deck.main_count(), deck.count_of(Part::Main, "ALP:bear")), (59, 0));
    assert_eq!((deck.count_of(Part::Sideboard, "ALP:angel"), deck.count_of(Part::Interest, "ALP:bolt")), (2, 1));
    assert_eq!((deck.basics.island, deck.notes.as_str()), (4, "Fly over."));
}

#[test]
fn decks_are_made_copied_renamed_and_archived() {
    let (_dir, library) = library();
    written(
        &library,
        r#"{"type": "create_deck", "name": "Skies", "main": ["4 Night Owl", "4 ALP:angel"], "sideboard": ["2 ALP:bolt"],
            "basics": {"island": 26, "plains": 26}, "sideboard_basics": {"plains": 1}, "notes": "Fly."},
           {"type": "duplicate_deck", "deck": "Skies", "name": "Skies 2"},
           {"type": "add_cards", "deck": "Skies 2", "cards": ["1 Dawn Angel"]},
           {"type": "rename_deck", "deck": "Burn", "name": "Fire"}"#,
    );
    let skies = library.deck("ALP + BET/Skies").unwrap();
    assert_eq!((skies.main_count(), skies.sideboard_count(), skies.notes.as_str()), (60, 3, "Fly."));
    assert_eq!(library.deck("ALP + BET/Skies 2").unwrap().count_of(Part::Main, "ALP:angel"), 5);
    assert_eq!(library.deck("ALP + BET/Fire").unwrap().name, "Fire");
    assert!(library.deck(BURN).is_err());
    let reply = parse_reply(
        &context(&library, Some("ALP + BET/Fire")),
        "Gone.\n```actions\n[{\"type\": \"archive_deck\"}]\n```",
    );
    assert!(matches!(&edits(&reply)[0].change, PlayChange::ArchiveDeck { key } if key == "ALP + BET/Fire"));
    apply(library.root(), reply.actions);
    assert_eq!(library.deleted_decks().len(), 1, "in the archive, not deleted");
}

#[test]
fn collections_are_made_from_sets_and_change_them() {
    let (_dir, library) = library();
    written(
        &library,
        r#"{"type": "create_collection", "sets": ["Gamma", "alp"], "name": "Big"},
           {"type": "create_deck", "collection": "Big", "name": "Wyrms", "main": ["4 GAM:wyrm"]},
           {"type": "set_format_sets", "sets": ["ALP", "BET", "GAM"]},
           {"type": "add_cards", "deck": "Burn", "cards": ["1 Old Wyrm"]}"#,
    );
    assert_eq!(library.collection("Big").unwrap().format.sets, ["GAM", "ALP"]);
    assert_eq!(library.deck("Big/Wyrms").unwrap().main_count(), 4);
    // Still called after its sets, so its folder follows, its decks with it.
    assert_eq!(library.deck("ALP + BET + GAM/Burn").unwrap().count_of(Part::Main, "GAM:wyrm"), 1);
    let reply = parse_reply(
        &context(&library, None),
        "```actions\n[{\"type\": \"create_collection\", \"sets\": [\"NOPE\"]}, {\"type\": \"set_format_sets\", \"collection\": \"Big\", \"sets\": []}]\n```",
    );
    assert!(reply.actions.is_empty());
    assert!(reply.errors[0].contains("no set NOPE") && reply.errors.len() == 2, "{:?}", reply.errors);
}

#[test]
fn a_second_collection_of_the_same_sets_is_numbered_and_old_words_still_read() {
    let (_dir, library) = library();
    // The words of answers from before collections were called that.
    written(
        &library,
        r#"{"type": "create_format", "sets": ["ALP", "BET"]},
           {"type": "create_deck", "format": "ALP + BET 2", "name": "Goblins"}"#,
    );
    let second = library.collection("ALP + BET 2").unwrap();
    assert_eq!((second.name.as_str(), &second.format.sets), ("ALP + BET 2", &vec!["ALP".into(), "BET".into()]));
    assert!(library.deck("ALP + BET 2/Goblins").is_ok() && library.deck("ALP + BET/Goblins").is_err());
}

#[test]
fn a_bad_card_is_left_out_and_the_repair_round_told() {
    let (_dir, library) = library();
    let reply = answer(
        &library,
        r#"{"type": "add_cards", "cards": ["4 Lightning Bolt", "1 GAM:wyrm", "1 Bolt", "2 ALP:goblin", "0 Night Owl",
            "-1 Night Owl", "251 BET:owl", "99999999999 BET:owl", "1 Runeclaw Baer", "2 BET:owl"]},
           {"type": "remove_cards", "cards": ["9 ALP:bolt"]}"#,
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let edits = edits(&reply);
    let refused = edits[0].refused.join("\n");
    for why in [
        "no card Lightning Bolt in the sets of ALP + BET",
        "GAM:wyrm",
        "2 cards are called Bolt: say which (ALP:bolt, BET:bolt)",
        "a token",
        "at least 1",
        "less than 0",
        "at most 250",
        "isn't a count",
        "Did you mean Runeclaw Bear (ALP:bear)?",
        "has 4 ALP:bolt, not 9",
    ] {
        assert!(refused.contains(why), "{why} in\n{refused}");
    }
    assert_eq!(edits[0].refused.len(), 10);
    // The good line of the list is written; the rest go to the repair round.
    let (_, items) = crate::agent::review::split(reply.actions.clone(), library.root(), |_| String::new());
    assert!(items[0].changes.iter().any(|change| change.field == crate::agent::review::WARNING));
    apply(library.root(), reply.actions);
    assert_eq!(library.deck(BURN).unwrap().count_of(Part::Main, "BET:owl"), 2);
    let request = repair::repair_request(&check::refused(&items));
    assert!(request.starts_with(repair::REPAIR_REQUEST) && request.contains("collections/ALP + BET/decks/Burn.toml"));
    assert!(request.contains("Lightning Bolt") && request.contains("deck actions"), "{request}");
}

#[test]
fn no_answer_names_a_path_or_a_sets_file() {
    let (dir, library) = library();
    let outside = dir.path().join("Alpha/card/bolt.toml");
    let before = fs::read_to_string(&outside).unwrap();
    let absolute = outside.display().to_string();
    let mut actions = Vec::new();
    for deck in [
        "../../Alpha/card/bolt",
        "collections/ALP + BET/decks/../../../../Alpha/card/bolt.toml",
        &absolute,
        "..",
        "sets.toml",
    ] {
        for kind in ["add_cards", "archive_deck", "rename_deck", "set_deck_notes", "duplicate_deck"] {
            let action =
                serde_json::json!({"type": kind, "deck": deck, "cards": ["1 BET:owl"], "name": "X", "notes": "X"});
            actions.push(action.to_string());
        }
        let collection = serde_json::json!({"type": "create_deck", "collection": deck, "name": "X"});
        actions.push(collection.to_string());
    }
    // A set's actions do nothing here.
    for action in [
        r#"{"type": "create_card", "toml": "name = 'X'"}"#,
        r#"{"type": "set_fields", "filename": "bolt.toml", "fields": {"name": "X"}}"#,
        r#"{"type": "create_lore", "path": "x.md", "text": "X"}"#,
        r#"{"type": "delete_print_run", "file": "x"}"#,
        r#"{"type": "delete_deck", "deck": "Burn"}"#,
        r#"{"type": "delete_collection", "collection": "ALP + BET"}"#,
    ] {
        actions.push(action.into());
    }
    let n = actions.len();
    let reply = answer(&library, &actions.join(","));
    assert!(reply.actions.is_empty(), "{:?}", reply.actions);
    assert_eq!(reply.errors.len(), n);
    // A name that looks like a path is a name.
    written(&library, r#"{"type": "create_deck", "name": "../../../Alpha/card/bolt", "main": ["1 BET:owl"]}"#);
    let made = library.all_deck_keys().into_iter().map(|(_, key)| key).find(|key| key != BURN).unwrap();
    assert!(library.root().join(card::play::deck_rel(&made)).is_file(), "{made}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), before);
}

#[test]
fn the_check_finds_what_the_answer_brought_and_nothing_old() {
    let (_dir, library) = library();
    let found = |out: &Outcome| repair::check(library.root(), &out.applied);
    let ids = |found: &[repair::FileProblems]| -> Vec<String> {
        found.iter().flat_map(|file| file.problems.iter().map(|problem| problem.id.clone())).collect()
    };
    // 60 cards, legal: nothing.
    let fine = written(&library, r#"{"type": "set_deck_notes", "notes": "Race."}"#);
    assert_eq!(found(&fine), Vec::new());
    // Under 60 and over four copies, by this answer.
    let small = written(
        &library,
        r#"{"type": "add_cards", "cards": ["2 ALP:bolt"]}, {"type": "set_basics", "basics": {"mountain": 40}}"#,
    );
    assert_eq!(ids(&found(&small)), ["copies", "deck-size"]);
    // It was short already: not this answer's doing.
    let more = written(&library, r#"{"type": "add_cards", "cards": ["1 BET:owl"]}"#);
    assert_eq!(ids(&found(&more)), Vec::<String>::new());
    // A new deck is the answer's own; one made empty isn't short.
    let new = written(&library, r#"{"type": "create_deck", "name": "New", "main": ["4 BET:owl"]}"#);
    assert_eq!(ids(&found(&new)), ["deck-size"]);
    let empty = written(&library, r#"{"type": "create_deck", "name": "Empty"}"#);
    assert_eq!(found(&empty), Vec::new());
    let side = written(&library, r#"{"type": "set_basics", "section": "sideboard", "basics": {"forest": 16}}"#);
    assert_eq!(ids(&found(&side)), ["sideboard-size"]);
}

#[test]
fn a_request_has_the_library_the_deck_and_the_collections_cards() {
    let (_dir, library) = library();
    let mut context = context(&library, Some(BURN));
    let text = prompt::user_prompt(&context, &[], "Is the Night Owl any good here?");
    for part in [
        "Sets to make collections of: ALP (Alpha), BET (Beta), GAM (Gamma)",
        "- ALP + BET (the open collection): ALP, BET. Decks: Burn (60)",
        "# The open deck: Burn (collection ALP + BET, key ALP + BET/Burn)",
        "4 ALP:bolt | Bolt {R} · Instant · Bolt deals 3 damage to any target.",
        "52 Mountain (basic lands)",
        "60 cards: 52 lands, 4 creatures, 4 other spells",
        "Colored mana symbols in their costs: 4 red, 4 green",
        "BET:owl | Night Owl {1}{U} · Creature — Bird · Flying | common",
        "BET:owl | Night Owl {1}{U} · Creature — Bird · Flying (named in the message",
        "Is the Night Owl any good here?",
    ] {
        assert!(text.contains(part), "{part} in\n{text}");
    }
    // No token, no card of a set outside the collection, nothing of a set's request.
    for part in ["Goblin", "GAM:wyrm", "set.toml", "art_prompt"] {
        assert!(!text.contains(part), "{part} in\n{text}");
    }
    let play = context.play.as_mut().unwrap();
    let other = DeckFile { main: vec!["2 BET:owl".into()], ..DeckFile::named("Other") };
    play.tabs = vec![OpenDeck::of("ALP + BET/Other", other)];
    let text = prompt::user_prompt(&context, &[], "Hello");
    assert!(
        text.contains("# Other decks open in tabs\n# Other (collection ALP + BET")
            && text.contains("2 BET:owl | Night Owl")
    );
}

/// A pool of thousands of cards over several sets and a deck of hundreds of
/// lines stay within the budget: the list goes in its smaller forms, the
/// deck and the message whole while they fit.
#[test]
fn a_big_collections_request_stays_within_the_budget() {
    let rules = "Whenever this creature attacks, draw a card, then discard a card. ".repeat(6);
    let mut cards = std::collections::BTreeMap::new();
    for set in 0..5 {
        for n in 0..1200 {
            let text = format!(
                "name = \"Card {set} {n}\"\nmana_cost = \"{{2}}{{R}}\"\ntype_line = \"Creature — Elemental\"\nrules_text = \"{rules}\"\nrarity = \"common\"\n"
            );
            cards.insert(format!("S{set}:card_{n}"), Card::from_toml(&text).unwrap());
        }
    }
    let collection = Collection {
        name: "Big".into(),
        folder: "Big".into(),
        format: card::play::Format::of(&(0..5).map(|n| format!("S{n}")).collect::<Vec<_>>()),
        ..Default::default()
    };
    let mut deck = DeckFile::named("Pile");
    deck.notes = "Long notes. ".repeat(50_000);
    deck.main = (0..500).map(|n| format!("1 S0:card_{n}")).collect();
    let play = PlayContext {
        collections: vec![collection],
        collection: Some("Big".into()),
        open: Some(OpenDeck::of("Big/Pile", deck)),
        pool: Pool::of(cards).into(),
        ..Default::default()
    };
    let context = AgentContext { play: Some(Box::new(play)), ..Default::default() };
    let message = "Swap in Card 3 77 for something weak";
    let plan = prompt::plan(&context, &[], message);
    assert!(plan.used() <= plan.budget, "{}", plan.summary());
    assert!(plan.budget <= crate::agent::prompt_parts::BUDGET_MAX);
    let text = prompt::user_prompt(&context, &[], message);
    assert!(text.contains("1 S0:card_499 | Card 0 499"), "the deck is there");
    assert!(text.contains("S4:card_1199"), "and every card's key");
    assert!(text.contains("S3:card_77 | Card 3 77 {2}{R} · Creature — Elemental · Whenever"), "the one named, whole");
}

#[test]
fn the_tools_look_only_in_the_collections_sets() {
    use crate::agent::tools::calls::{Scope, call_in};
    use crate::agent::tools::server::{answer, scope_of};
    use serde_json::json;
    let (dir, library) = library();
    let args = |more: &[&str]| -> Vec<String> {
        let root = library.root().display().to_string();
        ["--play".to_owned(), root].into_iter().chain(more.iter().map(|arg| arg.to_string())).collect()
    };
    let scope = scope_of(&args(&["--collection", "ALP + BET"])).unwrap();
    assert_eq!(scope_of(&args(&["--format", "ALP + BET"])), Some(scope.clone()), "as it was called");
    assert_eq!(scope, Scope::Collection { library: library.root().into(), folder: Some("ALP + BET".into()) });
    let found = call_in(&scope, "search_cards", &json!({"text": "bolt"})).unwrap();
    assert!(
        found.contains("ALP:bolt | Bolt") && found.contains("BET:bolt | Bolt") && !found.contains("Goblin"),
        "{found}"
    );
    let read = call_in(&scope, "read_card", &json!({"file": "BET:owl"})).unwrap();
    assert!(read.contains("# BET:owl") && read.contains("name = \"Night Owl\""), "{read}");
    assert!(call_in(&scope, "read_card", &json!({"name": "Old Wyrm"})).is_err(), "not in the collection");
    let outside = dir.path().join("Gamma/card/wyrm.toml").display().to_string();
    for file in ["GAM:wyrm", "../Gamma/card/wyrm.toml", "../../../Gamma/card/wyrm.toml", outside.as_str(), "sets.toml"]
    {
        assert!(call_in(&scope, "read_card", &json!({"file": file})).is_err(), "{file}");
    }
    assert!(call_in(&scope, "read_lore", &json!({"page": "x.md"})).is_err());
    let list = answer(&scope, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).unwrap();
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, crate::agent::tools::PLAY_TOOLS);
    let refused =
        answer(&scope, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"scryfall_search"}}"#)
            .unwrap();
    assert!(refused["error"]["message"].as_str().unwrap().contains("Unknown tool"));
    // Every collection's, with none open; never both a set and a library.
    assert!(call_in(&scope_of(&args(&[])).unwrap(), "read_card", &json!({"name": "Night Owl"})).is_ok());
    assert!(scope_of(&args(&["--set", "/x"])).is_none());
    // Reading changes nothing.
    assert_eq!(library.pending().unwrap(), Vec::<String>::new());
}

#[test]
fn broken_and_cut_off_answers_are_read_as_a_sets_are() {
    let (_dir, library) = library();
    let broken = "Done.\n```actions\n{\"actions\": [{\"type\": \"set_deck_notes\", \"notes\": \"A\"}, {\"type\": \"add_cards\", \"cards\": [\"1 \"BET:owl\"]}]}\n```";
    let reply = parse_reply(&context(&library, Some(BURN)), broken);
    assert!(reply.bad_json.is_some() && reply.actions.len() == 1 && reply.raw.is_some());
    let cut = parse_reply(&context(&library, Some(BURN)), "Done.\n```actions\n{\"actions\": [{\"type\": \"add_ca");
    assert!(cut.cut_off.is_some() && cut.actions.is_empty());
    let text = parse_reply(&context(&library, None), "Just an answer.");
    assert!(text.actions.is_empty() && text.errors.is_empty() && text.text == "Just an answer.");
}

#[test]
fn decks_in_folders_are_listed_named_and_made_there() {
    let (_dir, library) = library();
    for dir in ["Aggro", "Slow"] {
        library.new_deck_in("ALP + BET", dir, "Red").unwrap();
    }
    std::fs::create_dir(library.collection_dir("ALP + BET").join("decks/Ideas")).unwrap();
    let context = PlayContext::of_library(&library, Some("ALP + BET/Burn")).unwrap();
    let text: String = sections(&context, "hi").into_iter().map(|section| section.text).collect();
    assert!(text.contains("Aggro/Red (0), Slow/Red (0)") && text.contains("Folders without decks: Ideas"), "{text}");
    let read = |actions: serde_json::Value| {
        let mut reply = AgentReply::default();
        desk::read(&context, actions.as_array().unwrap(), &mut reply);
        let edits: Vec<PlayEdit> = (reply.actions.into_iter())
            .filter_map(|action| match action {
                AgentAction::Play(edit) => Some(*edit),
                _ => None,
            })
            .collect();
        (edits, reply.errors)
    };
    // Two of a name: its folder says which, the name alone asks.
    let (edits, errors) = read(serde_json::json!([
        {"type": "add_cards", "deck": "Red", "cards": ["4 ALP:bolt"]},
        {"type": "add_cards", "deck": "aggro/red", "cards": ["4 ALP:bolt"]},
        {"type": "rename_deck", "deck": "ALP + BET/Slow/Red", "name": "Slow Red"},
    ]));
    assert_eq!(
        edits.iter().map(|edit| edit.file.as_str()).collect::<Vec<_>>(),
        ["collections/ALP + BET/decks/Aggro/Red.toml", "collections/ALP + BET/decks/Slow/Slow Red.toml"],
        "{errors:?}"
    );
    assert!(errors.len() == 1 && errors[0].contains("ALP + BET/Aggro/Red"), "{errors:?}");
    // Made in a folder, one there by any case or a new one; a copy beside its deck.
    let (edits, errors) = read(serde_json::json!([
        {"type": "create_deck", "name": "Red", "folder": "slow"},
        {"type": "create_deck", "name": "Red", "folder": "New/One"},
        {"type": "duplicate_deck", "deck": "Aggro/Red", "name": "Redder"},
        {"type": "create_deck", "name": "Out", "folder": "../.."},
        {"type": "create_deck", "name": "Out", "folder": "collections/ALP/decks"},
        {"type": "create_deck", "name": "Out", "folder": "/tmp"},
    ]));
    assert_eq!(errors.len(), 3, "{errors:?}");
    let changes: Vec<PlayChange> = edits.into_iter().map(|edit| edit.change).collect();
    library.apply(&changes).unwrap();
    for key in ["Slow/Red 2", "New/One/Red", "Aggro/Redder"] {
        assert!(library.deck(&format!("ALP + BET/{key}")).is_ok(), "{key}");
    }
}

#[test]
fn a_card_with_only_a_name_survives_an_answer_and_can_be_moved_by_name() {
    let (_dir, library) = library();
    let mut deck = library.deck(BURN).unwrap();
    deck.main.extend(["4 \"Lightning Bolt\"".to_owned(), "1 \"Circle of Protection: Red\"".to_owned()]);
    library.save_deck(BURN, &deck).unwrap();
    let context = context(&library, Some(BURN));
    let text = list_text(context.play.as_ref().unwrap(), &deck, true);
    assert!(text.contains("4 \"Lightning Bolt\" (only a name: no set of the format has it)"), "{text}");
    let out = written(
        &library,
        r#"{"type": "remove_cards", "cards": ["1 ALP:bolt", "1 lightning bolt"]},
           {"type": "move_cards", "from": "main", "to": "sideboard", "cards": ["\"Circle of Protection: Red\""]}"#,
    );
    assert_eq!(repair::check(library.root(), &out.applied), Vec::new(), "nothing the answer brought");
    let deck = library.deck(BURN).unwrap();
    assert_eq!(deck.count_of(Part::Main, "\"Lightning Bolt\""), 3);
    assert_eq!(deck.sideboard, ["1 \"Circle of Protection: Red\""]);
}

#[test]
fn a_section_is_sorted_by_everyday_words() {
    use card::decks::{Sort, Spread};
    for (words, sort) in [
        ("mana value", Some(Sort::Cost)),
        ("cost", Some(Sort::Cost)),
        ("Mana Cost", Some(Sort::Cost)),
        ("CMC", Some(Sort::Cost)),
        ("converted mana cost", Some(Sort::Cost)),
        ("efter manakostnad", Some(Sort::Cost)),
        ("manavärde", Some(Sort::Cost)),
        ("color", Some(Sort::Color)),
        ("by colors", Some(Sort::Color)),
        ("färg", Some(Sort::Color)),
        ("arranged by hand", Some(Sort::Custom)),
        ("custom", Some(Sort::Custom)),
        ("by hand", Some(Sort::Custom)),
        ("rarity", None),
        ("", None),
    ] {
        assert_eq!(sorting::sort_of(words), sort, "{words}");
    }
    for (words, layout) in [
        ("Columns", Some(Spread::Columns)),
        ("i kolumner", Some(Spread::Columns)),
        ("free", Some(Spread::Free)),
        ("efter färg i fritt läge", Some(Spread::Free)),
        ("color", None),
    ] {
        assert_eq!(sorting::layout_of(words), layout, "{words}");
    }
    // The stub's messages: the deck's file by @, spaces and all, a section, a sort.
    let asked = |message: &str| {
        let action = sorting::request(message)?;
        let deck = action["deck"].as_str().map(str::to_owned);
        Some((deck, sorting::parts_of(&action).unwrap(), {
            let asked = sorting::asked(&action).unwrap();
            (asked.sort, asked.layout)
        }))
    };
    let main = || vec![Part::Main];
    let of = |deck: &str| Some(deck.to_owned());
    for (message, wanted) in [
        (
            "sort cards in @collections/SWE/decks/test.toml.toml main deck area by mana cost",
            (of("collections/SWE/decks/test.toml.toml"), vec![Part::Main], (Some(Sort::Cost), None)),
        ),
        (
            "Can you sort the sideboard of @collections/ALP + BET/decks/Burn.toml by color?",
            (of("collections/ALP + BET/decks/Burn.toml"), vec![Part::Sideboard], (Some(Sort::Color), None)),
        ),
        ("sortera efter mana", (None, vec![Part::Main], (Some(Sort::Cost), None))),
        ("Sortera korten i sideboard efter färg.", (None, vec![Part::Sideboard], (Some(Sort::Color), None))),
        ("Sortera korten efter färg i fritt läge", (None, main(), (Some(Sort::Color), Some(Spread::Free)))),
        ("sortera i fritt läge", (None, main(), (None, Some(Spread::Free)))),
        ("sort the main deck by mana value in columns", (None, main(), (Some(Sort::Cost), Some(Spread::Columns)))),
        ("sort it as free", (None, main(), (None, Some(Spread::Free)))),
        ("sort by CMC", (None, vec![Part::Main], (Some(Sort::Cost), None))),
        ("sort main and sideboard by color", (None, vec![Part::Main, Part::Sideboard], (Some(Sort::Color), None))),
        ("sort all sections by mana value", (None, Part::ALL.to_vec(), (Some(Sort::Cost), None))),
        ("sort Mono Red by color", (of("Mono Red"), vec![Part::Main], (Some(Sort::Color), None))),
    ] {
        assert_eq!(asked(message), Some(wanted), "{message}");
    }
    for other in ["what sort of mana do I need?", "sort it out", "sort by rarity", "How is it sorted?", ""] {
        assert_eq!(asked(other), None, "{other}");
    }
}

/// The sort and the layout apart, one of them, and answers from before they
/// were two choices.
#[test]
fn an_answer_sorts_and_lays_out_apart_and_old_ones_mean_what_they_did() {
    use card::decks::{Sort, Spread};
    let (hand, columns, free) = (Sort::Custom, Spread::Columns, Spread::Free);
    for (action, from, to) in [
        (r#""sort": "color", "layout": "free""#, (Sort::Cost, columns), (Sort::Color, free)),
        (r#""sort": "color""#, (Sort::Cost, free), (Sort::Color, free)),
        (r#""layout": "free""#, (Sort::Color, columns), (Sort::Color, free)),
        (r#""layout": "columns""#, (hand, free), (hand, columns)),
        (r#""layout": "columns""#, (Sort::Color, columns), (Sort::Color, columns)),
        (r#""sort": "custom", "layout": "free""#, (Sort::Cost, columns), (hand, free)),
        (r#""sort": "mana value", "layout": null"#, (hand, free), (Sort::Cost, free)),
        // As before.
        (r#""sort": "free""#, (hand, columns), (hand, free)),
        (r#""sort": "columns""#, (hand, free), (hand, columns)),
        (r#""sort": "columns""#, (Sort::Cost, columns), (hand, columns)),
        (r#""sort": "custom""#, (Sort::Cost, columns), (hand, columns)),
        (r#""sort": "custom""#, (hand, free), (hand, columns)),
    ] {
        let action: serde_json::Value = serde_json::from_str(&format!("{{{action}}}")).unwrap();
        assert_eq!(sorting::asked(&action).unwrap().of(from.0, from.1), to, "{action} from {from:?}");
    }
    let bad = |action: &str| sorting::asked(&serde_json::from_str(action).unwrap()).unwrap_err().to_string();
    assert!(bad(r#"{"sort": "color", "layout": "circle"}"#).contains("no layout circle"));
    assert!(bad(r#"{"sort": "rarity", "layout": "free"}"#).contains("no sort rarity"));
}

#[test]
fn a_sort_is_one_change_and_one_there_already_is_said() {
    use card::decks::Sort;
    let (_dir, library) = library();
    let play = context(&library, Some(BURN)).play.unwrap();
    let mut deck = library.deck(BURN).unwrap();
    deck.sideboard = vec!["2 BET:owl".into()];
    deck.sort_area(Part::Main, Sort::Custom, &play.pool.cards);
    library.save_deck(BURN, &deck).unwrap();
    // The request says how each section with cards is laid out.
    let text = prompt::user_prompt(&context(&library, Some(BURN)), &[], "Hello");
    let facts = "How its sections are laid out now: Main Deck arranged by hand (custom), in columns; Sideboard sorted by mana value, in columns\n";
    assert!(text.contains(facts), "{text}");

    let reply = answer(
        &library,
        r#"{"type": "sort_deck", "section": "all", "sort": "color"}, {"type": "add_cards", "cards": ["1 BET:owl"]}"#,
    );
    let edits = edits(&reply);
    let [edit] = edits.as_slice() else { panic!("{edits:?}") };
    let main = edit.changes.iter().find(|change| change.field == "Main Deck sort").unwrap();
    assert_eq!((main.before.as_deref(), main.after.as_deref()), (Some("Custom"), Some("Color")));
    let out = apply(library.root(), reply.actions.clone());
    assert!(out.applied[0].changes.contains(&"Sideboard sort Mana value → Color".to_owned()), "{:?}", out.applied[0]);
    let deck = library.deck(BURN).unwrap();
    assert!(Part::ALL.into_iter().all(|part| deck.layout.area(part).sort == Sort::Color));
    assert_eq!(deck.count_of(Part::Main, "BET:owl"), 1);

    // Freely, still sorted: told as the layout's change alone, and to the agent.
    let reply = answer(&library, r#"{"type": "sort_deck", "layout": "free"}"#);
    let out = apply(library.root(), reply.actions);
    assert_eq!(out.applied[0].changes, ["Main Deck layout Columns → Free"]);
    let text = prompt::user_prompt(&context(&library, Some(BURN)), &[], "Hello");
    assert!(text.contains("Main Deck sorted by color, laid out freely (free); Sideboard"), "{text}");

    // Already so: no change, and the answer says it; the rest is made.
    let reply = answer(&library, r#"{"type": "sort_deck", "sort": "color"}"#);
    assert!(reply.actions.is_empty() && reply.errors.is_empty(), "{reply:?}");
    assert_eq!(reply.text, "Done.\n\nThe Main Deck of Burn is already sorted by color.");
    let reply = answer(
        &library,
        r#"{"type": "sort_deck", "section": ["main", "sideboard"], "sort": "rarity"}, {"type": "sort_deck", "section": "hand", "sort": "color"}, {"type": "sort_deck"}"#,
    );
    assert!(reply.actions.is_empty());
    assert!(
        reply.errors[0].contains("no sort rarity") && reply.errors[1].contains("no section hand"),
        "{:?}",
        reply.errors
    );
    assert!(reply.errors[2].contains("no sort given"), "{:?}", reply.errors);
    // A deck the answer makes, named as a file is, sorted as asked.
    written(
        &library,
        r#"{"type": "create_deck", "name": "New.toml", "main": ["1 BET:owl"]},
           {"type": "sort_deck", "deck": "New.toml", "sort": "color"},
           {"type": "duplicate_deck", "deck": "Burn.toml", "name": "Copy.TOML"},
           {"type": "rename_deck", "deck": "Burn", "name": "Fire.toml"}"#,
    );
    assert_eq!(library.deck("ALP + BET/New").unwrap().layout.main.sort, Sort::Color);
    let mut keys: Vec<String> = library.all_deck_keys().into_iter().map(|(_, key)| key).collect();
    keys.sort();
    assert_eq!(keys, ["ALP + BET/Copy", "ALP + BET/Fire", "ALP + BET/New"]);
}

/// How long a request is in a library of many decks, with one of 60 cards
/// open: `-- --ignored --nocapture a_big_librarys_request_is_measured`.
#[test]
#[ignore = "prints sizes"]
fn a_big_librarys_request_is_measured() {
    let (_dir, library) = library();
    for n in 0..200 {
        let dir = ["", "Aggro", "Control/Blue"][n % 3];
        library.new_deck_in("ALP + BET", dir, &format!("Deck number {n}")).unwrap();
    }
    for (what, open) in [("a deck open", Some(BURN)), ("none open", None)] {
        for message in ["Is it any good?", "restore the deck Burn from the archive"] {
            let text = prompt::user_prompt(&context(&library, open), &[], message);
            println!("{what}, {message:?}: {} characters", text.chars().count());
        }
    }
    println!("the instructions: {} characters", system_prompt(true).chars().count());
}

#[test]
fn the_instructions_say_which_decks_it_sees_and_what_undo_leaves() {
    let text = system_prompt(false);
    assert!(text.contains("Of any other deck you see only its name and size") && text.contains("never guess"));
    assert!(text.contains("can undo the answer (a comment a flag posted stays)"));
    let set = prompt::SYSTEM_PROMPT;
    assert!(set.contains("Each becomes the card's art as it arrives") && !set.contains("the user picks one"));
    assert!(set.contains("images it generated and the art they replaced stay as they are"));
}

/// Suggest Lands is the button's, to 60 or the total asked for, and says
/// when it can't be that.
#[test]
fn suggested_lands_are_the_buttons() {
    let (_dir, library) = library();
    let cards = context(&library, Some(BURN)).play.unwrap().pool.cards.clone();
    let suggested = |deck: &DeckFile, total: usize| card::decks::suggest_basics(deck, &cards, total);
    let deck = library.deck(BURN).unwrap();
    let wanted = suggested(&deck, 60);
    assert_ne!(wanted, deck.basics);
    written(&library, r#"{"type": "suggest_lands"}"#);
    let now = library.deck(BURN).unwrap();
    assert_eq!((now.basics, now.main_count()), (wanted, 60));
    let reply = answer(&library, r#"{"type": "suggest_lands", "total": 60}"#);
    assert!(reply.actions.is_empty() && reply.errors.is_empty());
    assert_eq!(reply.text, "Done.\n\nBurn already has the lands Suggest Lands gives it (60 cards).");
    // After the answer's other changes, to another size.
    written(&library, r#"{"type": "add_cards", "cards": ["4 BET:owl"]}, {"type": "suggest_lands", "total": "40"}"#);
    let now = library.deck(BURN).unwrap();
    assert_eq!((now.main_count(), now.basics), (40, suggested(&now, 40)));
    assert!(now.basics.island > 0);
    // Too many cards already; no color; not a size.
    let reply = answer(&library, r#"{"type": "suggest_lands", "total": 10}"#);
    assert!(reply.text.contains("Burn has 12 cards without added basic lands, more than 10"), "{}", reply.text);
    let reply =
        answer(&library, r#"{"type": "create_deck", "name": "Empty"}, {"type": "suggest_lands", "deck": "Empty"}"#);
    assert!(reply.text.contains("The spells of Empty ask for no color"), "{}", reply.text);
    let reply = answer(&library, r#"{"type": "suggest_lands", "total": 0}, {"type": "suggest_lands", "total": 9000}"#);
    let refused = &edits(&reply)[0].refused;
    assert!(refused.len() == 2 && refused[0].contains("1 to 250 cards"), "{refused:?}");
    assert!(answer(&library, r#"{"type": "suggest_lands", "total": "many"}"#).errors[0].contains("isn't a number"));
}

#[test]
fn a_basic_land_by_its_name_is_the_formats_own() {
    let (dir, library) = library();
    let land = "name = 'Mountain'\ntype_line = 'Basic Land — Mountain'\n";
    fs::write(dir.path().join("Beta/card/mountain.toml"), land).unwrap();
    let has = || {
        let deck = library.deck(BURN).unwrap();
        (deck.basics.mountain, deck.count_of(Part::Main, "BET:mountain"))
    };
    let make = |actions: &str| {
        let reply = answer(&library, actions);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        apply(library.root(), reply.actions);
    };
    make(r#"{"type": "set_basics", "basics": {"mountain": 9, "forest": 2}}"#);
    assert_eq!(has(), (0, 9), "presets it had are the format's now");
    assert_eq!(library.deck(BURN).unwrap().basics.forest, 2, "no set has one");
    make(r#"{"type": "add_cards", "cards": ["2 Mountain"]}"#);
    assert_eq!(has(), (0, 11));
    make(r#"{"type": "remove_cards", "cards": ["3 Mountain"]}"#);
    assert_eq!(has(), (0, 8));
    make(r#"{"type": "move_cards", "to": "sideboard", "cards": ["1 Mountain"]}"#);
    assert_eq!((has(), library.deck(BURN).unwrap().count_of(Part::Sideboard, "BET:mountain")), ((0, 7), 1));
    let reply = answer(&library, r#"{"type": "remove_cards", "cards": ["30 Mountain"]}"#);
    assert!(edits(&reply)[0].refused[0].contains("has 7 Mountain, not 30"), "{:?}", edits(&reply)[0].refused);
    make(r#"{"type": "suggest_lands", "total": 60}"#);
    let deck = library.deck(BURN).unwrap();
    assert!(deck.main_count() == 60 && has().0 == 0 && has().1 > 0, "{:?}", deck.main);
}

#[test]
fn the_stub_suggests_lands_in_both_languages() {
    let (_dir, library) = library();
    let context = context(&library, Some(BURN));
    let play = context.play.as_ref().unwrap();
    for (message, main) in [
        ("suggest lands", 60),
        ("Suggest lands for Burn to 80 cards.", 80),
        ("föreslå länder", 60),
        ("föreslå länder till 40 kort", 40),
    ] {
        let reply = stub::reply(&context, play, message);
        apply(library.root(), reply.actions);
        assert_eq!(library.deck(BURN).unwrap().main_count(), main, "{message}");
        let mut deck = library.deck(BURN).unwrap();
        deck.basics = Default::default();
        library.save_deck(BURN, &deck).unwrap();
    }
    assert!(stub::reply(&context, play, "suggest lands for Nothing").actions.is_empty());
}
