//! Play This Deck, events, and how the cards are drawn.
use super::*;

#[gpui_kit::test]
fn play_this_deck_plays_the_edits_just_made_or_starts_nothing(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let seen = events(cx, &b);
    let plays = |seen: &Rc<RefCell<Vec<String>>>| -> Vec<String> {
        seen.borrow().iter().filter(|event| event.starts_with("play ")).cloned().collect()
    };
    // A saves meanwhile; B's Play This Deck, its edit not yet saved, saves
    // it as a deck of its own and plays that one: the deck with the edit.
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.play(cx).unwrap();
    });
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    assert_eq!(plays(&seen), [format!("play {copy}")], "not the deck as A saved it");
    assert_eq!(fixture.deck_file(&copy).count_of(Part::Main, "ALP:bear"), 1);
    assert!(notice.contains("your edits are now the deck \"Burn (your version)\""), "{notice}");
    // Its edits can't be saved at all: no game, and the builder says why.
    seen.borrow_mut().clear();
    let blocker = block_new_deck(&fixture, "Burn (your version 2)");
    a.update(cx, |v, cx| {
        v.open_deck(&copy, cx).unwrap();
        v.add_card("ALP:giant", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let err = b.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        let err = format!("{:#}", v.play(cx).unwrap_err());
        // Shown as the button shows it.
        v.error = Some(err.clone());
        err
    });
    // The poll, finding A's save, tries again and fails again: what the
    // builder says stays.
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    assert_eq!(b.read_with(cx, |v, _| v.error.clone()), Some(err.clone()));
    assert_eq!(plays(&seen), Vec::<String>::new(), "no game started");
    assert!(err.starts_with("No game was started: your edits couldn't be saved"), "{err}");
    assert!(err.contains("They are still in this window"), "{err}");
    b.read_with(cx, |v, _| assert!(v.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bolt") == 1));
    // Once they can be, Play This Deck plays them.
    drop(blocker);
    b.update(cx, |v, cx| v.play(cx).unwrap());
    let (third, _) = open_and_notice(&b, cx);
    assert_eq!(plays(&seen), [format!("play {third}")]);
    assert_eq!(fixture.deck_file(&third).count_of(Part::Main, "ALP:bolt"), 1);
}

#[gpui_kit::test]
fn play_this_deck_hands_its_word_to_new_game_and_keeps_it_until_drawn_there(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let other = fixture.library.new_deck("Mixed", "Other").unwrap();
    let b = other_app(cx, &fixture, &stem);
    let told = Rc::new(RefCell::new(Vec::new()));
    let seen = told.clone();
    cx.update(|cx| {
        cx.subscribe(&b, move |_, event: &DeckEvent, _| {
            if let DeckEvent::Play(stem, told) = event {
                seen.borrow_mut().push((stem.clone(), told.clone()));
            }
        })
        .detach()
    });
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.play(cx).unwrap();
    });
    let (played, word) = told.borrow_mut().pop().unwrap();
    let word = word.expect("what saving did, for New Game");
    assert_eq!(played, "Mixed/Burn (your version)");
    assert!(word.line.contains("your edits are now the deck \"Burn (your version)\""), "{}", word.line);
    // Not drawn on New Game: the builder keeps saying it.
    b.update(cx, |v, cx| v.open_deck(&other, cx).unwrap());
    assert!(b.read_with(cx, |v, _| v.notice.clone()).is_some_and(|n| n.contains("Burn (your version)")));
    // Drawn there: seen.
    word.mark_shown();
    b.update(cx, |v, cx| v.open_deck(&stem, cx).unwrap());
    assert_eq!(b.read_with(cx, |v, _| v.notice.clone()), None);
    // A plain Play This Deck has nothing to hand on.
    b.update(cx, |v, cx| v.play(cx).unwrap());
    assert!(told.borrow_mut().pop().unwrap().1.is_none());
}

