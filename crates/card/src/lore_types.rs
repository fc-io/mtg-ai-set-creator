//! Creature-type pages (`docs/lore.md`): a lore page whose head has the
//! line `Creature type: Dragon` (several: `Creature types: Dragon,
//! Drake`; Swedish `Varelsetyp:` or `Gubbtyp:`) describes that creature
//! type. A card of the type refers to the page without linking it
//! ([`super::Reference::ByType`]), the page's Preview lists the cards
//! ([`cards_of_type`]), and the agent gets the page with a request about
//! such a card ([`by_type`]).
//!
//! A word may be written in the set's language: it is matched by its
//! English word, through the set's dictionary ([`english_type`]), since
//! cards keep their type lines in English.

use std::path::{Path, PathBuf};

use super::{Page, head, mentions};
use crate::Card;
use crate::lang::Dictionary;

/// The line, as the app writes it.
pub const TYPE_LINE: &str = "Creature type:";

/// The words a creature-type line may start with, longest first.
const LABELS: [&str; 6] = ["creature types", "creature type", "varelsetyper", "varelsetyp", "gubbtyper", "gubbtyp"];

/// The creature types `line` names when it is a creature-type line
/// (`Creature type: Dragon, Drake`, any case, with `*`/`_` emphasis
/// allowed: `**Varelsetyp:** Drake`); `None` when it isn't one.
pub fn creature_type_line(line: &str) -> Option<Vec<String>> {
    let marks = ['*', '_'];
    let trimmed = line.trim().trim_start_matches(marks);
    let lower = trimmed.to_lowercase();
    let label = LABELS.iter().find(|label| lower.starts_with(*label))?;
    // The labels are ASCII, so the byte length is the same in `trimmed`.
    let rest = trimmed[label.len()..].trim_start_matches(marks).strip_prefix(':')?;
    let types: Vec<String> = rest
        .split([',', ';', '/'])
        .map(|word| word.trim().trim_matches(|c: char| marks.contains(&c) || c == '.' || c.is_whitespace()))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();
    Some(types)
}

/// The creature types the head of `text` names, in order, each once.
pub(super) fn creature_types(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in head(text).filter_map(creature_type_line).flatten() {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(&word)) {
            out.push(word);
        }
    }
    out
}

/// `word` (a type in English or in the set's language) as the English
/// type line word: a word of the dictionary's type tables (`Drake` in a
/// Swedish set) gives its English key (`Dragon`), before an English word
/// spelt the same (the Swedish set calls a Drake `Drakling`); a word it
/// doesn't know stays.
pub fn english_type(word: &str, dict: &Dictionary) -> String {
    let word = word.trim();
    let lower = word.to_lowercase();
    [&dict.subtypes, &dict.types, &dict.supertypes]
        .iter()
        .find_map(|table| table.iter().find(|(_, value)| value.to_lowercase() == lower))
        .map(|(key, _)| key.clone())
        .unwrap_or_else(|| word.to_string())
}

impl Page {
    /// Whether its head names a creature type.
    pub fn is_creature_type_page(&self) -> bool {
        !self.creature_types.is_empty()
    }

    /// Its creature types as English type line words ([`english_type`]).
    pub fn english_types(&self, dict: &Dictionary) -> Vec<String> {
        self.creature_types.iter().map(|word| english_type(word, dict)).collect()
    }
}

/// Whether one of `card`'s faces has one of `types` (English words) on
/// its type line, as a whole word, any case.
pub fn is_of_type(card: &Card, types: &[String]) -> bool {
    (0..card.face_count())
        .filter_map(|ix| card.face(ix))
        .filter_map(|face| face.type_line)
        .any(|line| types.iter().any(|word| mentions(&line, word)))
}

/// The creature-type pages for `card`'s types, by id.
pub fn by_type<'a>(card: &Card, pages: &'a [Page], dict: &Dictionary) -> Vec<&'a Page> {
    pages.iter().filter(|page| page.is_creature_type_page() && is_of_type(card, &page.english_types(dict))).collect()
}

