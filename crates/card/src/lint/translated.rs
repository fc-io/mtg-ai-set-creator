//! Lints on a card's translations (`[lang.<code>]`, `[faces.lang.<code>]`),
//! in every language the card has: the rules that make sense in any
//! language ([`TRANSLATED`]) run on each translation's own text, with
//! the language's dictionary for the words they write ("this spell" is
//! the dictionary's `[reminder.this]`, keywords its `[keywords]`).
//!
//! An English lint's fix then changes the translation the same way:
//! [`fold`] adds the translation's fix of the same lint to it, so one
//! click fixes every language, and the translation's lint isn't listed
//! twice. What a fix can't change in a translation (the dictionary has no
//! words for it, a Saga's reminder) stays a lint of its own without a fix,
//! its message starting with the language ("Swedish: …"), and the English
//! one says the translation needs updating by hand. Lints about English
//! wording only ([`ENGLISH_ONLY`]) leave translations alone.

use std::borrow::Cow;

use super::Lint;
use super::rules::{self, Words};
use crate::Card;
use crate::lang::{self, Locale};

/// The lints whose rules also run on translations.
pub(super) const TRANSLATED: &[&str] = &[
    "rules-symbol",
    "self-name",
    "cardname",
    "rules-hyphen",
    "loyalty-hyphen",
    "keywords-one-line",
    "keyword-order",
    "ability-word",
    "reminder-text",
    "type-reminder",
    "type-line-hyphen",
    "type-line-dash",
];

/// Lints about English templating only: a translation words it its own
/// way, so their fixes leave it alone without saying so.
const ENGLISH_ONLY: &[&str] = &["etb-wording"];

/// A lint of one translation: its face, its language's code as the card
/// writes it, and the lint as the rule wrote it (its fix's edits already
/// on that translation's table).
pub(super) struct Found {
    face: usize,
    code: String,
    lint: Lint,
}

/// The lints of every translation of every face of `card`; `locale` (the
/// set's) for its language, the built-in dictionaries for the others.
pub(super) fn run(card: &Card, set: &crate::SetMeta) -> Vec<Found> {
    let locale = &set.locale;
    let mut out = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        for (code, own) in &face.lang {
            if lang::is_english(code) {
                continue;
            }
            let locale: Cow<Locale> = match lang::code(code) == locale.code {
                true => Cow::Borrowed(locale),
                false => Cow::Owned(Locale::built_in(code)),
            };
            let words = Words::Dictionary(&locale.dict);
            let mut found = Vec::new();
            if let Some(text) = own.field("rules_text") {
                // The face in this language: its name and rules text
                // translated, its type line English (what the rules read
                // types from).
                let mut local = face.clone();
                local.name = own.field("name").unwrap_or(&face.name).to_string();
                local.rules_text = Some(text.to_string());
                rules::rules_symbols(&local, &mut found);
                rules::self_name_in(&local, words, &mut found);
                rules::cardname_in(&local, words, &mut found);
                rules::hyphens_in_rules(&local, &mut found);
                rules::keyword_lines_in(&local, words, &mut found);
                rules::ability_words_in(&local, words, &mut found);
                if locale.code == "sv" {
                    super::reminders::check(&local, &set.keywords, &set.reminder_lints, Some(&locale.dict), &mut found);
                }
                super::type_reminder::check_translation(&face, text, &mut found);
            }
            if let Some(types) = own.field("type_line")
                && !rules::type_line_hyphen(types, &mut found)
            {
                let english = english_type_line(&face);
                if lang::dictionary::split_type_line(&english).1.is_some() {
                    rules::translated_type_dash(types, &locale.dict.type_line(&english), &mut found);
                }
            }
            for mut lint in found {
                if let Some(fix) = &mut lint.fix {
                    fix.face = ix;
                    for edit in &mut fix.edits {
                        edit.lang = Some(code.clone());
                    }
                }
                out.push(Found { face: ix, code: code.clone(), lint });
            }
        }
    }
    out
}

/// The face's English type line as its own lints' fix leaves it (with
/// the em dash it lacks).
fn english_type_line(face: &Card) -> String {
    let mut lints = Vec::new();
    rules::type_line_dash(face, &mut lints);
    lints
        .into_iter()
        .filter_map(|lint| lint.fix)
        .flat_map(|fix| fix.edits)
        .find(|edit| edit.field == "type_line")
        .and_then(|edit| edit.value)
        .unwrap_or_else(|| face.type_line.clone().unwrap_or_default())
}

fn field_words(field: &str) -> &'static str {
    match field {
        "name" => "name",
        "type_line" => "type line",
        "rules_text" => "rules text",
        _ => "flavor text",
    }
}

/// `english` (the card's lints) with `found` (its translations') folded
/// in: an English fix of a field a translation also has takes that
/// translation's fix of the same lint, or says the translation needs
/// updating by hand; the translations' lints left are listed after their
/// language ("Swedish: …", "Swedish, Night: …" for a later face).
pub(super) fn fold(card: &Card, english: Vec<Lint>, found: Vec<Found>) -> Vec<Lint> {
    let mut used = vec![false; found.len()];
    let mut lints = english;
    for lint in &mut lints {
        let Some(fix) = &mut lint.fix else { continue };
        let fields: Vec<&'static str> = fix
            .edits
            .iter()
            .filter(|edit| edit.lang.is_none() && lang::FIELDS.contains(&edit.field))
            .map(|edit| edit.field)
            .collect();
        let Some(face) = card.face(fix.face).filter(|_| !fields.is_empty()) else { continue };
        let mut notes = Vec::new();
        for (code, own) in face.lang.iter().filter(|(code, _)| !lang::is_english(code)) {
            let has: Vec<&str> = fields.iter().copied().filter(|field| own.field(field).is_some()).collect();
            if has.is_empty() {
                continue;
            }
            let language = lang::english_name(code);
            let same = |f: &Found| f.face == fix.face && f.code == *code && f.lint.id == lint.id;
            let with_fix = (0..found.len()).find(|&i| !used[i] && same(&found[i]) && found[i].lint.fix.is_some());
            let what = has.iter().map(|field| field_words(field)).collect::<Vec<_>>().join(" and ");
            if let Some(i) = with_fix {
                used[i] = true;
                let theirs = found[i].lint.fix.as_ref().map(|fix| fix.edits.clone()).unwrap_or_default();
                fix.edits.extend(theirs);
                notes.push(format!("The fix changes the {language} {what} too."));
            } else if found.iter().any(same) {
                notes.push(format!("The fix doesn't change the {language} {what}: update it by hand."));
            } else if !TRANSLATED.contains(&lint.id) && !ENGLISH_ONLY.contains(&lint.id) {
                notes.push(format!("The fix doesn't change the {language} {what}: check that it still matches."));
            }
        }
        if !notes.is_empty() {
            lint.message = format!("{} {}", lint.message.trim_end(), notes.join(" "));
        }
    }
    for (found, used) in found.into_iter().zip(used) {
        if used {
            continue;
        }
        let language = lang::english_name(&found.code);
        let face = match found.face {
            0 => String::new(),
            ix => card.face(ix).map(|face| format!(", {}", face.name.trim())).unwrap_or_default(),
        };
        let lint = found.lint;
        lints.push(Lint { message: format!("{language}{face}: {}", lint.message), ..lint });
    }
    lints
}
