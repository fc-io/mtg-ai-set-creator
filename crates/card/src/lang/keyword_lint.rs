//! The `keyword-translation` lint: in a set whose language isn't English,
//! a face whose English rules text uses a set keyword (an ability or an
//! action) that its translation doesn't, as the keyword is written in
//! that language (its `[lang.<code>]` name) or in English. Such a face is
//! drawn without the keyword's reminder text. The word the translation
//! wrote instead is the capitalized word the keyword's pattern matches
//! with it as the name (`Stenkast 4.` for `Stonecast {N}.`).

use super::{Locale, shown::localized_keywords, translation};
use crate::Card;
use crate::keywords::Keyword;
use crate::keywords::actions::{actions_in, word_starts};
use crate::lint::{Lint, Severity};

/// Whether `keyword` is in `text` (rules text), as an ability on a keyword
/// line or as an action.
fn uses(text: &str, keyword: &Keyword) -> bool {
    let keywords = std::slice::from_ref(keyword);
    crate::rules_markup::plain(text).split('\n').any(|line| {
        let ability = crate::keywords::keyword_abilities(line)
            .is_some_and(|parts| parts.iter().any(|part| keyword.matches(part).is_some()));
        ability || !actions_in(line, keywords).is_empty()
    })
}

/// The capitalized word of `text` that the keyword's pattern matches
/// as its name: what the translation calls it.
fn written_as(text: &str, keyword: &Keyword) -> Option<String> {
    let english = keyword.head();
    let rest = &keyword.written()[english.len()..];
    for line in crate::rules_markup::plain(text).split('\n') {
        for (at, _) in word_starts(line) {
            let word: String = line[at..].chars().take_while(|c| c.is_alphanumeric()).collect();
            if !word.starts_with(char::is_uppercase) || word.eq_ignore_ascii_case(english) {
                continue;
            }
            let other = Keyword { pattern: format!("{word}{rest}"), ..keyword.clone() };
            if uses(&line[at..], &other) {
                return Some(word);
            }
        }
    }
    None
}

/// The lint, one per keyword a face's translation leaves out.
pub fn lint(card: &Card, locale: &Locale, keywords: &[Keyword]) -> Vec<Lint> {
    if locale.is_english() || keywords.is_empty() {
        return Vec::new();
    }
    let language = super::english_name(&locale.code);
    let mut lints = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let english = face.rules_text.as_deref().unwrap_or("");
        let Some(own) = translation(&face.lang, &locale.code).and_then(|t| t.rules_text.as_deref()) else { continue };
        let face_name = if ix == 0 { String::new() } else { format!("{}: ", face.name.trim()) };
        for keyword in keywords.iter().filter(|k| uses(english, k)) {
            let local = localized_keywords(std::slice::from_ref(keyword), &locale.code);
            if local.iter().any(|k| uses(own, k)) {
                continue;
            }
            let translated = keyword.localized(&locale.code).filter(|k| k.name.trim() != keyword.name.trim());
            let message = match (written_as(own, keyword), translated) {
                (Some(word), None) => format!(
                    "{face_name}{word} isn't one of the set's keywords in {language}: add its {language} name to \
                     the {} keyword's file ([lang.{}] name = \"{word}\").",
                    keyword.name.trim(),
                    locale.code
                ),
                (_, None) => format!(
                    "{face_name}The {language} rules text doesn't write {} as the set's keyword (it has no \
                     {language} name), so it gets no reminder text.",
                    keyword.name.trim()
                ),
                (_, Some(local)) => format!(
                    "{face_name}The {language} rules text doesn't write {} as “{}”, so it gets no reminder text.",
                    keyword.name.trim(),
                    local.written()
                ),
            };
            lints.push(Lint { id: "keyword-translation", severity: Severity::Warn, message, fix: None });
        }
    }
    lints
}