/// The cards of `page`'s creature types, by name (empty for a page with
/// none).
pub fn cards_of_type<'a>(page: &Page, dict: &Dictionary, cards: &'a [(PathBuf, Card)]) -> Vec<(&'a Path, &'a Card)> {
    let types = page.english_types(dict);
    if types.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(&Path, &Card)> =
        cards.iter().filter(|(_, card)| is_of_type(card, &types)).map(|(path, card)| (path.as_path(), card)).collect();
    out.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    out
}

/// `text` without the head lines the Preview shows as badges instead:
/// `Agent: always` and the creature-type lines.
pub fn without_badge_lines(text: &str) -> String {
    let mut in_head = true;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        in_head &= !line.trim_start().starts_with("##");
        if !(in_head && (super::is_always_line(line) || creature_type_line(line).is_some())) {
            out.push_str(line);
        }
    }
    out
}

/// `new` (a page's text an answer writes) with the creature-type lines
/// of `old` (its text before) put back under its title when the answer
/// left them all out: rewriting a page keeps what it is about.
pub fn keep_type_lines(old: &str, new: &str) -> String {
    let lines: Vec<&str> = head(old).filter(|line| creature_type_line(line).is_some()).collect();
    if lines.is_empty() || head(new).any(|line| creature_type_line(line).is_some()) {
        return new.to_string();
    }
    let block: String = lines.iter().map(|line| format!("{}\n", line.trim_end())).collect();
    let mut out = String::with_capacity(new.len() + block.len());
    let mut added = false;
    for line in new.split_inclusive('\n') {
        out.push_str(line);
        if !added && line.trim().starts_with("# ") {
            if !line.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&block);
            added = true;
        }
    }
    match added {
        true => out,
        false => format!("{block}{new}"),
    }
}

/// The English creature subtypes on the set's cards (the words after a
/// creature face's em dash), each with how many cards have it.
pub fn set_subtypes(cards: &[(PathBuf, Card)]) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for (_, card) in cards {
        let mut words: Vec<String> = Vec::new();
        for line in (0..card.face_count()).filter_map(|ix| card.face(ix)).filter_map(|face| face.type_line) {
            let (types, subtypes) = crate::lang::dictionary::split_type_line(&line);
            if !mentions(types, "Creature") && !mentions(types, "Kindred") && !mentions(types, "Tribal") {
                continue;
            }
            words.extend(subtypes.unwrap_or_default().split_whitespace().map(str::to_string));
        }
        words.sort();
        words.dedup();
        for word in words {
            *out.entry(word).or_insert(0) += 1;
        }
    }
    out
}

/// The folder names that hold creature-type pages.
const TYPE_FOLDERS: [&str; 5] = ["creature_types", "creature-types", "creaturetypes", "varelsetyper", "gubbtyper"];

/// The pages that look like creature-type pages without the line yet,
/// for Lore: Add Creature Types to Pages…: those in a `creature_types/`
/// folder, or whose title or file name names one of `subtypes` (English,
/// or in the set's language through `dict`, singular or plural), each
/// with the subtypes it names.
pub fn type_page_candidates<'a>(
    pages: &'a [Page],
    subtypes: &std::collections::BTreeMap<String, usize>,
    dict: &Dictionary,
) -> Vec<(&'a Page, Vec<String>)> {
    let forms = |word: &str| -> Vec<String> {
        let mut forms = vec![word.to_string(), format!("{word}s"), format!("{word}es")];
        if let Some(own) = dict.type_word(word) {
            let stem = own.strip_suffix(['e', 'a']).unwrap_or(own);
            let own_forms = [own.to_string(), format!("{own}r"), format!("{own}n")];
            forms.extend(own_forms.into_iter().chain(["ar", "er", "or"].map(|end| format!("{stem}{end}"))));
        }
        forms
    };
    pages
        .iter()
        .filter(|page| !page.is_readme() && !page.is_creature_type_page())
        .filter_map(|page| {
            let in_folder =
                page.id.split('/').rev().skip(1).any(|part| TYPE_FOLDERS.contains(&part.to_lowercase().as_str()));
            let names = format!("{}\n{}", page.title, super::humanize(page.id.rsplit('/').next().unwrap_or(&page.id)));
            let named: Vec<String> =
                subtypes.keys().filter(|word| forms(word).iter().any(|form| mentions(&names, form))).cloned().collect();
            (in_folder || !named.is_empty()).then_some((page, named))
        })
        .collect()
}
