use super::*;

fn matches(source: &str, set: &SetMeta) -> Vec<(String, String)> {
    let cursor = source.find('|').unwrap();
    let source = source.replacen('|', "", 1);
    suggest(&source, cursor, set, false)
        .into_iter()
        .map(|edit| {
            let mut result = source.clone();
            result.replace_range(edit.replace, &edit.insert);
            (edit.label, result)
        })
        .collect()
}

fn pick(source: &str, label: &str) -> String {
    matches(source, &SetMeta::default()).into_iter().find(|(key, _)| key == label).expect(source).1
}

#[test]
fn rarity_preserves_quotes_comments_and_suffixes() {
    let set = SetMeta::default();
    let all = matches("rarity = \"|\"", &set);
    assert_eq!(
        all.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
        ["common", "uncommon", "rare", "mythic", "special"]
    );
    for (_, value) in all {
        assert!(crate::Card::from_toml(&format!("name='Test'\n{value}")).is_ok());
    }
    assert_eq!(pick("rarity = 'Un|common' # yes", "uncommon"), "rarity = 'uncommon' # yes");
    assert_eq!(pick("rarity = my| # note", "mythic"), "rarity = \"mythic\" # note");
    assert_eq!(pick("rarity = \"ra|", "rare"), "rarity = \"rare\"");
    assert!(matches("rarity = 'rare'|", &set).is_empty());
    assert_eq!(pick("auto_reminder = f|", "false"), "auto_reminder = false");
    assert_eq!(pick("layout = \"mod|\"", "modal_dfc"), "layout = \"modal_dfc\"");
    assert_eq!(pick("layout = pl|", "planeswalker"), "layout = \"planeswalker\"");
    assert_eq!(pick("color = \"gr|\"", "green"), "color = \"green\"");
}

#[test]
fn only_the_current_type_word_changes() {
    assert_eq!(pick("type_line = \"Legendary Cr|ture — Elf\"", "Creature"), "type_line = \"Legendary Creature — Elf\"");
    assert_eq!(pick("type_line = 'Creature — Dr|'", "Dragon"), "type_line = 'Creature — Dragon'");
    assert_eq!(
        pick("name='Åsa'\r\n[[faces]]\r\ntype_line = 'Ru|'", "Rune"),
        "name='Åsa'\r\n[[faces]]\r\ntype_line = 'Rune'"
    );
    assert_eq!(pick("type_line = 'Rune'\ngal|", "galder"), "type_line = 'Rune'\ngalder = ");
    assert!(matches("type_line = 'Creature — İ|'", &SetMeta::default()).is_empty());
    let dir = tempfile::tempdir().unwrap();
    crate::card_types::create(dir.path()).unwrap();
    let set = crate::project::load_set(dir.path()).unwrap();
    assert!(matches("type_line = 'For|'", &set).iter().any(|e| e.0 == "Fortress"));
    assert_eq!(matches("type_line='Fortress'\ndur|", &set)[0].0, "durability");
}

#[test]
fn keys_follow_the_table_and_never_repeat_existing_fields() {
    let set = SetMeta::default();
    assert_eq!(pick("ra|", "rarity"), "rarity = ");
    assert_eq!(pick("ty|pe_line = 'Creature'", "type_line"), "type_line = 'Creature'");
    assert_eq!(pick("name='A'\n[[faces]]\nna|", "name"), "name='A'\n[[faces]]\nname = ");
    assert_eq!(pick("[lang.sv]\nfl|", "flavor_text"), "[lang.sv]\nflavor_text = ");
    assert!(matches("ra|\nrarity='rare'", &set).is_empty());
    assert!(matches("[[faces]]\nra|", &set).is_empty());
    assert!(!suggest("rarity = ", 9, &set, true).is_empty());
    assert!(suggest("rarity = ", 9, &set, false).is_empty());
}

#[test]
fn no_completions_in_prose_or_unrelated_tables() {
    let set = SetMeta::default();
    for source in [
        "# rarity = 'my|'",
        "rarity = 'rare' # my|",
        "name = 'rar|'",
        "rules_text = 'rarity = |'",
        "rules_text = \"\"\"\nrarity = 'ra|'\n\"\"\"",
        "rules_text = '''\nra|",
        "[parts]\nrarity = 'ra|'",
        "[lang.sv]\nrarity = 'ra|'",
        "notes = [\n'ra|'\n]",
        "x_my_thing = 'co|'",
        "rarity = r| + something",
        "flag = 'f|urther work needed'",
    ] {
        assert!(matches(source, &set).is_empty(), "{source}");
    }
}
