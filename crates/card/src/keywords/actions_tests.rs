use super::super::{Keyword, KeywordTranslation, expand_reminders};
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

fn set() -> Vec<Keyword> {
    vec![
        keyword("Scry", "Scry {N}.", "Look at the top {N:multiple} card{N:s} of your library."),
        keyword("Investigate", "Investigate.", "Create a Clue token."),
        keyword(
            "Stonecast",
            "Stonecast {N}.",
            "Choose a creature an opponent controls at random. {This:type} deals {N} damage to it.",
        ),
        keyword("Pack", "Pack {N}", "Find {N:words} more."),
    ]
}

fn expand(text: &str) -> Option<String> {
    expand_reminders(text, &set(), Subject { name: "Enskälle", type_line: "Creature — Giant" }, None)
}

#[test]
fn an_action_is_a_pattern_ending_with_a_period() {
    let set = set();
    assert!(set[0].is_action() && set[1].is_action());
    assert!(!set[3].is_action());
}

#[test]
fn an_action_alone_gets_its_reminder_after_the_period() {
    assert_eq!(expand("Scry 2.").unwrap(), "Scry 2. (Look at the top two cards of your library.)");
    assert_eq!(expand("Investigate.").unwrap(), "Investigate. (Create a Clue token.)");
    assert_eq!(
        expand("Stonecast 4.").unwrap(),
        "Stonecast 4. (Choose a creature an opponent controls at random. This creature deals 4 damage to it.)"
    );
}

#[test]
fn after_a_cost_and_inside_a_sentence() {
    assert_eq!(expand("{T}: Scry 1.").unwrap(), "{T}: Scry 1. (Look at the top card of your library.)");
    assert_eq!(
        expand("Kicker {2}{R}\nWhen this creature enters, if it was kicked, stonecast 3.").unwrap(),
        "Kicker {2}{R}\nWhen this creature enters, if it was kicked, stonecast 3. (Choose a creature an opponent \
         controls at random. This creature deals 3 damage to it.)"
    );
    assert_eq!(
        expand("When this creature dies, scry 2, then draw a card.").unwrap(),
        "When this creature dies, scry 2, then draw a card. (Look at the top two cards of your library.)"
    );
}

#[test]
fn several_on_one_line() {
    assert_eq!(
        expand("Scry 1. Investigate. Draw a card.").unwrap(),
        "Scry 1. (Look at the top card of your library.) Investigate. (Create a Clue token.) Draw a card."
    );
}

#[test]
fn no_duplicate_and_not_inside_other_words() {
    assert_eq!(expand("Scry 2. (Look at the top two cards of your library.)"), None);
    assert_eq!(expand("Scry 2. (My own reminder.)"), None);
    assert_eq!(expand("Creatures that scry can't attack."), None);
    assert_eq!(expand("Draw a card for each card you investigated."), None);
    // A keyword ability still works as before.
    assert_eq!(expand("Flying, Pack 2").unwrap(), "Flying, Pack 2 (Find two more.)");
}

#[test]
fn the_card_can_say_no() {
    let mut card = crate::Card { name: "x".into(), rules_text: Some("Scry 1.".into()), ..Default::default() };
    assert!(matches!(super::super::with_reminders(&card, &set()), std::borrow::Cow::Owned(_)));
    card.auto_reminder = Some(false);
    assert!(matches!(super::super::with_reminders(&card, &set()), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_translation_gets_the_translated_reminder() {
    let mut stonecast = set().remove(2);
    stonecast.lang.insert(
        "sv".into(),
        KeywordTranslation {
            name: "Stenkast".into(),
            reminder: "Slumpa fram ett target hos motståndarnas gubbar. {This:type} gör {N} skada på den.".into(),
            ..Default::default()
        },
    );
    let keywords = crate::lang::shown::localized_keywords(&[stonecast], "sv");
    let dict = crate::lang::Locale::built_in("sv").dict;
    let subject = Subject { name: "Enskälle", type_line: "Creature — Giant" };
    assert_eq!(
        expand_reminders("{T}: Stenkast 3.", &keywords, subject, Some(&dict.reminder)).unwrap(),
        "{T}: Stenkast 3. (Slumpa fram ett target hos motståndarnas gubbar. Denna varelse gör 3 skada på den.)"
    );
    assert!(
        expand_reminders("När den kommer in, utför Stenkast 3.", &keywords, subject, Some(&dict.reminder))
            .unwrap()
            .ends_with(
                "utför Stenkast 3. (Slumpa fram ett target hos motståndarnas gubbar. Denna varelse gör 3 skada på den.)"
            )
    );
}

#[test]
fn the_lint_flags_an_action_without_its_parameters() {
    let lint = |text: &str| {
        let card = crate::Card { name: "x".into(), rules_text: Some(text.into()), ..Default::default() };
        super::super::lint(&card, &set()).into_iter().map(|lint| lint.message).collect::<Vec<_>>()
    };
    assert!(lint("{T}: Stonecast 3.\nScry 1\nWhen it dies, scry 2, then draw a card.").is_empty());
    assert_eq!(
        lint("{T}: Stonecast."),
        ["“Stonecast”: the set's keyword Stonecast is written “Stonecast {N}.” (a number)."]
    );
}
