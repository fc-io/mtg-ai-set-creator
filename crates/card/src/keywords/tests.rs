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
fn edits_keywords_in_set_toml() {
    let text = "# My set\nname = \"S\" # the name\n";
    let pack = keyword("Pack", "Pack {N}", "Find {N}.");
    let added = edit_set_toml(text, 0, Some(&pack)).unwrap();
    assert!(added.starts_with("# My set\nname = \"S\" # the name\n"), "{added}");
    let set = crate::SetMeta::from_toml(&added).unwrap();
    assert_eq!(set.keywords, [pack.clone()]);
    let flood = keyword("Flood", "", "");
    let two = edit_set_toml(&added, 5, Some(&flood)).unwrap();
    let renamed = edit_set_toml(&two, 0, Some(&Keyword { name: "Herd".into(), ..pack })).unwrap();
    let set = crate::SetMeta::from_toml(&renamed).unwrap();
    assert_eq!(set.keywords.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["Herd", "Flood"]);
    let gone = edit_set_toml(&edit_set_toml(&renamed, 0, None).unwrap(), 0, None).unwrap();
    assert!(!gone.contains("keywords"), "{gone}");
}

#[test]
fn reads_and_writes_set_toml() {
    let text = "name = \"S\"\n\n[[keywords]]\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N}.\"\n\n[[keywords]]\nname = \"Flood\"\nauto_reminder = false\n";
    let set = crate::SetMeta::from_toml(text).unwrap();
    assert_eq!(set.keywords.len(), 2);
    assert!(set.keywords[0].auto_reminder && !set.keywords[1].auto_reminder);
    let again = crate::SetMeta::from_toml(&set.to_toml()).unwrap();
    assert_eq!(again.keywords, set.keywords);
    assert!(!set.to_toml().contains("auto_reminder = true"));
}
