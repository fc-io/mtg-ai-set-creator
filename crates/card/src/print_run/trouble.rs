//! Why a print run or booster file can't be read, for a person: the line,
//! what is written there and what should be ([`trouble`]). The parser's own
//! words ([`super::Problem`], TOML's) name keys and grammar; here the line
//! itself is looked at.

use std::ops::Range;

use toml_edit::{Document, Item, Value};

use super::boosters::Slot;
use super::{CopyLine, Run};

/// What is wrong with a file, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    /// From 1; none when it is no line's.
    pub line: Option<usize>,
    /// As it goes on after "line 12: ".
    pub what: String,
}

impl Trouble {
    /// "line 12: `sheets` should be a number, but it says "ten"".
    pub fn says(&self) -> String {
        match self.line {
            Some(line) => format!("line {line}: {}", self.what),
            None => self.what.clone(),
        }
    }
}

/// The line, from 1, that `at` is on.
fn line_at(text: &str, at: usize) -> usize {
    text.as_bytes()[..at.min(text.len())].iter().filter(|b| **b == b'\n').count() + 1
}

/// The first thing that keeps the print run or booster file `text` from
/// being read; none when nothing does.
pub fn trouble(text: &str) -> Option<Trouble> {
    if let Some(found) = syntax(text) {
        return Some(found);
    }
    let (_, problems) = Run::parse(text).ok()?;
    let problem = problems.into_iter().next()?;
    let doc = Document::parse(text).ok()?;
    let key = problem.key.rsplit('.').next().unwrap_or(&problem.key);
    let key = key.split('[').next().unwrap_or(key);
    let (span, value) = find(&doc, &problem.key);
    let line = span.map(|span| line_at(text, span.start));
    let reason = &problem.reason;
    let says = value.map(|value| format!(", but it says {}", shown(&value))).unwrap_or_default();
    let what = if reason.starts_with("unknown") {
        format!("“{key}” isn't a setting the app knows")
    } else if let Some(expected) = reason.strip_prefix("expected ") {
        format!("“{key}” should be {expected}{says}")
    } else {
        format!("“{key}”: {reason}")
    };
    Some(Trouble { line, what })
}

