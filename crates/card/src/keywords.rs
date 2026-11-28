//! A set's own keywords (`[[keywords]]` in `set.toml`): how each is
//! written on a card (its `pattern`, with parameters: `Pack {N}`), its
//! reminder text (`… search your library for {N} …`) and a note on how it
//! works. Cards get the reminder text drawn after the keyword by
//! themselves ([`with_reminders`]); the `keyword-parameters` lint
//! catches a keyword written without the parameters its pattern wants
//! ([`lint`]). Documented in `docs/set-format.md`, "Keywords".

use serde::{Deserialize, Serialize};

use crate::Card;
use crate::lint::{Lint, Severity};

/// One keyword of the set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Keyword {
    pub name: String,
    /// How it's written on a card, its parameters in braces: `{N}` a
    /// number (or X), `{mana}` a mana cost, `{cost}` a cost (mana, or
    /// words: "Discard a card"), `{text}` anything; a digit after one
    /// tells two of a kind apart (`{N2}`). Left out: the name alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    /// The reminder text, without its parentheses; the pattern's
    /// parameters in it are filled in from the card (`{N}`; `{N:words}`
    /// writes the number in words, "two"; `{N:a}` the same with "a" for
    /// one). `CARDNAME` and `~` are the card's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reminder: String,
    /// How it works, for designers and the agent; not on cards.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rules: String,
    /// Whether cards get the reminder text drawn after the keyword by
    /// themselves. Default true; a card can say no for itself
    /// (`auto_reminder = false`).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub auto_reminder: bool,
    /// Fields this version doesn't know (an import's `[keywords.mse]`).
    #[serde(flatten)]
    pub extra: toml::Table,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// A parameter's kind, from its placeholder's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    /// `{N}`: digits or X.
    Number,
    /// `{mana}`: mana symbols in braces.
    Mana,
    /// `{cost}`: mana symbols, or words up to the end of the ability.
    Cost,
    /// `{text}` (or any other name): words up to the end of the ability.
    Text,
}

impl Param {
    /// The kind of the placeholder `name` (`N`, `cost2`).
    pub fn of(name: &str) -> Param {
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
        match base.to_ascii_lowercase().as_str() {
            "n" | "number" | "x" => Param::Number,
            "mana" => Param::Mana,
            "cost" => Param::Cost,
            _ => Param::Text,
        }
    }

    /// What it wants, for messages: "a number".
    pub fn what(self) -> &'static str {
        match self {
            Param::Number => "a number",
            Param::Mana => "a mana cost",
            Param::Cost => "a cost",
            Param::Text => "some text",
        }
    }
}

/// A piece of a pattern.
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Text(String),
    /// The placeholder's name (`N`, `cost2`) and kind.
    Param(String, Param),
}

impl Keyword {
    /// The pattern, or the name when it has none.
    pub fn written(&self) -> &str {
        if self.pattern.trim().is_empty() { self.name.trim() } else { self.pattern.trim() }
    }

    fn tokens(&self) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut rest = self.written();
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            let name = &rest[open + 1..open + close];
            if !rest[..open].is_empty() {
                tokens.push(Token::Text(rest[..open].to_string()));
            }
            tokens.push(Token::Param(name.to_string(), Param::of(name)));
            rest = &rest[open + close + 1..];
        }
        if !rest.is_empty() {
            tokens.push(Token::Text(rest.to_string()));
        }
        tokens
    }

    /// The parameters, in order: placeholder name and kind.
    pub fn params(&self) -> Vec<(String, Param)> {
        self.tokens()
            .into_iter()
            .filter_map(|token| match token {
                Token::Param(name, kind) => Some((name, kind)),
                Token::Text(_) => None,
            })
            .collect()
    }

    /// The words it starts with, before any parameter: `Pack` of `Pack {N}`.
    pub fn head(&self) -> &str {
        let written = self.written();
        written[..written.find('{').unwrap_or(written.len())].trim()
    }

    /// `ability` as this keyword, the whole of it: the parameters' values
    /// by placeholder name; `None` if it isn't (or has other words after).
    pub fn matches(&self, ability: &str) -> Option<Vec<(String, String)>> {
        let tokens = self.tokens();
        let mut values = Vec::new();
        match_tokens(&tokens, ability.trim(), &mut values).then_some(values)
    }

    /// The reminder text for an ability matched with `values`, in
    /// parentheses, the card's name for `CARDNAME` and `~`.
    pub fn reminder_for(&self, values: &[(String, String)], card_name: &str) -> String {
        let mut out = String::new();
        let mut rest = self.reminder.trim();
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            out.push_str(&rest[..open]);
            let inner = &rest[open + 1..open + close];
            let (name, form) = inner.split_once(':').unwrap_or((inner, ""));
            match values.iter().find(|(key, _)| key == name) {
                Some((_, value)) => out.push_str(&match form {
                    "words" => number_words(value, false),
                    "a" => number_words(value, true),
                    _ => value.clone(),
                }),
                // Not a parameter: a mana symbol, kept.
                None => out.push_str(&rest[open..=open + close]),
            }
            rest = &rest[open + close + 1..];
        }
        out.push_str(rest);
        let text = out.replace("CARDNAME", card_name).replace('~', card_name);
        let text = text.trim();
        if text.starts_with('(') { text.to_string() } else { format!("({text})") }
    }
}

