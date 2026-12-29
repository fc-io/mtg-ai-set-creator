use super::*;
use crate::{
    SetMeta,
    lang::Locale,
    lint::{apply_fix, lint_for_set},
};
use std::collections::BTreeSet;

fn example(kind: &str, text: &str) -> Card {
    Card { type_line: Some(kind.into()), rules_text: Some(text.into()), ..Card::named("Mossling") }
}

fn finding(card: &Card, set: &SetMeta) -> Option<Lint> {
    lint_for_set(card, set).into_iter().find(|l| l.id == "reminder-text")
}

fn fixed(card: &Card, set: &SetMeta) -> String {
    let fix = finding(card, set).unwrap().fix.unwrap();
    let source = card.to_toml();
    let result = Card::from_toml(&apply_fix(&source, &fix).unwrap()).unwrap();
    assert!(finding(&result, set).is_none(), "{:?}", result.rules_text);
    result.rules_text.unwrap()
}

#[test]
fn bilingual_catalog_covers_the_ability_and_action_sections() {
    let sections = |action| {
        library::INDEX
            .values()
            .filter(|e| e.action == action && e.section < 700)
            .map(|e| e.section)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(sections(false), (2..=196).collect());
    assert_eq!(sections(true), (2..=72).collect());
    for name in crate::lint::KEYWORD_ORDER {
        assert!(library::INDEX.contains_key(name), "{name}");
    }
    for (use_, contains) in [
        ("Flying", "reach"),
        ("Kicker {1}{R}", "{1}{R}"),
        ("Flashback {U/P}", "{U/P}"),
        ("Toxic 3", "3 poison counters"),
        ("Toxic 1", "one poison counter"),
        ("Suspend 4—{1}{U}", "4 time counters"),
        ("Mutate {2}{G}", "{2}{G}"),
        ("Adventure", "exile"),
        ("Transform this creature.", "other face"),
        ("Investigate.", "Clue"),
        ("Scry 1.", "top card"),
        ("Surveil 1.", "graveyard"),
        ("Forestwalk", "land"),
        ("Islandcycling {2}", "{2}"),
        ("Amass Orcs 2.", "2 +1/+1"),
        ("Ward {X}", "{X}"),
        ("More than meets the eye {1}{R}", "{1}{R}"),
    ] {
        let en = explanation(use_, false).unwrap_or_else(|| panic!("{use_}"));
        let sv = explanation(use_, true).unwrap_or_else(|| panic!("{use_}"));
        assert!(en.contains(contains), "{use_}: {en}");
        assert_ne!(en, sv);
        for text in [en, sv] {
            assert!(!text.contains("{n}") && !text.contains("{cost}"), "{use_}: {text}");
        }
    }
}

#[test]
fn numbers_costs_triggers_and_existing_reminders() {
    let card = example(
        "Creature",
        "Kicker {1}{R}\nWard {2}  \nToxic 3\nWhen this creature enters, if it was kicked, scry 2. Draw a card.\nFlying (Existing.)\n",
    );
    let result = fixed(&card, &SetMeta::default());
    assert!(result.starts_with("Kicker {1}{R} (You may pay an additional {1}{R}"));
    assert!(result.contains("pays {2}.)  \nToxic 3 ("));
    assert!(result.contains("3 poison counters.)"));
    assert!(result.contains("scry 2. (Look at the top 2 cards"));
    assert!(result.ends_with(") Draw a card.\nFlying (Existing.)\n"));
    let spell = example("Instant", "Investigate. (My reminder.) Surveil 1. Scry 2.");
    let result = fixed(&spell, &SetMeta::default());
    assert!(result.starts_with("Investigate. (My reminder.) Surveil 1. (Look at the top card"));
    assert!(result.contains(") Scry 2. (Look"));
}

#[test]
fn policy_round_trips_and_evergreens_are_opt_in() {
    let set =
        SetMeta::from_toml("[reminder_lints]\nrarities=['uncommon']\ninclude=['Flying','trample']\nexclude=['ward']")
            .unwrap();
    assert_eq!(SetMeta::from_toml(&set.to_toml()).unwrap().reminder_lints, set.reminder_lints);
    assert!(!SetMeta::default().to_toml().contains("reminder_lints"));
    let mut card = example("Creature", "Flying\nTrample\nWard {1}");
    let normal = fixed(&card, &SetMeta::default());
    assert!(normal.starts_with("Flying\nTrample\nWard {1} ("));
    assert!(finding(&card, &set).is_none());
    card.rarity = Some("uncommon".into());
    let result = fixed(&card, &set);
    assert!(result.starts_with("Flying ("));
    assert!(result.contains("\nTrample ("));
    assert!(result.ends_with("\nWard {1}"));
    card.auto_reminder = Some(false);
    assert!(finding(&card, &set).is_none());
}

#[test]
fn no_guessing_costs_or_overwriting_custom_mechanics() {
    for text in ["Ward {T}", "Ward {bad}", "Kicker {3}{", "Suspend 2—", "Toxic -1", "Scry 1.5"] {
        assert!(explanation(text, false).is_none(), "{text}");
    }
    let mut set = SetMeta::default();
    for text in ["Ward {Q}", "Toxic 3\nWard {bad}", "Ward", "Kicker {2}\nFlying"] {
        assert!(finding(&example("Creature", text), &set).unwrap().fix.is_none(), "{text}");
    }
    set.keywords.push(Keyword {
        name: "Ward".into(),
        pattern: "Ward {N}".into(),
        reminder: "Do another thing.".into(),
        ..Default::default()
    });
    assert!(finding(&example("Creature", "Ward {2}"), &set).is_none());
    for text in [
        "Flying, vigilance",
        "Wardens attack.",
        "This spell has flashback.",
        "Draw a card. (Scry 2.)",
        "Whenever you investigate, draw a card.",
        "Scryfall",
        "Investigate this mystery.",
    ] {
        assert!(finding(&example("Instant", text), &set).is_none(), "{text}");
    }
}

#[test]
fn one_click_fixes_existing_swedish_too_but_not_other_languages() {
    let source = "name = 'Mossling'\ntype_line = 'Creature'\nrules_text = 'Ward {2}' # keep\n[lang.sv]\nrules_text = 'Värn {2}'\n[lang.fr]\nrules_text = 'Parade {2}'\n";
    let card = Card::from_toml(source).unwrap();
    let set = SetMeta::default();
    let fix = finding(&card, &set).unwrap().fix.unwrap();
    assert_eq!(fix.edits.len(), 2);
    let after = apply_fix(source, &fix).unwrap();
    assert!(after.contains("Ward {2} (Whenever"));
    assert!(after.contains("Värn {2} (När"));
    assert!(after.contains("betalar {2}."));
    assert!(after.contains("# keep"));
    assert!(after.ends_with("[lang.fr]\nrules_text = 'Parade {2}'\n"));
    assert!(finding(&Card::from_toml(&after).unwrap(), &set).is_none());
}

#[test]
fn translation_only_uses_the_sets_dictionary() {
    let mut set = SetMeta { locale: Locale::built_in("sv"), ..Default::default() };
    set.locale.dict.glossary.insert("scry".into(), "sia".into());
    let source = "name = 'Pool'\ntype_line = 'Sorcery'\nrules_text = 'Scry 1. (Already explained.)'\n[lang.sv]\nrules_text = 'Sia 1.'\n";
    let card = Card::from_toml(source).unwrap();
    let lint = finding(&card, &set).unwrap();
    assert!(lint.message.starts_with("Swedish:"));
    let after = apply_fix(source, &lint.fix.unwrap()).unwrap();
    assert!(after.contains("Sia 1. (Titta på det översta kortet"));
    assert!(after.starts_with(source.split_once("[lang.sv]").unwrap().0));
    set.keywords.push(Keyword { name: "Scry".into(), ..Default::default() });
    assert!(finding(&card, &set).is_none());
}

#[test]
fn every_template_can_be_filled_in_both_languages() {
    for entry in library::INDEX.values() {
        let arguments = match entry.form {
            "plain" | "action" => "",
            "words" | "verb" => " target creature",
            "clause" => " — {T}: Draw a card.",
            "number" | "count" => " 3",
            "cost" | "payment" => " {1}{R}",
            "army" => " Orcs 2",
            "pair" => " 2—{U}",
            other => panic!("Unknown form {other}"),
        };
        let printed = format!("{}{arguments}", entry.name);
        for sv in [false, true] {
            let filled = explanation(&printed, sv).unwrap_or_else(|| panic!("{printed}"));
            assert!(!filled.is_empty() && !filled.contains("{n}") && !filled.contains("{cost}"), "{printed}");
        }
    }
}

#[test]
fn life_ward_and_swedish_actions() {
    let source = "name = 'Mossling'\ntype_line = 'Creature'\nrules_text = 'Ward—Pay 3 life.'\n[lang.sv]\nrules_text = \"Värn—Betala 3 liv.\\nNär den kommer in, undersök.\"\n";
    let card = Card::from_toml(source).unwrap();
    let result = apply_fix(source, &finding(&card, &SetMeta::default()).unwrap().fix.unwrap()).unwrap();
    assert!(result.contains("pays 3 life."));
    assert!(result.contains("betalar 3 liv."));
    assert!(result.contains("undersök. (Skapa"));
    assert!(explanation("Ward—Pay stuff life.", false).is_none());
}

#[test]
fn no_edits_inside_malformed_tokens_or_ability_word_italics_on_ward() {
    let set = SetMeta::default();
    let card = example("Instant", "Scry 1.5. Investigate.");
    assert!(finding(&card, &set).unwrap().fix.is_none());
    let card = example("Creature", "Ward — Pay 2 life.");
    let issues = lint_for_set(&card, &set);
    assert!(!issues.iter().any(|issue| issue.id == "ability-word"));
    assert!(fixed(&card, &set).contains("pays 2 life."));
}

/// Double-faced cards say "transform" (or "convert") without a reminder, as
/// Delver of Secrets does at common. A set can still ask for one.
#[test]
fn turning_a_double_faced_card_over_needs_no_reminder_unless_asked_for() {
    let delver = "At the beginning of your upkeep, look at the top card of your library. You may reveal that card. If an instant or sorcery card is revealed this way, transform Delver of Secrets.";
    let asked = SetMeta::from_toml("[reminder_lints]\ninclude=['transform','convert']").unwrap();
    for text in [delver, "{2}{U}: Transform this creature.", "Whenever this creature attacks, convert it."] {
        let card = example("Creature", text);
        assert!(finding(&card, &SetMeta::default()).is_none(), "{text}");
        assert!(finding(&card, &asked).is_some(), "{text}");
    }
    let source = "name = 'Mossling'\ntype_line = 'Creature'\n[lang.sv]\nrules_text = '{2}: Förvandla denna varelse.'\n";
    let swedish = Card::from_toml(source).unwrap();
    assert!(finding(&swedish, &SetMeta::default()).is_none());
    assert!(finding(&swedish, &asked).is_some());
    // The other keyword actions on the same card are still checked.
    let both = example("Creature", "When this creature enters, investigate.\n{2}: Transform this creature.");
    let result = fixed(&both, &SetMeta::default());
    assert!(result.contains("investigate. (Create a Clue"));
    assert!(result.ends_with("Transform this creature."));
}
