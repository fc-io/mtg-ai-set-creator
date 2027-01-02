use super::*;
use crate::mana::ManaColor;

/// A library knowing SWE and NOR; the tests' pools are SWE's ([`swe`]).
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
    let nor = candidate(&nor, "Norse", "NOR");
    let (sets, ..) = library.register(&[candidate(&swe, "Swedish Tales", "SWE"), nor]).unwrap();
    (dir, library, sets)
}

fn swe() -> Vec<String> {
    codes(&["SWE"])
}

#[test]
fn decks_are_listed_with_counts_colors_and_hints() {
    let (_dir, library, sets) = with_sets();
    let pool = Pool::load(&sets, &swe());
    let mut burn = deck("Burn", &["4 SWE:shock", "2 SWE:missing", "1 SWE:bear"]);
    burn.basics.mountain = 20;
    burn.sideboard = vec!["2 SWE:shock".into()];
    library.save_deck(&f("burn"), &burn).unwrap();
    library.save_deck(&f("unnamed"), &deck("", &["1 SWE:goblin"])).unwrap();
    std::fs::write(library.root().join(f_rel("broken")), "main = [").unwrap();
    let list = library.collection_decks("F", &sets, &pool);
    assert_eq!(list.iter().map(|d| d.stem.as_str()).collect::<Vec<_>>(), ["F/broken", "F/burn", "F/unnamed"]);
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
    std::fs::write(library.root().join(f_rel("huge")), "#".repeat(2 << 20)).unwrap();
    let huge = library.collection_decks("F", &sets, &pool).into_iter().find(|d| d.stem == "F/huge").unwrap();
    assert!(huge.error.is_some(), "{huge:?}");
}

/// Summing up every collection's decks (the sidebar's read of the library)
/// reads the cards they name and no other: none at all for a collection
/// without decks, however big its sets.
#[test]
fn every_decks_summary_reads_only_the_cards_it_names() {
    use crate::game::setup::{NAMED_READS, SET_READS};
    let (_dir, library, sets) = with_sets();
    let empty = library.new_collection(&codes(&["SWE", "NOR"]), Some("Empty")).unwrap().folder;
    let folder = library.new_collection(&swe(), Some("Burn")).unwrap().folder;
    let mut burn = deck("Burn", &["4 SWE:shock", "2 SWE:missing", "1 NOR:troll"]);
    burn.sideboard = vec!["2 SWE:goblin".into()];
    library.save_deck(&deck_key(&folder, "burn"), &burn).unwrap();
    let whole = library.collection_decks(&folder, &sets, &Pool::load(&sets, &swe()));
    SET_READS.set(0);
    NAMED_READS.set(0);
    let all = library.all_decks(&sets);
    assert_eq!(SET_READS.get(), 0, "no set is read whole");
    assert_eq!(NAMED_READS.get(), 2, "Shock and Goblin: SWE:missing has no file, NOR isn't the collection's");
    let summed: Vec<DeckSummary> = all.iter().filter(|(c, _)| c.folder == folder).map(|(_, d)| d.clone()).collect();
    assert_eq!(summed, whole, "as against the collection's whole pool");
    assert!(summed[0].hints.iter().any(|h| h.contains("Goblin is a token")), "{:?}", summed[0].hints);
    assert!(all.iter().all(|(c, _)| c.folder != empty));
}

#[test]
fn a_pool_lists_its_cards_and_knows_when_they_changed() {
    let (dir, _library, sets) = with_sets();
    let pool = Pool::load(&sets, &swe());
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
    let pool = Pool::load(&sets, &swe());
    assert_eq!(pool.get("SWE:shock").unwrap().mana_cost.as_deref(), Some("{1}{R}"));

    std::fs::write(dir.path().join("swe/card/elk.toml"), card("Elk", "Creature", "{G}")).unwrap();
    assert!(pool.is_stale(&sets), "a card added");
    assert!(Pool::load(&sets, &codes(&["SWE", "NOR"])).get("NOR:troll").is_some(), "a pool of both sets");
    assert_eq!(pool.codes(), ["SWE"]);
}

