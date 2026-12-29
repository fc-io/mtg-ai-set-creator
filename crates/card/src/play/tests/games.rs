use super::*;
use crate::draft::Source;
use crate::game::{Action, Control, Player, SavedDeck};
use crate::play::GamesReport;
use std::collections::BTreeMap;

#[test]
fn keywords_merge_once_when_they_agree_and_keep_each_version_labeled_when_not() {
    let words = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let sets: Vec<(String, BTreeMap<String, String>)> = vec![
        ("SWE".into(), words(&[("Ward", "Counter it."), ("Flying", "Can't be blocked."), ("Quiet", "")])),
        ("DAN".into(), words(&[("ward", " Pay 2 life. "), ("Flying", "Can't be blocked."), ("Quiet", "Shh.")])),
        ("NOR".into(), words(&[("WARD", "Pay 2 life.")])),
    ];
    let merged = merge_keywords(&sets);
    assert_eq!(merged.keys().collect::<Vec<_>>(), ["Flying", "Quiet", "ward"], "first spelling in code order");
    assert_eq!(merged["ward"], "DAN, NOR: Pay 2 life.\n\nSWE: Counter it.");
    assert_eq!(merged["Flying"], "Can't be blocked.");
    assert_eq!(merged["Quiet"], "Shh.", "a set without text adds no version");
    assert_eq!(merge_keywords(&sets[..1]), sets[0].1, "one set's keywords are its own");
}

#[test]
fn a_constructed_game_is_created_saved_reloaded_and_played() {
    let (dir, library) = library();
    let swe = make_set(
        &dir.path().join("swe"),
        "Swedish Tales",
        "SWE",
        "[[keywords]]\nname = \"Ward\"\nreminder = \"Counter it.\"\n\n[[keywords]]\nname = \"Flying\"\nreminder = \"Can't be blocked.\"\n",
        &[
            ("shock", card("Shock", "Instant", "{R}")),
            ("bear", card("Bear", "Creature — Bear", "{1}{G}")),
            ("goblin", card("Goblin", "Token Creature — Goblin", "")),
        ],
    );
    let nor = make_set(
        &dir.path().join("nor"),
        "Norse",
        "NOR",
        "[[keywords]]\nname = \"ward\"\nreminder = \"Pay 2 life.\"\n\n[[keywords]]\nname = \"Flying\"\nreminder = \"Can't be blocked.\"\n",
        &[("troll", card("Troll", "Creature — Troll", "{B}"))],
    );
    library.register(&[candidate(&swe, "Swedish Tales", "SWE"), candidate(&nor, "Norse", "NOR")]).unwrap();
    let mut burn = deck("Burn", &["4 SWE:shock", "2 NOR:troll"]);
    burn.basics.mountain = 10;
    burn.notes = "Go face.".into();
    let mut green = deck("Green", &["4 SWE:bear"]);
    green.basics.forest = 10;
    library.save_deck(&f("burn"), &burn).unwrap();
    library.save_deck(&f("green"), &green).unwrap();
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages_in(&library, "F")[0], "Save deck Burn, save deck Green");

    let seats = [
        ConstructedSeat { deck: f("burn"), name: " Ann ".into(), control: Control::Human },
        ConstructedSeat { deck: f("green"), name: "Bo".into(), control: Control::Local },
    ];
    let game = library.new_constructed_game(seats, 1, 7, 1_000).unwrap();
    let saved = |stem: &str, name: &str| Some(SavedDeck { stem: stem.into(), name: name.into() });
    assert_eq!(game.players[0].saved_deck, saved("F/burn", "Burn"));
    assert_eq!(game.players[1].saved_deck, saved("F/green", "Green"));
    assert_eq!((game.players[0].name.as_str(), game.players[0].brief.as_str()), ("Ann", "Go face."));
    assert_eq!((game.players[1].control.clone(), game.first, game.players[0].deck.len()), (Control::Local, 1, 16));
    for stem in ["~set/SWE/shock", "~set/NOR/troll", "~set/SWE/bear", "~set/SWE/goblin", "~basic/mountain"] {
        assert!(game.cards.contains_key(stem), "{stem} is missing from {:?}", game.cards.keys());
    }
    assert_eq!(game.keywords["Flying"], "Can't be blocked.");
    assert_eq!(game.keywords["ward"], "NOR: Pay 2 life.\n\nSWE: Counter it.");
    assert_eq!(messages(&library)[0], "Start game Burn against Green");
    assert!(library.pending().unwrap().is_empty());

    let file = library.root().join(format!("games/{}.json", game.id));
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"saved_deck\""));
    let mut again = library.game(&game.id).unwrap();
    assert_eq!(again, game);
    assert_eq!(library.games().unwrap(), std::slice::from_ref(&game));

    again.act(0, Source::Human, Action::Draw { count: 1 }, 2_000).unwrap();
    library.save_game(&again).unwrap();
    assert_eq!(library.game(&game.id).unwrap().log.len(), game.log.len() + 1);
    assert_eq!(library.pending().unwrap(), [format!("games/{}.json", game.id)]);
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages(&library)[0], format!("Record game {}", game.id));

    // The deck changing later leaves the game as it was.
    library.save_deck(&f("burn"), &deck("Burn", &["1 SWE:bear"])).unwrap();
    assert_eq!(library.game(&game.id).unwrap().players[0].deck.len(), 16);
}

