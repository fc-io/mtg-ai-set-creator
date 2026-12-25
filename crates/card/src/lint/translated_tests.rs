//! Lints on a card's translations (`[lang.<code>]`): the language-neutral
//! rules run on each translation, and an English fix that changes the
//! translation the same way (`translated.rs`).

use super::*;
use crate::SetMeta;
use crate::lang::Locale;

fn swedish_set() -> SetMeta {
    SetMeta { locale: Locale::built_in("sv"), ..Default::default() }
}

fn english_set() -> SetMeta {
    SetMeta::default()
}

fn lints(text: &str, set: &SetMeta) -> Vec<Lint> {
    lint_for_set(&Card::from_toml(text).unwrap(), set)
}

fn find_in(lints: &[Lint], id: &str) -> Lint {
    lints.iter().find(|lint| lint.id == id).cloned().unwrap_or_else(|| panic!("no {id} in {lints:#?}"))
}

/// A spell named in its own rules text in both languages, as Runblixt
/// (Runebolt) was in the Swedish set it was found in.
const SPARK: &str = r#"name = "Spark"
mana_cost = "{1}{R}"
type_line = "Instant"
art_prompt = "A spark"
rules_text = "Spark deals 2 damage to any target."

[lang.sv]
name = "Gnista"
rules_text = "Gnista gör 2 skada på valfritt mål."
"#;

#[test]
fn an_english_fix_changes_the_translation_too() {
    let lints = lints(SPARK, &swedish_set());
    let lint = find_in(&lints, "self-name");
    let fix = lint.fix.expect("a fix");
    let out = apply_fix(SPARK, &fix).unwrap();
    let card = Card::from_toml(&out).unwrap();
    assert_eq!(card.rules_text.as_deref(), Some("This spell deals 2 damage to any target."));
    let sv = &card.lang["sv"];
    assert_eq!(sv.rules_text.as_deref(), Some("Denna besvärjelse gör 2 skada på valfritt mål."));
    assert_eq!(sv.name.as_deref(), Some("Gnista"));
    assert!(lint.message.contains("Swedish"), "{}", lint.message);
    // Folded into the English lint, not listed twice.
    assert_eq!(lints.iter().filter(|lint| lint.id == "self-name").count(), 1, "{lints:#?}");
}

#[test]
fn fix_all_of_fixes_every_language() {
    let root = tempfile::tempdir().unwrap();
    let out = fix_all_of(root.path(), SPARK, "self-name", &swedish_set()).unwrap().expect("fixed");
    assert!(out.contains("\"This spell deals 2 damage to any target.\""), "{out}");
    assert!(out.contains("\"Denna besvärjelse gör 2 skada på valfritt mål.\""), "{out}");
    assert_eq!(fix_all_of(root.path(), &out, "self-name", &swedish_set()).unwrap(), None);
}

#[test]
fn a_problem_only_in_the_translation_is_a_lint_naming_the_language() {
    let text = SPARK.replace("Spark deals", "This spell deals");
    let lints = lints(&text, &swedish_set());
    let lint = find_in(&lints, "self-name");
    assert!(lint.message.starts_with("Swedish: "), "{}", lint.message);
    assert!(lint.message.contains("Gnista"), "{}", lint.message);
    let out = apply_fix(&text, lint.fix.as_ref().expect("a fix")).unwrap();
    assert!(out.contains("rules_text = \"This spell deals 2 damage to any target.\""), "{out}");
    assert!(out.contains("rules_text = \"Denna besvärjelse gör 2 skada på valfritt mål.\""), "{out}");
}

#[test]
fn every_language_the_card_has_is_linted_even_in_an_english_set() {
    let text = format!("{SPARK}\n[lang.de]\nname = \"Funke\"\nrules_text = \"Funke fügt einem Ziel 2 Schaden zu.\"\n");
    let lints = lints(&text, &english_set());
    let lint = find_in(&lints, "self-name");
    // Swedish has words for "this spell" in the built-in dictionary.
    let out = apply_fix(&text, lint.fix.as_ref().unwrap()).unwrap();
    assert!(out.contains("Denna besvärjelse gör"), "{out}");
    // German has no dictionary: flagged, by hand.
    let german = lints.iter().find(|lint| lint.message.starts_with("German: ")).expect("a German lint");
    assert_eq!(german.id, "self-name");
    assert!(german.fix.is_none());
    assert!(german.message.contains("by hand"), "{}", german.message);
    assert!(out.contains("Funke fügt"), "German untouched: {out}");
}

#[test]
fn hyphens_and_cardname_in_a_translation_are_fixed_there() {
    let text = r#"name = "Spark"
type_line = "Instant"
art_prompt = "A spark"
rules_text = "This spell deals 2 damage to any target."

[lang.sv]
rules_text = "Kraft - CARDNAME gör 2 skada på valfritt mål."
"#;
    let lints = lints(text, &swedish_set());
    let hyphen = find_in(&lints, "rules-hyphen");
    assert!(hyphen.message.starts_with("Swedish: "), "{}", hyphen.message);
    let out = apply_fix(text, hyphen.fix.as_ref().unwrap()).unwrap();
    assert!(out.contains("\"Kraft — CARDNAME gör"), "{out}");
    let cardname = find_in(&lints, "cardname");
    let out = apply_fix(text, cardname.fix.as_ref().unwrap()).unwrap();
    assert!(out.contains("Kraft - denna besvärjelse gör"), "{out}");
}