/// Whether `text` is all of `tokens`, each parameter's value pushed.
fn match_tokens(tokens: &[Token], text: &str, values: &mut Vec<(String, String)>) -> bool {
    let Some((first, rest)) = tokens.split_first() else {
        return text.trim().is_empty();
    };
    match first {
        Token::Text(literal) => {
            // Spaces at the pattern's edges are as loose as the text's.
            let want_t = literal.trim_start();
            let Some(after) = strip_prefix_ci(text.trim_start(), want_t.trim_end()) else {
                return false;
            };
            // A word ends where the literal does, unless a parameter follows.
            if rest.is_empty() && after.trim().chars().next().is_some() {
                return false;
            }
            if !rest.is_empty()
                && want_t.ends_with(|c: char| c.is_alphanumeric())
                && after.starts_with(|c: char| c.is_alphanumeric())
            {
                return false;
            }
            match_tokens(rest, after, values)
        }
        Token::Param(name, kind) => {
            let text = text.trim_start();
            for end in candidates(*kind, text) {
                let value = text[..end].trim();
                if value.is_empty() {
                    continue;
                }
                values.push((name.clone(), value.to_string()));
                if match_tokens(rest, &text[end..], values) {
                    return true;
                }
                values.pop();
            }
            false
        }
    }
}

/// `text` after `prefix`, compared without case.
fn strip_prefix_ci<'t>(text: &'t str, prefix: &str) -> Option<&'t str> {
    let mut rest = text;
    for want in prefix.chars() {
        let got = rest.chars().next()?;
        if !got.to_lowercase().eq(want.to_lowercase()) {
            return None;
        }
        rest = &rest[got.len_utf8()..];
    }
    Some(rest)
}

/// Where a parameter of `kind` at the start of `text` could end, longest
/// first.
fn candidates(kind: Param, text: &str) -> Vec<usize> {
    let symbols = || {
        let mut end = 0;
        let mut rest = text;
        while rest.starts_with('{')
            && let Some(close) = rest.find('}')
        {
            end += close + 1;
            rest = &rest[close + 1..];
        }
        end
    };
    match kind {
        Param::Number => {
            let end = text.find(|c: char| !(c.is_ascii_digit() || c == 'X' || c == 'x')).unwrap_or(text.len());
            vec![end]
        }
        Param::Mana => vec![symbols()],
        Param::Cost | Param::Text => {
            // Any end at a character boundary, longest first.
            let mut ends: Vec<usize> = text.char_indices().map(|(at, _)| at).skip(1).collect();
            ends.push(text.len());
            ends.reverse();
            if kind == Param::Cost && symbols() > 0 {
                ends.retain(|end| *end == symbols() || !text[..*end].starts_with('{'));
            }
            ends
        }
    }
}

/// `2` → "two"; `1` → "one" (or "a" with `a`); others as they are.
fn number_words(value: &str, a: bool) -> String {
    const WORDS: [&str; 21] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    match value.parse::<usize>() {
        Ok(1) if a => "a".into(),
        Ok(n) if n < WORDS.len() => WORDS[n].into(),
        _ => value.to_string(),
    }
}

/// A line's abilities when it is a keyword line (`Flying, Pack 2`): its
/// parts between commas, each with no sentence in it (no `.` or `:`);
/// `None` for a line of other text. Text in parentheses is left out.
fn keyword_abilities(line: &str) -> Option<Vec<&str>> {
    let bare = line.split('(').next().unwrap_or("").trim();
    if bare.is_empty() {
        return None;
    }
    let parts: Vec<&str> = bare.split(", ").map(str::trim).collect();
    parts.iter().all(|part| !part.is_empty() && !part.contains(['.', ':'])).then_some(parts)
}

