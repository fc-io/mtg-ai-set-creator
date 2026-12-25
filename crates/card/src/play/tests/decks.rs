use super::*;
use crate::mana::ManaColor;

/// A library knowing SWE (constructed) and NOR (not).
fn with_sets() -> (tempfile::TempDir, Library, Sets) {
    let (dir, library) = library();
    let swe = make_set(
        &dir.path().join("swe"),
        "Swedish Tales",
        "SWE",
        "",
        &[
            ("shock", card("Shock", "Instant", "{R}")),
            ("bear", card("Bear", "Creature — Bear", "{1}{G}")),
            ("goblin", card("Goblin", "Token Creature — Goblin", "")),
        ],
    );
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", card("Troll", "Creature", "{B}"))]);
    let mut nor = candidate(&nor, "Norse", "NOR");
    nor.constructed = false;
    let (sets, ..) = library.register(&[candidate(&swe, "Swedish Tales", "SWE"), nor]).unwrap();
    (dir, library, sets)
}

#[test]
fn decks_are_listed_with_counts_colors_and_hints() {
    let (_dir, library, sets) = with_sets();
    let pool = Pool::load(&sets);
    let mut burn = deck("Burn", &["4 SWE:shock", "2 SWE:missing", "1 SWE:bear"]);
    burn.basics.mountain = 20;
    burn.sideboard = vec!["2 SWE:shock".into()];
    library.save_deck("burn", &burn).unwrap();
    library.save_deck("unnamed", &deck("", &["1 SWE:goblin"])).unwrap();
    std::fs::write(library.root().join("decks/broken.toml"), "main = [").unwrap();
    let list = library.decks(&sets, &pool);
    assert_eq!(list.iter().map(|d| d.stem.as_str()).collect::<Vec<_>>(), ["broken", "burn", "unnamed"]);
    let [broken, burn, unnamed] = &list[..] else { unreachable!() };
    assert!(broken.error.is_some() && broken.main == 0, "{broken:?}");
    assert_eq!((burn.name.as_str(), burn.main, burn.sideboard), ("Burn", 27, 2));
    assert_eq!(burn.colors, [ManaColor::Red, ManaColor::Green], "WUBRG order");
    assert_eq!(burn.spells, 5, "the Shocks and the Bear: not the missing card nor the Mountains");
    assert!(burn.hints.iter().any(|h| h.contains("No card \"SWE:missing\"")), "{:?}", burn.hints);
    assert!(burn.hints.iter().any(|h| h.contains("at least 60")), "{:?}", burn.hints);
    assert_eq!(unnamed.name, "unnamed");
    assert!(unnamed.hints.iter().any(|h| h.contains("Goblin is a token")), "{:?}", unnamed.hints);

    // A deck file too big to be one is listed with an error, never read whole.
    std::fs::write(library.root().join("decks/huge.toml"), "#".repeat(2 << 20)).unwrap();
    let huge = library.decks(&sets, &pool).into_iter().find(|d| d.stem == "huge").unwrap();
    assert!(huge.error.is_some(), "{huge:?}");
}

#[test]
fn a_pool_lists_its_cards_and_knows_when_they_changed() {
    let (dir, _library, mut sets) = with_sets();
    let pool = Pool::load(&sets);
    let listed: Vec<(&str, &str, &str, bool)> = pool.iter().map(|c| (c.key, c.set, c.id, c.is_token())).collect();
    assert_eq!(
        listed,
        [
            ("SWE:bear", "SWE", "bear", false),
            ("SWE:goblin", "SWE", "goblin", true),
            ("SWE:shock", "SWE", "shock", false)
        ]
    );
    assert_eq!(pool.tokens().keys().collect::<Vec<_>>(), ["~set/SWE/goblin"]);
    assert!(!pool.is_stale(&sets));

    let shock = dir.path().join("swe/card/shock.toml");
    std::fs::write(&shock, card("Shock", "Instant", "{1}{R}")).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(&shock).unwrap().set_modified(later).unwrap();
    assert!(pool.is_stale(&sets), "a card edited in place");
    let pool = Pool::load(&sets);
    assert_eq!(pool.get("SWE:shock").unwrap().mana_cost.as_deref(), Some("{1}{R}"));

    std::fs::write(dir.path().join("swe/card/elk.toml"), card("Elk", "Creature", "{G}")).unwrap();
    assert!(pool.is_stale(&sets), "a card added");
    let pool = Pool::load(&sets);
    sets.set_constructed("NOR", true);
    assert!(pool.is_stale(&sets), "another set in the pool");
    assert!(Pool::load(&sets).get("NOR:troll").is_some());
}

