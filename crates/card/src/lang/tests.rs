use super::*;
use crate::keywords::Keyword;

const SPRITE: &str = r#"name = "Faerie Scout"
mana_cost = "{1}{U}"
type_line = "Creature — Faerie Scout"
rules_text = "Flying\nShield 2"
flavor_text = "Quick."
power = "1"
toughness = "1"

[lang.sv]
name = "Fespejare"
rules_text = "Flygande\nSköld 2"
mood = "kept"
"#;

const FIRE_ICE: &str = r#"name = "Fire"
layout = "split"
type_line = "Instant"
rules_text = "Fire deals 2 damage."

[lang.sv]
name = "Eld"

[[faces]]
name = "Ice"
type_line = "Instant"
rules_text = "Tap target permanent."

[faces.lang.sv]
name = "Is"
rules_text = "Vänd ett bestående kort."
"#;

fn shield() -> Keyword {
    Keyword::from_toml(
        "name = \"Shield\"\npattern = \"Shield {N}\"\nreminder = \"This enters with {N:a} shield counter{N:s}.\"\n\n\
         [lang.sv]\nname = \"Sköld\"\nreminder = \"{This:creature} kommer in med {N:a} sköldmarkör{N:|er}.\"\n",
    )
    .unwrap()
}

fn swedish_set() -> SetMeta {
    SetMeta { language: "sv".into(), locale: Locale::built_in("sv"), keywords: vec![shield()], ..Default::default() }
}

use crate::SetMeta;

#[test]
fn translations_parse_and_round_trip_on_cards_and_faces() {
    let card = Card::from_toml(SPRITE).unwrap();
    let sv = &card.lang["sv"];
    assert_eq!(sv.name.as_deref(), Some("Fespejare"));
    assert_eq!(sv.type_line, None);
    assert_eq!(sv.extra["mood"].as_str(), Some("kept"));
    assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
    assert!(card.to_toml().contains("[lang.sv]"));

    let split = Card::from_toml(FIRE_ICE).unwrap();
    assert_eq!(split.faces[0].lang["sv"].name.as_deref(), Some("Is"));
    let saved = split.to_toml();
    assert!(saved.contains("[faces.lang.sv]"), "{saved}");
    assert_eq!(Card::from_toml(&saved).unwrap(), split);
    // A face as a card of its own carries its translation.
    assert_eq!(split.face(1).unwrap().lang["sv"].name.as_deref(), Some("Is"));
    assert_eq!(full_name_in(&split, "sv"), "Eld // Is");
    assert_eq!(full_name_in(&split, "en"), "Fire // Ice");
    assert_eq!(names_in(&split, "sv"), ["Fire", "Ice", "Eld", "Is"]);
}

#[test]
fn the_app_lists_cards_by_the_names_drawn_or_in_english_when_asked() {
    let swedish = Locale::built_in("sv");
    let sprite = Card::from_toml(SPRITE).unwrap();
    let split = Card::from_toml(FIRE_ICE).unwrap();

    let sv = listed(&swedish, false);
    assert_eq!(sv.full_name(&sprite), "Fespejare");
    assert_eq!(sv.full_name(&split), "Eld // Is");
    assert_eq!((sv.face_name(&split, 0), sv.face_name(&split, 1)), ("Eld".into(), "Is".into()));
    // No `[lang.sv].type_line`: the dictionary's, as the renderer draws it.
    assert_eq!(sv.type_line(&sprite), "Varelse — Fe Spejare");

    // English names asked for, or a set in English: the cards as they are.
    for en in [listed(&swedish, true), listed(&Locale::english(), false), listed(&Locale::english(), true)] {
        assert!(en.is_english());
        assert_eq!(en.full_name(&split), "Fire // Ice");
        assert_eq!(en.face_name(&split, 1), "Ice");
        assert_eq!(en.type_line(&sprite), "Creature — Faerie Scout");
    }

    // Left out or blank in the translation: the English name, as drawn.
    let mut half = split.clone();
    half.faces[0].lang.clear();
    half.lang.get_mut("sv").unwrap().name = Some("  ".into());
    assert_eq!(sv.full_name(&half), "Fire // Ice");
    assert_eq!(sv.full_name(&half), [sv.name(&half), half.faces[0].name.as_str()].join(" // "));
    assert_eq!(sv.face_name(&half, 1), "Ice");
    // A face with no name at all is still told apart.
    half.faces[0].name.clear();
    assert_eq!(sv.face_name(&half, 1), "Face 2");
}

