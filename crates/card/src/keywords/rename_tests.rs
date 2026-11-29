use super::*;

fn pack() -> Keyword {
    Keyword { name: "Pack".into(), pattern: "Pack {N}".into(), auto_reminder: true, ..Default::default() }
}

#[test]
fn renames_the_pattern_with_the_name() {
    let herd = renamed(&pack(), " Herd ");
    assert_eq!((herd.name.as_str(), herd.pattern.as_str()), ("Herd", "Herd {N}"));
    let flood = Keyword { name: "Flood".into(), ..Default::default() };
    assert_eq!(renamed(&flood, "Surge").written(), "Surge");
    let dormant = Keyword { name: "Dormant".into(), pattern: "Dormant {N}—{mana}".into(), ..Default::default() };
    assert_eq!(renamed(&dormant, "Asleep").pattern, "Asleep {N}—{mana}");
}

#[test]
fn renames_abilities_keeping_parameters() {
    let (old, new) = (pack(), renamed(&pack(), "Herd"));
    let rename = |text: &str| rename_in_text(text, &old, &new, &["Wolf Pack Alpha"]);
    assert_eq!(rename("Flying, Pack 2").as_deref(), Some("Flying, Herd 2"));
    assert_eq!(rename("pack X (Old reminder.)").as_deref(), Some("Herd X (Old reminder.)"));
    assert_eq!(
        rename("Pack 1\nCreatures you control with Pack get +1/+1.\nWhen this enters, pack 2.").as_deref(),
        Some("Herd 1\nCreatures you control with Herd get +1/+1.\nWhen this enters, herd 2.")
    );
    // Not a word of its own, prose in lower case, or the card's name.
    assert_eq!(rename("Packed lunch: draw a card."), None);
    assert_eq!(rename("Search for a pack of wolves."), None);
    assert_eq!(rename("Wolf Pack Alpha deals 2 damage."), None);
    assert_eq!(rename_in_text("Pack 2", &old, &old, &[]), None);
}

#[test]
fn renames_in_card_files_keeping_the_rest() {
    let (old, new) = (pack(), renamed(&pack(), "Herd"));
    let text = "name = \"Wolf\" # the wolf\nrules_text = \"Pack 2\"\n\n[[faces]]\nname = \"Back\"\nrules_text = \"\"\"\nTrample\nPack 3\"\"\"\n";
    assert_eq!(
        rename_in_card(text, &old, &new).as_deref(),
        Some(
            "name = \"Wolf\" # the wolf\nrules_text = \"Herd 2\"\n\n[[faces]]\nname = \"Back\"\nrules_text = \"\"\"\nTrample\nHerd 3\"\"\"\n"
        )
    );
    assert_eq!(rename_in_card("name = \"Bear\"\nrules_text = \"Trample\"\n", &old, &new), None);
}
