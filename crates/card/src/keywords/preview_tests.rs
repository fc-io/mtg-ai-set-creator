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

#[test]
fn explains_forms_with_examples() {
    let notes = param_notes(&pack());
    assert_eq!(notes[0].uses[0].1, "in words, a for one: “a” (Pack 1), “two” (Pack 2)");
    assert_eq!(notes[0].uses[1].1, "s unless it is one: nothing (Pack 1), “s” (Pack 2)");
    let ward = Keyword {
        name: "Ward".into(),
        pattern: "Ward {cost}".into(),
        reminder: "Unless its controller {cost:+pays }.".into(),
        ..Default::default()
    };
    assert!(
        param_notes(&ward)[0].uses[0]
            .1
            .ends_with("“pays {2}{G}” (Ward {2}{G}), “discard a card” (Ward Discard a card)")
    );
}

#[test]
fn explains_this_and_cardname() {
    let rally = Keyword {
        name: "Rally".into(),
        pattern: "Rally {N}".into(),
        reminder: "When {this:creature} attacks, CARDNAME gets +{N}/+0.".into(),
        ..Default::default()
    };
    let notes = other_notes(&rally);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].placeholder, "{this:creature}");
    let on: Vec<(&str, &str)> = notes[0].uses.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(
        on,
        [
            ("on a creature", "“this creature”"),
            ("on a land", "“this land”"),
            ("on an Aura", "“that creature”"),
            ("on an instant", "“that creature”"),
            ("{this:type} instead", "the card's own type, “this enchantment” on an Aura")
        ]
    );
    assert_eq!((notes[1].placeholder.as_str(), notes[1].uses[0].1.as_str()), ("CARDNAME", "“Rally 1 Example”"));
    let own = Keyword { reminder: "Sacrifice {this:type}.".into(), ..rally.clone() };
    assert_eq!(other_notes(&own)[0].uses[1].1, "“this land”");
    assert_eq!(other_notes(&own)[0].uses.len(), 4);
    assert!(other_notes(&pack()).iter().all(|note| note.placeholder == "CARDNAME"));

    // The examples: Rally 1 and 2 on creatures, then a land and an Aura.
    let cards = example_cards(&rally);
    let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["Rally 1 Example", "Rally 2 Example", "Rally 1 Land", "Rally 1 Aura"]);
    let drawn: Vec<String> = cards
        .iter()
        .map(|card| super::super::with_reminders(card, &[drawn(&rally)]).rules_text.clone().unwrap())
        .collect();
    assert!(drawn[0].contains("When this creature attacks"));
    assert!(drawn[2].contains("When this land attacks, Rally 1 Land gets"));
    assert!(drawn[3].contains("When that creature attacks, Rally 1 Aura gets"));
    let mse = Keyword { reminder: "When {this:creature|that} attacks.".into(), ..rally.clone() };
    assert_eq!(other_notes(&mse)[0].uses[1].1, "“that creature”");
    assert_eq!(example_cards(&pack()).len(), 2);
    let kinds: Vec<Option<&str>> = cards.iter().map(example_kind).collect();
    assert_eq!(kinds, [None, None, Some("a land"), Some("an Aura")]);
}