#[test]
fn codes_and_names() {
    assert_eq!(code(" SV "), "sv");
    assert_eq!(code(""), "en");
    assert!(is_english("EN") && is_english("") && !is_english("sv"));
    assert_eq!(display_name("sv"), "Svenska");
    assert_eq!(display_name("de"), "DE");
    assert_eq!(english_name("sv"), "Swedish");
}

#[test]
fn the_set_dictionary_merges_over_the_built_in_one_key_by_key() {
    let own = "[subtypes]\nDevotee = \"Trogen\"\nKeiga = \"Keiga\"\n\n[text]\nlanguage_code = \"SE\"\n\n\
               [reminder]\nnumbers = [\"noll\", \"ett\"]\n";
    let locale = Locale::from_texts("sv", Some(own)).unwrap();
    assert_eq!(locale.dict.subtypes["Devotee"], "Trogen");
    assert_eq!(locale.dict.subtypes["Keiga"], "Keiga");
    assert_eq!(locale.dict.subtypes["Human"], "Människa", "the rest stays");
    assert_eq!(locale.dict.text["language_code"], "SE");
    assert_eq!(locale.dict.text["level"], "NIVÅ");
    assert_eq!(locale.dict.reminder.numbers, ["noll", "ett"], "a list is replaced whole");
    assert_eq!(locale.dict.reminder.and, "och");
    assert_ne!(locale.fingerprint, Locale::built_in("sv").fingerprint);
    assert!(Locale::from_texts("sv", Some("[subtypes")).is_err());
    // A language without a built-in dictionary has only the set's.
    let de = Locale::from_texts("de", Some("[types]\nCreature = \"Kreatur\"\n")).unwrap();
    assert_eq!(de.dict.type_line("Creature — Elf"), "Kreatur — Elf");
}

#[test]
fn a_set_reads_its_language_and_own_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"S\"\nlanguage = \"sv\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join(LOCALES_DIR)).unwrap();
    std::fs::write(dir.path().join("locales/sv.toml"), "[subtypes]\nDevotee = \"Trogen\"\n").unwrap();
    let set = crate::project::load_set(dir.path()).unwrap();
    assert_eq!(set.locale.code, "sv");
    assert_eq!(set.locale.dict.type_line("Creature — Human Devotee"), "Varelse — Människa Trogen");
    // Broken, it falls back to the built-in words.
    std::fs::write(dir.path().join("locales/sv.toml"), "[subtypes").unwrap();
    let set = crate::project::load_set(dir.path()).unwrap();
    assert_eq!(set.locale.dict.type_line("Creature — Devotee"), "Varelse — Anhängare");
    assert!(!set.to_toml().contains("locale"));
    assert!(set.in_english().locale.is_english());
    std::fs::write(dir.path().join("set.toml"), "name = \"S\"\nlanguage = \"EN\"\n").unwrap();
    assert!(crate::project::load_set(dir.path()).unwrap().locale.is_english());
}

