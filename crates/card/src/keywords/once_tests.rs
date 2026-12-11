use super::super::{Keyword, KeywordTranslation, Subject, expand_reminders, with_reminders};
use crate::Card;

fn keyword(name: &str, pattern: &str, reminder: &str) -> Keyword {
    Keyword {
        name: name.into(),
        pattern: pattern.into(),
        reminder: reminder.into(),
        auto_reminder: true,
        ..Default::default()
    }
}

fn stonecast() -> Keyword {
    let mut stonecast = keyword(
        "Stonecast",
        "Stonecast {N}.",
        "Choose a creature an opponent controls at random. {This:type} deals {N} damage to it.",
    );
    stonecast.lang.insert(
        "sv".into(),
        KeywordTranslation {
            name: "Stenkast".into(),
            reminder: "Slumpa fram ett target hos motståndarnas gubbar. {This:type} gör {N} skada på den.".into(),
            ..Default::default()
        },
    );
    stonecast
}

fn set() -> Vec<Keyword> {
    vec![
        stonecast(),
        keyword("Scry", "Scry {N}.", "Look at the top {N:multiple} card{N:s} of your library."),
        keyword("Investigate", "Investigate.", "Create a Clue token."),
        keyword("Pack", "Pack {N}", "Find {N:words} more."),
    ]
}

fn expand(text: &str) -> Option<String> {
    expand_reminders(text, &set(), Subject { name: "Giant", type_line: "Creature — Giant" }, None)
}

const STONECAST_X: &str = "(Choose a creature an opponent controls at random. This creature deals X damage to it.)";

#[test]
fn hesterslid_gets_one_reminder_with_x_after_its_last_use() {
    assert_eq!(
        expand("When this creature enters, stonecast 3. Then stonecast 4.").unwrap(),
        format!("When this creature enters, stonecast 3. Then stonecast 4. {STONECAST_X}")
    );
}

#[test]
fn hesterslid_in_swedish_gets_one_reminder() {
    let set = crate::SetMeta {
        language: "sv".into(),
        locale: crate::lang::Locale::built_in("sv"),
        keywords: vec![stonecast()],
        ..Default::default()
    };
    let card = Card::from_toml(
        "name = \"Giant of Hesterslid\"\ntype_line = \"Creature — Giant\"\nrules_text = \"When this creature enters, \
         stonecast 3. Then stonecast 4.\"\n\n[lang.sv]\nrules_text = \"När den här gubben kommer in, utför Stenkast 3. \
         Utför sen Stenkast 4.\"\n",
    )
    .unwrap();
    let shown = crate::lang::shown::with_shown_rules(&card, &set);
    assert_eq!(
        shown.lang["sv"].rules_text.as_deref().unwrap(),
        "När den här gubben kommer in, utför Stenkast 3. Utför sen Stenkast 4. (Slumpa fram ett target hos \
         motståndarnas gubbar. Denna varelse gör X skada på den.)"
    );
}

#[test]
fn the_same_use_twice_keeps_its_number() {
    assert_eq!(
        expand("Scry 2. Then you may scry 2.").unwrap(),
        "Scry 2. Then you may scry 2. (Look at the top two cards of your library.)"
    );
    // Jadelight Ranger, Secrets of the Key.
    assert_eq!(
        expand("Investigate. If this spell was cast from a graveyard, investigate twice instead.").unwrap(),
        "Investigate. If this spell was cast from a graveyard, investigate twice instead. (Create a Clue token.)"
    );
}

#[test]
fn only_the_first_line_using_a_keyword_gets_it() {
    assert_eq!(
        expand("When this creature enters, stonecast 3.\n{T}: Stonecast 3.").unwrap(),
        "When this creature enters, stonecast 3. (Choose a creature an opponent controls at random. This creature \
         deals 3 damage to it.)\n{T}: Stonecast 3."
    );
    assert_eq!(
        expand("When this creature enters, stonecast 3.\n{T}: Stonecast 1.").unwrap(),
        format!("When this creature enters, stonecast 3. {STONECAST_X}\n{{T}}: Stonecast 1.")
    );
    assert_eq!(expand("Pack 2\nFlying, Pack 2").unwrap(), "Pack 2 (Find two more.)\nFlying, Pack 2");
}

#[test]
fn different_keywords_each_get_theirs() {
    assert_eq!(
        expand("Scry 1. Investigate.\nWhen this creature dies, investigate.").unwrap(),
        "Scry 1. (Look at the top card of your library.) Investigate. (Create a Clue token.)\nWhen this creature \
         dies, investigate."
    );
    assert_eq!(
        expand("Stonecast 2. Scry 1. Stonecast 2.").unwrap(),
        "Stonecast 2. Scry 1. (Look at the top card of your library.) Stonecast 2. (Choose a creature an opponent \
         controls at random. This creature deals 2 damage to it.)"
    );
}

#[test]
fn a_keyword_once_is_as_before() {
    assert_eq!(
        expand("When this creature enters, stonecast 3.").unwrap(),
        "When this creature enters, stonecast 3. (Choose a creature an opponent controls at random. This creature \
         deals 3 damage to it.)"
    );
    assert_eq!(expand("Flying, Pack 2").unwrap(), "Flying, Pack 2 (Find two more.)");
}

#[test]
fn the_cards_own_reminder_counts() {
    // Written by the card for the first use: none added for the second.
    assert_eq!(expand("Scry 2. (Look at the top two cards.)\n{T}: Scry 1."), None);
    // A use with its own reminder doesn't make the other's generic.
    assert_eq!(
        expand("Pack 3 (Find three.)\nWhen this enters, scry 1.\nFlying, Pack 2").unwrap(),
        "Pack 3 (Find three.)\nWhen this enters, scry 1. (Look at the top card of your library.)\nFlying, Pack 2"
    );
}

#[test]
fn each_face_counts_for_itself() {
    let card = Card::from_toml(
        "name = \"Front\"\nlayout = \"transform\"\ntype_line = \"Creature — Giant\"\nrules_text = \"Scry 1. Then \
         scry 1.\"\n\n[[faces]]\nname = \"Back\"\ntype_line = \"Creature — Giant\"\nrules_text = \"{T}: Scry 1.\"\n",
    )
    .unwrap();
    let drawn = with_reminders(&card, &set());
    assert_eq!(drawn.rules_text.as_deref().unwrap(), "Scry 1. Then scry 1. (Look at the top card of your library.)");
    assert_eq!(drawn.faces[0].rules_text.as_deref().unwrap(), "{T}: Scry 1. (Look at the top card of your library.)");
}
