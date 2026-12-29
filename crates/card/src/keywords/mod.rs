//! A set's own keywords (one file each in `keywords/`, [`files`]): how each is
//! written on a card (its `pattern`, with parameters: `Pack {N}`), its
//! reminder text (`… search your library for {N} …`) and a note on how it
//! works. Cards get the reminder text drawn after the keyword by
//! themselves ([`with_reminders`]); the `keyword-parameters` lint
//! catches a keyword written without the parameters its pattern wants
//! ([`lint`]); [`template`] fills in the reminder text and [`preview`]
//! makes what a keyword's Preview shows. Documented in `docs/keywords.md`.

use serde::{Deserialize, Serialize};

use crate::Card;
use crate::lint::{Lint, Severity};

pub mod actions;
pub mod files;
mod once;
pub mod preview;
pub mod rename;
pub mod template;

pub use template::Subject;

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
    /// How it works, for designers and the agent; not on cards, and not
    /// shown by the app (the agent's prompt has it).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rules: String,
    /// Whether cards get the reminder text drawn after the keyword by
    /// themselves. Default true; a card can say no for itself
    /// (`auto_reminder = false`).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub auto_reminder: bool,
    /// Rules text for the Preview's example card (`Flying\nPack 2`); left
    /// out, the Preview makes its own from the pattern.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub example: String,
    /// The keyword in other languages, by language code: `[lang.sv]` with
    /// its `name`, `pattern` and `reminder` there ([`KeywordTranslation`],
    /// `docs/languages.md`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lang: std::collections::BTreeMap<String, KeywordTranslation>,
    /// Fields this version doesn't know (an import's `[mse]` table); an
    /// older file's `example_card` is dropped on reading
    /// ([`files::DROPPED`]).
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// A keyword in another language: `[lang.sv]` in its file. Left out, a
/// field is the English one's (a pattern from `name`: the English
/// pattern with its words before the parameters replaced).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeywordTranslation {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reminder: String,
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

    /// The words it starts with, before any parameter: `Pack` of `Pack {N}`
    /// (`Investigate` of the action `Investigate.`).
    pub fn head(&self) -> &str {
        let written = self.written();
        written[..written.find('{').unwrap_or(written.len())].trim().trim_end_matches('.').trim_end()
    }

    /// `ability` as this keyword, the whole of it: the parameters' values
    /// by placeholder name; `None` if it isn't (or has other words after).
    pub fn matches(&self, ability: &str) -> Option<Vec<(String, String)>> {
        let tokens = self.tokens();
        let mut values = Vec::new();
        match_tokens(&tokens, ability.trim(), &mut values).then_some(values)
    }

    /// The reminder text for an ability matched with `values`, in
    /// parentheses, filled in for `subject` ([`template`]).
    pub fn reminder_for(&self, values: &[(String, String)], subject: Subject) -> String {
        self.reminder_in(values, subject, None)
    }

    /// [`Keyword::reminder_for`] with another language's `words` for
    /// numbers and `{this:…}` ([`template::fill_in`]).
    pub fn reminder_in(
        &self,
        values: &[(String, String)],
        subject: Subject,
        words: Option<&crate::lang::dictionary::ReminderWords>,
    ) -> String {
        let text = template::fill_in(&self.reminder, values, subject, words);
        if text.starts_with('(') { text } else { format!("({text})") }
    }

    /// The keyword in language `code` (its `[lang.<code>]`), if it has
    /// one: its name, pattern and reminder there, each left out the
    /// English one's (a pattern from the name: `Shield {N}` with the name
    /// "Sköld" is `Sköld {N}`).
    pub fn localized(&self, code: &str) -> Option<Keyword> {
        let own = self.lang.iter().find(|(key, _)| key.eq_ignore_ascii_case(code)).map(|(_, own)| own)?;
        let name = if own.name.trim().is_empty() { self.name.clone() } else { own.name.trim().to_string() };
        let pattern = if !own.pattern.trim().is_empty() {
            own.pattern.trim().to_string()
        } else if own.name.trim().is_empty() || self.pattern.trim().is_empty() {
            self.pattern.clone()
        } else {
            let written = self.written();
            let head = self.head();
            format!("{name}{}", &written[head.len().min(written.len())..])
        };
        let reminder = if own.reminder.trim().is_empty() { self.reminder.clone() } else { own.reminder.clone() };
        Some(Keyword { name, pattern, reminder, lang: Default::default(), ..self.clone() })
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

/// A line's abilities when it is a keyword line (`Flying, Pack 2`): its
/// parts between commas, each with no sentence in it (no `.` or `:`);
/// `None` for a line of other text. Text in parentheses is left out.
pub(crate) fn keyword_abilities(line: &str) -> Option<Vec<&str>> {
    let bare = line.split('(').next().unwrap_or("").trim();
    if bare.is_empty() {
        return None;
    }
    let parts: Vec<&str> = bare.split(", ").map(str::trim).collect();
    parts.iter().all(|part| !part.is_empty() && !part.contains(['.', ':'])).then_some(parts)
}

/// `card` with the reminder text of the set's keywords after them, on
/// each face, once per keyword ([`once`]): a keyword line (`Pack 2`, `Flying, Pack 2`) of a keyword
/// whose `auto_reminder` is on and has reminder text gets it at the end
/// of the line, unless the line has that reminder text already (in any
/// parentheses), its parentheses are the card's own reminder text for
/// the line's set keywords (every ability on it is one), or the card says
/// `auto_reminder = false`. Borrowed when nothing changes.
pub fn with_reminders<'a>(card: &'a Card, keywords: &[Keyword]) -> std::borrow::Cow<'a, Card> {
    if card.auto_reminder == Some(false) || keywords.iter().all(|k| !k.auto_reminder || k.reminder.trim().is_empty()) {
        return std::borrow::Cow::Borrowed(card);
    }
    let mut out = card.clone();
    let mut changed = false;
    let front = Subject { name: &card.name, type_line: card.type_line.as_deref().unwrap_or("") };
    if let Some(text) = card.rules_text.as_deref().and_then(|text| expand_reminders(text, keywords, front, None)) {
        out.rules_text = Some(text);
        changed = true;
    }
    for face in &mut out.faces {
        let subject = Subject {
            name: &face.name,
            type_line: face.type_line.as_deref().unwrap_or(card.type_line.as_deref().unwrap_or("")),
        };
        if let Some(text) = face.rules_text.as_deref().and_then(|text| expand_reminders(text, keywords, subject, None))
        {
            face.rules_text = Some(text);
            changed = true;
        }
    }
    if changed { std::borrow::Cow::Owned(out) } else { std::borrow::Cow::Borrowed(card) }
}

