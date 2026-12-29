//! The rules text a card is drawn with in the set's language: the
//! translation's `rules_text`, else the English one with its lines of
//! keywords translated ([`super::Dictionary::keyword_line`]); either with
//! the set's keywords' reminder text in that language after them
//! ([`crate::keywords::expand_reminders`] with each keyword's
//! [`crate::keywords::Keyword::localized`] and the dictionary's numbers).

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::{Locale, Translation, translation};
use crate::keywords::{Keyword, Subject};
use crate::{Card, SetMeta};

/// `card` with the rules text it is drawn with in the set's language put
/// in its (and each face's) `[lang.<code>]` `rules_text`, which the
/// renderer draws ([`Locale::rules`]). Borrowed for English. Call it
/// before [`crate::keywords::with_reminders`], which adds the English
/// reminders to the English text.
pub fn with_shown_rules<'a>(card: &'a Card, set: &SetMeta) -> Cow<'a, Card> {
    with_sources(card, set, &mut |_| {})
}

pub(crate) fn with_sources<'a>(card: &'a Card, set: &SetMeta, inserted: &mut dyn FnMut(&Keyword)) -> Cow<'a, Card> {
    let locale = &set.locale;
    if locale.is_english() {
        return Cow::Borrowed(card);
    }
    let keywords = localized_keywords(&set.keywords, &locale.code);
    let heads = keyword_heads(&set.keywords, &locale.code);
    let reminders = card.auto_reminder != Some(false);
    let mut out = card.clone();
    let mut changed = false;
    let front_types = card.type_line.as_deref().unwrap_or("");
    let mut shown = |english: Option<&str>, lang: &BTreeMap<String, Translation>, name: &str, types: &str| {
        let own = translation(lang, &locale.code).and_then(|t| t.rules_text.as_deref());
        let subject_name = translation(lang, &locale.code).and_then(|t| t.field("name")).unwrap_or(name);
        let subject = Subject { name: subject_name, type_line: types };
        shown_rules(english, own, locale, &heads, reminders.then_some(keywords.as_slice()), subject, inserted)
    };
    if let Some(text) = shown(card.rules_text.as_deref(), &card.lang, &card.name, front_types) {
        set_rules(&mut out.lang, &locale.code, text);
        changed = true;
    }
    for (ix, face) in card.faces.iter().enumerate() {
        let types = face.type_line.as_deref().unwrap_or(front_types);
        if let Some(text) = shown(face.rules_text.as_deref(), &face.lang, &face.name, types) {
            set_rules(&mut out.faces[ix].lang, &locale.code, text);
            changed = true;
        }
    }
    if changed { Cow::Owned(out) } else { Cow::Borrowed(card) }
}

/// The rules text drawn for one face, or `None` to keep it as it is.
fn shown_rules(
    english: Option<&str>,
    own: Option<&str>,
    locale: &Locale,
    heads: &BTreeMap<String, String>,
    keywords: Option<&[Keyword]>,
    subject: Subject,
    inserted: &mut dyn FnMut(&Keyword),
) -> Option<String> {
    let base = match own {
        Some(own) => own.to_string(),
        None => {
            let english = english?;
            english
                .split('\n')
                .map(|line| locale.dict.keyword_line(line, heads).unwrap_or_else(|| line.to_string()))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    let expanded = keywords.and_then(|keywords| {
        crate::keywords::expand_tracking(&base, keywords, subject, Some(&locale.dict.reminder), inserted)
    });
    let text = expanded.unwrap_or(base);
    let unchanged = own.is_none() && english == Some(text.as_str());
    (!unchanged).then_some(text)
}

fn set_rules(lang: &mut BTreeMap<String, Translation>, code: &str, text: String) {
    let key = lang.keys().find(|key| key.eq_ignore_ascii_case(code)).cloned().unwrap_or_else(|| code.to_string());
    lang.entry(key).or_default().rules_text = Some(text);
}

/// The set's keywords as matched in a card's text in `code`: each in that
/// language ([`Keyword::localized`]), then as written in English with
/// the language's reminder (for a keyword the translation left in
/// English).
pub fn localized_keywords(keywords: &[Keyword], code: &str) -> Vec<Keyword> {
    let mut out: Vec<Keyword> = Vec::new();
    for keyword in keywords {
        match keyword.localized(code) {
            Some(own) => {
                let english = Keyword { reminder: own.reminder.clone(), ..keyword.clone() };
                let differs = english.written() != own.written();
                out.push(own);
                if differs {
                    out.push(english);
                }
            }
            None => out.push(keyword.clone()),
        }
    }
    out
}

/// The set's keywords' words before their parameters, English to the
/// language's, for translating keyword lines (`Shield` → `Sköld`).
pub fn keyword_heads(keywords: &[Keyword], code: &str) -> BTreeMap<String, String> {
    keywords
        .iter()
        .filter_map(|keyword| {
            let own = keyword.localized(code)?;
            let (english, own) = (keyword.head(), own.head().to_string());
            (!english.is_empty() && !own.is_empty()).then(|| (english.to_string(), own))
        })
        .collect()
}
