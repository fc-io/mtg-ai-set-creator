use super::*;
use crate::SetMeta;

const SET: &str = r#"# The set itself
name = "Sample Set"   # shown in the title
code = "SMP"
mystery = 3           # not the app's
art_style = "classic-painterly"

[targets]
preset = "zen"

[[archetypes]]
pair = "WU"   # fliers
name = "Fliers"
description = "Evasive creatures."
glyph = "wing"

[[archetypes]]
pair = "BR"
name = "Sacrifice"
"#;

#[test]
fn a_field_edit_changes_only_its_line() {
    let text = with_field(SET, SetField::Name, "Skyward  ").unwrap();
    assert_eq!(text, SET.replace(r#"name = "Sample Set""#, r#"name = "Skyward""#));
    assert!(text.contains("# shown in the title"));
    assert_eq!(SetMeta::from_toml(&text).unwrap().name, "Skyward");
}

#[test]
fn a_new_field_goes_among_the_settings_and_an_empty_one_goes_away() {
    let text = with_field(SET, SetField::Copyright, "™ & © 2026 Me").unwrap();
    let set = SetMeta::from_toml(&text).unwrap();
    assert_eq!(set.copyright, "™ & © 2026 Me");
    assert!(text.find("copyright").unwrap() < text.find("[targets]").unwrap());
    let text = with_field(&text, SetField::Copyright, " ").unwrap();
    assert_eq!(text, SET);
    let text = with_field(SET, SetField::ArtStyle, "").unwrap();
    assert!(!text.contains("art_style"));
    // The name keeps its place while it is retyped.
    let text = with_field(SET, SetField::Name, "").unwrap();
    assert!(text.starts_with("# The set itself\nname = \"\"   # shown in the title\ncode"), "{text}");
    assert_eq!(with_field(&text, SetField::Name, "Sample Set").unwrap(), SET);
}

#[test]
fn unknown_settings_and_comments_survive_every_edit() {
    let mut text = SET.to_string();
    for field in SetField::ALL {
        text = with_field(&text, field, "X").unwrap();
    }
    text = with_archetype_field(&text, 0, ArchetypeField::Name, "Skies").unwrap();
    text = with_archetype_added(&text, "rg").unwrap();
    text = with_archetype_removed(&text, 1).unwrap();
    for kept in ["# The set itself", "mystery = 3", "# not the app's", "[targets]", "preset = \"zen\"", "# fliers"] {
        assert!(text.contains(kept), "{kept} lost:\n{text}");
    }
    let set = SetMeta::from_toml(&text).unwrap();
    assert_eq!(set.extra.get("mystery").and_then(|v| v.as_integer()), Some(3));
    assert_eq!(set.archetypes[0].extra.get("glyph").and_then(|v| v.as_str()), Some("wing"));
    let pairs: Vec<_> = set.archetypes.iter().map(|a| (a.pair.as_str(), a.name.as_str())).collect();
    assert_eq!(pairs, [("WU", "Skies"), ("RG", "")]);
}

#[test]
fn archetypes_are_edited_added_and_removed_in_place() {
    let text = with_archetype_field(SET, 1, ArchetypeField::Description, "Death triggers.").unwrap();
    let set = SetMeta::from_toml(&text).unwrap();
    assert_eq!(set.archetypes[1].description, "Death triggers.");
    let text = with_archetype_field(&text, 1, ArchetypeField::Pair, "rb").unwrap();
    assert_eq!(SetMeta::from_toml(&text).unwrap().archetypes[1].pair, "RB");
    // A pair can't be taken out.
    let text = with_archetype_field(&text, 1, ArchetypeField::Pair, "").unwrap();
    assert_eq!(SetMeta::from_toml(&text).unwrap().archetypes.len(), 2);
    assert!(with_archetype_field(SET, 5, ArchetypeField::Name, "x").is_err());

    let none = "name = \"New\"\n";
    let text = with_archetype_added(none, "GW").unwrap();
    assert_eq!(text, "name = \"New\"\n\n[[archetypes]]\npair = \"GW\"\n");
    assert_eq!(with_archetype_removed(&text, 0).unwrap(), none);
    assert!(with_archetype_removed(none, 0).is_err());
}

#[test]
fn other_keys_are_what_the_preview_does_not_show() {
    assert_eq!(other_keys(SET), ["mystery", "targets"]);
    assert!(other_keys("name = \"x\"\n[[archetypes]]\npair = \"WU\"\n").is_empty());
    assert!(other_keys("not toml =").is_empty());
}

#[test]
fn a_new_archetype_takes_a_free_pair() {
    let set = SetMeta::from_toml(SET).unwrap();
    assert_eq!(free_pair(&set.archetypes), "UB");
    assert_eq!(free_pair(&[]), "WU");
}

#[test]
fn text_that_does_not_parse_is_left_alone() {
    assert!(with_field("name = ", SetField::Name, "x").is_err());
}