#[test]
fn type_line_dashes_in_a_translation() {
    let text = r#"name = "Bear"
type_line = "Creature Bear"
art_prompt = "A bear"
power = "2"
toughness = "2"

[lang.sv]
type_line = "Varelse Björn"
"#;
    let found = lints(text, &swedish_set());
    let dash = find_in(&found, "type-line-dash");
    let out = apply_fix(text, dash.fix.as_ref().unwrap()).unwrap();
    assert!(out.contains("type_line = \"Creature — Bear\""), "{out}");
    assert!(out.contains("type_line = \"Varelse — Björn\""), "{out}");
    // A hyphen in the Swedish one only.
    let text = text.replace("Creature Bear", "Creature — Bear").replace("Varelse Björn", "Varelse - Björn");
    let lints = lints(&text, &swedish_set());
    let hyphen = find_in(&lints, "type-line-hyphen");
    assert!(hyphen.message.starts_with("Swedish: "), "{}", hyphen.message);
    let out = apply_fix(&text, hyphen.fix.as_ref().unwrap()).unwrap();
    assert!(out.contains("type_line = \"Varelse — Björn\""), "{out}");
}

#[test]
fn a_type_line_dash_the_dictionary_cannot_place_is_flagged() {
    let text = r#"name = "Bear"
type_line = "Creature — Bear"
art_prompt = "A bear"
power = "2"
toughness = "2"

[lang.sv]
type_line = "Björnvarelse Stor"
"#;
    let lints = lints(text, &swedish_set());
    let dash = find_in(&lints, "type-line-dash");
    assert!(dash.message.starts_with("Swedish: "), "{}", dash.message);
    assert!(dash.fix.is_none());
}

#[test]
fn keyword_order_in_a_translation() {
    let text = r#"name = "Bird"
type_line = "Creature — Bird"
art_prompt = "A bird"
power = "1"
toughness = "1"
rules_text = "Vigilance\nFlying"

[lang.sv]
rules_text = "Vaksamhet\nFlygande"
"#;
    let lints = lints(text, &swedish_set());
    let lint = find_in(&lints, "keywords-one-line");
    let out = apply_fix(text, lint.fix.as_ref().unwrap()).unwrap();
    let card = Card::from_toml(&out).unwrap();
    assert_eq!(card.rules_text.as_deref(), Some("Flying, vigilance"));
    assert_eq!(card.lang["sv"].rules_text.as_deref(), Some("Flygande, vaksamhet"));
}

#[test]
fn a_saga_translation_without_its_reminder_is_flagged() {
    let text = r#"name = "Tale"
type_line = "Enchantment — Saga"
art_prompt = "A tale"
rules_text = "I — Draw a card.\nII — Draw a card.\nIII — Draw a card."

[lang.sv]
rules_text = "I — Dra ett kort.\nII — Dra ett kort.\nIII — Dra ett kort."
"#;
    let found = lints(text, &swedish_set());
    let english = found.iter().find(|l| l.id == "type-reminder" && !l.message.starts_with("Swedish")).unwrap();
    assert!(english.fix.is_some());
    assert!(english.message.contains("Swedish"), "says the Swedish isn't fixed: {}", english.message);
    let swedish = found.iter().find(|l| l.id == "type-reminder" && l.message.starts_with("Swedish: ")).unwrap();
    assert!(swedish.fix.is_none());
    // Once the Swedish has its reminder, no lint.
    let done = text.replace("rules_text = \"I — Dra", "rules_text = \"(Lägg en kunskapsmarkör …)\\nI — Dra");
    assert!(!lints(&done, &swedish_set()).iter().any(|l| l.message.starts_with("Swedish: ")));
}

#[test]
fn english_only_wording_leaves_translations_alone() {
    let text = r#"name = "Elf"
type_line = "Creature — Elf"
art_prompt = "An elf"
power = "1"
toughness = "1"
rules_text = "When this creature enters the battlefield, draw a card."

[lang.sv]
rules_text = "När denna varelse kommer in på slagfältet drar du ett kort."
"#;
    let lints = lints(text, &swedish_set());
    let etb = find_in(&lints, "etb-wording");
    assert!(!etb.message.contains("Swedish"), "{}", etb.message);
    assert!(etb.fix.unwrap().edits.iter().all(|edit| edit.lang.is_none()));
    assert!(!lints.iter().any(|l| l.message.starts_with("Swedish")), "{lints:#?}");
}

#[test]
fn a_back_faces_translation_is_fixed_in_its_own_table() {
    let text = r#"name = "Day"
layout = "transform"
type_line = "Creature — Human"
power = "2"
toughness = "2"
art_prompt = "x"
rules_text = "Draw a card."

[lang.sv]
name = "Dag"

[[faces]]
name = "Night"
type_line = "Creature — Werewolf"
power = "4"
toughness = "4"
art_prompt = "y"
rules_text = "Night gets +1/+1."

[faces.lang.sv]
name = "Natt"
rules_text = "Natt får +1/+1." # kept
"#;
    let lints = lints(text, &swedish_set());
    let lint = find_in(&lints, "self-name");
    let fix = lint.fix.unwrap();
    assert_eq!(fix.face, 1);
    let out = apply_fix(text, &fix).unwrap();
    assert!(out.contains("rules_text = \"This creature gets +1/+1.\""), "{out}");
    assert!(out.contains("rules_text = \"Denna varelse får +1/+1.\" # kept"), "{out}");
    assert!(out.contains("[lang.sv]\nname = \"Dag\"\n\n[[faces]]"), "front untouched: {out}");
}

#[test]
fn a_translation_edit_without_its_table_makes_it() {
    let fix = Fix {
        label: "x".into(),
        face: 0,
        edits: vec![FieldEdit { field: "rules_text", value: Some("Ny".into()), lang: Some("sv".into()) }],
        rename: None,
        key: None,
    };
    let out = apply_fix("name = \"A\"\n", &fix).unwrap();
    let card = Card::from_toml(&out).unwrap();
    assert_eq!(card.lang["sv"].rules_text.as_deref(), Some("Ny"), "{out}");
}