#[gpui_kit::test]
fn a_deck_deleted_or_broken_elsewhere_is_never_written_without_an_edit_here(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let file = super::super::deck_path(fixture.library.root(), &stem);
    // Deleted in A while B shows it: B looks, says so, and leaves it deleted.
    let b = other_app(cx, &fixture, &stem);
    a.update(cx, |v, _| v.library.delete_deck(&stem).map(drop).unwrap());
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    let (_, notice) = open_and_notice(&b, cx);
    b.update(cx, |v, cx| v.save_now(cx));
    settle(cx);
    assert!(!file.exists(), "B wrote it again");
    assert!(notice.contains("Burn was deleted in another window or app"), "{notice}");
    assert!(fixture.library.all_deck_keys().iter().all(|(_, key)| *key != stem));
    let deleted = fixture.library.deleted_decks();
    assert_eq!(deleted.len(), 1, "in Recently Deleted, to restore");
    // Or Restore, right in the preview: the deck as it was, open again.
    let b = {
        fixture.library.restore_deck(&deleted[0].id).unwrap();
        other_app(cx, &fixture, &stem)
    };
    a.update(cx, |v, _| v.library.delete_deck(&stem).map(drop).unwrap());
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    b.update(cx, |v, cx| {
        assert_eq!(v.open.as_ref().unwrap().gone, Some(super::super::Gone::Deleted));
        v.restore_open(cx).unwrap();
        assert_eq!(v.open.as_ref().unwrap().stem, stem);
        assert_eq!(v.open.as_ref().unwrap().gone, None);
        assert_eq!(v.notice.as_deref(), Some("Restored Burn."));
    });
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bolt"), 1);
    b.update(cx, |v, cx| v.save_now(cx));

    // A file that doesn't read (half edited by hand) is left alone too...
    let stem = fixture.library.new_deck("Mixed", "Fire").unwrap();
    let file = super::super::deck_path(fixture.library.root(), &stem);
    let (b, c) = (other_app(cx, &fixture, &stem), other_app(cx, &fixture, &stem));
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&file, "main = [").unwrap();
    for view in [&b, &c] {
        view.update(cx, |v, cx| v.poll_now(cx));
        cx.run_until_parked();
        let (_, notice) = open_and_notice(view, cx);
        assert!(notice.contains("Fire's file no longer reads (being edited by hand?)"), "{notice}");
    }
    b.update(cx, |v, cx| v.save_now(cx));
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), "main = [", "B wrote over it");
    // ...and read again once it does, the hand edit kept.
    let fixed = "name = 'Fire'\nmain = ['2 ALP:bear']\n";
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&file, fixed).unwrap();
    c.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), fixed, "C wrote over the hand edit");
    assert_eq!(deck(&c, cx).count_of(Part::Main, "ALP:bear"), 2, "read again");
    c.update(cx, |v, cx| v.save_now(cx));
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), fixed);
}

#[gpui_kit::test]
fn edit_card_and_play_this_deck_send_their_events(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let seen = events(cx, &view);
    view.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.act(&Target { part: Part::Main, slot: Slot::Card("ALP:bolt".into()), nth: 0 }, CardAction::Edit, cx).unwrap();
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.act(&Target { part: Part::Main, slot: Slot::Card("ALP:bear".into()), nth: 0 }, CardAction::Edit, cx).unwrap();
        // Resolved as the library resolves a set's folder: `C:\…` on
        // Windows, where `Path::canonicalize` would give `\\?\C:\…`.
        let bolt = card::platform::canonical(&fixture.dir.path().join("Alpha/card/bolt.toml")).unwrap();
        assert_eq!(v.card_file("ALP:bolt").unwrap(), bolt);
        v.play(cx).unwrap();
    });
    let seen = seen.borrow();
    assert_eq!(seen[0], "edit bolt.toml");
    assert_eq!(seen[1], "edit bear.toml");
    assert!(seen.contains(&format!("play {stem}")));
}

#[gpui_kit::test]
fn every_card_is_drawn_from_its_own_sets_folder_and_settings(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    // Beta in the pool too, with a basic Mountain of its own.
    let beta = fixture.dir.path().join("Beta");
    fs::write(beta.join("card/mountain.toml"), "name='Mountain'\ntype_line='Basic Land — Mountain'").unwrap();
    fixture.library.set_format_sets("Mixed", &["ALP".to_owned(), "BET".to_owned()]).unwrap();
    let (view, _) = building(cx, &fixture, "Birds");
    // As the library resolves them (`C:\…` on Windows, not `\\?\C:\…`).
    let canonical = |path: &std::path::Path| card::platform::canonical(path).unwrap();
    let (alpha, beta) = (canonical(&fixture.dir.path().join("Alpha")), canonical(&beta));
    view.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.add_card("BET:owl", Part::Main, cx).unwrap();
        for basic in [0, 3] {
            v.act(&Target { part: Part::Main, slot: Slot::Basic(basic), nth: 0 }, CardAction::AddCopy, cx).unwrap();
        }
        // Bolt and the plain Plains are drawn with Alpha (the first set);
        // the Owl and Beta's own Mountain with Beta.
        let expected = |name: &str| match name {
            "Bolt" | "Plains" => (alpha.clone(), "ALP"),
            "Owl" | "Mountain" => (beta.clone(), "BET"),
            other => panic!("{other} isn't in this deck"),
        };
        let check = |v: &DeckView, slot: &Slot, place: &str| {
            let (card, look) = v.slot_card(slot).unwrap();
            assert_eq!((look.root, look.meta.code.as_str()), expected(&card.name), "{} in {place}", card.name);
        };
        for key in ["ALP:bolt", "BET:owl"] {
            check(v, &Shown::Stack(Part::Main, Slot::Card(key.into())).slot(), "the preview");
        }
        let layout = v.open.as_ref().unwrap().deck.shown_layout(&v.pool.cards);
        assert_eq!(layout.main.columns.iter().flatten().count(), 4);
        for slot in layout.main.columns.iter().flatten() {
            check(v, slot, "the deck area");
        }
        v.draw_seven();
        for slot in v.hand.clone() {
            check(v, &slot, "the sample hand");
        }
        v.hover = Some(Shown::Stack(Part::Main, Slot::Basic(3)));
        check(v, &v.hover.clone().unwrap().slot(), "the preview");
    });
}

