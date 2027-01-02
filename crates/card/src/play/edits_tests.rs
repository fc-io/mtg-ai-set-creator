//! What the agent's changes do to the library, without a window.
use super::*;
use crate::play::Candidate;
use std::collections::BTreeMap;

const DRAGGED: &str = r#"name = "Burn"
notes = "Race."
main = ["4 ALP:bolt", "2 ALP:bear"]
sideboard = ["1 BET:owl"]
future = "kept"

[basics]
mountain = 20

[layout.main]
sort = "custom"
columns = [["ALP:bear"], [], ["ALP:bolt", { basic = "Mountain" }, { rune = 3 }]]
zoom = 2

[layout.sideboard]
sort = "free"
places = [{ card = "BET:owl", x = 140, y = 30 }]

[layout.tray]
open = true
"#;

/// A library with the sets Alpha and Beta, the collection ALP + BET and the
/// deck Burn in it, arranged by hand; the deck's key.
fn library() -> (tempfile::TempDir, Library, String) {
    let dir = tempfile::tempdir().unwrap();
    let set = |name: &str, code: &str, cards: &[(&str, &str)]| {
        let root = dir.path().join(name);
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
        for (id, text) in cards {
            std::fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
        }
        Candidate { path: root, name: name.into(), code: code.into() }
    };
    let bolt = "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'";
    let bear = "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'";
    let owl = "name='Owl'\nmana_cost='{1}{U}'\ntype_line='Creature — Bird'";
    let sets = [set("Alpha", "ALP", &[("bolt", bolt), ("bear", bear)]), set("Beta", "BET", &[("owl", owl)])];
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&sets).unwrap();
    let collection = library.new_collection(&["ALP".into(), "BET".into()], None).unwrap();
    let key = library.new_deck(&collection.folder, "Burn").unwrap();
    std::fs::write(library.root().join(deck_rel(&key)), DRAGGED).unwrap();
    library.commit(None).unwrap();
    (dir, library, key)
}

fn text(library: &Library, key: &str) -> String {
    std::fs::read_to_string(library.root().join(deck_rel(key))).unwrap()
}

fn edit(key: &str, ops: Vec<DeckOp>) -> PlayChange {
    PlayChange::EditDeck { key: key.into(), rename: None, ops }
}

fn main(card: &str, count: u32) -> DeckOp {
    DeckOp::Add { part: Part::Main, card: card.into(), count }
}

#[test]
fn steps_change_counts_and_refuse_what_isnt_there() {
    let mut deck = DeckFile::parse(DRAGGED).unwrap();
    main("ALP:bolt", 1).apply(&mut deck, [None; 3], &BTreeMap::new()).unwrap();
    assert_eq!(deck.count_of(Part::Main, "ALP:bolt"), 5);
    let to_side = |count| DeckOp::Move { from: Part::Main, to: Part::Sideboard, card: "ALP:bolt".into(), count };
    to_side(Some(2)).apply(&mut deck, [None; 3], &BTreeMap::new()).unwrap();
    assert_eq!((deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Sideboard, "ALP:bolt")), (3, 2));
    to_side(None).apply(&mut deck, [None; 3], &BTreeMap::new()).unwrap();
    assert_eq!((deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Sideboard, "ALP:bolt")), (0, 5));
    assert!(to_side(None).apply(&mut deck, [None; 3], &BTreeMap::new()).is_err(), "none left to move");
    // Basic lands are the added basics, of any section.
    DeckOp::Set { part: Part::Main, card: "Mountain".into(), count: 9 }
        .apply(&mut deck, [None; 3], &BTreeMap::new())
        .unwrap();
    DeckOp::Add { part: Part::Sideboard, card: "Forest".into(), count: 2 }
        .apply(&mut deck, [None; 3], &BTreeMap::new())
        .unwrap();
    assert_eq!((deck.basics.mountain, deck.side_basics.forest), (9, 2));
    let bad = [
        main("ALP:bear", 0),
        main("ALP:bear", MAX_COUNT),
        main("Mountain", u32::MAX),
        DeckOp::Remove { part: Part::Main, card: "ALP:bear".into(), count: Some(3) },
        DeckOp::Remove { part: Part::Main, card: "BET:owl".into(), count: None },
        DeckOp::Set { part: Part::Interest, card: "BET:owl".into(), count: MAX_COUNT + 1 },
        DeckOp::Move { from: Part::Main, to: Part::Main, card: "ALP:bear".into(), count: None },
    ];
    for op in bad {
        assert!(op.apply(&mut deck.clone(), [None; 3], &BTreeMap::new()).is_err(), "{op:?}");
    }
}

