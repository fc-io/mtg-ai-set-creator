//! A deck's copies as cards of their own: where each lies, moving one of
//! several, and what the file keeps of it.
use super::tests::{keys, library_cards, library_deck, name, piles};
use super::*;

fn troll() -> Slot {
    Slot::Card("SWE:troll".into())
}

fn shock() -> Slot {
    Slot::Card("SWE:shock".into())
}

/// The library's deck (4 shock, 2 owl, 4 troll, 4 peak, 8 Mountains) with
/// its main deck arranged by hand, nothing moved.
fn arranged() -> (DeckFile, BTreeMap<String, Card>) {
    let (mut deck, cards) = (library_deck(), library_cards());
    deck.sort_area(Part::Main, Sort::Custom, &cards);
    (deck, cards)
}

fn main_piles(deck: &DeckFile, cards: &BTreeMap<String, Card>) -> Vec<Vec<String>> {
    piles(&deck.shown_layout(cards).main.columns)
}

fn saved(deck: &DeckFile) -> DeckFile {
    DeckFile::parse(&deck.to_toml()).unwrap()
}

/// Every copy the lists hold is in the layout, once.
fn check(deck: &DeckFile, cards: &BTreeMap<String, Card>) {
    let shown = deck.shown_layout(cards);
    for part in Part::ALL {
        let area = shown.area(part);
        let mut slots: Vec<Slot> = area.columns.iter().flatten().cloned().collect();
        if area.is_free() {
            slots = area.places.iter().map(|(slot, ..)| slot.clone()).collect();
        }
        assert_eq!(slots.len(), deck.part_count(part), "{part:?}");
        for slot in &slots {
            let drawn = slots.iter().filter(|s| *s == slot).count();
            assert_eq!(drawn as u32, deck.stack_count(part, slot), "{}", name(slot));
        }
    }
    let again = saved(deck);
    assert_eq!(again.to_toml(), deck.to_toml());
    assert_eq!(keys(&again.shown_layout(cards).main.columns), keys(&shown.main.columns));
}

#[test]
fn every_copy_is_drawn_and_a_deck_whose_copies_lie_together_is_written_as_before() {
    let (deck, cards) = arranged();
    check(&deck, &cards);
    let want = [vec!["4 SWE:shock"], vec!["2 NOR:owl"], vec!["4 SWE:troll"], vec!["4 NOR:peak"], vec!["8 Mountain"]];
    assert_eq!(main_piles(&deck, &cards), want);
    // Each named once, as the versions before drew stacks.
    let text = deck.to_toml();
    assert_eq!(text.matches("SWE:troll").count(), 2, "its line and its place: {text}");
    assert_eq!(text.matches("Mountain").count(), 1, "{text}");
    // And such a file loads with the copies where the stack was.
    let old = "main = [\"4 SWE:shock\", \"3 SWE:troll\"]\n[basics]\nmountain = 14\n[layout.main]\nsort = \"custom\"\n\
               columns = [[\"SWE:troll\", { basic = \"Mountain\" }], [], [\"SWE:shock\"]]\n";
    let old = DeckFile::parse(old).unwrap();
    assert_eq!(main_piles(&old, &cards), [vec!["3 SWE:troll", "14 Mountain"], vec![], vec!["4 SWE:shock"]]);
    check(&old, &cards);
}

#[test]
fn one_of_four_moves_alone_and_the_file_remembers_it() -> Result<()> {
    let (mut deck, cards) = arranged();
    let lines = deck.main.clone();
    // The second troll onto the owls; a Mountain to a new column.
    deck.place(Part::Main, (&troll(), 1), 1, 1, &cards)?;
    deck.place(Part::Main, (&Slot::Basic(3), LAST), 9, 0, &cards)?;
    let want = [
        vec!["4 SWE:shock"],
        vec!["1 NOR:owl", "1 SWE:troll", "1 NOR:owl"],
        vec!["3 SWE:troll"],
        vec!["4 NOR:peak"],
        vec!["7 Mountain"],
        vec!["1 Mountain"],
    ];
    assert_eq!(main_piles(&deck, &cards), want);
    check(&deck, &cards);
    let again = saved(&deck);
    assert_eq!(main_piles(&again, &cards), want);
    // The list still has one line a card.
    assert_eq!(
        {
            let mut m = again.main.clone();
            m.sort();
            m
        },
        {
            let mut m = lines;
            m.sort();
            m
        }
    );
    // Back together, it is named once again.
    deck.place(Part::Main, (&troll(), 0), 2, 0, &cards)?;
    assert_eq!(main_piles(&deck, &cards)[2], ["4 SWE:troll"]);
    assert_eq!(deck.to_toml().matches("SWE:troll").count(), 2);
    // Within a column, before and after itself.
    deck.place(Part::Main, (&shock(), 0), 0, 4, &cards)?;
    assert_eq!(main_piles(&deck, &cards)[0], ["4 SWE:shock"]);
    Ok(())
}

