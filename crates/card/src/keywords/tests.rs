use super::*;

fn keyword(name: &str, pattern: &str, reminder: &str) -> Keyword {
    Keyword {
        name: name.into(),
        pattern: pattern.into(),
        reminder: reminder.into(),
        auto_reminder: true,
        ..Default::default()
    }
}

#[test]
fn matches_patterns_with_parameters() {
    let pack = keyword("Pack", "Pack {N}", "");
    assert_eq!(pack.matches("Pack 2"), Some(vec![("N".into(), "2".into())]));
    assert_eq!(pack.matches("pack X"), Some(vec![("N".into(), "X".into())]));
    assert_eq!(pack.matches("Pack"), None);
    assert_eq!(pack.matches("Pack two"), None);
    assert_eq!(pack.matches("Packed 2"), None);
    let marque = keyword("Letter of Marque", "Letter of Marque {cost}", "");
    assert_eq!(marque.matches("Letter of Marque {R}"), Some(vec![("cost".into(), "{R}".into())]));
    assert_eq!(marque.matches("Letter of Marque Discard a card"), Some(vec![("cost".into(), "Discard a card".into())]));
    let dormant = keyword("Dormant", "Dormant {N}—{mana}", "");
    assert_eq!(
        dormant.matches("Dormant 3—{2}{G}"),
        Some(vec![("N".into(), "3".into()), ("mana".into(), "{2}{G}".into())])
    );
    let flood = keyword("Flood", "", "");
    assert_eq!(flood.matches("Flood"), Some(vec![]));
    assert_eq!(flood.matches("Flood 1"), None);
    assert_eq!(dormant.head(), "Dormant");
    assert_eq!(flood.head(), "Flood");
}

#[test]
fn fills_in_reminder_text() {
    let pack = keyword("Pack", "Pack {N}", "Search your library for {N:words} cards named CARDNAME. {N:a} card");
    let values = pack.matches("Pack 2").unwrap();
    assert_eq!(
        pack.reminder_for(&values, Subject { name: "Wolf", type_line: "" }),
        "(Search your library for two cards named Wolf. two card)"
    );
    let values = pack.matches("Pack 1").unwrap();
    assert!(pack.reminder_for(&values, Subject { name: "Wolf", type_line: "" }).ends_with("a card)"));
    let pay = keyword("Ward", "Ward {cost}", "Counter it unless that player pays {cost}. {T}");
    let values = pay.matches("Ward {2}").unwrap();
    assert_eq!(
        pay.reminder_for(&values, Subject { name: "x", type_line: "" }),
        "(Counter it unless that player pays {2}. {T})"
    );
}

#[test]
fn cards_get_reminders_after_keyword_lines() {
    let keywords = vec![
        keyword("Pack", "Pack {N}", "Find {N:words} more."),
        keyword("Quiet", "", ""),
        Keyword { auto_reminder: false, ..keyword("Hush", "", "Shh.") },
    ];
    let mut card = Card::named("Wolf");
    card.rules_text = Some("Flying, Pack 2\nWhen this enters, Pack 2.\nHush\nPack 3 (Find three.)".into());
    let drawn = with_reminders(&card, &keywords);
    assert_eq!(
        drawn.rules_text.as_deref(),
        Some("Flying, Pack 2 (Find two more.)\nWhen this enters, Pack 2.\nHush\nPack 3 (Find three.)")
    );
    card.auto_reminder = Some(false);
    assert!(matches!(with_reminders(&card, &keywords), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn reminders_go_after_other_keywords_reminders() {
    let keywords = vec![keyword("Pack", "Pack {N}", "Find {N:words} more.")];
    let draw = |rules: &str| {
        let mut card = Card::named("Wolf");
        card.rules_text = Some(rules.into());
        with_reminders(&card, &keywords).rules_text.clone().unwrap()
    };
    // Toxic isn't a set keyword: its reminder stays, Pack's follows.
    assert_eq!(
        draw("Toxic 2, Pack 1 (Players dealt combat damage by this creature also get two poison counters.)"),
        "Toxic 2, Pack 1 (Players dealt combat damage by this creature also get two poison counters.) (Find one more.)"
    );
    // Pack's reminder already on the line, alone or merged: not twice.
    for line in [
        "Toxic 2, Pack 1 (Players get two poison counters.) (Find one more.)",
        "Toxic 2, Pack 1 (Players get two poison counters. Find one  more.)",
        "Flying, Pack 1 (<i>find one more.</i>)",
    ] {
        assert_eq!(draw(line), line);
    }
    assert_eq!(draw("Flying, Pack 2 (It flies.)"), "Flying, Pack 2 (It flies.) (Find two more.)");
}

#[test]
fn lints_keywords_written_wrong() {
    let keywords = vec![keyword("Pack", "Pack {N}", ""), keyword("Flood", "", "")];
    let mut card = Card::named("Wolf");
    card.rules_text = Some("Pack\nFlood 1\nPack 2, Flood\n{2}: Flood 1.".into());
    let lints = lint(&card, &keywords);
    assert_eq!(lints.len(), 2, "{lints:?}");
    assert!(lints[0].message.contains("“Pack {N}” (a number)"), "{}", lints[0].message);
    assert!(lints[1].message.contains("(no parameters)"), "{}", lints[1].message);
}

#[test]
fn reads_set_toml_and_writes_files() {
    let text = "name = \"S\"\n\n[[keywords]]\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N}.\"\n\n[[keywords]]\nname = \"Flood\"\nauto_reminder = false\n";
    let set = crate::SetMeta::from_toml(text).unwrap();
    assert_eq!(set.keywords.len(), 2);
    assert!(set.keywords[0].auto_reminder && !set.keywords[1].auto_reminder);
    // Read for older sets, never written: they live in keywords/ now.
    assert!(!set.to_toml().contains("keywords"));
    let text = set.keywords[0].to_toml();
    assert_eq!(Keyword::from_toml(&text).unwrap(), set.keywords[0]);
    assert!(!set.keywords[1].to_toml().contains("auto_reminder = true"));
}