#[test]
fn an_edit_keeps_the_arrangement_and_what_it_doesnt_know() {
    let (_dir, library, key) = library();
    let ops = vec![
        main("BET:owl", 2),
        DeckOp::Remove { part: Part::Main, card: "ALP:bear".into(), count: Some(1) },
        DeckOp::Set { part: Part::Main, card: "Mountain".into(), count: 21 },
    ];
    let done = library.apply(&[edit(&key, ops)]).unwrap();
    assert_eq!(done, [Done::Updated { file: deck_rel(&key), before: DRAGGED.into() }]);
    let after: toml::Table = text(&library, &key).parse().unwrap();
    assert_eq!(after["future"].as_str(), Some("kept"));
    let layout = after["layout"].as_table().unwrap();
    assert_eq!(layout["tray"]["open"].as_bool(), Some(true));
    let main = layout["main"].as_table().unwrap();
    assert_eq!((main["sort"].as_str(), main["zoom"].as_integer()), (Some("custom"), Some(2)));
    let columns = main["columns"].as_array().unwrap();
    assert_eq!(columns[0].as_array().unwrap()[0].as_str(), Some("ALP:bear"), "where it was dragged: {columns:?}");
    assert!(columns[2].to_string().contains("ALP:bolt") && columns[2].to_string().contains("rune"), "{columns:?}");
    assert!(columns.iter().any(|column| column.to_string().contains("BET:owl")), "the new card has a place");
    let place = &layout["sideboard"]["places"][0];
    assert_eq!((place["x"].as_integer(), place["y"].as_integer()), (Some(140), Some(30)));
    // Undone: the file as it was, to the byte.
    let (undone, left) = library.undo(&done);
    assert_eq!((undone.len(), left.len()), (1, 0));
    assert_eq!(text(&library, &key), DRAGGED);
}

#[test]
fn an_answer_is_made_whole_or_not_at_all_and_isnt_committed() {
    let (_dir, library, key) = library();
    let log = || library.collection_history("ALP + BET").unwrap().lock().unwrap().log(0, 50).unwrap();
    let versions = log().len();
    let bad = edit(&key, vec![DeckOp::Remove { part: Part::Main, card: "BET:owl".into(), count: None }]);
    let new =
        PlayChange::NewDeck { folder: "ALP + BET".into(), dir: String::new(), name: "New".into(), text: String::new() };
    let halted = library.apply(&[new.clone(), bad]).unwrap_err();
    assert!(halted.done.is_empty() && format!("{:#}", halted.error).contains("Burn"), "{halted:?}");
    assert_eq!(library.all_deck_keys().len(), 1, "nothing written");
    library.apply(&[new, edit(&key, vec![main("BET:owl", 1)])]).unwrap();
    assert_eq!(log().len(), versions, "the caller commits");
    let mark = crate::attribution::AgentMark::new("codex", "m", "Ann");
    library.commit_as(Some("Agent: both"), Some(&mark)).unwrap();
    let log = log();
    assert_eq!((log.len(), log[0].entry.message.as_str()), (versions + 1, "Agent: both"));
    assert_eq!(log[0].entry.author, crate::history::Author::Agent);
}