#[gpui_kit::test]
fn a_cards_set_code_shows_only_while_the_pool_has_several_sets(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Birds");
    let bolt = Slot::Card("ALP:bolt".into());
    view.update(cx, |v, _| assert_eq!(v.set_tag(&bolt), None, "one set: nothing to tell apart"));
    fixture.library.set_format_sets("Mixed", &["ALP".to_owned(), "BET".to_owned()]).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.set_tag(&bolt), Some("ALP"));
        assert_eq!(v.set_tag(&Slot::Card("BET:owl".into())), Some("BET"));
        assert_eq!(v.set_tag(&Slot::Basic(3)), None, "an added basic is no set's");
    });
}

#[gpui_kit::test]
fn deck_areas_do_not_cover_cards_with_set_codes(cx: &mut TestAppContext) {
    use crate::deck_sections::Sections;

    let fixture = Fixture::new();
    fixture.library.set_format_sets("Mixed", &["ALP".to_owned(), "BET".to_owned()]).unwrap();
    let (view, _) = building(cx, &fixture, "Birds");
    view.update(cx, |v, cx| {
        for key in ["ALP:bolt", "BET:owl"] {
            let slot = Slot::Card(key.into());
            assert!(v.set_tag(&slot).is_some(), "the two sets are loaded");
            for part in Part::ALL {
                assert!(v.marks(part, &slot, (120., 1.), cx).is_empty(), "{part:?}: {key}");
            }
        }
    });
}

#[gpui_kit::test]
fn draw_seven_draws_from_the_main_deck_only(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        for _ in 0..4 {
            v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        }
        v.add_card("ALP:giant", Part::Sideboard, cx).unwrap();
        v.act(&Target { part: Part::Main, slot: Slot::Basic(3), nth: 0 }, CardAction::AddCopy, cx).unwrap();
        v.draw_seven();
        assert_eq!(v.hand.len(), 5, "all five main-deck cards");
        assert!(!v.hand.contains(&Slot::Card("ALP:giant".into())));
        // An edit to the main deck puts the hand away.
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        assert!(v.hand.is_empty());
    });
}

#[gpui_kit::test]
fn a_card_with_only_a_name_is_drawn_as_an_empty_card_counted_and_linted(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let key = "\"Lightning Bolt\"";
    view.update(cx, |v, cx| {
        v.edit(cx, |deck, _| {
            deck.set_count(Part::Main, key, 4);
            Ok(())
        })
        .unwrap();
        let slot = Slot::Card(key.to_owned());
        assert_eq!(v.slot_card(&slot).unwrap().0.into_owned(), card::Card::named("Lightning Bolt"));
        assert_eq!(v.set_tag(&slot), None);
        assert_eq!(v.slot_card(&slot).unwrap().1.meta.code, "", "no set's code on its bottom line");
        assert!(v.card_file(key).is_err(), "it has no file to edit");
        // It adds, moves and goes as any card.
        v.edit(cx, |deck, cards| deck.drop_copy(Some(Part::Main), (&slot, 0), Part::Sideboard, None, cards)).unwrap();
    });
    settle(cx);
    let deck = fixture.deck_file(&stem);
    assert_eq!(
        (deck.main.as_slice(), deck.sideboard.as_slice()),
        (&[format!("3 {key}")][..], &[format!("1 {key}")][..])
    );
    let hints = card::decks::check(&deck, &view.read_with(cx, |v, _| v.pool.cards.clone()));
    assert_eq!(hints[0], "Lightning Bolt is only a name: not in any of the format's sets.");
}