/// `card` with the reminder text of the set's keywords after them, on
/// each face: a keyword line (`Pack 2`, `Flying, Pack 2`) of a keyword
/// whose `auto_reminder` is on and has reminder text gets it at the end
/// of the line, unless the line has text in parentheses already or the
/// card says `auto_reminder = false`. Borrowed when nothing changes.
pub fn with_reminders<'a>(card: &'a Card, keywords: &[Keyword]) -> std::borrow::Cow<'a, Card> {
    if card.auto_reminder == Some(false) || keywords.iter().all(|k| !k.auto_reminder || k.reminder.trim().is_empty()) {
        return std::borrow::Cow::Borrowed(card);
    }
    let expand = |rules: &Option<String>, name: &str| -> Option<String> {
        let text = rules.as_deref()?;
        let mut changed = false;
        let lines: Vec<String> = text
            .split('\n')
            .map(|line| {
                if line.contains('(') {
                    return line.to_string();
                }
                let Some(parts) = keyword_abilities(line) else { return line.to_string() };
                let mut out = line.trim_end().to_string();
                for part in parts {
                    let found = keywords
                        .iter()
                        .filter(|k| k.auto_reminder && !k.reminder.trim().is_empty())
                        .find_map(|k| Some((k, k.matches(part)?)));
                    if let Some((keyword, values)) = found {
                        out.push(' ');
                        out.push_str(&keyword.reminder_for(&values, name));
                        changed = true;
                    }
                }
                out
            })
            .collect();
        changed.then(|| lines.join("\n"))
    };
    let mut out = card.clone();
    let mut changed = false;
    if let Some(text) = expand(&card.rules_text, &card.name) {
        out.rules_text = Some(text);
        changed = true;
    }
    for face in &mut out.faces {
        if let Some(text) = expand(&face.rules_text, &face.name) {
            face.rules_text = Some(text);
            changed = true;
        }
    }
    if changed { std::borrow::Cow::Owned(out) } else { std::borrow::Cow::Borrowed(card) }
}

/// The `keyword-parameters` lint: a keyword line where a set keyword's
/// words start an ability that its pattern doesn't match (`Pack` with no
/// number, `Flood 1` for a keyword without parameters).
pub fn lint(card: &Card, keywords: &[Keyword]) -> Vec<Lint> {
    let mut lints = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let rules = crate::rules_markup::plain(face.rules_text.as_deref().unwrap_or(""));
        for line in rules.split('\n') {
            let Some(parts) = keyword_abilities(line) else { continue };
            for part in parts {
                for keyword in keywords {
                    let head = keyword.head();
                    let starts = !head.is_empty()
                        && strip_prefix_ci(part, head).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric));
                    if !starts || keyword.matches(part).is_some() {
                        continue;
                    }
                    let params = keyword.params();
                    let wants = if params.is_empty() {
                        "no parameters".to_string()
                    } else {
                        params.iter().map(|(_, kind)| kind.what()).collect::<Vec<_>>().join(" and ")
                    };
                    let face_name = if ix == 0 { String::new() } else { format!("{}: ", face.name.trim()) };
                    lints.push(Lint {
                        id: "keyword-parameters",
                        severity: Severity::Warn,
                        message: format!(
                            "{face_name}“{part}”: the set's keyword {} is written “{}” ({wants}).",
                            keyword.name.trim(),
                            keyword.written()
                        ),
                        fix: None,
                    });
                }
            }
        }
    }
    lints
}