#[test]
fn renames_copies_and_the_archive_undo_together() {
    let (_dir, library, key) = library();
    let deck = library.deck(&key).unwrap();
    let copy = PlayChange::NewDeck {
        folder: "ALP + BET".into(),
        dir: String::new(),
        name: "Burn".into(),
        text: deck.to_toml(),
    };
    let rename = PlayChange::EditDeck { key: key.clone(), rename: Some("Fire".into()), ops: vec![main("BET:owl", 1)] };
    let done = library.apply(&[copy, rename]).unwrap();
    // The old deck was renamed first, so the new one has its name.
    let names = || {
        let mut keys: Vec<String> = library.all_deck_keys().into_iter().map(|(_, key)| key).collect();
        keys.sort();
        keys
    };
    assert_eq!(names(), ["ALP + BET/Burn", "ALP + BET/Fire"]);
    assert_eq!(library.deck("ALP + BET/Fire").unwrap().count_of(Part::Main, "BET:owl"), 1);
    let gone = library.apply(&[PlayChange::ArchiveDeck { key: "ALP + BET/Fire".into() }]).unwrap();
    assert_eq!(names(), ["ALP + BET/Burn"]);
    assert_eq!(library.deleted_decks().len(), 1);
    assert_eq!(library.undo(&gone).0, [Done::Created { file: deck_rel("ALP + BET/Fire") }]);
    assert_eq!(names(), ["ALP + BET/Burn", "ALP + BET/Fire"]);
    let (undone, left) = library.undo(&done);
    assert_eq!((undone.len(), left), (3, Vec::new()));
    assert_eq!(names(), ["ALP + BET/Burn"]);
    assert_eq!(text(&library, &key), DRAGGED);
    assert_eq!(library.deleted_decks().len(), 1, "the copy is in the archive, not gone");
}

#[test]
fn collections_are_made_and_change_their_sets_with_their_decks_edited() {
    let (_dir, library, key) = library();
    let changes = [
        edit(&key, vec![DeckOp::Remove { part: Part::Sideboard, card: "BET:owl".into(), count: None }]),
        PlayChange::NewDeck {
            folder: "BET".into(),
            dir: String::new(),
            name: "Birds".into(),
            text: "main = ['4 BET:owl']".into(),
        },
        PlayChange::NewCollection { folder: "BET".into(), name: None, sets: vec!["BET".into()] },
        PlayChange::FormatSets { folder: "ALP + BET".into(), sets: vec!["ALP".into()] },
    ];
    let done = library.apply(&changes).unwrap();
    // Named after its sets, so its folder follows, and its deck with it.
    assert_eq!(library.collection("ALP").unwrap().format.sets, ["ALP"]);
    assert!(library.collection("ALP + BET").is_err());
    assert_eq!(library.deck("ALP/Burn").unwrap().sideboard_count(), 0);
    assert_eq!(library.deck("BET/Birds").unwrap().main_count(), 4);
    let (_, left) = library.undo(&done);
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(library.collection("ALP + BET").unwrap().format.sets, ["ALP", "BET"]);
    assert_eq!(library.collections().0.list.len(), 1);
    assert_eq!(text(&library, &key), DRAGGED);
    // A collection that has another deck by now stays.
    let done = library.apply(&changes[2..3]).unwrap();
    library.new_deck("BET", "Mine").unwrap();
    let (undone, left) = library.undo(&done);
    assert!(undone.is_empty() && left[0].contains("other decks"), "{left:?}");
    assert!(library.collection("BET").is_ok());
    let unknown = PlayChange::NewCollection { folder: "X".into(), name: None, sets: vec!["XXX".into()] };
    assert!(library.apply(&[unknown]).is_err());
}

