//! The `translation-missing` lint: in a set whose language isn't
//! English, a card (or face) with English text in a field and no
//! translation of it in `[lang.<code>]` (a suggestion). The type line
//! counts only when the dictionary leaves a word of it in English, and
//! the rules text not when every line is keywords the dictionary (or the
//! set's keywords' translations) translate.

use super::{Locale, translation};
use crate::Card;
use crate::keywords::Keyword;
use crate::lint::{Lint, Severity};

/// The fields of each face that want a translation: (face index, face
/// name, fields), faces with none left out.
pub fn missing_fields(card: &Card, locale: &Locale, keywords: &[Keyword]) -> Vec<(usize, String, Vec<&'static str>)> {
    if locale.is_english() {
        return Vec::new();
    }
    let heads = super::shown::keyword_heads(keywords, &locale.code);
    let mut out = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let own = translation(&face.lang, &locale.code);
        let has = |key: &str| own.and_then(|t| t.field(key)).is_some();
        let english = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
        let mut fields = Vec::new();
        if english(&Some(face.name.clone())) && !has("name") {
            fields.push("name");
        }
        let types = face.type_line.as_deref().unwrap_or("");
        if !types.trim().is_empty() && !has("type_line") && !locale.dict.unknown_type_words(types).is_empty() {
            fields.push("type_line");
        }
        let keywords_only = face.rules_text.as_deref().is_some_and(|rules| {
            rules.lines().filter(|l| !l.trim().is_empty()).all(|line| locale.dict.keyword_line(line, &heads).is_some())
        });
        if english(&face.rules_text) && !has("rules_text") && !keywords_only {
            fields.push("rules_text");
        }
        if english(&face.flavor_text) && !has("flavor_text") {
            fields.push("flavor_text");
        }
        if !fields.is_empty() {
            out.push((ix, face.name.trim().to_string(), fields));
        }
    }
    out
}

fn field_words(field: &str) -> &'static str {
    match field {
        "name" => "name",
        "type_line" => "type line",
        "rules_text" => "rules text",
        _ => "flavour text",
    }
}

/// The lint, one per face that wants a translation.
pub fn lint(card: &Card, locale: &Locale, keywords: &[Keyword]) -> Vec<Lint> {
    let language = super::english_name(&locale.code);
    missing_fields(card, locale, keywords)
        .into_iter()
        .map(|(ix, name, fields)| {
            let words: Vec<&str> = fields.iter().map(|field| field_words(field)).collect();
            let list = match words.as_slice() {
                [one] => one.to_string(),
                [init @ .., last] => format!("{} and {last}", init.join(", ")),
                [] => String::new(),
            };
            let face = if ix == 0 { String::new() } else { format!("{name}: ") };
            let table =
                if ix == 0 { format!("[lang.{}]", locale.code) } else { format!("[faces.lang.{}]", locale.code) };
            Lint {
                id: "translation-missing",
                severity: Severity::Info,
                message: format!("{face}No {language} {list} ({table})."),
                fix: None,
            }
        })
        .collect()
}