#[test]
fn copies_go_to_another_part_one_at_a_time_leaving_the_others_where_they_lie() -> Result<()> {
    let (mut deck, cards) = arranged();
    deck.place(Part::Main, (&troll(), 0), 0, 0, &cards)?;
    // The one apart, not the pile.
    deck.drop_copy(Some(Part::Main), (&troll(), 0), Part::Sideboard, Some((0, 0)), &cards)?;
    assert_eq!(main_piles(&deck, &cards)[0], ["4 SWE:shock"]);
    assert_eq!(main_piles(&deck, &cards)[2], ["3 SWE:troll"]);
    check(&deck, &cards);
    // Dropped on a column that has none, though the part has one elsewhere.
    deck.drop_copy(Some(Part::Main), (&troll(), 0), Part::Sideboard, Some((7, 0)), &cards)?;
    let side = piles(&deck.shown_layout(&cards).sideboard.columns);
    assert_eq!((side[0][0].as_str(), side.last().unwrap()[0].as_str()), ("1 SWE:troll", "1 SWE:troll"));
    // From the pool, onto a column; without one, to its others.
    deck.drop_copy(None, (&shock(), 0), Part::Main, Some((2, 0)), &cards)?;
    deck.drop_copy(None, (&shock(), 0), Part::Main, None, &cards)?;
    assert_eq!(main_piles(&deck, &cards)[0], ["5 SWE:shock"]);
    assert_eq!(main_piles(&deck, &cards)[2][0], "1 SWE:shock");
    check(&deck, &cards);
    Ok(())
}

#[test]
fn a_copy_is_added_and_taken_where_it_is_asked() {
    let (mut deck, cards) = arranged();
    deck.place(Part::Main, (&troll(), 0), 0, 0, &cards).unwrap();
    deck.add_copy(Part::Main, &troll(), 0, &cards);
    assert_eq!(main_piles(&deck, &cards)[0], ["2 SWE:troll", "4 SWE:shock"]);
    deck.remove_copy(Part::Main, &troll(), 3, &cards);
    assert_eq!(main_piles(&deck, &cards)[2], ["2 SWE:troll"]);
    deck.remove_copy(Part::Main, &troll(), 0, &cards);
    deck.remove_copy(Part::Main, &troll(), 0, &cards);
    assert_eq!(main_piles(&deck, &cards)[0], ["4 SWE:shock"]);
    check(&deck, &cards);
    // In a sorted area too, which stays sorted.
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    deck.add_copy(Part::Main, &Slot::Basic(3), 2, &cards);
    deck.remove_copy(Part::Main, &shock(), 1, &cards);
    assert_eq!((deck.basics.mountain, deck.count_of(Part::Main, "SWE:shock")), (9, 3));
    assert_eq!(deck.layout.main.sort, Sort::Cost);
    check(&deck, &cards);
    // None left: nothing to take.
    deck.remove_copy(Part::Main, &Slot::Basic(0), 0, &cards);
    assert_eq!(deck.basics.plains, 0);
}

