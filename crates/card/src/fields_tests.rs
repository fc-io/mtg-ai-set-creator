use super::*;

/// The serialised `pub` fields of `pub struct <name>`, except the flattened `extra`.
fn struct_fields(source: &str, name: &str) -> Vec<String> {
    let start = source.find(&format!("pub struct {name} {{")).expect("the struct is there");
    let body = &source[start..];
    let body = &body[..body.find("\n}").expect("the struct ends")];
    std::iter::once("")
        .chain(body.lines())
        .zip(body.lines())
        .filter(|(previous, _)| previous.trim() != "#[serde(skip)]")
        .filter_map(|(_, line)| line.trim().strip_prefix("pub ")?.split_once(':').map(|(field, _)| field.to_string()))
        .filter(|field| field != "extra")
        .collect()
}

/// Every field of the structs is a known key: a field added to `Card`,
/// `Face` or `Translation` (and so to the `every_*_field` lists, or they
/// don't build) but left empty there fails here. Fields keep their Rust
/// names in files (no `serde(rename)`); a rename would show here too.
#[test]
fn every_field_is_known() {
    let cases = [
        (include_str!("card.rs"), "Card", Level::Card),
        (include_str!("faces.rs"), "Face", Level::Face),
        (include_str!("lang/mod.rs"), "Translation", Level::Lang),
    ];
    for (source, name, level) in cases {
        let fields = struct_fields(source, name);
        assert!(fields.len() >= 4, "{name}: {fields:?}");
        assert_eq!(known(level), fields.as_slice(), "{name}");
        for field in &fields {
            assert!(kind(level, field).is_some(), "{name}.{field} has no kind");
        }
    }
    assert!(known(Level::Card).iter().any(|key| key == "rules_text"));
    assert!(!known(Level::Card).iter().any(|key| key == "types"));
    assert!(!known(Level::Face).iter().any(|key| key == "flag"), "a flag is the card's");
}

#[test]
fn own_keys() {
    for key in ["notes", "x_design", "x-playtest", "mse"] {
        assert!(is_own(key), "{key}");
    }
    for key in ["note", "xdesign", "ai", "watermark"] {
        assert!(!is_own(key), "{key}");
    }
}

/// The message and line of the error parsing `text`.
fn error(text: &str) -> (String, usize) {
    let err = Card::from_toml(text).expect_err(text);
    let line = err.span().map(|span| text[..span.start].matches('\n').count() + 1).unwrap_or(0);
    (err.message().trim().to_string(), line)
}