/// `text` (rules text) with the reminder text of `keywords` after them,
/// by the rules of [`with_reminders`], filled in for `subject` (in another
/// language's `words`, [`template::fill_in`]); `None` when nothing changes.
pub(crate) fn expand_reminders(
    text: &str,
    keywords: &[Keyword],
    subject: Subject,
    words: Option<&crate::lang::dictionary::ReminderWords>,
) -> Option<String> {
    expand_tracking(text, keywords, subject, words, &mut |_| {})
}

/// Report only the reminders actually inserted (not suppressed repetitions
/// or text already supplied by the card).
pub(crate) fn expand_tracking(
    text: &str,
    keywords: &[Keyword],
    subject: Subject,
    words: Option<&crate::lang::dictionary::ReminderWords>,
    inserted: &mut dyn FnMut(&Keyword),
) -> Option<String> {
    let keywords: Vec<&Keyword> =
        keywords.iter().filter(|k| k.auto_reminder && !k.reminder.trim().is_empty()).collect();
    let actions = actions::Actions::new(keywords.iter().copied());
    let mut once = once::Once::new(text, &keywords, &actions);
    let mut changed = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let line = ability_reminders(line, &keywords, subject, words, &mut once, &mut changed, inserted);
            match actions::with_actions(&line, &actions, subject, words, &mut once, inserted) {
                Some(out) => {
                    changed = true;
                    out
                }
                None => line,
            }
        })
        .collect();
    changed.then(|| lines.join("\n"))
}