/// Sets the time of SWE's card folder and of every card file in it to
/// `time`: as a change made in the same grain as the last leaves them.
#[cfg(unix)]
fn swe_times(dir: &Path, time: std::time::SystemTime) {
    let cards = dir.join("swe/card");
    crate::folders::test_clock::set_folder_times(&cards, time);
    for file in crate::folders::files_under(&cards) {
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    }
}

/// A time some way into a second (a disk with fine times), an hour ago.
#[cfg(unix)]
fn a_fine_time() -> std::time::SystemTime {
    std::time::SystemTime::now() - std::time::Duration::from_secs(3600) + std::time::Duration::from_millis(123)
}

#[cfg(unix)]
fn content_reads() -> usize {
    crate::play::pool::CONTENT_READS.with(std::cell::Cell::get)
}

/// A card edited in place, renamed, or added with another removed, in the
/// same grain as the pool was read (on Windows within a few milliseconds;
/// on a FAT or HFS+ disk in the same second), leaves every time and count
/// as it was: imitated by putting the times back. The pool is stale at
/// once, and a pool just read isn't.
#[cfg(unix)]
#[test]
fn a_card_changed_in_the_same_grain_as_the_pool_read_makes_it_stale() {
    use crate::folders::test_clock::pin;
    let (dir, _library, sets) = with_sets();
    let tick = a_fine_time();
    pin();
    swe_times(dir.path(), tick);
    let pool = Pool::load(&sets, &swe());
    assert!(!pool.is_stale(&sets), "just read");
    let shock = dir.path().join("swe/card/shock.toml");
    // The same length: only the contents tell.
    std::fs::write(&shock, card("Shock", "Instant", "{G}")).unwrap();
    swe_times(dir.path(), tick);
    assert!(pool.is_stale(&sets), "a card edited in place");
    let pool = Pool::load(&sets, &swe());
    assert_eq!(pool.get("SWE:shock").unwrap().mana_cost.as_deref(), Some("{G}"));
    assert!(!pool.is_stale(&sets));
    std::fs::rename(dir.path().join("swe/card/bear.toml"), dir.path().join("swe/card/bruin.toml")).unwrap();
    swe_times(dir.path(), tick);
    assert!(pool.is_stale(&sets), "a card renamed");
    let pool = Pool::load(&sets, &swe());
    std::fs::remove_file(dir.path().join("swe/card/bruin.toml")).unwrap();
    std::fs::write(dir.path().join("swe/card/elk.toml"), card("Elk", "Creature", "{G}")).unwrap();
    swe_times(dir.path(), tick);
    assert!(pool.is_stale(&sets), "one card removed, another added");
}

/// After a pool is read, a check reads the card files; once past the
/// window, once more, then never: a `stat` per card file, as before,
/// whatever the files' times.
#[cfg(unix)]
#[test]
fn a_settled_pool_reads_no_card_file_to_check() {
    use crate::folders::test_clock::{ahead, pin};
    let (dir, _library, sets) = with_sets();
    let tick = a_fine_time();
    pin();
    swe_times(dir.path(), tick);
    let pool = Pool::load(&sets, &swe());
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    assert_eq!(content_reads() - before, 1, "in the window");
    ahead(crate::folders::COARSE_WINDOW);
    assert!(!pool.is_stale(&sets));
    assert_eq!(content_reads() - before, 2, "once past it");
    for _ in 0..5 {
        assert!(!pool.is_stale(&sets));
    }
    assert_eq!(content_reads() - before, 2, "then never");
    // Old files (the app's start, a share whose server's clock is behind):
    // read in the window too, once past it, then never.
    pin();
    swe_times(dir.path(), tick - std::time::Duration::from_secs(24 * 3600));
    let pool = Pool::load(&sets, &swe());
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    ahead(crate::folders::COARSE_WINDOW);
    for _ in 0..5 {
        assert!(!pool.is_stale(&sets));
    }
    assert_eq!(content_reads() - before, 2, "old files: in the window, and once past it");
}