#[test]
fn type_lines_translate_word_by_word() {
    let dict = Locale::built_in("sv").dict;
    assert_eq!(dict.type_line("Legendary Creature — Human Wizard"), "Legendarisk Varelse — Människa Trollkarl");
    assert_eq!(dict.type_line("Instant"), "Omedelbar");
    assert_eq!(dict.type_line("Enchantment - Aura"), "Förtrollning — Aura");
    assert_eq!(dict.type_line("Basic Land — Forest"), "Basland — Skog", "a compound wins over its words");
    assert_eq!(dict.type_line("Artifact Creature — Construct"), "Artefaktvarelse — Konstruktion");
    assert_eq!(dict.type_line("legendary creature — Keiga Spirit"), "Legendarisk Varelse — Keiga Ande");
    assert_eq!(dict.type_line("Kindred Instant — Devotee"), "Släkt Omedelbar — Anhängare");
    assert_eq!(dict.unknown_type_words("Creature — Keiga Human Blorb"), ["Keiga", "Blorb"]);
    assert!(dict.unknown_type_words("Legendary Creature — Human God").is_empty());
    assert_eq!(dict.type_line(""), "");
}

#[test]
fn keyword_lines_translate_when_every_keyword_is_known() {
    let dict = Locale::built_in("sv").dict;
    let none = BTreeMap::new();
    assert_eq!(dict.keyword_line("Flying, vigilance", &none).as_deref(), Some("Flygande, vaksamhet"));
    assert_eq!(dict.keyword_line("First strike, lifelink", &none).as_deref(), Some("Första slag, livslänk"));
    assert_eq!(dict.keyword_line("Ward {2}", &none).as_deref(), Some("Värn {2}"));
    assert_eq!(dict.keyword_line("Enchant creature", &none).as_deref(), Some("Förtrolla varelse"));
    assert_eq!(dict.keyword_line("Flying (It flies.)", &none), None, "its own reminder");
    assert_eq!(dict.keyword_line("Flying, Shield 2", &none), None);
    let heads = BTreeMap::from([("Shield".to_string(), "Sköld".to_string())]);
    assert_eq!(dict.keyword_line("Flying, shield 2", &heads).as_deref(), Some("Flygande, sköld 2"));
    assert_eq!(dict.keyword_line("Draw a card.", &heads), None);
    assert_eq!(dict.keyword_line("Flying creatures", &heads), None);
}

#[test]
fn the_locale_falls_back_to_the_dictionary_and_english() {
    let card = Card::from_toml(SPRITE).unwrap();
    let sv = Locale::built_in("sv");
    assert_eq!(sv.name(&card), "Fespejare");
    assert_eq!(sv.type_line(&card), "Varelse — Fe Spejare");
    assert_eq!(sv.flavor(&card), "Quick.");
    let en = Locale::english();
    assert_eq!((en.name(&card), en.type_line(&card)), ("Faerie Scout", "Creature — Faerie Scout".into()));
    assert_eq!(sv.text("fuse", "Fuse"), "Sammanfoga");
    assert_eq!(en.text("fuse", "Fuse"), "Fuse");
    assert_eq!(sv.text("nothing", "Nothing"), "Nothing");
    assert_eq!(sv.collector_code("sv"), "SV");
    assert_eq!(en.collector_code(""), "EN");
    assert_eq!(en.collector_code("DE"), "DE");
}

#[test]
fn shown_rules_get_swedish_reminders() {
    let set = swedish_set();
    let card = Card::from_toml(SPRITE).unwrap();
    let shown = shown::with_shown_rules(&card, &set);
    assert_eq!(set.locale.rules(&shown), "Flygande\nSköld 2 (Denna varelse kommer in med två sköldmarkörer.)",);
    // No Swedish rules text: the English with its keyword lines translated.
    let mut plain = card.clone();
    plain.lang.clear();
    plain.rules_text = Some("Flying, shield 1\nDraw a card.".into());
    let shown = shown::with_shown_rules(&plain, &set);
    assert_eq!(
        set.locale.rules(&shown),
        "Flygande, sköld 1 (Denna varelse kommer in med en sköldmarkör.)\nDraw a card."
    );
    // English: as it was.
    let english = SetMeta { keywords: vec![shield()], ..Default::default() };
    assert!(matches!(shown::with_shown_rules(&card, &english), Cow::Borrowed(_)));
    // The card's auto_reminder = false: no reminders.
    plain.auto_reminder = Some(false);
    let shown = shown::with_shown_rules(&plain, &set);
    assert_eq!(set.locale.rules(&shown), "Flygande, sköld 1\nDraw a card.");
}

