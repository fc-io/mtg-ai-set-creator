//! `art-prompt-language`: an art prompt that isn't in English, which the
//! image model follows best. A cheap guess with no dictionary: the share
//! of Swedish, German, French and Spanish function words ("och", "und",
//! "les", "con") and of words with letters English doesn't use (å, ß, ñ),
//! against English function words, leaving out quoted text and the card's
//! names (which may be quoted as they are), and only for prompts of at
//! least [`MIN_WORDS`] words.

use super::{Lint, Severity};
use crate::Card;

/// Shorter prompts aren't judged: too few words to tell.
pub const MIN_WORDS: usize = 8;

/// Function words of Swedish, German, French and Spanish that aren't
/// English words too ("den", "an", "on", "in" are left out).
const FOREIGN: [&[&str]; 4] = [SWEDISH, GERMAN, FRENCH, SPANISH];
const SWEDISH: &[&str] = &[
    "och", "det", "på", "med", "en", "ett", "som", "är", "av", "för", "till", "att", "från", "över", "mot", "hans",
    "hennes", "sin", "sitt", "sina", "vid", "ur", "där", "när", "inte", "mellan", "bakom", "framför", "genom", "sett",
    "medan", "eller", "mitt", "dess",
];
const GERMAN: &[&str] = &[
    "der", "die", "das", "und", "mit", "ein", "eine", "einem", "einen", "einer", "im", "auf", "von", "zu", "ist",
    "dem", "sich",
];
const FRENCH: &[&str] = &[
    "le", "la", "les", "et", "des", "du", "un", "une", "avec", "dans", "sur", "est", "au", "aux", "sous", "qui", "de",
];
const SPANISH: &[&str] = &["el", "los", "las", "y", "con", "del", "una", "uno", "por", "sobre", "que", "bajo"];

/// English function words.
const ENGLISH: &[&str] = &[
    "the", "a", "an", "of", "and", "in", "on", "at", "with", "to", "from", "is", "its", "his", "her", "their", "by",
    "into", "under", "over", "behind", "through", "against", "as", "while", "or", "that", "who", "which", "are",
];

/// Letters English doesn't use.
fn foreign_letter(c: char) -> bool {
    "åäöæøßéèêëñçàâùûìîòôúíóáüœ".contains(c.to_lowercase().next().unwrap_or(c))
}

/// `text` without what's in quotes ("…", “…”, «…», „…“).
pub(super) fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut close: Option<char> = None;
    for c in text.chars() {
        match close {
            Some(end) if c == end => close = None,
            Some(_) => {}
            None => match c {
                '"' => close = Some('"'),
                '“' | '”' => close = Some('”'),
                '«' => close = Some('»'),
                '„' => close = Some('“'),
                _ => out.push(c),
            },
        }
    }
    // An unclosed quote: judge the whole text rather than nothing.
    if close.is_some() { text.to_string() } else { out }
}

/// Whether `prompt` reads as another language than English, with `names`
/// (the card's, in any language) left out.
pub fn not_english(prompt: &str, names: &[&str]) -> bool {
    let mut text = unquoted(prompt);
    for name in names.iter().map(|name| name.trim()).filter(|name| !name.is_empty()) {
        text = text.replace(name, " ");
    }
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() < MIN_WORDS {
        return false;
    }
    let english = words.iter().filter(|w| ENGLISH.contains(&w.as_str())).count();
    let foreign = words
        .iter()
        .filter(|w| FOREIGN.iter().any(|list| list.contains(&w.as_str())) || w.chars().any(foreign_letter))
        .count();
    foreign >= 2 && foreign * 10 >= words.len() && foreign > english
}

/// The card's names, in English and its translations.
pub(super) fn names(card: &Card) -> Vec<&str> {
    let mut names = vec![card.name.as_str()];
    names.extend(card.lang.values().filter_map(|t| t.name.as_deref()));
    names
}

/// Each of the card's art prompts that says anything, with what a
/// message calls it: "Art prompt", or "Art prompt 2" when there are
/// several.
pub(super) fn written(card: &Card) -> Vec<(String, &str)> {
    let Some(prompts) = &card.art_prompt else { return Vec::new() };
    let several = prompts.count() > 1;
    let name = |ix: usize| if several { format!("Art prompt {}", ix + 1) } else { "Art prompt".to_string() };
    prompts
        .all()
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.trim().is_empty())
        .map(|(ix, p)| (name(ix), p.as_str()))
        .collect()
}

/// One lint for each art prompt that isn't in English.
pub(super) fn check(card: &Card, lints: &mut Vec<Lint>) {
    for (which, prompt) in written(card) {
        if not_english(prompt, &names(card)) {
            lints.push(Lint {
                id: "art-prompt-language",
                severity: Severity::Warn,
                message: format!(
                    "{which} isn't in English: the image model follows English best; translate it, quoting the \
                     card's names as they are."
                ),
                fix: None,
            });
        }
    }
}