#[test]
fn wrong_types_say_which_field_what_was_found_and_what_it_should_be() {
    let cases = [
        ("name = 3", "`name` should be text in quotes, like \"Serra Angel\", found the number 3", 1),
        ("name = \"x\"\nmana_cost = 3", "`mana_cost` should be text in quotes, like \"{2}{W}\", found the number 3", 2),
        (
            "name = \"x\"\nrules_text = [\"Flying\", \"Haste\"]",
            "`rules_text` should be text in quotes, like \"Flying\", found a list of text",
            2,
        ),
        ("name = \"x\"\npower = true", "`power` should be text like \"3\" or \"*\", or a number, found `true`", 2),
        (
            "name = \"x\"\ntoughness = [1]",
            "`toughness` should be text like \"3\" or \"*\", or a number, found a list holding the number 1",
            2,
        ),
        (
            "name = \"x\"\nloyalty = {a = 1}",
            "`loyalty` should be text like \"3\" or \"*\", or a number, found a table",
            2,
        ),
        (
            "name = \"x\"\ncollector_number = true",
            "`collector_number` should be a number or text in quotes, like \"7a\", found `true`",
            2,
        ),
        (
            "name = \"x\"\nlore = 3",
            "`lore` should be a lore page or a list of them, like [\"characters/keiga\"], found the number 3",
            2,
        ),
        (
            "name = \"x\"\narchetype = [\"WU\", 2]",
            "`archetype` should be a colour pair or a list of them, like [\"WU\", \"UB\"], found a list holding the number 2",
            2,
        ),
        (
            "name = \"x\"\nart_prompt = [\"A knight\", 2]",
            "`art_prompt` should be text in quotes or a list of them, the first the default, like [\"A knight at the gate\", \"The gate from above\"], found a list holding the number 2",
            2,
        ),
        (
            "name = \"x\"\nprinted_art = [\"1\"]",
            "`printed_art` should be art version numbers, like [1, 3], found a list holding the text \"1\"",
            2,
        ),
        (
            "name = \"x\"\nprinted_art = -1",
            "`printed_art` should be art version numbers, like [1, 3], found the number -1",
            2,
        ),
        (
            "name = \"x\"\nauto_reminder = \"no\"",
            "`auto_reminder` should be `true` or `false`, found the text \"no\"",
            2,
        ),
        ("name = \"x\"\nflag = 3", "`flag` should be `true`, `false` or a note in quotes, found the number 3", 2),
        (
            "name = \"x\"\nart = 2025-01-01",
            "`art` should be text in quotes, like \"card art/serra_angel.png\", found the date 2025-01-01",
            2,
        ),
        (
            "name = \"x\"\nparts = 3",
            "`parts` should be a table of template part versions, like [parts] with landsymbol = 2, found the number 3",
            2,
        ),
        (
            "name = \"x\"\n[parts]\nlandsymbol = \"2\"",
            "`landsymbol` in [parts] should be a version number, like 2, found the text \"2\"",
            3,
        ),
        (
            "name = \"x\"\nlang = [1]",
            "`lang` should be a table for each language, like [lang.sv], found a list holding the number 1",
            2,
        ),
        (
            "name = \"x\"\nlang = { sv = \"Ängel\" }",
            "`sv` in [lang] should be a table of the card's text in that language, like [lang.sv] with name = \"…\", found the text \"Ängel\"",
            2,
        ),
        (
            "name = \"x\"\n[lang.sv]\nname = 3",
            "`name` in [lang.sv] should be text in quotes, like \"Serra Angel\", found the number 3",
            3,
        ),
        (
            "name = \"x\"\n[faces]\nname = \"y\"",
            "`faces` should be [[faces]] tables, one for each face after the first, found a table",
            2,
        ),
        (
            "name = \"x\"\n[[faces]]\nname = \"y\"\nmana_cost = 3",
            "`mana_cost` in [[faces]] table 1 should be text in quotes, like \"{2}{W}\", found the number 3",
            4,
        ),
        (
            "name = \"x\"\n[[faces]]\nname = \"y\"\n[[faces]]\nname = \"z\"\npower = false",
            "`power` in [[faces]] table 2 should be text like \"3\" or \"*\", or a number, found `false`",
            6,
        ),
        (
            "name = \"x\"\n[[faces]]\nname = \"y\"\n[faces.lang.sv]\nrules_text = 4",
            "`rules_text` in [faces.lang.sv] of [[faces]] table 1 should be text in quotes, like \"Flying\", found the number 4",
            5,
        ),
    ];
    for (text, message, line) in cases {
        assert_eq!(error(text), (message.to_string(), line), "{text}");
    }
}

#[test]
fn a_missing_name_says_so() {
    let (message, _) = error("mana_cost = \"{R}\"");
    assert_eq!(message, "A card needs a `name`, like name = \"Serra Angel\"");
    let (message, line) = error("name = \"x\"\n[[faces]]\nmana_cost = \"{R}\"");
    assert_eq!((message.as_str(), line), ("Each [[faces]] table needs a `name`, like name = \"Serra Angel\"", 2));
}

#[test]
fn lenient_values_are_taken() {
    let card = Card::from_toml(
        "name = \"x\"\npower = 3\ntoughness = 2.5\nloyalty = 4\ndefense = 5\ncollector_number = 7\n\
         lore = \"characters/keiga\"\narchetype = \"WU\"\nprinted_art = 2\nflag = true\n\
         [[faces]]\nname = \"y\"\npower = 1\nprinted_art = 3\n",
    )
    .unwrap();
    assert_eq!(card.power.as_deref(), Some("3"));
    assert_eq!(card.toughness.as_deref(), Some("2.5"));
    assert_eq!(card.loyalty.as_deref(), Some("4"));
    assert_eq!(card.defense.as_deref(), Some("5"));
    assert_eq!(card.collector_number.as_deref(), Some("7"));
    assert_eq!(card.lore, ["characters/keiga"]);
    assert_eq!(card.archetype, ["WU"]);
    assert_eq!(card.printed_art, [2]);
    assert_eq!(card.flag.as_deref(), Some(""));
    assert_eq!(card.faces[0].power.as_deref(), Some("1"));
    assert_eq!(card.faces[0].printed_art, [3]);
}

#[test]
fn other_errors_are_left_as_they_are() {
    // Bad TOML, and values serde rejects for another reason.
    let err = Card::from_toml("name = \"x\"\npower = ").unwrap_err();
    assert!(!err.message().contains("should be"), "{err}");
    let err = Card::from_toml("name = \"x\"\nprinted_art = [99999999999]").unwrap_err();
    assert!(err.message().contains("printed_art"), "{err}");
    // An unknown key with any value is kept, not an error.
    let card = Card::from_toml("name = \"x\"\nwatermark = 3\n[ai]\nnotes = [1]\n").unwrap();
    assert_eq!(card.extra["watermark"].as_integer(), Some(3));
}
