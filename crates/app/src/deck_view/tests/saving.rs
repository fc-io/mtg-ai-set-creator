//! Saving: the debounce, conflicts with other apps, copies kept apart.
use super::*;

#[gpui_kit::test]
fn edits_are_saved_after_the_debounce_and_committed(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let seen = events(cx, &view);
    view.update(cx, |v, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap());
    assert_eq!(fixture.deck_file(&stem).main_count(), 0, "not written before the debounce");
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert_eq!(fixture.deck_file(&stem), deck(&view, cx));
    assert!(!fixture.library.pending().unwrap().is_empty(), "the commit waits for the edits to settle");
    cx.executor().advance_clock(card::history::IDLE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(fixture.library.pending().unwrap().is_empty());
    assert_eq!(fixture.messages()[0], "Save deck Burn");
    assert!(seen.borrow().contains(&"changed".to_owned()));
    // Leaving the builder saves at once.
    view.update(cx, |v, cx| {
        v.edit(cx, |deck, _| {
            deck.notes = "Burn them out.".into();
            Ok(())
        })
        .unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file(&stem).notes, "Burn them out.");
}

#[gpui_kit::test]
fn a_decks_notes_are_read_from_its_file_and_survive_every_save(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let stem = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let mut written = fixture.deck_file(&stem);
    written.notes = "Race.\nHold the bolts for their fliers.".into();
    fixture.library.save_deck(&stem, &written).unwrap();
    let view = view(cx, &fixture, &stem);
    for edit in 0..3 {
        view.update(cx, |v, cx| match edit {
            0 => v.add_card("ALP:bolt", Part::Main, cx).unwrap(),
            1 => v.arrange(Part::Main, Some(Sort::Color), None, cx).unwrap(),
            _ => v.suggest_lands(cx).unwrap(),
        });
        cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
        cx.run_until_parked();
        assert_eq!(fixture.deck_file(&stem).notes, written.notes);
    }
    assert_eq!(fixture.deck_file(&stem).main_count(), 60);
}

#[gpui_kit::test]
fn a_deck_changed_on_disk_is_read_again_unless_edits_wait(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let mut outside = fixture.deck_file(&stem);
    outside.main = vec!["3 ALP:bear".into()];
    // A file system's time may not move between two quick writes.
    std::thread::sleep(Duration::from_millis(20));
    fixture.library.save_deck(&stem, &outside).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    assert_eq!(deck(&view, cx).count_of(Part::Main, "ALP:bear"), 3, "read again");
    counts_follow_the_deck(&view, cx);
    // With an edit waiting, the edits are kept...
    view.update(cx, |v, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap());
    outside.main = vec!["1 ALP:giant".into()];
    std::thread::sleep(Duration::from_millis(20));
    fixture.library.save_deck(&stem, &outside).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    let kept = deck(&view, cx);
    assert_eq!((kept.count_of(Part::Main, "ALP:bolt"), kept.count_of(Part::Main, "ALP:giant")), (1, 0));
    counts_follow_the_deck(&view, cx);
    // ...as a deck of their own: the file keeps what was saved elsewhere.
    let copy = view.read_with(cx, |v, _| v.open.as_ref().unwrap().stem.clone());
    assert_ne!(copy, stem);
    assert!(view.read_with(cx, |v, _| v.notice.clone()).unwrap().contains("while you edited it"));
    settle(cx);
    assert_eq!(fixture.deck_file(&stem), outside);
    assert_eq!(fixture.deck_file(&copy), kept);
}

#[gpui_kit::test]
fn a_save_never_writes_over_another_apps_save_of_the_same_deck(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    // A saves an edit; B, which hasn't looked since, then saves one of its own.
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let held = |deck: &DeckFile| (deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Main, "ALP:bear"));
    let saved_by_a = fixture.deck_file(&stem);
    assert_eq!(held(&saved_by_a), (1, 0), "A's save stands");
    // B's edits are a deck of their own, open in B, which says so.
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    let kept = fixture.deck_file(&copy);
    assert_eq!(held(&kept), (0, 1), "B's edits");
    assert_eq!(kept.name, "Burn (your version)");
    assert_eq!(deck(&b, cx), kept);
    assert!(notice.contains("Another window or app saved Burn while you edited it"), "{notice}");
    // From then on B saves its own deck, and A's is left as A saved it.
    b.update(cx, |v, cx| {
        v.add_card("ALP:giant", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file(&copy).count_of(Part::Main, "ALP:giant"), 1);
    assert_eq!(fixture.deck_file(&stem), saved_by_a);
    settle(cx);
    assert!(fixture.messages().iter().any(|m| m == "Create deck Burn (your version)"), "{:?}", fixture.messages());
}

#[gpui_kit::test]
fn a_save_after_another_app_deleted_the_deck_or_broke_its_file_keeps_both(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    // Deleted in A: B's save writes it again, and says so.
    a.update(cx, |v, _| v.library.delete_deck(&stem).map(drop).unwrap());
    b.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bolt"), 1);
    let (open, notice) = open_and_notice(&b, cx);
    assert_eq!(open, stem);
    assert!(notice.contains("Burn was deleted elsewhere while you edited it"), "{notice}");
    assert_eq!(fixture.library.deleted_decks().len(), 1, "the deleted one can still be restored");
    // A file that no longer reads is left as it is: B's edits go to a
    // deck of their own.
    let file = super::super::deck_path(fixture.library.root(), &stem);
    fs::write(&file, "main = [").unwrap();
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), "main = [");
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    let kept = fixture.deck_file(&copy);
    assert_eq!((kept.count_of(Part::Main, "ALP:bolt"), kept.count_of(Part::Main, "ALP:bear")), (1, 1));
    assert!(notice.contains("Burn's file no longer reads, so it is left as it is"), "{notice}");
}

/// A saves an edit to the deck B has open; then B, which hasn't looked
/// since, saves an edit of its own. B's open deck and notice after.
fn conflict(cx: &mut TestAppContext, a: &Entity<DeckView>, b: &Entity<DeckView>) -> (String, String) {
    let stem = b.read_with(cx, |v, _| v.open.as_ref().unwrap().stem.clone());
    a.update(cx, |v, cx| {
        v.open_deck(&stem, cx).unwrap();
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    open_and_notice(b, cx)
}

#[gpui_kit::test]
fn a_copy_of_a_copy_is_numbered_not_named_twice(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let c = other_app(cx, &fixture, &stem);
    let name = |stem: &str| fixture.deck_file(stem).name;
    let (first, _) = conflict(cx, &a, &b);
    assert_eq!(name(&first), "Burn (your version)");
    // Another conflict, on the copy B now has open.
    let (second, notice) = conflict(cx, &a, &b);
    assert_eq!(name(&second), "Burn (your version 2)");
    assert!(notice.contains("Another window or app saved Burn (your version) while you edited it"), "{notice}");
    assert!(notice.contains("your edits are now the deck \"Burn (your version 2)\""), "{notice}");
    // And one on Burn itself, in a third window: the next free number.
    let (third, _) = conflict(cx, &a, &c);
    assert_eq!(name(&third), "Burn (your version 3)");
    assert_eq!(decks::stems(&fixture.library.collection_dir("Mixed")).len(), 4);
}

#[gpui_kit::test]
fn a_copy_that_cant_be_written_leaves_nothing_and_keeps_the_edits_here(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let root = fixture.library.collection_dir("Mixed");
    // The copy's file can't be written (`project::refuse_writes`).
    let copy = card::play::deck_stem_for(&root, "", "Burn (your version)", None);
    let blocker = card::project::refuse_writes(&decks::path(&root, &copy));
    let before = decks::stems(&root);
    let (open, _) = conflict(cx, &a, &b);
    assert_eq!(decks::stems(&root), before, "no deck was made, empty or not");
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bear"), 0, "A's save stands");
    let (error, edit) = b.read_with(cx, |v, _| {
        (v.error.clone().unwrap_or_default(), v.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bear"))
    });
    assert!(error.contains("Your edits couldn't be saved"), "{error}");
    assert!(error.contains("They are still in this window"), "{error}");
    assert_eq!((open, edit), (stem.clone(), 1), "B still has the deck open, with its edit");
    // Trying again doesn't drop them: the deck stays open with them.
    b.update(cx, |v, cx| v.save_now(cx));
    b.read_with(cx, |v, _| assert!(v.open.as_ref().is_some_and(|open| open.dirty)));
    // Once the file can be written, the next try makes the copy, whole.
    drop(blocker);
    b.update(cx, |v, cx| v.save_now(cx));
    let (error, notice) = b.read_with(cx, |v, _| (v.error.clone(), v.notice.clone().unwrap_or_default()));
    assert_eq!(error, None);
    assert!(notice.contains("your edits are now the deck \"Burn (your version)\""), "{notice}");
    let kept = fixture.deck_file(&format!("Mixed/{copy}"));
    assert_eq!((kept.name.as_str(), kept.count_of(Part::Main, "ALP:bear")), ("Burn (your version)", 1));
    let mut files: Vec<String> =
        fs::read_dir(root.join(decks::DIR)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    let mut expected = [format!("{}.toml", stem.trim_start_matches("Mixed/")), format!("{copy}.toml")];
    files.sort();
    expected.sort();
    assert_eq!(files, expected, "nothing left of the try that failed");
}

#[gpui_kit::test]
fn a_copy_with_a_long_name_is_made_once_and_saved_after(cx: &mut TestAppContext) {
    // At the 200-byte limit with its " (your version)", one byte over, far
    // over, and two-byte letters where the cut falls.
    for name in ["B".repeat(185), "B".repeat(186), "B".repeat(250), "ö".repeat(100)] {
        let fixture = Fixture::new();
        let (a, stem) = building(cx, &fixture, "Burn");
        a.update(cx, |v, cx| {
            v.edit(cx, |deck, _| {
                deck.name = name.clone();
                Ok(())
            })
            .unwrap();
            v.save_now(cx);
        });
        let b = other_app(cx, &fixture, &stem);
        let (copy, _) = conflict(cx, &a, &b);
        let kept = fixture.deck_file(&copy);
        let len = name.len();
        assert!(kept.name.len() <= 200 && kept.name.ends_with(" (your version)"), "{len}: {}", kept.name);
        assert!(name.starts_with(kept.name.trim_end_matches(" (your version)")), "{len}: {}", kept.name);
        assert_eq!(deck(&b, cx).name, kept.name, "{len}: the builder names it as the file does");
        // Later edits are saved to the copy, no further copies made.
        for card in ["ALP:giant", "ALP:bolt"] {
            b.update(cx, |v, cx| {
                v.add_card(card, Part::Main, cx).unwrap();
                v.save_now(cx);
            });
        }
        assert_eq!(decks::stems(&fixture.library.collection_dir("Mixed")).len(), 2, "{len}: one copy");
        assert_eq!(fixture.deck_file(&copy), deck(&b, cx), "{len}");
        // A conflict on the copy numbers the next, its number kept whole.
        let (second, _) = conflict(cx, &a, &b);
        let next = fixture.deck_file(&second).name;
        assert!(next.len() <= 200 && next.ends_with(" (your version 2)"), "{len}: {next}");
    }
}

#[gpui_kit::test]
fn what_a_save_wrote_is_what_the_next_save_checks_against(cx: &mut TestAppContext) {
    // A deck a newer version arranged, with an entry this one doesn't
    // know in its second column: it is written back where it can be.
    let fixture = Fixture::new();
    let text = "name = 'Newer'\nmain = ['1 ALP:bolt', '1 ALP:bear']\n\n[layout.main]\nsort = 'custom'\n\
                columns = [['ALP:bolt'], [{ future = 'x' }, 'ALP:bear']]\n";
    fs::write(decks::path(&fixture.library.collection_dir("Mixed"), "newer"), text).unwrap();
    let view = view(cx, &fixture, "Mixed/newer");
    // The Bear goes, and its column with it; then two more edits.
    for (card, delta) in [("ALP:bear", -1), ("ALP:giant", 1), ("ALP:bolt", 1)] {
        view.update(cx, |v, cx| {
            v.edit(cx, |deck, _| {
                deck.add_slot(Part::Main, &Slot::Card(card.into()), delta);
                Ok(())
            })
            .unwrap();
            v.save_now(cx);
        });
    }
    let (open, notice) = open_and_notice(&view, cx);
    assert_eq!(open, "Mixed/newer", "its own saves aren't another app's: {notice}");
    assert_eq!(decks::stems(&fixture.library.collection_dir("Mixed")), ["newer"]);
    let saved = fixture.deck_file("Mixed/newer");
    assert_eq!((saved.count_of(Part::Main, "ALP:bolt"), saved.count_of(Part::Main, "ALP:giant")), (2, 1));
    // A newer version's field holding a float that isn't a number reads
    // back unequal to itself (NaN): still the same file.
    let text = "name = 'Odd'\nrating = nan\nmain = ['1 ALP:bolt']\n";
    fs::write(decks::path(&fixture.library.collection_dir("Mixed"), "odd"), text).unwrap();
    for card in ["ALP:bear", "ALP:giant"] {
        view.update(cx, |v, cx| {
            if v.open.as_ref().is_some_and(|open| open.stem == "Mixed/newer") {
                v.open_deck("Mixed/odd", cx).unwrap();
            }
            v.add_card(card, Part::Main, cx).unwrap();
            v.save_now(cx);
        });
    }
    let (open, notice) = open_and_notice(&view, cx);
    assert_eq!(open, "Mixed/odd", "{notice}");
    assert_eq!(decks::stems(&fixture.library.collection_dir("Mixed")), ["newer", "odd"]);
    let saved = fixture.deck_file("Mixed/odd");
    assert_eq!((saved.count_of(Part::Main, "ALP:bear"), saved.count_of(Part::Main, "ALP:giant")), (1, 1));
    assert!(saved.extra["rating"].as_float().is_some_and(f64::is_nan), "kept as it was");
}
