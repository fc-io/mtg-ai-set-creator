//! Local, schema-aware edits for the card TOML editor. All offsets are
//! bytes. Never reserialize the buffer: only replace the token at the caret.

#[cfg(test)]
#[path = "completion_tests.rs"]
mod tests;

use std::{ops::Range, sync::LazyLock};

use crate::fields::{self, Kind, Level};
use crate::{CardLayout, Frame, SetMeta, lang::Locale};

#[derive(Debug)]
pub struct Suggestion {
    pub label: String,
    pub replace: Range<usize>,
    pub insert: String,
    pub field: bool,
}

// Substitute a marker for the unfinished line. Let TOML, not a backwards
// search for '[', decide whether this is a card, a face or a translation.
// Inside a multiline string the marker is text, never an assignment.
const MARK: &str = "__csc_caret__";

fn context(before: &str, after: &str) -> Option<(Level, toml::Table)> {
    let source = format!("{before}{MARK} = true{after}");
    if before.contains(MARK) || after.contains(MARK) {
        return None;
    }
    let doc: toml::Table = source.parse().or_else(|_| format!("{before}{MARK} = true").parse()).ok()?;
    fn in_table(table: &toml::Table, level: Level) -> Option<(Level, toml::Table)> {
        if table.get(MARK).and_then(toml::Value::as_bool) == Some(true) {
            return Some((level, table.clone()));
        }
        if level != Level::Lang {
            for (_, lang) in table.get("lang")?.as_table()? {
                if let Some(found) = lang.as_table().and_then(|t| in_table(t, Level::Lang)) {
                    return Some(found);
                }
            }
        }
        None
    }
    in_table(&doc, Level::Card).or_else(|| {
        doc.get("faces")?.as_array()?.iter().filter_map(toml::Value::as_table).find_map(|t| in_table(t, Level::Face))
    })
}