#[test]
fn nothing_outside_the_library_is_written() {
    let (dir, library, key) = library();
    let outside = dir.path().join("Alpha/card/bolt.toml");
    let before = std::fs::read_to_string(&outside).unwrap();
    let absolute = outside.to_string_lossy().into_owned();
    for rel in [
        "../Alpha/card/bolt.toml",
        "collections/../../Alpha/card/bolt.toml",
        "collections/ALP + BET/decks/../../../../Alpha/card/bolt.toml",
        "collections/../decks/x.toml",
        absolute.as_str(),
        "/etc/hosts",
        "sets.toml",
        "games/1.json",
        "decks/old.toml",
        "collections/ALP + BET/decks/.hidden.toml",
        "",
    ] {
        assert!(library.own_file(rel).is_err(), "{rel}");
    }
    for key in
        ["../../Alpha/card/bolt", "ALP + BET/../../../Alpha/card/bolt", "..", "../x", &absolute, "ALP + BET/../Burn"]
    {
        assert!(library.apply(&[edit(key, vec![main("BET:owl", 1)])]).is_err(), "{key}");
        assert!(library.apply(&[PlayChange::ArchiveDeck { key: key.into() }]).is_err(), "{key}");
    }
    for folder in ["..", "../Alpha", "/tmp", "ALP + BET/decks", ""] {
        let new =
            PlayChange::NewDeck { folder: folder.into(), dir: String::new(), name: "X".into(), text: String::new() };
        assert!(library.apply(&[new]).is_err(), "{folder}");
        let sets = PlayChange::FormatSets { folder: folder.into(), sets: vec!["ALP".into()] };
        assert!(library.apply(&[sets]).is_err(), "{folder}");
    }
    // A name is only ever a name: its file is in the collection's folder.
    let named = |name: &str| PlayChange::NewDeck {
        folder: "ALP + BET".into(),
        dir: String::new(),
        name: name.into(),
        text: String::new(),
    };
    let done = library.apply(&[named("../../../Alpha/card/bolt"), named("/etc/passwd")]).unwrap();
    for done in &done {
        let Done::Created { file } = done else { panic!("{done:?}") };
        let path = library.root().join(file);
        assert_eq!(path.parent().unwrap(), library.root().join("collections/ALP + BET/decks"), "{file}");
        assert!(path.is_file());
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), before);
    assert!(library.deck(&key).is_ok());
    // A stored answer's Undo is held to the same.
    let planted = Done::Updated { file: "../Alpha/card/bolt.toml".into(), before: "gone".into() };
    let (undone, left) = library.undo(&[planted]);
    assert!(undone.is_empty() && left.len() == 1);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn a_link_is_never_written_through() {
    use std::os::unix::fs::symlink;
    let (dir, library, key) = library();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("Stolen.toml"), DRAGGED).unwrap();
    // A deck that is a link.
    let decks = library.root().join("collections/ALP + BET/decks");
    symlink(outside.join("Stolen.toml"), decks.join("Link.toml")).unwrap();
    assert!(library.apply(&[edit("ALP + BET/Link", vec![main("BET:owl", 1)])]).is_err());
    assert!(library.apply(&[PlayChange::ArchiveDeck { key: "ALP + BET/Link".into() }]).is_err());
    // A collection whose decks folder is one.
    library.new_collection(&["ALP".into()], Some("Linked")).unwrap();
    let linked = library.root().join("collections/Linked/decks");
    std::fs::remove_dir_all(&linked).unwrap();
    symlink(&outside, &linked).unwrap();
    let new =
        PlayChange::NewDeck { folder: "Linked".into(), dir: String::new(), name: "New".into(), text: String::new() };
    assert!(library.apply(&[new]).is_err());
    assert!(library.apply(&[edit("Linked/Stolen", vec![main("BET:owl", 1)])]).is_err());
    // A collection's folder that is one.
    symlink(&outside, library.root().join("collections/Away")).unwrap();
    std::fs::write(outside.join("format.toml"), "name = 'Away'\nsets = ['ALP']\n").unwrap();
    let new =
        PlayChange::NewDeck { folder: "Away".into(), dir: String::new(), name: "New".into(), text: String::new() };
    assert!(library.apply(&[new]).is_err());
    let sets = PlayChange::FormatSets { folder: "Away".into(), sets: vec!["BET".into()] };
    assert!(library.apply(&[sets]).is_err());
    assert_eq!(std::fs::read_to_string(outside.join("Stolen.toml")).unwrap(), DRAGGED);
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 2, "nothing made there");
    assert!(library.deck(&key).is_ok());
}