#[test]
fn a_deck_naming_a_card_of_a_disabled_set_shows_one_hint_for_the_set() {
    let (dir, library, sets) = with_sets();
    let pool = Pool::load(&sets);
    assert_eq!(pool.iter().map(|c| c.set).collect::<std::collections::BTreeSet<_>>().len(), 1, "NOR is left out");
    let mixed = deck("Mixed", &["4 SWE:shock", "4 NOR:troll", "2 NOR:elk", "1 XYZ:thing", "1 plain"]);
    let summary = DeckSummary::of("mixed", &mixed, &sets, &pool);
    let hints = &summary.hints;
    assert!(hints.iter().any(|h| h == "Norse (NOR) isn't used for constructed: its cards are left out."), "{hints:?}");
    assert!(hints.iter().any(|h| h.starts_with("No set has the code XYZ")), "{hints:?}");
    assert!(!hints.iter().any(|h| h.contains("\"NOR:") || h.contains("\"XYZ:")), "one line per set: {hints:?}");
    assert!(hints.iter().any(|h| h.contains("No card \"plain\"")), "a card without a set code: {hints:?}");

    library.save_deck("mixed", &mixed).unwrap();
    library.save_deck("burn", &deck("Burn", &["4 SWE:shock"])).unwrap();
    let seats = |a: &str, b: &str| {
        [a, b].map(|deck| ConstructedSeat {
            deck: deck.into(),
            name: "Ann".into(),
            control: crate::game::Control::Human,
        })
    };
    let err = library.new_constructed_game(seats("burn", "mixed"), 0, 1, 0).unwrap_err();
    assert!(format!("{err:#}").contains("Can't play Mixed: Norse (NOR) isn't used for constructed"), "{err:#}");

    // A set whose folder is gone: a hint, never an error.
    std::fs::rename(dir.path().join("swe"), dir.path().join("elsewhere")).unwrap();
    let summary = DeckSummary::of("burn", &deck("Burn", &["4 SWE:shock"]), &sets, &Pool::load(&sets));
    assert_eq!(summary.hints[0], "The folder of Swedish Tales (SWE) is missing: its cards are left out.");
    assert!(library.new_constructed_game(seats("burn", "burn"), 0, 1, 0).is_err());
    assert!(crate::game::store::load(library.root()).unwrap().is_empty(), "no game was saved");
}