/// Complete an unfinished key or a choice-valued field, never free prose.
/// `manual` allows asking for the full list at the start of a token.
pub fn suggest(source: &str, cursor: usize, set: &SetMeta, manual: bool) -> Vec<Suggestion> {
    let Some(left) = source.get(..cursor) else { return vec![] };
    let start = left.rfind('\n').map_or(0, |i| i + 1);
    let end = source[cursor..].find(['\r', '\n']).map_or(source.len(), |i| cursor + i);
    let line = &source[start..end];
    let column = cursor - start;
    let (key, tail) = line.split_once('=').unwrap_or((line, ""));
    let name = key.trim();
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return vec![];
    }
    if column <= key.len() {
        let first = key.len() - key.trim_start().len();
        if column < first || column > first + name.len() || (column == first && !manual) {
            return vec![];
        }
        let Some((level, table)) = context(&source[..start], &source[end..]) else { return vec![] };
        let prefix = key[first..column].to_ascii_lowercase();
        let counter = table
            .get("type_line")
            .and_then(toml::Value::as_str)
            .and_then(|line| set.card_types.matching(line))
            .and_then(|ty| ty.counter.as_ref())
            .filter(|c| level != Level::Lang && !table.keys().any(|key| c.accepts(key)));
        return fields::known(level)
            .iter()
            .filter(|k| !matches!(fields::kind(level, k), Some(Kind::Parts | Kind::Lang | Kind::Faces)))
            .chain(counter.map(|c| &c.field))
            .filter(|k| k.starts_with(&prefix) && !table.contains_key(k.as_str()))
            .map(|k| Suggestion {
                label: k.clone(),
                field: true,
                replace: start + first..start + first + name.len(),
                insert: if key.len() == line.len() { format!("{k} = ") } else { k.clone() },
            })
            .collect();
    }
    let Some(choices) = values(name, set, &line[key.len() + 1..column]) else { return vec![] };
    let value = tail.trim_start();
    let at = end - value.len();
    if cursor < at || value.starts_with("\"\"\"") || value.starts_with("'''") {
        return vec![];
    }
    let quote = value.chars().next().filter(|ch| matches!(ch, '"' | '\''));
    let begin = at + usize::from(quote.is_some());
    let rest = &source[begin..end];
    let close = quote.and_then(|q| rest.find(q));
    let stop = begin + close.unwrap_or_else(|| rest.find('#').unwrap_or(rest.len()));
    if quote.is_some() && close.is_none() && rest.contains('#') {
        return vec![];
    }
    if cursor < begin || cursor > stop || source[begin..stop].contains(['\\', '#']) {
        return vec![];
    }
    let before = &source[begin..cursor];
    let after = &source[cursor..stop];
    let is_type = name == "type_line";
    let separator = |c: char| c.is_whitespace() || matches!(c, '—' | '–');
    if before.ends_with(['—', '–']) {
        return vec![];
    }
    let prefix = if is_type { before.rsplit(separator).next().unwrap_or("") } else { before };
    let suffix = if is_type { after.split(separator).next().unwrap_or("") } else { after.trim_end() };
    if !manual && prefix.is_empty() && quote.is_none() {
        return vec![];
    }
    if !is_type && !prefix.bytes().chain(suffix.bytes()).all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return vec![];
    }
    let Some((level, _)) = context(&source[..start], &source[end..]) else { return vec![] };
    if level == Level::Lang || fields::kind(level, name).is_none() {
        return vec![];
    }
    let boolean = matches!(name, "auto_reminder" | "flag");
    if boolean && quote.is_some() {
        return vec![];
    }
    let range = cursor - prefix.len()..cursor + suffix.len();
    // Bare words are convenience input, not valid TOML strings. Quote
    // them on acceptance, but leave existing single/double quotes intact.
    if quote.is_none() && (range.start != begin || !source[range.end..stop].trim().is_empty()) {
        return vec![];
    }
    let previous = &before[..before.len() - prefix.len()];
    let prefix = prefix.to_lowercase();
    choices
        .into_iter()
        .filter(|s| s.to_lowercase().starts_with(&prefix))
        .filter(|s| !is_type || !previous.split_whitespace().any(|w| w.eq_ignore_ascii_case(s)))
        .filter_map(|label| {
            let insert = match quote {
                None if !boolean => format!("\"{label}\""),
                Some(q) if close.is_none() && range.end == stop => format!("{label}{q}"),
                _ => label.clone(),
            };
            (manual || source[range.clone()] != insert).then_some(Suggestion {
                label,
                replace: range.clone(),
                insert,
                field: false,
            })
        })
        .collect()
}

fn values(name: &str, set: &SetMeta, before: &str) -> Option<Vec<String>> {
    let fixed: &[&str] = match name {
        "rarity" => &["common", "uncommon", "rare", "mythic", "special"],
        "color" => &Frame::ALL.map(Frame::name),
        "border" => &["black", "white", "silver", "borderless"],
        "frame_effect" => &["nyx", "snow", "devoid", "none"],
        "layout" => &CardLayout::ALL.map(CardLayout::name),
        "split_kind" => &["plain", "aftermath", "fuse"],
        "auto_reminder" | "flag" => &["true", "false"],
        "type_line" => {
            if before.contains(['—', '–']) || before.contains(" - ") {
                // English keys in the built-in type dictionary; set-specific additions too.
                static WORDS: LazyLock<Locale> = LazyLock::new(|| Locale::built_in("sv"));
                let mut words: Vec<_> =
                    WORDS.dict.subtypes.keys().chain(set.locale.dict.subtypes.keys()).cloned().collect();
                words.sort();
                words.dedup();
                return Some(words);
            }
            let mut types: Vec<String> = [
                "Creature",
                "Artifact",
                "Enchantment",
                "Instant",
                "Sorcery",
                "Land",
                "Planeswalker",
                "Battle",
                "Kindred",
                "Legendary",
                "Basic",
                "Snow",
                "World",
                "Token",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
            types.extend(set.card_types.definitions().map(|d| d.name.clone()));
            return Some(types);
        }
        _ => return None,
    };
    Some(fixed.iter().map(|s| s.to_string()).collect())
}