/// `set.toml`'s text with keyword `index` of its `[[keywords]]` set to
/// `keyword` (an index past the end adds it; `None` removes it), the rest
/// of the file, comments included, as it was.
pub fn edit_set_toml(text: &str, index: usize, keyword: Option<&Keyword>) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    let table = match keyword {
        Some(keyword) => {
            let text = toml::to_string(keyword).map_err(|err| err.to_string())?;
            let doc: toml_edit::DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
            Some(doc.as_table().clone())
        }
        None => None,
    };
    let item = doc.entry("keywords").or_insert(toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new()));
    let Some(array) = item.as_array_of_tables_mut() else {
        return Err("set.toml's keywords aren't [[keywords]] tables".into());
    };
    match table {
        Some(table) if index < array.len() => {
            if let Some(slot) = array.get_mut(index) {
                *slot = table;
            }
        }
        Some(table) => {
            array.push(table);
        }
        None if index < array.len() => {
            array.remove(index);
        }
        None => {}
    }
    if array.is_empty() {
        doc.remove("keywords");
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyword(name: &str, pattern: &str, reminder: &str) -> Keyword {
        Keyword {
            name: name.into(),
            pattern: pattern.into(),
            reminder: reminder.into(),
            auto_reminder: true,
            ..Default::default()
        }
    }

    #[test]
    fn matches_patterns_with_parameters() {
        let pack = keyword("Pack", "Pack {N}", "");
        assert_eq!(pack.matches("Pack 2"), Some(vec![("N".into(), "2".into())]));
        assert_eq!(pack.matches("pack X"), Some(vec![("N".into(), "X".into())]));
        assert_eq!(pack.matches("Pack"), None);
        assert_eq!(pack.matches("Pack two"), None);
        assert_eq!(pack.matches("Packed 2"), None);
        let marque = keyword("Letter of Marque", "Letter of Marque {cost}", "");
        assert_eq!(marque.matches("Letter of Marque {R}"), Some(vec![("cost".into(), "{R}".into())]));
        assert_eq!(
            marque.matches("Letter of Marque Discard a card"),
            Some(vec![("cost".into(), "Discard a card".into())])
        );
        let dormant = keyword("Dormant", "Dormant {N}—{mana}", "");
        assert_eq!(
            dormant.matches("Dormant 3—{2}{G}"),
            Some(vec![("N".into(), "3".into()), ("mana".into(), "{2}{G}".into())])
        );
        let flood = keyword("Flood", "", "");
        assert_eq!(flood.matches("Flood"), Some(vec![]));
        assert_eq!(flood.matches("Flood 1"), None);
        assert_eq!(dormant.head(), "Dormant");
        assert_eq!(flood.head(), "Flood");
    }

    #[test]
    fn fills_in_reminder_text() {
        let pack = keyword("Pack", "Pack {N}", "Search your library for {N:words} cards named CARDNAME. {N:a} card");
        let values = pack.matches("Pack 2").unwrap();
        assert_eq!(pack.reminder_for(&values, "Wolf"), "(Search your library for two cards named Wolf. two card)");
        let values = pack.matches("Pack 1").unwrap();
        assert!(pack.reminder_for(&values, "Wolf").ends_with("a card)"));
        let pay = keyword("Ward", "Ward {cost}", "Counter it unless that player pays {cost}. {T}");
        let values = pay.matches("Ward {2}").unwrap();
        assert_eq!(pay.reminder_for(&values, "x"), "(Counter it unless that player pays {2}. {T})");
    }

    #[test]
    fn cards_get_reminders_after_keyword_lines() {
        let keywords = vec![
            keyword("Pack", "Pack {N}", "Find {N:words} more."),
            keyword("Quiet", "", ""),
            Keyword { auto_reminder: false, ..keyword("Hush", "", "Shh.") },
        ];
        let mut card = Card::named("Wolf");
        card.rules_text = Some("Flying, Pack 2\nWhen this enters, Pack 2.\nHush\nPack 3 (Find three.)".into());
        let drawn = with_reminders(&card, &keywords);
        assert_eq!(
            drawn.rules_text.as_deref(),
            Some("Flying, Pack 2 (Find two more.)\nWhen this enters, Pack 2.\nHush\nPack 3 (Find three.)")
        );
        card.auto_reminder = Some(false);
        assert!(matches!(with_reminders(&card, &keywords), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn lints_keywords_written_wrong() {
        let keywords = vec![keyword("Pack", "Pack {N}", ""), keyword("Flood", "", "")];
        let mut card = Card::named("Wolf");
        card.rules_text = Some("Pack\nFlood 1\nPack 2, Flood\n{2}: Flood 1.".into());
        let lints = lint(&card, &keywords);
        assert_eq!(lints.len(), 2, "{lints:?}");
        assert!(lints[0].message.contains("“Pack {N}” (a number)"), "{}", lints[0].message);
        assert!(lints[1].message.contains("(no parameters)"), "{}", lints[1].message);
    }

    #[test]
    fn edits_keywords_in_set_toml() {
        let text = "# My set\nname = \"S\" # the name\n";
        let pack = keyword("Pack", "Pack {N}", "Find {N}.");
        let added = edit_set_toml(text, 0, Some(&pack)).unwrap();
        assert!(added.starts_with("# My set\nname = \"S\" # the name\n"), "{added}");
        let set = crate::SetMeta::from_toml(&added).unwrap();
        assert_eq!(set.keywords, [pack.clone()]);
        let flood = keyword("Flood", "", "");
        let two = edit_set_toml(&added, 5, Some(&flood)).unwrap();
        let renamed = edit_set_toml(&two, 0, Some(&Keyword { name: "Herd".into(), ..pack })).unwrap();
        let set = crate::SetMeta::from_toml(&renamed).unwrap();
        assert_eq!(set.keywords.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["Herd", "Flood"]);
        let gone = edit_set_toml(&edit_set_toml(&renamed, 0, None).unwrap(), 0, None).unwrap();
        assert!(!gone.contains("keywords"), "{gone}");
    }

    #[test]
    fn reads_and_writes_set_toml() {
        let text = "name = \"S\"\n\n[[keywords]]\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N}.\"\n\n[[keywords]]\nname = \"Flood\"\nauto_reminder = false\n";
        let set = crate::SetMeta::from_toml(text).unwrap();
        assert_eq!(set.keywords.len(), 2);
        assert!(set.keywords[0].auto_reminder && !set.keywords[1].auto_reminder);
        let again = crate::SetMeta::from_toml(&set.to_toml()).unwrap();
        assert_eq!(again.keywords, set.keywords);
        assert!(!set.to_toml().contains("auto_reminder = true"));
    }
}