#[test]
fn deck_actions_are_committed_with_readable_messages() {
    let (_dir, library, _) = with_sets();
    let stem = library.new_deck(" Burn ").unwrap();
    assert_eq!(stem, "burn");
    assert!(library.new_deck("  ").is_err());
    let mut burn = library.deck(&stem).unwrap();
    burn.main.push("4 SWE:shock".into());
    library.save_deck(&stem, &burn).unwrap();
    assert_eq!(library.pending().unwrap(), ["decks/burn.toml"], "saving doesn't commit");
    library.commit(None).unwrap().unwrap();
    assert_eq!(library.commit(None).unwrap(), None, "nothing left");

    library.rename_deck(&stem, "Sligh").unwrap();
    assert_eq!(library.deck(&stem).unwrap().name, "Sligh", "the file keeps its stem");
    let copy = library.duplicate_deck(&stem, "Sligh copy").unwrap();
    assert_eq!(library.deck(&copy).unwrap().main, ["4 SWE:shock"]);
    let id = library.delete_deck(&stem).unwrap();
    assert!(!library.root().join("decks/burn.toml").exists());
    let deleted = library.deleted_decks();
    assert_eq!((deleted.len(), deleted[0].card.as_deref()), (1, Some("Sligh")));
    // Another deck takes the stem; the deleted one comes back beside it.
    assert_eq!(library.new_deck("Burn").unwrap(), "burn");
    let restored = library.restore_deck(&id).unwrap();
    assert_eq!(restored, "burn-2");
    assert_eq!(library.deck(&restored).unwrap().name, "Sligh");
    assert!(library.deleted_decks().is_empty());
    for bad in ["../x", "", ".", id.as_str()] {
        assert!(library.restore_deck(bad).is_err(), "{bad:?}");
    }
    assert!(library.delete_deck("../sets").is_err() && library.delete_deck("nope").is_err());
    assert_eq!(
        messages(&library)[..8],
        [
            "Restore deck Sligh",
            "Create deck Burn",
            "Delete deck Sligh",
            "Duplicate deck Sligh as Sligh copy",
            "Rename deck Burn to Sligh",
            "Save deck Burn",
            "Create deck Burn",
            "Add sets SWE, NOR",
        ]
        .map(String::from)
    );
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn a_deck_made_from_another_is_written_whole_or_not_at_all() {
    let (_dir, library, _) = with_sets();
    let mut edits = deck("Burn", &["4 SWE:shock"]);
    edits.notes = "Go face.".into();
    let (stem, written) = library.new_deck_from("Burn (your version)", &edits).unwrap();
    let made = library.deck(&stem).unwrap();
    assert_eq!(
        (made.name.as_str(), &made.main[..], made.notes.as_str()),
        ("Burn (your version)", &edits.main[..], "Go face.")
    );
    assert_eq!(written, made, "what it says it wrote is what reads back");
    assert_eq!(messages(&library)[0], "Create deck Burn (your version)");
    assert!(library.pending().unwrap().is_empty(), "one commit, with its cards");
    // A name over the limit is cut, at a character, in the file and in
    // what it says it wrote.
    let (long, written) = library.new_deck_from(&"ö".repeat(101), &edits).unwrap();
    assert_eq!((written.name.len(), library.deck(&long).unwrap()), (200, written));
    // Its file can't be written: no deck is made, not even an empty one.
    let blocker = library.root().join("decks/.burn_your_version_2.toml.tmp");
    std::fs::create_dir_all(&blocker).unwrap();
    let before = crate::decks::stems(library.root());
    assert!(library.new_deck_from("Burn (your version)", &edits).is_err());
    assert_eq!(crate::decks::stems(library.root()), before);
    assert!(library.new_deck_from(" ", &edits).is_err(), "a deck needs a name");
}

#[test]
fn unsaved_edits_are_kept_to_restore_and_said_once() {
    let (_dir, library, _) = with_sets();
    let stem = library.new_deck("Burn").unwrap();
    // The decks folder can't be written: the archive still can.
    let blocker = library.root().join("decks/.burn.toml.tmp");
    std::fs::create_dir_all(&blocker).unwrap();
    let name = library.keep_unsaved_deck(&stem, &deck("Burn", &["4 SWE:shock"])).unwrap();
    assert_eq!(name, "Burn (unsaved edits)");
    assert_eq!(library.deck(&stem).unwrap().main, Vec::<String>::new(), "the deck itself is left as it was");
    let said = library.take_unsaved_decks();
    assert_eq!(said.iter().map(|e| e.card.as_deref()).collect::<Vec<_>>(), [Some("Burn (unsaved edits)")]);
    assert!(library.take_unsaved_decks().is_empty(), "said once");
    std::fs::remove_dir(&blocker).unwrap();
    let restored = library.restore_deck(&said[0].id).unwrap();
    assert_ne!(restored, stem, "beside the deck, not over it");
    let deck = library.deck(&restored).unwrap();
    assert_eq!((deck.name.as_str(), &deck.main[..]), ("Burn (unsaved edits)", &["4 SWE:shock".to_owned()][..]));
    // A long name keeps its "(unsaved edits)" within the limit.
    let long = DeckFile::unsaved_name(&"ö".repeat(100));
    assert!(long.len() <= crate::decks::MAX_NAME && long.ends_with("ö (unsaved edits)"), "{long}");
}

#[test]
fn a_debounced_commit_takes_every_pending_library_file_and_nothing_else() {
    let (_dir, library, _) = with_sets();
    library.save_deck("a", &deck("Aggro", &[])).unwrap();
    library.save_deck("b", &deck("Brew", &[])).unwrap();
    library.save_deck_and_commit("a", &deck("Aggro", &["1 SWE:shock"])).unwrap();
    let history = library.history().unwrap();
    assert_eq!(last_files(&history), [('A', "decks/a.toml".to_owned())], "only that deck");
    assert_eq!(messages(&library)[0], "Save deck Aggro");

    std::fs::write(library.root().join("notes.txt"), "mine").unwrap();
    std::fs::write(library.root().join("decks/.c.toml.tmp"), "half").unwrap();
    std::fs::write(library.root().join("games/.x.partial"), "half").unwrap();
    library.save_deck("c", &deck("Control", &[])).unwrap();
    assert_eq!(library.pending().unwrap(), ["decks/b.toml", "decks/c.toml"]);
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages(&library)[0], "Save deck Brew, save deck Control");
    library.delete_deck("c").unwrap();
    std::fs::remove_file(library.root().join("decks/b.toml")).unwrap();
    library.commit(Some("Tidy up")).unwrap().unwrap();
    assert_eq!(last_files(&history), [('D', "decks/b.toml".to_owned())]);
    assert_eq!(messages(&library)[0], "Tidy up");
}