#[test]
fn a_count_changed_elsewhere_joins_the_pile_or_goes_from_the_end() {
    let (mut deck, cards) = arranged();
    deck.place(Part::Main, (&troll(), 0), 9, 0, &cards).unwrap();
    assert_eq!(
        main_piles(&deck, &cards)[2..],
        [vec!["3 SWE:troll"], vec!["4 NOR:peak"], vec!["8 Mountain"], vec!["1 SWE:troll"]]
    );
    // As a hand edit, the agent or a merge leaves it: the layout is as it was.
    let edited = |n: &str| DeckFile::parse(&deck.to_toml().replace("4 SWE:troll", n)).unwrap();
    let more = edited("6 SWE:troll");
    assert_eq!(more.count_of(Part::Main, "SWE:troll"), 6);
    assert_eq!(main_piles(&more, &cards)[2], ["5 SWE:troll"]);
    assert_eq!(main_piles(&more, &cards)[5], ["1 SWE:troll"]);
    let fewer = edited("2 SWE:troll");
    assert_eq!(main_piles(&fewer, &cards)[2..], [vec!["2 SWE:troll"], vec!["4 NOR:peak"], vec!["8 Mountain"], vec![]]);
    for mut other in [more, fewer] {
        other.repair_layout(&cards);
        check(&other, &cards);
    }
}

#[test]
fn a_free_areas_copies_lie_in_a_pile_until_one_is_put_elsewhere() {
    let (mut deck, cards) = arranged();
    deck.arrange(Part::Main, Some(Sort::Custom), Some(Spread::Free), None, &cards);
    check(&deck, &cards);
    let at = |deck: &DeckFile, slot: &Slot| -> Vec<(f32, f32)> {
        let shown = deck.shown_layout(&cards);
        shown.main.places.iter().filter(|(s, ..)| s == slot).map(|(_, x, y)| (*x, *y)).collect()
    };
    let x = 2. * 173.;
    assert_eq!(at(&deck, &troll()), [(x, 24.), (x, 48.), (x, 72.), (x, 96.)]);
    assert_eq!(deck.to_toml().matches("SWE:troll").count(), 2, "one line, one place: {}", deck.to_toml());
    // A file from before: one place for the four.
    let old = DeckFile::parse(
        "main = [\"4 SWE:troll\"]\n[layout.main]\nsort = \"free\"\nplaces = [{ card = \"SWE:troll\", x = 40, y = 30 }]\n",
    );
    assert_eq!(at(&old.unwrap(), &troll()), [(40., 30.), (40., 54.), (40., 78.), (40., 102.)]);
    // One put elsewhere: each copy has its place in the file.
    deck.place_free(Some(Part::Main), (&troll(), 1), Part::Main, (500., 300.), &cards).unwrap();
    let apart = [(x, 24.), (x, 72.), (x, 96.), (500., 300.)];
    assert_eq!(at(&deck, &troll()), apart);
    assert_eq!(at(&saved(&deck), &troll()), apart);
    check(&deck, &cards);
    // One more lies under the pile of two; one from another part where it is dropped.
    deck.add(Part::Main, "SWE:troll", 1);
    deck.repair_layout(&cards);
    assert_eq!(at(&deck, &troll())[4], (x, 120.));
    deck.drop_copy(Some(Part::Main), (&troll(), 0), Part::Sideboard, None, &cards).unwrap();
    assert_eq!(at(&deck, &troll())[0], (x, 72.), "that copy went, no other");
    deck.place_free(Some(Part::Sideboard), (&troll(), 0), Part::Main, (10., 700.), &cards).unwrap();
    assert_eq!(at(&deck, &troll()).last(), Some(&(10., 700.)));
    check(&deck, &cards);
}

#[test]
fn a_list_too_long_to_draw_shows_every_card_and_keeps_its_counts() {
    let mut cards = library_cards();
    let mut deck = DeckFile::named("Pile");
    let plain = cards["SWE:troll"].clone();
    for n in 0..120 {
        cards.insert(format!("SWE:c{n}"), plain.clone());
        deck.main.push(format!("250 SWE:c{n}"));
    }
    deck.basics.island = 250;
    let clock = std::time::Instant::now();
    deck.sort_area(Part::Main, Sort::Custom, &cards);
    let shown = deck.shown_layout(&cards);
    let drawn = shown.main.columns.iter().flatten().count();
    assert!((121..=400).contains(&drawn), "{drawn}");
    let text = deck.to_toml();
    deck.remove_copy(Part::Main, &Slot::Basic(1), 0, &cards);
    deck.add_copy(Part::Main, &Slot::Basic(1), 0, &cards);
    assert_eq!(deck.to_toml(), text);
    assert!(clock.elapsed() < std::time::Duration::from_secs(4), "{:?}", clock.elapsed());
}