use std::borrow::Cow;

#[test]
fn faces_get_their_own_shown_rules() {
    let set = swedish_set();
    let mut card = Card::from_toml(FIRE_ICE).unwrap();
    card.faces[0].rules_text = Some("Flying".into());
    card.faces[0].lang.clear();
    let shown = shown::with_shown_rules(&card, &set);
    assert_eq!(set.locale.rules(&shown.face(1).unwrap()), "Flygande");
    assert_eq!(set.locale.rules(&shown.face(0).unwrap()), "Fire deals 2 damage.");
}

#[test]
fn a_keyword_left_in_english_still_gets_the_swedish_reminder() {
    let set = swedish_set();
    let mut card = Card::from_toml(SPRITE).unwrap();
    card.lang.get_mut("sv").unwrap().rules_text = Some("Shield 3".into());
    let shown = shown::with_shown_rules(&card, &set);
    assert_eq!(set.locale.rules(&shown), "Shield 3 (Denna varelse kommer in med tre sköldmarkörer.)");
}

#[test]
fn keywords_localize_their_name_pattern_and_reminder() {
    let shield = shield();
    let sv = shield.localized("SV").unwrap();
    assert_eq!((sv.name.as_str(), sv.pattern.as_str()), ("Sköld", "Sköld {N}"));
    assert!(sv.reminder.contains("sköldmarkör"));
    assert!(shield.localized("de").is_none());
    let round = Keyword::from_toml(&shield.to_toml()).unwrap();
    assert_eq!(round, shield);
    assert!(shield.to_toml().contains("[lang.sv]"));
}

#[test]
fn the_missing_translation_lint() {
    let sv = Locale::built_in("sv");
    let keywords = vec![shield()];
    let card = Card::from_toml(SPRITE).unwrap();
    let lints = missing::lint(&card, &sv, &keywords);
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0].id, "translation-missing");
    assert_eq!(lints[0].severity, crate::lint::Severity::Info);
    assert_eq!(lints[0].message, "No Swedish flavor text ([lang.sv]).");
    assert!(missing::lint(&card, &Locale::english(), &keywords).is_empty());
    // A vanilla flier needs only its name: its keywords translate.
    let mut bird =
        Card::from_toml("name = \"Bird\"\ntype_line = \"Creature — Bird\"\nrules_text = \"Flying\"\n").unwrap();
    let lints = missing::lint(&bird, &sv, &keywords);
    assert_eq!(lints[0].message, "No Swedish name ([lang.sv]).");
    bird.type_line = Some("Creature — Blorb".into());
    bird.rules_text = Some("Flying\nDraw a card.".into());
    assert_eq!(
        missing::lint(&bird, &sv, &keywords)[0].message,
        "No Swedish name, type line and rules text ([lang.sv])."
    );
    let split = Card::from_toml(FIRE_ICE).unwrap();
    let lints = missing::lint(&split, &sv, &keywords);
    assert_eq!(lints.len(), 1, "{lints:?}");
    assert_eq!(lints[0].message, "No Swedish rules text ([lang.sv]).");
    let mut split = split;
    split.faces[0].lang.clear();
    let lints = missing::lint(&split, &sv, &keywords);
    assert_eq!(lints[1].message, "Ice: No Swedish name and rules text ([faces.lang.sv]).");
}