/// A sort is what the deck builder's dropdown makes of the same deck, from
/// columns and from free, and undone to the byte.
#[test]
fn a_sort_is_the_deck_builders_and_undoes() {
    let (_dir, library, key) = library();
    let cards = Pool::load_unstamped(&library.sets().0, &["ALP".into(), "BET".into()]);
    let (cost, color, custom) = (Some(Sort::Cost), Some(Sort::Color), Some(Sort::Custom));
    for (part, sort, spread) in [
        (Part::Main, cost, None),
        (Part::Main, color, None),
        (Part::Main, None, Some(Spread::Free)),
        (Part::Main, color, Some(Spread::Free)),
        (Part::Sideboard, custom, None),
        (Part::Sideboard, custom, Some(Spread::Free)),
        (Part::Sideboard, cost, None),
    ] {
        let mut sorted = library.deck(&key).unwrap();
        sorted.arrange(part, sort, spread, None, &cards.cards);
        let done = library.apply(&[edit(&key, vec![DeckOp::Sort { part, sort, spread, across: None }])]).unwrap();
        assert_eq!(done, [Done::Updated { file: deck_rel(&key), before: DRAGGED.into() }]);
        assert_eq!(library.deck(&key).unwrap().to_toml(), sorted.to_toml(), "{part:?} {sort:?} {spread:?}");
        let (_, left) = library.undo(&done);
        assert_eq!((text(&library, &key), left), (DRAGGED.to_owned(), Vec::new()));
    }
    // As it is already: nothing is written.
    let by_cost =
        || edit(&key, vec![DeckOp::Sort { part: Part::Main, sort: Some(Sort::Cost), spread: None, across: None }]);
    library.apply(&[by_cost()]).unwrap();
    assert_eq!(library.apply(&[by_cost()]).unwrap(), []);
}

/// Kept in a chat by a version whose one dropdown had Free as a sort.
#[test]
fn a_sort_step_of_an_older_version_reads() {
    let step = |json: &str| serde_json::from_str::<DeckOp>(json).unwrap();
    let sort = |sort, spread| DeckOp::Sort { part: Part::Main, sort, spread, across: None };
    assert_eq!(step(r#"{"op":"sort","part":"main","sort":"color"}"#), sort(Some(Sort::Color), None));
    assert_eq!(step(r#"{"op":"sort","part":"main","sort":"free"}"#), sort(None, None));
    let now = sort(Some(Sort::Color), Some(Spread::Free));
    assert_eq!(step(&serde_json::to_string(&now).unwrap()), now);
}

/// Cards put in places are one step, kept in the chat as it is, on the deck
/// as it is by then; what isn't there by then stops the whole answer.
#[test]
fn cards_are_put_in_places_as_a_step() {
    let (_dir, library, key) = library();
    let before = library.deck(&key).unwrap();
    let card = before.lines(Part::Main).0[0].key();
    let place = |card: &str, column| DeckOp::Place {
        part: Part::Main,
        places: vec![PlaceCards { cards: vec![(card.into(), None)], row: 0, column: Some(column) }],
        across: None,
    };
    let change = edit(&key, vec![place(&card, 9)]);
    let text = serde_json::to_string(&change).unwrap();
    assert_eq!(serde_json::from_str::<PlayChange>(&text).unwrap(), change);
    let done = library.apply(&[change]).unwrap();
    let deck = library.deck(&key).unwrap();
    let rows = deck.rows_shown(Part::Main, None, &BTreeMap::new());
    assert!(rows[0][9].iter().all(|slot| *slot == Slot::Card(card.clone())) && !rows[0][9].is_empty());
    assert_eq!(deck.counts(Part::Main), before.counts(Part::Main));
    library.undo(&done);
    assert!(library.deck(&key).unwrap().same_file(&before));
    let halted = library.apply(&[edit(&key, vec![place(&card, 9), place("SWE:gone", 1)])]).unwrap_err();
    assert!(halted.done.is_empty() && format!("{:#}", halted.error).contains("has no SWE:gone"));
}
