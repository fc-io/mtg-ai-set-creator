//! Reminder text templates: a keyword's `reminder` with its pattern's
//! parameters filled in from the card (`docs/keywords.md`, "Reminder
//! text"). A placeholder is `{name}` or `{name:form}`:
//!
//! - `{N}` the value as written; `{text:lower}` in lower case;
//! - numbers: `{N:words}` "two" (`{N:Words}` "Two"), `{N:a}` the same with
//!   "a" for one (`{N:A}`), `{N:multiple}` nothing for one, `{N:ordinal}`
//!   "second" (`{N:Ordinal}`); a value that isn't a number (X) is written
//!   as it is;
//! - plurals: `{N:s}` is "s" unless the number is one, `{N:card|cards}`
//!   the first word for one and the second otherwise;
//! - costs: `{cost:+pay }` is "pay {2}{G}" for a mana cost and the cost
//!   in lower case for one in words ("discard a card", two costs joined
//!   with "and");
//! - `{text:a}` (not a number) the value after "a" or "an".
//!
//! Placeholders that aren't parameters: `{this:creature}` is "this
//! creature" on a creature, the card's own type on another permanent
//! ("this land") and "that creature" on a card that gives the keyword to
//! another (an Aura, Equipment, an instant); `{this:creature|that}` is
//! "that creature" on every card that isn't a creature (MSE's
//! `this_or_that`); `{this:type}` is the card's own type ("this
//! artifact"); `{This:…}` capitalized. Anything else in
//! braces (`{T}`, `{2}`) is a symbol and stays. A parameter's value after
//! the word "a" turns it into "an" before a vowel ("an Elf"), as MSE does.
//! `CARDNAME` and `~` are the card's name.
//!
//! In another language ([`fill_in`] with the dictionary's
//! [`ReminderWords`]), numbers and ordinals in words are that language's,
//! `{this:…}` writes its words for the English phrase, a cost's parts are
//! joined with its `and`, and no "a" becomes "an" (`{text:a}` is the
//! value alone: the reminder writes its own article).

use super::Param;
use crate::lang::dictionary::ReminderWords;

/// The card a reminder is filled in for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Subject<'a> {
    pub name: &'a str,
    pub type_line: &'a str,
}

/// `reminder` with `values` (the parameters' values by placeholder name)
/// filled in for `subject`, without parentheses.
pub fn fill(reminder: &str, values: &[(String, String)], subject: Subject) -> String {
    fill_in(reminder, values, subject, None)
}

/// [`fill`] in the language of `words` (English when `None`).
pub fn fill_in(reminder: &str, values: &[(String, String)], subject: Subject, words: Option<&ReminderWords>) -> String {
    let mut out = String::new();
    let mut rest = reminder.trim();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        out.push_str(&rest[..open]);
        let inner = &rest[open + 1..open + close];
        let (name, form) = inner.split_once(':').unwrap_or((inner, ""));
        match values.iter().find(|(key, _)| key == name) {
            Some((_, value)) => {
                let kind = Param::of(name);
                let text = form_of(kind, value, form, words);
                if words.is_none() && kind != Param::Number && value.trim().parse::<u64>().is_err() {
                    fix_article(&mut out, &text);
                }
                out.push_str(&text);
            }
            None if name == "this" || name == "This" => {
                let upper = name == "This";
                let english = this_or_that(subject.type_line, if form.is_empty() { "type" } else { form }, false);
                let text = match words.and_then(|words| words.this_phrase(&english)) {
                    Some(own) => own.to_string(),
                    None => english,
                };
                out.push_str(&if upper { capitalise(&text) } else { text });
            }
            // Not a parameter: a mana symbol, kept.
            None => out.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    let text = out.replace("CARDNAME", subject.name).replace('~', subject.name);
    let mut text = text.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    for (from, to) in [(" ,", ","), (" .", ".")] {
        text = text.replace(from, to);
    }
    text.trim().to_string()
}

/// A parameter's `value` written in `form`.
fn form_of(kind: Param, value: &str, form: &str, words: Option<&ReminderWords>) -> String {
    let number = value.trim().parse::<u64>().ok();
    let one = number == Some(1);
    if let Some((singular, plural)) = form.split_once('|') {
        return if one { singular } else { plural }.to_string();
    }
    if let Some(prefix) = form.strip_prefix('+') {
        let and = words.map(|w| w.and.trim()).filter(|and| !and.is_empty()).unwrap_or("and");
        return cost_with(value, prefix, and);
    }
    match form {
        "s" => if one { "" } else { "s" }.into(),
        "lower" => value.to_lowercase(),
        "a" | "A" if number.is_none() && kind != Param::Number && words.is_some() => value.to_string(),
        "a" | "A" if number.is_none() && kind != Param::Number => {
            let article = article_for(value);
            let article = if form == "A" { capitalise(article) } else { article.to_string() };
            format!("{article} {value}")
        }
        "words" | "Words" | "a" | "A" | "multiple" | "ordinal" | "Ordinal" => {
            let Some(n) = number else { return value.to_string() };
            let text = match (form, words) {
                ("multiple", _) if n == 1 => String::new(),
                ("ordinal" | "Ordinal", Some(words)) => words.ordinal(n).map_or_else(|| n.to_string(), str::to_string),
                (_, Some(words)) => words.number(n).map_or_else(|| n.to_string(), str::to_string),
                ("a" | "A", None) if n == 1 => "a".to_string(),
                ("ordinal" | "Ordinal", None) => ordinal(n),
                _ => english_number(n),
            };
            if form.starts_with(char::is_uppercase) { capitalise(&text) } else { text }
        }
        _ => value.to_string(),
    }
}

/// MSE's `for_mana_costs`: a mana cost after `prefix` ("pay {2}{G}"); a
/// cost in words with its first letter in lower case, its parts joined
/// with "and" ("discard a card and pay 2 life").
fn cost_with(value: &str, prefix: &str, and: &str) -> String {
    let value = value.trim();
    if is_mana_cost(value) {
        return format!("{prefix}{value}");
    }
    let parts: Vec<String> = value.split(", ").map(lower_first).collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} {and} {last}", init.join(", ")),
    }
}

