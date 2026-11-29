//! Renaming a keyword (`docs/keywords.md`, "Renaming"): its new name, its
//! pattern's words following ([`renamed`]), and the set's cards that use
//! it written with the new words ([`rename_in_text`],
//! [`rename_in_card`]), each ability's parameters as they were
//! (`Pack 2` → `Herd 2`).

use super::{Keyword, keyword_abilities, strip_prefix_ci};

/// `keyword` named `new_name`, the old name's words in its pattern
/// replaced too (`Pack {N}` → `Herd {N}`).
pub fn renamed(keyword: &Keyword, new_name: &str) -> Keyword {
    let (old, new) = (keyword.name.trim(), new_name.trim());
    let pattern = match keyword.pattern.trim().is_empty() || old.is_empty() {
        true => keyword.pattern.clone(),
        false => replace_words(&keyword.pattern, old, new, |_, _| true, false),
    };
    Keyword { name: new.to_string(), pattern, ..keyword.clone() }
}

/// `rules` (a face's rules text) with `old`'s words written as `new`'s:
/// in a keyword line (`Flying, Pack 2`) each ability that starts with
/// them, in any case; elsewhere the words as the name writes them
/// ("creatures with Pack"), or in lower case before a parameter's value
/// ("pack 2"), but not inside the card's own name (`card_names`). `None`
/// when nothing changes.
pub fn rename_in_text(rules: &str, old: &Keyword, new: &Keyword, card_names: &[&str]) -> Option<String> {
    let (from, to) = (old.head(), new.head());
    if from.is_empty() || to.is_empty() || from == to {
        return None;
    }
    let has_params = !old.params().is_empty();
    let lines: Vec<String> = rules
        .split('\n')
        .map(|line| match keyword_abilities(line) {
            Some(_) => rename_abilities(line, from, to),
            None => {
                let line = replace_words(line, from, to, outside_names(line, card_names), true);
                if !has_params {
                    return line;
                }
                // "pack 2": in lower case, before a value.
                let inside = outside_names(&line, card_names);
                let before_value = |start: usize, end: usize| {
                    inside(start, end)
                        && line[end..].trim_start().starts_with(|c: char| c.is_ascii_digit() || c == 'X' || c == '{')
                };
                replace_words(&line, &from.to_lowercase(), &to.to_lowercase(), before_value, true)
            }
        })
        .collect();
    let out = lines.join("\n");
    (out != rules).then_some(out)
}

/// Whether a range of `line` is outside every occurrence of the card's
/// names.
fn outside_names(line: &str, card_names: &[&str]) -> impl Fn(usize, usize) -> bool {
    let names: Vec<(usize, usize)> = card_names
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .flat_map(|name| line.match_indices(name).map(|(at, s)| (at, at + s.len())).collect::<Vec<_>>())
        .collect();
    move |start, end| !names.iter().any(|(a, b)| start < *b && end > *a)
}

/// A keyword line's abilities that start with `from` (any case) written
/// with `to`; the text in parentheses after them as it was.
fn rename_abilities(line: &str, from: &str, to: &str) -> String {
    let paren = line.find('(').unwrap_or(line.len());
    let parts: Vec<String> = line[..paren]
        .split(", ")
        .map(|part| {
            let lead = &part[..part.len() - part.trim_start().len()];
            match strip_prefix_ci(part.trim_start(), from) {
                Some(rest) if !rest.starts_with(char::is_alphanumeric) => format!("{lead}{to}{rest}"),
                _ => part.to_string(),
            }
        })
        .collect();
    format!("{}{}", parts.join(", "), &line[paren..])
}

/// Where `word` is in `text` (as written) with no letter or digit either
/// side.
fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = text[..start].chars().next_back().is_some_and(char::is_alphanumeric);
        let after = text[end..].chars().next().is_some_and(char::is_alphanumeric);
        if !before && !after {
            return Some(start);
        }
        from = end;
    }
    None
}

/// `text` with each `from` that is a word of its own (as written, or in
/// any case when `exact` is false) and `keep(start, end)` says may go,
/// written `to`.
fn replace_words(text: &str, from: &str, to: &str, keep: impl Fn(usize, usize) -> bool, exact: bool) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    let hay = if exact { text.to_string() } else { text.to_lowercase() };
    let want = if exact { from.to_string() } else { from.to_lowercase() };
    // Lower-casing can change lengths; fall back to exact matching then.
    let (hay, want) = if hay.len() == text.len() { (hay, want) } else { (text.to_string(), from.to_string()) };
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while let Some(found) = find_word(&hay[at..], &want) {
        let start = at + found;
        let end = start + want.len();
        if keep(start, end) {
            out.push_str(&text[last..start]);
            out.push_str(to);
            last = end;
        }
        at = end;
    }
    out.push_str(&text[last..]);
    out
}

/// A card file's text with `old` renamed to `new` in the rules text of
/// each face (the rest of the file as it was); `None` when nothing
/// changes or it doesn't parse.
pub fn rename_in_card(text: &str, old: &Keyword, new: &Keyword) -> Option<String> {
    let card = crate::Card::from_toml(text).ok()?;
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    let mut changed = false;
    for (ix, face) in card.face_cards().iter().enumerate() {
        let Some(rules) = face.rules_text.as_deref() else { continue };
        let names = [face.name.as_str(), card.name.as_str()];
        let Some(new_rules) = rename_in_text(rules, old, new, &names) else { continue };
        let Ok(table) = crate::face_edit::table_mut(&mut doc, ix) else { continue };
        // A face without its own rules text shows the card's.
        if table.get("rules_text").is_none() {
            continue;
        }
        let multiline = table
            .get("rules_text")
            .and_then(|item| item.as_value())
            .and_then(|value| value.as_str().map(|_| value.to_string()))
            .is_some_and(|repr| repr.trim_start().starts_with("\"\"\"") || repr.trim_start().starts_with("'''"));
        let value = match multiline {
            true => format!("\"\"\"\n{}\"\"\"", new_rules.replace('\\', "\\\\").replace("\"\"\"", "\"\"\\\""))
                .parse::<toml_edit::Value>()
                .unwrap_or_else(|_| new_rules.clone().into()),
            false => new_rules.into(),
        };
        crate::face_edit::set_value(table, "rules_text", value);
        changed = true;
    }
    changed.then(|| doc.to_string())
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
