use super::*;
use crate::{SetMeta, lint::apply_fix};

const SIA: &str = r#"
name = "Augur"
pattern = "Augur {text}."
reminder = "A card also counts if its Adventure has the indicated type."
[lang.sv]
name = "Sia"
pattern = "Sia {text}."
reminder = "Ett kort räknas också om dess sägenfärd har den angivna typen." # keep
"#;

fn walker() -> Card {
    Card::from_toml(
        r#"
name = "Year Walker"
rules_text = "When this creature enters, augur sorcery."
[lang.sv]
name = "Årsgångare"
rules_text = "När den här gubben kommer in, sia trolldom."
"#,
    )
    .unwrap()
}

#[test]
fn shared_reminder_belongs_to_the_keyword() {
    let locale = Locale::from_texts("sv", Some("[glossary]\nadventure = 'äventyr'")).unwrap();
    let kw = Keyword::from_toml(SIA).unwrap();
    let mut card = walker();
    let sources = shared::Source::from_keyword("keywords/augur.toml".as_ref(), &kw, &locale);
    let set = SetMeta { locale, keywords: vec![kw], ..Default::default() };
    assert!(card_lints(&card, &set.locale).is_empty());
    assert_eq!(sources.len(), 1, "{sources:?}");
    let source = &sources[0];
    assert!(source.affects(&shared::affected(&card, &set, &sources)));
    let lint = source.described(&[set.locale.full_name(&card)]);
    assert!(lint.message.contains("Årsgångare") && lint.message.contains("sägenfärd"));
    assert_eq!(lint.id, OLD);
    let fixed = apply_fix(SIA, lint.fix.as_ref().unwrap()).unwrap();
    assert!(fixed.contains("dess äventyr har") && fixed.contains("# keep"));
    assert!(keyword_lints(&Keyword::from_toml(&fixed).unwrap(), &set.locale).is_empty());
    card.auto_reminder = Some(false);
    assert!(shared::affected(&card, &set, &sources).is_empty());
    card.auto_reminder = None;
    card.lang.get_mut("sv").unwrap().rules_text = Some("Sia trolldom. (Egen text.)".into());
    assert!(shared::affected(&card, &set, &sources).is_empty());
}

#[test]
fn translated_faces_fix_only_confirmed_whole_words() {
    let locale = Locale::built_in("sv");
    let raw = r#"
name = "Front"
[lang.sv]
flavor_text = "Sägenfärd"
[[faces]]
name = "Back"
type_line = "Sorcery — Adventure"
rules_text = "Its Adventure."
[faces.lang.sv]
type_line = "Trolldom — SÄGENFÄRD"
rules_text = "Sägenfärden. Sägenfärdskort. {sägenfärd}"
"#;
    let found = card_lints(&Card::from_toml(raw).unwrap(), &locale);
    assert_eq!(found.len(), 2, "{found:?}");
    let fixed = apply_fix(raw, found[0].fix.as_ref().unwrap()).unwrap();
    assert!(fixed.contains("Trolldom — ÄVENTYR"));
    assert!(fixed.contains("Sägenfärdskort"));
    assert!(found[1].fix.is_none() && found[1].message.contains("Sägenfärden"));
    let ok = raw.replace("Sägenfärden.", "Äventyret.").replace("SÄGENFÄRD", "ÄVENTYR");
    assert!(card_lints(&Card::from_toml(&ok).unwrap(), &locale).is_empty());
}

#[test]
fn current_phrases_and_parameters_are_not_stale_words() {
    let locale =
        Locale::from_texts("xx", Some("[glossary]\nrelic = 'moon stone'\n[previous]\n'glossary.relic' = ['stone']"))
            .unwrap();
    let results = check(
        &locale,
        Field {
            face: 0,
            code: "xx",
            key: "reminder",
            english: "Relic.",
            translated: "Moon  stone. {stone} <stone> stonework",
        },
    );
    assert!(results.is_empty(), "{results:?}");
}

#[test]
fn history_follows_the_concept_and_a_reversal() {
    let old = "[glossary]\nadventure = 'uno'\n";
    let mid = super::super::edit::remember(old, &old.replace("uno", "dos"), "xx").unwrap();
    let new = super::super::edit::remember(&mid, &mid.replace("'dos'", "'tres'"), "xx").unwrap();
    let findings = |text: &str, word: &str| {
        let locale = Locale::from_texts("xx", Some(text)).unwrap();
        check(&locale, Field { face: 0, code: "xx", key: "rules_text", english: "Its adventure.", translated: word })
    };
    for name in ["uno", "dos"] {
        let lints = findings(&new, name);
        assert!(lints[0].fix.is_some() && lints[0].message.contains("tres"));
    }
    let reversed = super::super::edit::remember(&new, &new.replace("'tres'", "'uno'"), "xx").unwrap();
    assert!(findings(&reversed, "uno").is_empty());
    let weak = findings(old, "dos");
    assert_eq!(weak[0].id, CHECK);
    assert!(weak[0].fix.is_none());
    let conflict = findings(&format!("{new}\n[types]\nOther = 'uno'"), "uno");
    assert!(conflict[0].fix.is_none());
}
