//! Deck lists as text, read as Cockatrice reads what is pasted into it:
//!
//! - A card line starts with a letter, a digit or a bracket; others (`//`
//!   comments) are skipped. Its count is `4`, `4x`, `[4]` or `(4)`, or a
//!   first field ended by a tab; without one it is one copy.
//! - A printing after the name, `(SWE) 12` or `(PLST) ABC-123` (the set is
//!   then `ABC`), and a last `*F*` (foil) aren't part of the name.
//! - The first card line's own block starts after the last empty line
//!   before it: what is above is the deck's name, then its notes.
//! - The sideboard: lines marked `SB:` when there is any; else what
//!   follows a line starting with "Sideboard"; else what follows the first
//!   empty line, if no other empty line comes after the next card.
//!
//! Beyond that, the headings of Arena and deck sites, alone on their line
//! (a count may follow, `Deck (60)`): About with its Name line, Deck,
//! Commander and Companion (the main deck) and Maybeboard (the cards of
//! interest). Their blocks are taken out first, and the rest read as above.

use std::sync::LazyLock;

use regex::Regex;

use super::{DeckList, Entry, clean};
use crate::decks::Part;

/// The headings that may stand alone on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heading {
    About,
    Deck,
    Commander,
    Companion,
    Sideboard,
    Maybeboard,
}

fn heading(line: &str) -> Option<Heading> {
    static COUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*(\(\d+\)|\[\d+\])?\s*:?\s*$").expect("a pattern"));
    let line = line.trim().to_lowercase();
    let name = &line[..COUNT.find(&line).map_or(line.len(), |m| m.start())];
    Some(match name {
        "about" => Heading::About,
        "deck" | "main deck" | "maindeck" | "mainboard" | "main" => Heading::Deck,
        "commander" => Heading::Commander,
        "companion" => Heading::Companion,
        "sideboard" => Heading::Sideboard,
        "maybeboard" | "cards of interest" => Heading::Maybeboard,
        _ => return None,
    })
}

fn is_empty(line: &str) -> bool {
    line.trim().is_empty()
}

fn starts_card(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '[' | '(' | '{')
}

fn is_card(line: &str) -> bool {
    line.trim_start().chars().next().is_some_and(starts_card)
}

/// A comment's text: from its first letter, digit or bracket.
fn comment(line: &str) -> &str {
    line.find(starts_card).map_or("", |at| line[at..].trim_end())
}

/// `sideboard` at the start of a line, as a word.
fn starts_sideboard(line: &str) -> bool {
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^sideboard\b").expect("a pattern"));
    MARK.is_match(line)
}

fn sb_mark(line: &str) -> Option<&str> {
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*sb:\s*(.+)").expect("a pattern"));
    MARK.captures(line).and_then(|found| Some(found.get(1)?.as_str()))
}

/// A line of the text with its number, from 1.
type Numbered<'a> = (usize, &'a str);

/// Takes the blocks under the headings Cockatrice doesn't know out of
/// `lines`: their cards, each with its section, the companions, and the
/// name an About block gives; and the lines left.
struct Blocks<'a> {
    cards: Vec<(Numbered<'a>, Part)>,
    companions: Vec<Numbered<'a>>,
    name: Option<String>,
    rest: Vec<Numbered<'a>>,
}

fn blocks(text: &str) -> Blocks<'_> {
    let mut out = Blocks { cards: Vec::new(), companions: Vec::new(), name: None, rest: Vec::new() };
    // The heading of the block being taken out, and whether it has a line.
    let mut within: Option<(Heading, bool)> = None;
    let mut sideboard = false;
    for (ix, line) in text.lines().enumerate() {
        let line = (ix + 1, line);
        if let Some(heading) = heading(line.1) {
            within = match heading {
                Heading::Sideboard => {
                    sideboard = true;
                    None
                }
                // A main deck after the sideboard is still the main deck.
                Heading::Deck if !sideboard => None,
                heading => Some((heading, false)),
            };
            if within.is_none() {
                out.rest.push(line);
            }
            continue;
        }
        let Some((heading, begun)) = &mut within else {
            out.rest.push(line);
            continue;
        };
        if is_empty(line.1) {
            // Blocks of a few lines end at an empty one; the others hold
            // empty lines until the next heading.
            if *begun && !matches!(heading, Heading::Maybeboard | Heading::Deck) {
                within = None;
            }
            continue;
        }
        *begun = true;
        match heading {
            Heading::About => {
                if let Some(name) = line.1.trim().strip_prefix("Name ") {
                    out.name = Some(name.trim().to_owned());
                }
            }
            Heading::Companion => out.companions.push(line),
            Heading::Maybeboard => out.cards.push((line, Part::Interest)),
            _ => out.cards.push((line, Part::Main)),
        }
    }
    out
}

/// Where the sideboard starts in `lines`, whose cards start at `start`: a
/// line of no card, the cards after it being the sideboard's. `None` when
/// its lines are marked `SB:`; `lines.len()` when there is none.
fn sideboard_start(lines: &[Numbered], start: usize) -> Option<usize> {
    let find = |from: usize, is: &dyn Fn(&str) -> bool| (from..lines.len()).find(|&ix| is(lines[ix].1));
    if find(start, &|line| sb_mark(line).is_some()).is_some() {
        return None;
    }
    if let Some(at) = find(start, &starts_sideboard) {
        return Some(at);
    }
    let Some(at) = find(start + 1, &is_empty) else { return Some(lines.len()) };
    let Some(card) = find(at + 1, &is_card) else { return Some(lines.len()) };
    Some(if find(card + 1, &is_empty).is_some() { lines.len() } else { at })
}