#[test]
fn a_player_without_a_saved_deck_is_written_as_before() {
    let json = serde_json::to_string(&Player::default()).unwrap();
    assert!(!json.contains("saved_deck"), "{json}");
    let read: Player = serde_json::from_str(r#"{"name":"Ann","control":"Human","deck":["x"]}"#).unwrap();
    assert_eq!(read.saved_deck, None);
}

/// A game of two decks of Forests, saved in the library's `games/`.
fn forest_game(library: &Library, seed: u64) -> crate::game::Game {
    let (stem, card) = crate::game::setup::basic(4);
    let deck = crate::game::setup::Deck {
        name: "Forests".into(),
        stems: vec![stem.clone(); 10],
        cards: BTreeMap::from([(stem, card)]),
        ..Default::default()
    };
    let seat = |name: &str| crate::game::setup::Seat { name: name.into(), control: Control::Human, deck: deck.clone() };
    let game =
        crate::game::setup::new_game(seed, 0, [seat("Ann"), seat("Bo")], BTreeMap::new(), BTreeMap::new(), None, 0);
    let game = game.unwrap();
    crate::game::store::save(library.root(), &game).unwrap();
    game
}

#[test]
fn a_broken_game_file_is_reported_and_never_hides_the_others() {
    let (_dir, library) = library();
    assert_eq!(library.games_report(), GamesReport::default());
    let (older, newer) = (forest_game(&library, 1), forest_game(&library, 2));
    let games = library.root().join("games");
    std::fs::write(games.join("broken.json"), "{ not json").unwrap();
    let mut renamed = serde_json::to_value(&older).unwrap();
    renamed["id"] = "other".into();
    std::fs::write(games.join("mismatch.json"), format!("{{\"version\":1,\"game\":{renamed}}}")).unwrap();
    std::fs::write(games.join(".x.partial"), "half").unwrap();
    std::fs::write(games.join(".hidden.json"), "half").unwrap();
    std::fs::write(games.join("notes.txt"), "mine").unwrap();
    std::fs::write(games.join("x y.json"), "{}").unwrap();

    let report = library.games_report();
    let ids: Vec<&str> = report.games.iter().map(|game| game.id.as_str()).collect();
    assert_eq!(ids, [newer.id.as_str(), older.id.as_str()], "newest first");
    let broken: Vec<&str> = report.broken.iter().map(|file| file.file.as_str()).collect();
    assert_eq!(broken, ["games/broken.json", "games/mismatch.json", "games/x y.json"]);
    assert!(report.broken[1].error.contains("does not match"), "{:?}", report.broken[1]);
    assert_eq!(library.games().unwrap(), report.games);
    assert!(crate::game::store::load(library.root()).is_err(), "the store's own list stops at the first");

    std::fs::remove_dir_all(&games).unwrap();
    std::fs::write(&games, "not a folder").unwrap();
    let report = library.games_report();
    assert!(report.games.is_empty() && report.broken[0].file == "games", "{report:?}");
}

#[test]
fn a_deleted_game_goes_to_the_archive_and_comes_back_under_its_own_id() {
    let (_dir, library) = library();
    let game = forest_game(&library, 3);
    std::fs::write(library.root().join("games/broken.json"), "{ not json").unwrap();
    library.save_deck(&f("burn"), &deck("Burn", &[])).unwrap();
    library.commit(None).unwrap().unwrap();

    let archived = library.delete_game(&game.id).unwrap();
    assert!(library.games_report().games.is_empty());
    assert_eq!(messages(&library)[0], "Delete game Ann against Bo");
    let deleted = library.deleted_games();
    assert_eq!((deleted.len(), deleted[0].card.as_deref()), (1, Some("Ann against Bo")));
    let broken = library.delete_game("broken").unwrap();
    assert_eq!(messages(&library)[0], "Delete game broken", "a file that doesn't read can go too");
    assert!(library.games_report().broken.is_empty());
    library.delete_deck(&f("burn")).unwrap();
    assert_eq!((library.deleted_games().len(), library.deleted_decks().len()), (2, 1), "decks and games apart");
    assert!(library.restore_deck(&archived).is_err() && library.restore_game(&library.deleted_decks()[0].id).is_err());

    assert_eq!(library.restore_game(&archived).unwrap(), game.id);
    assert_eq!(library.game(&game.id).unwrap(), game);
    assert_eq!(messages(&library)[0], "Restore game Ann against Bo");
    assert!(library.pending().unwrap().is_empty());
    assert!(library.restore_game(&archived).is_err(), "restored once");

    // A game with the same ID came back meanwhile: the archived one waits.
    let again = library.delete_game(&game.id).unwrap();
    crate::game::store::save(library.root(), &game).unwrap();
    let err = library.restore_game(&again).unwrap_err();
    assert!(format!("{err:#}").contains("in the library again"), "{err:#}");
    assert!(library.deleted_games().iter().any(|entry| entry.id == again));
    assert_eq!(library.restore_game(&broken).unwrap(), "broken");

    for bad in ["", "../x", "a/b", "x y", "nope", "CON", "com1"] {
        assert!(library.delete_game(bad).is_err(), "{bad:?}");
        assert!(library.restore_game(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn game_names_survive_reopening_and_restoring_without_changing_the_log() {
    let (_dir, library) = library();
    let original = forest_game(&library, 1);
    let other = forest_game(&library, 2);
    let id = &original.id;
    let name = "Åska / Round 2";
    library.rename_game(id, &format!("  {name}  ")).unwrap();
    let reopened = Library::open(library.root()).unwrap();
    let mut named = original.clone();
    named.custom_name = Some(name.into());
    assert_eq!(reopened.game(id).unwrap(), named);
    assert_eq!(reopened.active_games()[id], format!("{name} · Turn 1"));
    assert_eq!(reopened.game(&other.id).unwrap(), other);
    // A name isn't a file or a key. Even two identical labels remain independent.
    library.rename_game(&other.id, name).unwrap();
    assert!(library.save_game(&original).is_err());
    assert!(crate::game::store::rename(library.root(), &original, None).is_err());
    assert_eq!(library.game(id).unwrap(), named);
    let archived = library.delete_game(id).unwrap();
    assert!(library.rename_game(id, "Missing").is_err());
    assert_eq!(library.restore_game(&archived).unwrap(), *id);
    assert_eq!(library.game(id).unwrap(), named);
    library.rename_game(id, "  ").unwrap();
    assert_eq!(library.game(id).unwrap(), original);
    assert_eq!(library.game(&other.id).unwrap().display_name(), name);
}

#[test]
fn invalid_game_names_do_not_change_a_save() {
    let (_dir, library) = library();
    let game = forest_game(&library, 5);
    for title in ["a\nb", "two\tlines", &"å".repeat(81)] {
        assert!(library.rename_game(&game.id, title).is_err());
    }
    assert_eq!(library.game(&game.id).unwrap(), game);
}

#[test]
fn active_games_rebuild_from_logs_and_follow_close_reopen_delete_and_restore() {
    let (_dir, library) = library();
    let mut game = forest_game(&library, 1);
    let other = forest_game(&library, 2);
    let index = library.root().join(crate::play::ACTIVE_GAMES);
    let entry = index.join(format!("{}.resume", game.id));
    let active = library.active_games();
    assert_eq!(active.len(), 2);
    assert!(active[&game.id].starts_with("Ann vs Bo · Turn "));
    assert!(std::fs::read_to_string(&entry).unwrap().starts_with(&format!("games/{}.json\n", game.id)));
    game.close().unwrap();
    library.save_game(&game).unwrap();
    assert!(library.update_active_game(&game.id).is_none());
    assert!(!entry.exists());
    game.reopen().unwrap();
    library.save_game(&game).unwrap();
    assert!(library.update_active_game(&game.id).is_some());
    let archived = library.delete_game(&game.id).unwrap();
    assert_eq!(library.active_games().keys().collect::<Vec<_>>(), [&other.id]);
    assert!(!entry.exists());
    library.restore_game(&archived).unwrap();
    assert_eq!(library.active_games(), active);
    std::fs::remove_file(&entry).unwrap();
    assert_eq!(Library::open(library.root()).unwrap().active_games(), active);
    assert_eq!(library.game(&game.id).unwrap(), game);
    assert!(library.update_active_game("../../outside").is_none());
}

#[test]
fn finished_games_leave_active_games_but_keep_their_replay() {
    let (_dir, library) = library();
    let mut game = forest_game(&library, 9);
    assert!(library.active_games().contains_key(&game.id));
    game.act(0, Source::Human, Action::Concede, 2_000).unwrap();
    library.save_game(&game).unwrap();
    assert!(library.active_games().is_empty());
    assert_eq!(library.game(&game.id).unwrap(), game);
}