/// Card times far ahead of this computer's clock (a share whose server's
/// clock is ahead) are racy only for the window after a read; a change
/// there, its times moving on, is still seen.
#[cfg(unix)]
#[test]
fn card_times_far_ahead_cost_reads_only_in_the_window() {
    use crate::folders::test_clock::{ahead, pin};
    let (dir, _library, sets) = with_sets();
    let now = a_fine_time();
    pin();
    let server = now + std::time::Duration::from_secs(24 * 3600);
    swe_times(dir.path(), server);
    let pool = Pool::load(&sets, &swe());
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    ahead(crate::folders::COARSE_WINDOW);
    for _ in 0..5 {
        assert!(!pool.is_stale(&sets));
    }
    assert_eq!(content_reads() - before, 2, "in the window, and once past it");
    std::fs::write(dir.path().join("swe/card/shock.toml"), card("Shock", "Instant", "{G}")).unwrap();
    swe_times(dir.path(), server + std::time::Duration::from_secs(3));
    assert!(pool.is_stale(&sets));
}

/// Card times a day behind this computer's clock (a share whose server's
/// clock is behind): a card edited in place in the same grain right after
/// the pool was read, its times put back, makes the pool stale at once.
#[cfg(unix)]
#[test]
fn a_card_edited_on_a_share_whose_clock_is_behind_makes_the_pool_stale() {
    use crate::folders::test_clock::pin;
    let (dir, _library, sets) = with_sets();
    pin();
    let server = a_fine_time() - std::time::Duration::from_secs(24 * 3600);
    swe_times(dir.path(), server);
    let pool = Pool::load(&sets, &swe());
    assert!(!pool.is_stale(&sets));
    std::fs::write(dir.path().join("swe/card/shock.toml"), card("Shock", "Instant", "{G}")).unwrap();
    swe_times(dir.path(), server);
    assert!(pool.is_stale(&sets), "a card edited in place");
}

/// One card file on a whole second among fine times (copied from a FAT or
/// HFS+ stick): the coarse window, so an edit 0.1 to 2 s after the read in
/// the same grain is seen.
#[cfg(unix)]
#[test]
fn one_whole_second_card_file_gives_the_pool_the_coarse_window() {
    use crate::folders::test_clock::{ahead, pin};
    let (dir, _library, sets) = with_sets();
    pin();
    let fine = a_fine_time();
    let whole = std::time::UNIX_EPOCH
        + std::time::Duration::from_secs(fine.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    let shock = dir.path().join("swe/card/shock.toml");
    let times = || {
        swe_times(dir.path(), fine);
        std::fs::File::options().write(true).open(&shock).unwrap().set_modified(whole).unwrap();
    };
    times();
    let pool = Pool::load(&sets, &swe());
    ahead(crate::folders::FINE_WINDOW + std::time::Duration::from_millis(400));
    assert!(!pool.is_stale(&sets));
    std::fs::write(&shock, card("Shock", "Instant", "{G}")).unwrap();
    times();
    assert!(pool.is_stale(&sets), "edited in the same second");
}

/// A pool read without a stamp has the same cards, takes no stamp (no
/// card file read for one: each read once, by the pool), and is always
/// stale, as it can't tell.
#[test]
fn a_pool_read_without_a_stamp_reads_each_card_once_and_is_always_stale() {
    let (_dir, _library, sets) = with_sets();
    let before = crate::play::pool::CONTENT_READS.with(std::cell::Cell::get);
    let once = Pool::load_unstamped(&sets, &swe());
    assert_eq!(crate::play::pool::CONTENT_READS.with(std::cell::Cell::get), before, "no card file read for a stamp");
    let stamped = Pool::load(&sets, &swe());
    assert!(crate::play::pool::CONTENT_READS.with(std::cell::Cell::get) > before, "a load's stamp reads them");
    assert_eq!(once.cards, stamped.cards);
    assert!(once.is_stale(&sets), "can't tell: always stale");
    assert!(!stamped.is_stale(&sets));
}

/// A named pipe in a set's card folder, named as a card or not: the pool
/// is read and asked whether stale without opening it (either would wait
/// for a writer for ever), as the pool's own read skips it.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_card_folder_is_never_opened_for_the_stamp() {
    let (dir, _library, sets) = with_sets();
    for name in ["pipe.toml", "notes.fifo"] {
        let fifo = dir.path().join("swe/card").join(name);
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    }
    let pool = Pool::load(&sets, &swe());
    assert!(pool.get("SWE:shock").is_some());
    assert!(!pool.is_stale(&sets));
    crate::folders::test_clock::ahead(crate::folders::COARSE_WINDOW);
    assert!(!pool.is_stale(&sets));
}