/// A value as it is written, cut when it is long.
fn shown(text: &str) -> String {
    const MOST: usize = 40;
    let text = text.trim();
    match text.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// Where the value the parser names (`sheet.sheets`,
/// `generated.group[2].cards[5]`) is, and how it is written. In a list, the
/// entry that doesn't read.
fn find(doc: &Document<&str>, key: &str) -> (Option<Range<usize>>, Option<String>) {
    let mut item: &Item = doc.as_item();
    let mut span = None;
    for part in key.split('.') {
        let (name, nth) = match part.split_once('[') {
            Some((name, nth)) => (name, nth.trim_end_matches(']').parse::<usize>().ok()),
            None => (part, None),
        };
        let Some(next) = item.as_table_like().and_then(|table| table.get(name)) else { break };
        // A setting on its line: where its name is.
        let at = item.as_table_like().and_then(|table| table.get_key_value(name)).and_then(|(key, _)| key.span());
        span = at.or_else(|| next.span()).or(span);
        item = next;
        if let Some(nth) = nth.and_then(|n| n.checked_sub(1)) {
            match item {
                Item::ArrayOfTables(tables) => {
                    let Some(table) = tables.get(nth) else { break };
                    span = table.span().or(span);
                    // The rest of the way is in this table.
                    let rest = key.split_once("].").map_or("", |(_, rest)| rest);
                    return in_table(table, rest, span);
                }
                Item::Value(Value::Array(array)) => {
                    let value = array.get(nth);
                    return (value.and_then(Value::span).or(span), value.map(written));
                }
                _ => {}
            }
        }
    }
    of_item(item, key, span)
}

fn in_table(
    table: &toml_edit::Table,
    rest: &str,
    span: Option<Range<usize>>,
) -> (Option<Range<usize>>, Option<String>) {
    let name = rest.split('[').next().unwrap_or(rest);
    let nth = rest.split_once('[').and_then(|(_, n)| n.trim_end_matches(']').parse::<usize>().ok());
    let Some(array) = table.get(name).and_then(Item::as_array) else { return (span, None) };
    let value = nth.and_then(|n| array.get(n.checked_sub(1)?)).or_else(|| array.iter().find(|v| v.as_str().is_none()));
    (value.and_then(Value::span).or(span), value.map(written))
}

fn of_item(item: &Item, key: &str, span: Option<Range<usize>>) -> (Option<Range<usize>>, Option<String>) {
    let Some(value) = item.as_value() else { return (span, None) };
    let Some(array) = value.as_array() else { return (value.span().or(span), Some(written(value))) };
    let bad = |value: &&Value| match value.as_str() {
        None => true,
        Some(text) if key.ends_with("slots") => Slot::parse_spec(text).is_err(),
        Some(text) if key.ends_with("cards") => CopyLine::parse(text).is_err(),
        Some(_) => false,
    };
    match array.iter().find(bad) {
        Some(value) => (value.span().or(span), Some(written(value))),
        None => (span, None),
    }
}

fn written(value: &Value) -> String {
    value.to_string().trim().to_owned()
}

/// What stops `text` from being TOML at all, said of its line: any of the
/// set's files.
pub fn syntax(text: &str) -> Option<Trouble> {
    let err = Document::parse(text).err()?;
    let at = err.span().map_or(0, |span| span.start);
    let line = line_at(text, at);
    // An error found at a line's end or the next line's start is of the
    // line written, not of an empty one after it.
    let lines: Vec<&str> = text.lines().collect();
    let line = (1..=line.min(lines.len().max(1)))
        .rev()
        .find(|n| lines.get(n - 1).is_some_and(|text| !text.trim().is_empty()))
        .unwrap_or(line);
    let written = lines.get(line - 1).map_or("", |text| text.trim());
    let message = err.message().to_lowercase();
    let quoted = format!("“{}”", shown(written));
    let (name, value) = written.split_once('=').unwrap_or((written, ""));
    let name = name.trim();
    let what = if message.contains("duplicate") {
        match written.starts_with('[') {
            true => format!("{quoted} is there twice"),
            false => format!("“{name}” is set twice"),
        }
    } else if written.starts_with('[') && written.matches('[').count() != written.matches(']').count() {
        format!("{quoted} has no closing “]”")
    } else if !written.starts_with('[') && !written.contains('=') && !written.contains('"') {
        format!("{quoted} isn't a setting: one is written as “name = value”")
    } else if written.contains('=') && value.trim().is_empty() {
        format!("“{name}” has no value after its “=”")
    } else if written.matches('"').count() % 2 == 1 {
        format!("{quoted} has no closing quotation mark")
    } else if value.trim().starts_with('[') && !value.contains(']') {
        format!("the list “{name}” isn't closed with “]”, or a comma is missing in it")
    } else if written.contains('=') && !value.trim().starts_with(['"', '\'', '[', '{']) {
        format!("“{name}” says {}, which needs quotation marks around it if it is text", shown(value))
    } else {
        format!("{quoted} isn't written as the app expects")
    };
    Some(Trouble { line: Some(line), what })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(text: &str) -> String {
        trouble(text).expect("trouble").says()
    }

    #[test]
    fn a_value_that_is_not_what_it_should_be_says_both_and_its_line() {
        let run = "kind = \"print-run\"\n\n[sheet]\n";
        assert_eq!(
            says(&format!("{run}sheets = \"ten\"\n")),
            "line 4: “sheets” should be a whole number from 0 to 999, but it says \"ten\""
        );
        assert_eq!(says(&format!("{run}sheets = 0\n")), "line 4: “sheets” should be at least 1 sheet, but it says 0");
        assert_eq!(says(&format!("{run}shets = 2\n")), "line 4: “shets” isn't a setting the app knows");
        assert_eq!(says("kind = \"print-run\"\n[shet]\nsheets = 2\n"), "line 2: “shet” isn't a setting the app knows");
        let cards = says(&format!("{run}cards = [\n  \"4 bolt\",\n  7,\n]\n"));
        assert!(cards.starts_with("line 6: “cards” should be ") && cards.ends_with("but it says 7"), "{cards}");
        let slots = says("kind = \"draft-booster\"\n[booster]\nslots = [\"rare\", \"comon 3\"]\n");
        assert!(slots.starts_with("line 3: “slots”: \"comon\": expected rare,"), "{slots}");
        let copy = says("kind='print-run'\n[generated]\nrecipe='x'\n[[generated.group]]\ncards=[\n'a',\n5]\n");
        assert_eq!(copy, "line 7: “cards” should be strings, but it says 5");
        assert_eq!(trouble("kind = \"print-run\"\n[sheet]\nsheets = 2\n"), None);
    }

    #[test]
    fn a_file_that_breaks_off_says_what_is_missing() {
        assert_eq!(says("kind = \"print-run\"\n[sheet\nsheets = 1\n"), "line 2: “[sheet” has no closing “]”");
        assert_eq!(says("kind =\n"), "line 1: “kind” has no value after its “=”");
        assert_eq!(says("name = \"Rare\nseed = 1\n"), "line 1: “name = \"Rare” has no closing quotation mark");
        assert_eq!(
            says("seed = 1\nhello there\n"),
            "line 2: “hello there” isn't a setting: one is written as “name = value”"
        );
        assert_eq!(says("seed = 1\nseed = 2\n"), "line 2: “seed” is set twice");
        assert_eq!(
            says("name = Rare\n"),
            "line 1: “name” says Rare, which needs quotation marks around it if it is text"
        );
        assert!(syntax("seed = 1\n").is_none());
    }
}
