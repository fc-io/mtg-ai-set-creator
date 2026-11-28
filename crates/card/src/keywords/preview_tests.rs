use super::*;

fn pack() -> Keyword {
    Keyword {
        name: "Pack".into(),
        pattern: "Pack {N}".into(),
        reminder: "Search your library for {N:a} card{N:s} named CARDNAME.".into(),
        auto_reminder: false,
        ..Default::default()
    }
}

#[test]
fn explains_parameters() {
    let notes = param_notes(&pack());
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].placeholder, "{N}");
    assert_eq!(notes[0].uses.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["{N:a}", "{N:s}"]);
    assert!(param_notes(&Keyword { name: "Flood".into(), ..Default::default() }).is_empty());
}

#[test]
fn examples_show_one_and_two() {
    assert_eq!(example_abilities(&pack()), ["Pack 1", "Pack 2"]);
    let ward = Keyword { name: "Ward".into(), pattern: "Ward {cost}".into(), ..Default::default() };
    assert_eq!(example_abilities(&ward), ["Ward {2}{G}", "Ward Discard a card"]);
    let names: Vec<String> = example_cards(&ward).into_iter().map(|card| card.name).collect();
    assert_eq!(names, ["Ward Example", "Ward Discard a card Example"]);
    let flood = Keyword { name: "Flood".into(), ..Default::default() };
    assert_eq!(example_abilities(&flood), ["Flood"]);
    let cards = example_cards(&pack());
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[1].name, "Pack 2 Example");
    // Drawn with the reminder text, even though the set's cards aren't.
    let drawn_cards: Vec<String> = cards
        .iter()
        .map(|card| super::super::with_reminders(card, &[drawn(&pack())]).rules_text.clone().unwrap())
        .collect();
    assert_eq!(
        drawn_cards,
        [
            "Pack 1 (Search your library for a card named Pack 1 Example.)",
            "Pack 2 (Search your library for two cards named Pack 2 Example.)"
        ]
    );
    // The keyword's own example.
    let own = Keyword { example: "Flying\nPack 3".into(), ..pack() };
    let cards = example_cards(&own);
    assert_eq!((cards.len(), cards[0].name.as_str()), (1, "Pack Example"));
}

#[test]
fn finds_cards_using_it() {
    let card = |rules: &str| Card { rules_text: Some(rules.into()), ..Card::named("X") };
    assert!(uses(&card("Flying, Pack 2"), &pack()));
    assert!(uses(&card("Pack"), &pack()), "written wrong still counts");
    assert!(uses(&card("When this enters, pack 2."), &pack()));
    assert!(!uses(&card("Packed lunch"), &pack()));
    assert!(!uses(&card("Flying"), &pack()));
}