/// Whether `text` is mana symbols only (`{2}{G}`).
pub fn is_mana_cost(text: &str) -> bool {
    let mut rest = text.trim();
    if rest.is_empty() {
        return false;
    }
    while let Some(after) = rest.strip_prefix('{') {
        let Some(close) = after.find('}') else { return false };
        rest = &after[close + 1..];
    }
    rest.is_empty()
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "a" or "an" before `word`.
fn article_for(word: &str) -> &'static str {
    let lower = word.trim().to_lowercase();
    let vowel = lower.starts_with(['a', 'e', 'i', 'o', 'u']);
    let sounds_like_y = ["one", "uni", "use", "usu", "eu"].iter().any(|start| lower.starts_with(start));
    if vowel && !sounds_like_y { "an" } else { "a" }
}

/// Turns a trailing "a " in `out` into "an " when `next` wants it.
fn fix_article(out: &mut String, next: &str) {
    if article_for(next) != "an" {
        return;
    }
    let before = out.len().checked_sub(2).and_then(|at| out.get(..at));
    let word_start = before.is_some_and(|before| before.is_empty() || before.ends_with([' ', '(', '"', '“']));
    if word_start && (out.ends_with("a ") || out.ends_with("A ")) {
        out.insert(out.len() - 1, 'n');
    }
}

const ONES: [&str; 20] = [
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
];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

/// `2` → "two", `21` → "twenty-one"; 100 and up as digits.
pub fn english_number(n: u64) -> String {
    match n {
        0..20 => ONES[n as usize].into(),
        20..100 if n.is_multiple_of(10) => TENS[(n / 10) as usize].into(),
        20..100 => format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize]),
        _ => n.to_string(),
    }
}

/// `2` → "second", `21` → "twenty-first".
pub fn ordinal(n: u64) -> String {
    let word = english_number(n);
    if n >= 100 {
        let suffix = match (n % 10, n % 100) {
            (_, 11..=13) => "th",
            (1, _) => "st",
            (2, _) => "nd",
            (3, _) => "rd",
            _ => "th",
        };
        return format!("{n}{suffix}");
    }
    let (head, last) = match word.rsplit_once('-') {
        Some((head, last)) => (format!("{head}-"), last.to_string()),
        None => (String::new(), word.clone()),
    };
    let last = match last.as_str() {
        "one" => "first".to_string(),
        "two" => "second".into(),
        "three" => "third".into(),
        "five" => "fifth".into(),
        "eight" => "eighth".into(),
        "nine" => "ninth".into(),
        "twelve" => "twelfth".into(),
        word if word.ends_with('y') => format!("{}ieth", &word[..word.len() - 1]),
        word => format!("{word}th"),
    };
    format!("{head}{last}")
}

/// `{this:kind}`: the card with the keyword, or the creature it gives
/// the keyword to. `kind` "creature" is "this creature" on a creature,
/// the card's own type on another permanent ("this land"), and "that
/// creature" on an Aura or Equipment and on an instant or sorcery;
/// "creature|that" is MSE's `this_or_that("creature")`, "that creature"
/// on every card that isn't a creature. `kind` "type" is the card's own
/// type; any other kind is as MSE's `this_or_that` writes it.
fn this_or_that(type_line: &str, kind: &str, upper: bool) -> String {
    let (types, subtypes) = type_line.split_once(['—', '-']).unwrap_or((type_line, ""));
    let types = types.to_lowercase();
    let has = |word: &str| types.split_whitespace().any(|w| w == word);
    let creaturish = has("creature") || type_line.to_lowercase().split_whitespace().any(|w| w == "vehicle");
    let spell = has("instant") || has("sorcery");
    let main = ["creature", "planeswalker", "battle", "land", "artifact", "enchantment"]
        .into_iter()
        .find(|word| has(word))
        .unwrap_or_else(|| {
            if spell {
                "spell"
            } else {
                types.split_whitespace().rev().find(|word| !crate::lint::reserved_type(word)).unwrap_or("permanent")
            }
        });
    let kind = kind.trim().to_lowercase();
    let (wanted, that) = if kind == "creature" {
        let grants =
            subtypes.split_whitespace().any(|w| w.eq_ignore_ascii_case("aura") || w.eq_ignore_ascii_case("equipment"));
        if creaturish || types.trim().is_empty() {
            ("creature".to_string(), false)
        } else if grants || spell {
            ("creature".to_string(), true)
        } else {
            (main.to_string(), false)
        }
    } else {
        let kind = kind.strip_suffix("|that").unwrap_or(&kind).to_string();
        let wanted = match kind.as_str() {
            "type" => main.to_string(),
            "card" => kind.clone(),
            _ if creaturish => "creature".into(),
            _ => kind.clone(),
        };
        let that = (kind == "creature" && !creaturish) || (spell && !matches!(wanted.as_str(), "spell" | "card"));
        let wanted = match wanted.as_str() {
            "" => "permanent".to_string(),
            "artifact" if !that && !has("artifact") => "permanent".into(),
            "land" if !that && !has("land") => "permanent".into(),
            _ => wanted,
        };
        (wanted, that)
    };
    let this = match (that, upper) {
        (true, true) => "That",
        (true, false) => "that",
        (false, true) => "This",
        (false, false) => "this",
    };
    format!("{this} {wanted}")
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