#[test]
fn a_deck_naming_a_card_of_an_unknown_set_shows_one_hint_for_the_set() {
    let (dir, library, sets) = with_sets();
    let pool = Pool::load(&sets, &swe());
    assert_eq!(pool.iter().map(|c| c.set).collect::<std::collections::BTreeSet<_>>().len(), 1, "NOR is left out");
    let mixed = deck("Mixed", &["4 SWE:shock", "4 NOR:troll", "1 XYZ:thing", "1 plain"]);
    let summary = DeckSummary::of("F/mixed", &mixed, &sets, &pool);
    let hints = &summary.hints;
    assert!(hints.iter().any(|h| h.starts_with("No set has the code XYZ")), "{hints:?}");
    assert!(!hints.iter().any(|h| h.contains("\"XYZ:")), "one line per set: {hints:?}");
    assert!(hints.iter().any(|h| h.contains("No card \"plain\"")), "a card without a set code: {hints:?}");
    assert_eq!(summary.name, "Mixed");

    library.save_deck(&f("mixed"), &mixed).unwrap();
    library.save_deck(&f("burn"), &deck("Burn", &["4 SWE:shock"])).unwrap();
    let seats = |a: &str, b: &str| {
        [a, b].map(|deck| ConstructedSeat { deck: f(deck), name: "Ann".into(), control: crate::game::Control::Human })
    };
    let err = library.new_constructed_game(seats("burn", "mixed"), 0, 1, 0).unwrap_err();
    assert!(format!("{err:#}").contains("Can't play Mixed: No set has the code XYZ"), "{err:#}");

    // A set whose folder is gone: a hint, never an error.
    std::fs::rename(dir.path().join("swe"), dir.path().join("elsewhere")).unwrap();
    let summary = DeckSummary::of("F/burn", &deck("Burn", &["4 SWE:shock"]), &sets, &Pool::load(&sets, &swe()));
    assert_eq!(
        summary.hints[0],
        "The folder of Swedish Tales (SWE) is missing. Its cards stay in the deck, but the deck can't be played until you have the set."
    );
    assert!(library.new_constructed_game(seats("burn", "burn"), 0, 1, 0).is_err());
    assert!(crate::game::store::load(library.root()).unwrap().is_empty(), "no game was saved");
}