#[test]
fn reminders_fill_in_swedish_numbers_and_costs() {
    use crate::keywords::template::fill_in;
    let words = Locale::built_in("sv").dict.reminder;
    let subject = crate::keywords::Subject { name: "Eld", type_line: "Enchantment — Aura" };
    let values = |n: &str| vec![("N".to_string(), n.to_string())];
    assert_eq!(fill_in("dra {N:words} kort", &values("3"), subject, Some(&words)), "dra tre kort");
    assert_eq!(fill_in("{N:a} marker", &values("1"), subject, Some(&words)), "en marker");
    assert_eq!(fill_in("den {N:ordinal}", &values("2"), subject, Some(&words)), "den andra");
    assert_eq!(fill_in("{N:words}", &values("40"), subject, Some(&words)), "40");
    assert_eq!(fill_in("{this:creature} får +1/+1", &[], subject, Some(&words)), "den varelsen får +1/+1");
    let cost = vec![("cost".to_string(), "Discard a card, pay 2 life".to_string())];
    assert_eq!(fill_in("{cost:+betala }", &cost, subject, Some(&words)), "discard a card och pay 2 life");
    // English as before.
    assert_eq!(fill_in("draw {N:a} card{N:s}", &values("1"), subject, None), "draw a card");
}

#[test]
fn keyword_translation_flags_a_keyword_the_translation_leaves_out() {
    use crate::keywords::{Keyword, KeywordTranslation};
    let sv = Locale::built_in("sv");
    let mut stonecast = Keyword {
        name: "Stonecast".into(),
        pattern: "Stonecast {N}.".into(),
        reminder: "{This:type} deals {N} damage.".into(),
        auto_reminder: true,
        ..Default::default()
    };
    let giant = Card::from_toml(
        "name = \"Enskälle\"\ntype_line = \"Creature — Giant\"\nrules_text = \"{T}: Stonecast 3.\"\n\n[lang.sv]\nrules_text = \"{T}: Stenkast 3.\"\n",
    )
    .unwrap();
    let lints = keyword_lint::lint(&giant, &sv, std::slice::from_ref(&stonecast));
    assert_eq!(
        lints.iter().map(|lint| lint.message.as_str()).collect::<Vec<_>>(),
        ["Stenkast isn't one of the set's keywords in Swedish: add its Swedish name to the Stonecast keyword's file \
          ([lang.sv] name = \"Stenkast\")."]
    );
    stonecast.lang.insert("sv".into(), KeywordTranslation { name: "Stenkast".into(), ..Default::default() });
    assert!(keyword_lint::lint(&giant, &sv, std::slice::from_ref(&stonecast)).is_empty());
    // Left in English in the translation: still the keyword.
    stonecast.lang.clear();
    let mut english = giant.clone();
    english.lang.get_mut("sv").unwrap().rules_text = Some("{T}: Stonecast 3.".into());
    assert!(keyword_lint::lint(&english, &sv, std::slice::from_ref(&stonecast)).is_empty());
    assert!(keyword_lint::lint(&giant, &Locale::english(), &[stonecast]).is_empty());
}

/// A translation as it was kept before its unknown fields were boxed
/// ([`super::extra::Extra`]): what files and answers hold must stay the
/// same, byte for byte.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptBefore {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    type_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flavor_text: Option<String>,
    #[serde(flatten)]
    extra: toml::Table,
}

/// A card with every field of a translation, unknown ones of each kind (a
/// nested table among them), translations with some fields or none, and a
/// face with translations of its own.
const EVERY_FIELD: &str = r#"name = "Bear"
type_line = "Creature — Bear"
rules_text = "Flying"
mood = "card's own"

[lang.de]

[lang.fr]
name = "Ours"

[lang.ja]
mood = "only unknown"

[lang.sv]
name = "Björn"
type_line = "Varelse — Björn"
rules_text = "Flygande\nVaksamhet"
flavor_text = "\"Tyst.\""
mood = "kept"
numbers = [1, 2]
when = 2026-12-24

[lang.sv.notes]
by = "someone"

[[faces]]
name = "Back"
rules_text = "Trample"

[faces.lang.sv]
name = "Baksida"
face_only = true
"#;

