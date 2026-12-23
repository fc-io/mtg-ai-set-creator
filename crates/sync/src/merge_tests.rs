use super::*;

const BASE: &str = r#"name = "Serra Angel"
mana_cost = "{3}{W}{W}"
type_line = "Creature — Angel"
# Evasive and on defence.
rules_text = "Flying, vigilance"
flavor_text = "Born with wings of light."
power = "4"
toughness = "4"
printed_art = [1, 2]
"#;

fn conflicts(merge: &FieldMerge) -> Vec<String> {
    merge.conflicts().map(|change| change.path.to_string()).collect()
}

#[test]
fn one_sided_changes_merge_by_themselves() {
    let mine = BASE.replace("Flying, vigilance", "Flying, vigilance, lifelink");
    let theirs =
        BASE.replace("Born with wings of light.", "Her wings shine.").replace("power = \"4\"", "power = \"5\"");
    let merge = FieldMerge::new(Some(BASE), &mine, &theirs).unwrap();
    assert!(!merge.has_conflicts());
    let mine_changed: Vec<_> = merge.changed_by(Side::Mine).map(|c| c.path.to_string()).collect();
    let theirs_changed: Vec<_> = merge.changed_by(Side::Theirs).map(|c| c.path.to_string()).collect();
    assert_eq!(mine_changed, ["rules_text"]);
    assert_eq!(theirs_changed, ["flavor_text", "power"]);
    let merged = apply(&merge, &mine, &theirs, |_| None).unwrap();
    assert!(merged.contains("Flying, vigilance, lifelink"));
    assert!(merged.contains("Her wings shine."));
    assert!(merged.contains("power = \"5\""));
    assert!(merged.contains("# Evasive and on defence."), "comments are kept");
    assert!(card::Card::from_toml(&merged).is_ok());
}

#[test]
fn the_same_change_on_both_sides_is_no_conflict() {
    let changed = BASE.replace("power = \"4\"", "power = \"3\"");
    let merge = FieldMerge::new(Some(BASE), &changed, &changed).unwrap();
    assert!(!merge.has_conflicts());
    assert_eq!(apply(&merge, &changed, &changed, |_| None).unwrap(), changed);
}

#[test]
fn layout_alone_is_no_change() {
    let reformatted = BASE.replace("printed_art = [1, 2]", "printed_art = [\n  1,\n  2,\n]");
    let merge = FieldMerge::new(Some(BASE), &reformatted, BASE).unwrap();
    assert!(merge.changes.is_empty());
}

#[test]
fn different_changes_to_a_field_conflict() {
    let mine = BASE.replace("Flying, vigilance", "Flying, first strike");
    let theirs = BASE.replace("Flying, vigilance", "Flying, lifelink").replace("Born with", "Made of");
    let merge = FieldMerge::new(Some(BASE), &mine, &theirs).unwrap();
    assert_eq!(conflicts(&merge), ["rules_text"]);
    let change = merge.conflicts().next().unwrap();
    assert_eq!(show(change.mine.as_ref()), "Flying, first strike");
    assert_eq!(show(change.theirs.as_ref()), "Flying, lifelink");
    assert_eq!(show(change.base.as_ref()), "Flying, vigilance");
    // Keep mine for the conflict: theirs' flavor text still comes in.
    let kept = apply(&merge, &mine, &theirs, |_| None).unwrap();
    assert!(kept.contains("Flying, first strike") && kept.contains("Made of"));
    // Keep theirs.
    let taken = merge_all(Some(BASE), &mine, &theirs, Side::Theirs).unwrap();
    assert!(taken.contains("Flying, lifelink") && taken.contains("Made of"));
}

#[test]
fn arrays_are_one_value() {
    let mine = BASE.replace("printed_art = [1, 2]", "printed_art = [1, 2, 3]");
    let theirs = BASE.replace("printed_art = [1, 2]", "printed_art = [2]");
    let merge = FieldMerge::new(Some(BASE), &mine, &theirs).unwrap();
    assert_eq!(conflicts(&merge), ["printed_art"]);
    let only_theirs = FieldMerge::new(Some(BASE), BASE, &theirs).unwrap();
    assert!(!only_theirs.has_conflicts());
    assert!(apply(&only_theirs, BASE, &theirs, |_| None).unwrap().contains("printed_art = [2]"));
}