#[test]
fn deck_actions_are_committed_with_readable_messages() {
    let (_dir, library, _) = with_sets();
    let key = library.new_deck("F", " Burn ").unwrap();
    assert_eq!(key, "F/Burn", "the file is named after the deck");
    assert!(library.new_deck("F", "  ").is_err());
    let mut burn = library.deck(&key).unwrap();
    burn.main.push("4 SWE:shock".into());
    library.save_deck(&key, &burn).unwrap();
    assert_eq!(library.pending().unwrap(), [f_rel("Burn")], "saving doesn't commit");
    library.commit(None).unwrap().unwrap();
    assert_eq!(library.commit(None).unwrap(), None, "nothing left");

    let key = library.rename_deck(&key, "Sligh").unwrap();
    assert_eq!(key, "F/Sligh", "the file follows the name");
    assert!(!library.root().join(f_rel("Burn")).exists());
    assert_eq!(library.deck(&key).unwrap().name, "Sligh");
    assert_eq!(library.rename_deck(&key, "sligh").unwrap(), "F/sligh", "a change of case only");
    let key = library.rename_deck("F/sligh", "Sligh").unwrap();
    let copy = library.duplicate_deck(&key, "Sligh copy").unwrap();
    assert_eq!(copy, "F/Sligh copy");
    assert_eq!(library.deck(&copy).unwrap().main, ["4 SWE:shock"]);
    let id = library.delete_deck(&key).unwrap();
    assert!(!library.root().join(f_rel("Sligh")).exists());
    let deleted = library.deleted_decks();
    assert_eq!((deleted.len(), deleted[0].card.as_deref()), (1, Some("Sligh")));
    // Another deck takes the file's name; the deleted one comes back beside it.
    assert_eq!(library.new_deck("F", "Sligh").unwrap(), "F/Sligh");
    let restored = library.restore_deck(&id).unwrap();
    assert_ne!(restored, "F/Sligh");
    assert!(restored.starts_with("F/Sligh"), "{restored}");
    assert_eq!(library.deck(&restored).unwrap().name, "Sligh");
    assert!(library.deleted_decks().is_empty());
    for bad in ["../x", "", ".", id.as_str()] {
        assert!(library.restore_deck(bad).is_err(), "{bad:?}");
    }
    assert!(library.delete_deck("F/../sets").is_err() && library.delete_deck("F/nope").is_err());
    assert_eq!(
        messages_in(&library, "F"),
        [
            "Restore deck Sligh",
            "Create deck Sligh",
            "Delete deck Sligh",
            "Duplicate deck Sligh as Sligh copy",
            "Rename deck sligh to Sligh",
            "Rename deck Sligh to sligh",
            "Rename deck Burn to Sligh",
            "Save deck Burn",
            "Create deck Burn",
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
    let (stem, written) = library.new_deck_from("F", "Burn (your version)", &edits).unwrap();
    let made = library.deck(&stem).unwrap();
    assert_eq!(
        (made.name.as_str(), &made.main[..], made.notes.as_str()),
        ("Burn (your version)", &edits.main[..], "Go face.")
    );
    assert_eq!(written, made, "what it says it wrote is what reads back");
    assert_eq!(messages_in(&library, "F")[0], "Create deck Burn (your version)");
    assert!(library.pending().unwrap().is_empty(), "one commit, with its cards");
    // A name over the limit is cut, at a character, in the file and in
    // what it says it wrote.
    let (long, written) = library.new_deck_from("F", &"ö".repeat(101), &edits).unwrap();
    assert_eq!((written.name.len(), library.deck(&long).unwrap()), (200, written));
    // Its file can't be written: no deck is made, not even an empty one.
    let _blocker = crate::project::refuse_writes(&library.root().join(f_rel("Burn (your version) 2")));
    let dir = library.collection_dir("F");
    let before = crate::decks::stems(&dir);
    assert!(library.new_deck_from("F", "Burn (your version)", &edits).is_err());
    assert_eq!(crate::decks::stems(&dir), before);
    assert!(library.new_deck_from("F", " ", &edits).is_err(), "a deck needs a name");
}

#[test]
fn unsaved_edits_are_kept_to_restore_and_said_once() {
    let (_dir, library, _) = with_sets();
    let stem = library.new_deck("F", "Burn").unwrap();
    // The deck's file can't be written: the archive still can.
    let blocker = crate::project::refuse_writes(&library.root().join(f_rel("Burn")));
    let name = library.keep_unsaved_deck(&stem, &deck("Burn", &["4 SWE:shock"])).unwrap();
    assert_eq!(name, "Burn (unsaved edits)");
    assert_eq!(library.deck(&stem).unwrap().main, Vec::<String>::new(), "the deck itself is left as it was");
    let said = library.unsaved_decks();
    assert_eq!(said.iter().map(|e| e.card.as_deref()).collect::<Vec<_>>(), [Some("Burn (unsaved edits)")]);
    library.forget_unsaved_decks();
    assert!(library.unsaved_decks().is_empty(), "said once");
    drop(blocker);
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
    library.save_deck(&f("a"), &deck("Aggro", &[])).unwrap();
    library.save_deck(&f("b"), &deck("Brew", &[])).unwrap();
    library.save_deck_and_commit(&f("a"), &deck("Aggro", &["1 SWE:shock"])).unwrap();
    let of = |stem: &str| format!("decks/{stem}.toml");
    assert_eq!(last_files_in(&library, "F"), [('A', of("a"))], "only that deck");
    assert_eq!(messages_in(&library, "F")[0], "Save deck Aggro");

    std::fs::write(library.root().join("notes.txt"), "mine").unwrap();
    std::fs::write(library.root().join("collections/F/decks/.c.toml.0badf00d.partial"), "half").unwrap();
    std::fs::write(library.root().join("collections/F/notes.txt"), "mine").unwrap();
    std::fs::write(library.root().join("games/.x.partial"), "half").unwrap();
    library.save_deck(&f("c"), &deck("Control", &[])).unwrap();
    // In a collection's folder everything is the collection's, as in a set's.
    assert_eq!(library.pending().unwrap(), [f_rel("b"), f_rel("c"), "collections/F/notes.txt".into()]);
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages_in(&library, "F")[0], "Save deck Brew, save deck Control, edit notes.txt");
    library.delete_deck(&f("c")).unwrap();
    std::fs::remove_file(library.root().join(f_rel("b"))).unwrap();
    library.commit(Some("Tidy up")).unwrap().unwrap();
    assert_eq!(last_files_in(&library, "F"), [('D', of("b"))]);
    assert_eq!(messages_in(&library, "F")[0], "Tidy up");
}

/// A name typed as a file's (`test.toml`) is the deck's name without the
/// ending, however it is given; a deck that has such a name from before
/// keeps it until it is renamed.
#[test]
fn a_typed_toml_ending_is_no_part_of_a_decks_name() {
    let (_dir, library, _) = with_sets();
    for (typed, key) in [
        ("test.toml", "F/test"),
        ("Loud.TOML", "F/Loud"),
        (" Twice.toml.Toml ", "F/Twice"),
        ("Spaced .toml", "F/Spaced"),
        ("a.tomls", "F/a.tomls"),
    ] {
        assert_eq!(library.new_deck("F", typed).unwrap(), key, "{typed}");
        assert_eq!(format!("F/{}", library.deck(key).unwrap().name), key);
        assert!(library.root().join(deck_rel(key)).is_file());
    }
    assert!(library.new_deck("F", ".toml").is_err(), "no name is left");
    assert_eq!(library.duplicate_deck("F/test", "Copy.toml").unwrap(), "F/Copy");
    assert_eq!(library.rename_deck("F/Copy", "Copy.toml").unwrap(), "F/Copy", "its own name");
    assert_eq!(library.rename_deck("F/Copy", "Fire.toml").unwrap(), "F/Fire");
    // From before.
    library.save_deck("F/old.toml", &DeckFile::named("old.toml")).unwrap();
    assert!(library.root().join("collections/F/decks/old.toml.toml").is_file());
    assert_eq!(library.deck("F/old.toml").unwrap().name, "old.toml");
    assert_eq!(library.rename_deck("F/old.toml", "old").unwrap(), "F/old");
    assert!(library.root().join("collections/F/decks/old.toml").is_file());
    assert!(!library.root().join("collections/F/decks/old.toml.toml").exists());
}
