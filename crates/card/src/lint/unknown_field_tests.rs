use super::unknown_field::suggest;
use super::*;

fn unknown(text: &str) -> Vec<Lint> {
    lint(&Card::from_toml(text).unwrap()).into_iter().filter(|lint| lint.id == "unknown-field").collect()
}

fn messages(text: &str) -> Vec<String> {
    unknown(text).into_iter().map(|lint| lint.message).collect()
}

#[test]
fn flags_unknown_keys_at_every_level() {
    let text = r#"name = "Ice"
rules_txt = "Tap target permanent."
pwer = "2"

[lang.sv]
name = "Is"
flavour_text = "Kallt."

[[faces]]
name = "Fire"
Mana_Cost = "{1}{R}"

[faces.lang.sv]
rules_tetx = "Eld."
"#;
    assert_eq!(
        messages(text),
        [
            "Unknown field `rules_txt`. Did you mean `rules_text`?",
            "Unknown field `pwer`: the app ignores it.",
            "[lang.sv]: Unknown field `flavour_text`. Did you mean `flavor_text`?",
            "Fire: Unknown field `Mana_Cost`. Did you mean `mana_cost`?",
            "Fire [faces.lang.sv]: Unknown field `rules_tetx`. Did you mean `rules_text`?",
        ]
    );
    assert!(unknown(text).iter().all(|lint| lint.severity == Severity::Warn));
}

#[test]
fn suggests_only_close_keys() {
    let known = crate::fields::known(crate::fields::Level::Card);
    assert_eq!(suggest("rules_txt", known), Some("rules_text"));
    assert_eq!(suggest("RulesText", known), Some("rules_text"));
    assert_eq!(suggest("type-line", known), Some("type_line"));
    assert_eq!(suggest("flavor_txet", known), Some("flavor_text"));
    assert_eq!(suggest("artis", known), Some("artist"));
    assert_eq!(suggest("Power", known), Some("power"));
    assert_eq!(suggest("pwer", known), None);
    assert_eq!(suggest("watermark", known), None);
    assert_eq!(suggest("ai", known), None);
}

#[test]
fn the_fix_renames_the_key_and_keeps_the_file() {
    let text = r#"name = "Ice"   # the front
# what it does
rules_txt   = """
Tap target permanent.
Draw a card."""  # two lines
flavor_text = "Cold."

[lang.sv]
name = "Is"
flavour_text = 'Kallt.'

[[faces]]
name = "Fire"
Mana_Cost = "{1}{R}" # cheap
"#;
    let root = std::path::Path::new("/nowhere");
    let fixed = fix_all_of(root, text, "unknown-field", &crate::SetMeta::default()).unwrap().unwrap();
    assert_eq!(
        fixed,
        text.replace("rules_txt   =", "rules_text   =")
            .replace("flavour_text = 'Kallt.'", "flavor_text = 'Kallt.'")
            .replace("Mana_Cost =", "mana_cost =")
    );
    let card = Card::from_toml(&fixed).unwrap();
    assert_eq!(card.rules_text.as_deref(), Some("Tap target permanent.\nDraw a card."));
    assert_eq!(card.lang["sv"].flavor_text.as_deref(), Some("Kallt."));
    assert_eq!(card.faces[0].mana_cost.as_deref(), Some("{1}{R}"));
    assert!(unknown(&fixed).is_empty());
}

#[test]
fn the_fix_moves_a_misnamed_table() {
    let text =
        "name = \"Ice\"\n\n[lnag.sv]\nname = \"Is\"\n\n[x_design]\nnote = \"cold\"\n\n[lnag.de]\nname = \"Eis\"\n";
    let lints = unknown(text);
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0].message, "Unknown field `lnag`. Did you mean `lang`?");
    let fixed = apply_fix(text, lints[0].fix.as_ref().unwrap()).unwrap();
    let card = Card::from_toml(&fixed).unwrap();
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Is"));
    assert_eq!(card.lang["de"].name.as_deref(), Some("Eis"));
    assert!(fixed.find("[lang.sv]") < fixed.find("[x_design]"), "{fixed}");
}

#[test]
fn no_fix_when_the_key_is_there_already() {
    let text = "name = \"Ice\"\nrules_text = \"Tap.\"\nrules_txt = \"Untap.\"\n";
    let lints = unknown(text);
    assert_eq!(lints.len(), 1);
    assert!(lints[0].fix.is_none());
    assert_eq!(
        lints[0].message,
        "Unknown field `rules_txt`. Did you mean `rules_text`? It is there already, so the app reads that one and ignores `rules_txt`; merge them by hand."
    );
    assert_eq!(
        fix_all_of(std::path::Path::new("/nowhere"), text, "unknown-field", &crate::SetMeta::default()).unwrap(),
        None
    );
    let fix = Fix {
        label: String::new(),
        face: 0,
        edits: Vec::new(),
        rename: None,
        key: Some(KeyRename { lang: None, from: "rules_txt".into(), to: "rules_text".into() }),
    };
    assert!(apply_fix(text, &fix).is_err());
}

#[test]
fn own_fields_are_never_flagged() {
    let text = r#"name = "Ice"
notes = "Too strong?"
x_playtest = 3
x-source = "forum"
x_design = { by = "Anna" }

[mse]
stylesheet = "m15"

[lang.sv]
name = "Is"
x_note = "check"

[[faces]]
name = "Fire"
x_mood = "warm"
notes = "the back"
"#;
    assert!(unknown(text).is_empty(), "{:?}", messages(text));
    let table = "name = \"Ice\"\n\n[notes]\ndesign = \"cold\"\nplaytest = [1, 2]\n";
    assert!(unknown(table).is_empty());
}

#[test]
fn a_card_field_in_a_face_says_to_move_it() {
    // The flag and lore pages are the whole card's: in a [[faces]] table
    // they do nothing.
    let text = "name = \"Ice\"\n\n[[faces]]\nname = \"Fire\"\nflag = true\nlore = [\"places/drakudden\"]\n";
    let moved = |key: &str| {
        format!(
            "Fire: Unknown field `{key}` in a [[faces]] table: it is the whole card's, so the app ignores it here; move it to the card's top-level fields."
        )
    };
    assert_eq!(messages(text), [moved("flag"), moved("lore")]);
    assert!(unknown(text).iter().all(|lint| lint.fix.is_none()));
}