/// Each translation table of `text` (a card file) read both ways: as
/// `[lang.*]` tables and `[faces.lang.*]` tables, by code.
fn translation_tables(text: &str) -> Vec<toml::Table> {
    let card: toml::Table = text.parse().unwrap();
    let faces = card.get("faces").and_then(|faces| faces.as_array()).cloned().unwrap_or_default();
    let faces = faces.into_iter().filter_map(|face| face.as_table()?.get("lang")?.as_table().cloned());
    card.get("lang").and_then(|lang| lang.as_table()).cloned().into_iter().chain(faces).collect()
}

/// Every translation writes to TOML and JSON as it did when its unknown
/// fields were a plain table, reads the same fields back, and a card file
/// of them reads and writes as it is.
#[test]
fn translations_write_byte_for_byte_as_before_their_unknown_fields_were_boxed() {
    let spec = crate::fixtures::Spec::of(1, 20);
    // Card 7 of the fixture's first set has a back face, both sides in ten languages.
    let fixture = spec.card(0, 7).to_toml();
    assert!(fixture.contains("[faces.lang.zht]"), "{fixture}");
    for text in [EVERY_FIELD, SPRITE, FIRE_ICE, fixture.as_str()] {
        let tables = translation_tables(text);
        assert!(!tables.is_empty());
        for table in tables {
            let before: BTreeMap<String, KeptBefore> = toml::Value::Table(table.clone()).try_into().unwrap();
            let now: BTreeMap<String, Translation> = toml::Value::Table(table).try_into().unwrap();
            assert_eq!(toml::to_string_pretty(&now).unwrap(), toml::to_string_pretty(&before).unwrap());
            assert_eq!(toml::to_string(&now).unwrap(), toml::to_string(&before).unwrap());
            assert_eq!(serde_json::to_string(&now).unwrap(), serde_json::to_string(&before).unwrap());
            for (code, translation) in &now {
                let was = &before[code];
                assert_eq!(translation.extra, was.extra, "{code}");
                let fields = (&translation.name, &translation.type_line, &translation.rules_text);
                assert_eq!(fields, (&was.name, &was.type_line, &was.rules_text), "{code}");
                assert_eq!(translation.flavor_text, was.flavor_text, "{code}");
            }
        }
        let card = Card::from_toml(text).unwrap();
        let written = card.to_toml();
        assert_eq!(Card::from_toml(&written).unwrap(), card);
        assert_eq!(Card::from_toml(&written).unwrap().to_toml(), written, "a written card writes as it is");
    }
    let card = Card::from_toml(EVERY_FIELD).unwrap();
    assert_eq!(card.lang["sv"].extra["notes"]["by"].as_str(), Some("someone"));
    assert!(card.lang["de"].extra.is_empty() && card.lang["de"] == Translation::default());
    assert_eq!(card.faces[0].lang["sv"].extra["face_only"].as_bool(), Some(true));
}

/// Unknown fields are no room while there are none, read and written as
/// a table, and equal by their fields however they are kept.
#[test]
fn a_translation_without_unknown_fields_keeps_no_table() {
    let word = std::mem::size_of::<usize>();
    assert!(std::mem::size_of::<Translation>() <= 4 * std::mem::size_of::<Option<String>>() + word);
    let mut extra = super::extra::Extra::default();
    assert!(extra.is_empty() && extra.get("mood").is_none());
    extra.insert("mood".into(), "kept".into());
    assert_eq!(extra["mood"].as_str(), Some("kept"));
    extra.remove("mood");
    assert_eq!(extra, super::extra::Extra::default(), "emptied is empty");
    extra.insert("mood".into(), "kept".into());
    extra.clear();
    assert_eq!(extra, toml::Table::new());
    let table: toml::Table = toml::from_str("a = 1").unwrap();
    assert_eq!(super::extra::Extra::from(table.clone()).into_table(), table);
}