#[test]
fn multiline_strings_come_across_as_written() {
    let theirs = BASE.replace(
        "rules_text = \"Flying, vigilance\"",
        "rules_text = \"\"\"\nFlying, vigilance\nWhen Serra Angel enters, you gain 3 life.\"\"\"",
    );
    let mine = BASE.replace("toughness = \"4\"", "toughness = \"5\"");
    let merged = merge_all(Some(BASE), &mine, &theirs, Side::Mine).unwrap();
    assert!(merged.contains("rules_text = \"\"\"\nFlying, vigilance\nWhen Serra Angel enters"), "{merged}");
    assert!(merged.contains("toughness = \"5\""));
    let card = card::Card::from_toml(&merged).unwrap();
    assert!(card.rules_text.unwrap().contains("gain 3 life"));
}

#[test]
fn fields_added_and_removed() {
    let mine = format!("{BASE}artist = \"Me\"\n");
    let theirs = BASE.replace("flavor_text = \"Born with wings of light.\"\n", "");
    let merge = FieldMerge::new(Some(BASE), &mine, &theirs).unwrap();
    assert!(!merge.has_conflicts());
    let merged = apply(&merge, &mine, &theirs, |_| None).unwrap();
    assert!(merged.contains("artist = \"Me\""));
    assert!(!merged.contains("flavor_text"), "{merged}");
    // Removed on one side, changed on the other: a conflict.
    let changed = BASE.replace("Born with", "Made of");
    let merge = FieldMerge::new(Some(BASE), &changed, &theirs).unwrap();
    assert_eq!(conflicts(&merge), ["flavor_text"]);
    assert_eq!(show(merge.conflicts().next().unwrap().theirs.as_ref()), "(none)");
}

const FACES: &str = r#"name = "Delver of Secrets"
layout = "transform"

[[faces]]
name = "Delver of Secrets"
rules_text = "Look at the top card."

[[faces]]
name = "Insectile Aberration"
rules_text = "Flying"
flavor_text = "Bzzt."
"#;

#[test]
fn faces_merge_field_by_field() {
    let mine = FACES.replace("Look at the top card.", "Look at the top card of your library.");
    let theirs = FACES.replace("Bzzt.", "Buzz.");
    let merge = FieldMerge::new(Some(FACES), &mine, &theirs).unwrap();
    assert!(!merge.has_conflicts());
    let merged = apply(&merge, &mine, &theirs, |_| None).unwrap();
    assert!(merged.contains("of your library") && merged.contains("Buzz."), "{merged}");
    let card = card::Card::from_toml(&merged).unwrap();
    assert_eq!(card.faces.len(), 2);

    let both = mine.replace("Bzzt.", "Zzz.");
    let merge = FieldMerge::new(Some(FACES), &both, &theirs).unwrap();
    assert_eq!(conflicts(&merge), ["faces[1].flavor_text"]);
    assert_eq!(merge.conflicts().next().unwrap().path.label(), "the back face's flavour text");
    let taken = apply(&merge, &both, &theirs, |_| Some(Side::Theirs)).unwrap();
    assert!(taken.contains("Buzz.") && taken.contains("of your library"));
}

#[test]
fn inline_tables_merge_too() {
    let base = "name = \"X\"\nstyle = { frame = \"m15\", border = \"black\" }\n";
    let mine = "name = \"X\"\nstyle = { frame = \"m15\", border = \"white\" }\n";
    let theirs = "name = \"X\"\nstyle = { frame = \"future\", border = \"black\" }\n";
    let merged = merge_all(Some(base), mine, theirs, Side::Mine).unwrap();
    assert!(merged.contains("frame = \"future\"") && merged.contains("border = \"white\""), "{merged}");
}

#[test]
fn added_on_both_sides_without_a_base() {
    let mine = "name = \"A\"\npower = \"1\"\n";
    let theirs = "name = \"A\"\npower = \"2\"\ntoughness = \"2\"\n";
    let merge = FieldMerge::new(None, mine, theirs).unwrap();
    assert_eq!(conflicts(&merge), ["power"]);
    let merged = apply(&merge, mine, theirs, |_| None).unwrap();
    assert!(merged.contains("power = \"1\"") && merged.contains("toughness = \"2\""));
}

#[test]
fn bad_toml_is_an_error() {
    assert!(FieldMerge::new(Some(BASE), "name = ", BASE).is_err());
}

#[test]
fn labels_read_as_words() {
    let path = FieldPath(vec![Seg::Key("rules_text".into())]);
    assert_eq!(path.label(), "rules text");
    let path = FieldPath(vec![Seg::Key("faces".into()), Seg::Index(2), Seg::Key("name".into())]);
    assert_eq!(path.label(), "face 3's name");
    assert_eq!(path.to_string(), "faces[2].name");
}