pub(super) fn parse(text: &str) -> DeckList {
    let mut list = DeckList::default();
    let blocks = blocks(text);
    let mut lines = &blocks.rest[..];
    while let [(_, first), rest @ ..] = lines
        && is_empty(first)
    {
        lines = rest;
    }
    while let [rest @ .., (_, last)] = lines
        && is_empty(last)
    {
        lines = rest;
    }

    for (line, part) in &blocks.cards {
        card(&mut list, *line, *part);
    }

    let first = lines.iter().position(|(_, line)| is_card(line));
    // The list starts after the last empty line above the first card.
    let start = match first {
        None => lines.len(),
        Some(first) => lines[..=first].iter().rposition(|(_, line)| is_empty(line)).unwrap_or(0),
    };
    let mut above = lines[..start].iter().map(|(_, line)| comment(line)).filter(|line| !line.is_empty());
    list.name = above.next().unwrap_or_default().to_owned();
    list.notes = above.collect::<Vec<_>>().join("\n");
    if let Some(name) = blocks.name {
        list.name = name;
    }

    if first.is_some() {
        static DECK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)^((main)?deck(list)?|mainboard)\b").expect("a pattern"));
        let side = sideboard_start(lines, start);
        let mut at = start;
        while at < lines.len() && is_empty(lines[at].1) {
            at += 1;
        }
        if at < lines.len() && DECK.is_match(lines[at].1) {
            at += 1;
        }
        for (ix, &(number, line)) in lines.iter().enumerate().skip(at) {
            if !is_card(line) || heading(line) == Some(Heading::Deck) {
                continue;
            }
            match side {
                None => match sb_mark(line) {
                    Some(line) => card(&mut list, (number, line), Part::Sideboard),
                    None => card(&mut list, (number, line), Part::Main),
                },
                Some(side) if ix == side => {}
                Some(side) => card(&mut list, (number, line), if ix > side { Part::Sideboard } else { Part::Main }),
            }
        }
    }

    // Arena lists a companion under its heading and in the sideboard it is
    // played from: it is one card.
    for line in blocks.companions {
        let mut read = DeckList::default();
        card(&mut read, line, Part::Main);
        let same = |entry: &Entry| {
            entry.part == Part::Sideboard && read.entries.iter().any(|e| e.name.eq_ignore_ascii_case(&entry.name))
        };
        if !list.entries.iter().any(same) {
            card(&mut list, line, Part::Main);
        }
    }
    list
}

/// Reads one card line into `list`.
fn card(list: &mut DeckList, (number, line): Numbered, part: Part) {
    // A count and brackets around it.
    static COUNT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[xX(\[]*([0-9]+)[xX*)\]]* ?(.+)").expect("a pattern"));
    static FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]+)[xX]?$").expect("a pattern"));
    // `(PLST) ABC-123`, `(SWE) 12`, and (not Cockatrice's) a code alone at
    // the end, in capitals: a name may end in a word in parentheses.
    static HYPHEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\([A-Za-z0-9_]+\)\s+([A-Za-z0-9_]{2,})-([0-9]+[^\s]*)").expect("a pattern"));
    static REGULAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\(([A-Za-z0-9_-]{1,16})\)\s+([0-9]+[^\s]*)").expect("a pattern"));
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s\(([A-Z0-9_-]{2,16})\)$").expect("a pattern"));

    if !is_card(line) {
        return;
    }
    let digits = |text: &str| text.parse::<u64>().unwrap_or(u64::MAX);
    let mut fields = line.split('\t').map(str::trim).skip_while(|field| field.is_empty());
    let tabbed = match (fields.next(), fields.next()) {
        (Some(count), Some(name)) => FIELD.captures(count).map(|found| (digits(&found[1]), clean(name))),
        _ => None,
    };
    let (mut count, has_count) = (tabbed.as_ref().map_or(1, |(count, _)| *count), tabbed.is_some());
    let mut name = tabbed.map_or_else(|| line.split_whitespace().collect::<Vec<_>>().join(" "), |(_, name)| name);
    for mark in ["*F*", "*E*"] {
        if name.len() >= mark.len()
            && name.get(name.len() - mark.len()..).is_some_and(|end| end.eq_ignore_ascii_case(mark))
        {
            name.truncate(name.len() - mark.len());
            name.truncate(name.trim_end().len());
        }
    }
    let (mut set, mut collector) = (None, None);
    let printing = HYPHEN.captures(&name).or_else(|| REGULAR.captures(&name)).or_else(|| CODE.captures(&name));
    if let Some(found) = printing {
        let start = found.get(0).map_or(0, |all| all.start());
        set = Some(found[1].to_uppercase());
        collector = found.get(2).map(|number| number.as_str().to_owned());
        name = name[..start].trim().to_owned();
    }
    if !has_count {
        let read = COUNT.captures(&name).map(|found| (digits(&found[1]), found[2].to_owned()));
        if let Some((copies, rest)) = read {
            (count, name) = (copies, rest);
        }
    }
    list.push(Entry { line: Some(number), count: 0, name, part, set, number: collector }, count);
}