/// A keyword line (`Flying, Pack 2`) with its set keywords' reminder text
/// at its end, by the rules of [`with_reminders`], each keyword's only if
/// the face hasn't had it ([`once::Once`]); other lines as they are.
fn ability_reminders(
    line: &str,
    keywords: &[&Keyword],
    subject: Subject,
    words: Option<&crate::lang::dictionary::ReminderWords>,
    once: &mut once::Once,
    changed: &mut bool,
    inserted: &mut dyn FnMut(&Keyword),
) -> String {
    let Some(parts) = keyword_abilities(line) else { return line.to_string() };
    let found: Vec<_> = parts
        .iter()
        .map(|part| {
            // `keywords` are those with a reminder to give already.
            keywords.iter().find_map(|k| Some((*k, k.matches(part)?)))
        })
        .collect();
    let written = line.find('(').map(|open| loose(&crate::rules_markup::plain(&line[open..])));
    // Every ability a set keyword: the parentheses are the
    // card's own reminder text for them.
    if written.is_some() && found.iter().all(Option::is_some) {
        found.iter().flatten().for_each(|(keyword, _)| once.give(keyword));
        return line.to_string();
    }
    let mut out = line.trim_end().to_string();
    for (keyword, values) in found.into_iter().flatten() {
        if once.given(keyword) {
            continue;
        }
        once.give(keyword);
        let reminder = keyword.reminder_in(&once.values(keyword, &values), subject, words);
        let inner = loose(reminder.trim_start_matches('(').trim_end_matches(')'));
        if written.as_ref().is_some_and(|written| written.contains(&inner)) {
            continue;
        }
        out.push(' ');
        inserted(keyword);
        out.push_str(&reminder);
        *changed = true;
    }
    out
}

/// `text` in lower case with runs of spaces as one, to find a reminder
/// already on a line.
fn loose(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The `keyword-parameters` lint: a keyword line where a set keyword's
/// words start an ability that its pattern doesn't match (`Pack` with no
/// number, `Flood 1` for a keyword without parameters).
pub fn lint(card: &Card, keywords: &[Keyword]) -> Vec<Lint> {
    let mut lints = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let rules = crate::rules_markup::plain(face.rules_text.as_deref().unwrap_or(""));
        let face_name = if ix == 0 { String::new() } else { format!("{}: ", face.name.trim()) };
        let mut wrong = |part: &str, keyword: &Keyword| {
            let params = keyword.params();
            let wants = if params.is_empty() {
                "no parameters".to_string()
            } else {
                params.iter().map(|(_, kind)| kind.what()).collect::<Vec<_>>().join(" and ")
            };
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
        };
        for line in rules.split('\n') {
            let starts = |text: &str, keyword: &Keyword| {
                let head = keyword.head();
                !head.is_empty()
                    && strip_prefix_ci(text, head).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            };
            let Some(parts) = keyword_abilities(line) else {
                // A sentence starting with an action's words that isn't it.
                let found = actions::actions_in(line, keywords);
                for (at, clause) in actions::word_starts(line) {
                    if !clause || found.iter().any(|found| found.start == at) {
                        continue;
                    }
                    let sentence = line[at..].split(['.', '(']).next().unwrap_or("").trim();
                    for keyword in keywords.iter().filter(|k| k.is_action() && starts(sentence, k)) {
                        wrong(sentence, keyword);
                    }
                }
                continue;
            };
            for part in parts {
                for keyword in keywords {
                    let matched = keyword.matches(part).is_some()
                        || (keyword.is_action() && keyword.action_body().matches(part).is_some());
                    if starts(part, keyword) && !matched {
                        wrong(part, keyword);
                    }
                }
            }
        }
    }
    lints
}

#[cfg(test)]
mod tests;
