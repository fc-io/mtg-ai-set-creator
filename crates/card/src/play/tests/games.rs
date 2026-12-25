use super::*;
use crate::draft::Source;
use crate::game::{Action, Control, Player, SavedDeck};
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
    library.save_deck("burn", &burn).unwrap();
    library.save_deck("green", &green).unwrap();
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages(&library)[0], "Save deck Burn, save deck Green");

    let seats = [
        ConstructedSeat { deck: "burn".into(), name: " Ann ".into(), control: Control::Human },
        ConstructedSeat { deck: "green".into(), name: "Bo".into(), control: Control::Local },
    ];
    let game = library.new_constructed_game(seats, 1, 7, 1_000).unwrap();
    let saved = |stem: &str, name: &str| Some(SavedDeck { stem: stem.into(), name: name.into() });
    assert_eq!(game.players[0].saved_deck, saved("burn", "Burn"));
    assert_eq!(game.players[1].saved_deck, saved("green", "Green"));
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
    library.save_deck("burn", &deck("Burn", &["1 SWE:bear"])).unwrap();
    assert_eq!(library.game(&game.id).unwrap().players[0].deck.len(), 16);
}

#[test]
fn a_player_without_a_saved_deck_is_written_as_before() {
    let json = serde_json::to_string(&Player::default()).unwrap();
    assert!(!json.contains("saved_deck"), "{json}");
    let read: Player = serde_json::from_str(r#"{"name":"Ann","control":"Human","deck":["x"]}"#).unwrap();
    assert_eq!(read.saved_deck, None);
}
