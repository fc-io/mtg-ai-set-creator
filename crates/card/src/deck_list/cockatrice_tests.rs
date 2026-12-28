//! Whether Cockatrice reads what [`export`] writes: a deck goes out as text
//! or a `.cod`, is read by [`paste`] or [`open`], which follow Cockatrice's
//! rules and not ours, and is looked for in the card database that
//! exporting its sets makes.
//!
//! The rules are those of Cockatrice 3.0.2 (its tag
//! 2026-06-26-Release-3.0.2), written here from how it behaves: its reader
//! of plain text, what it does to a card's name before looking for it, and
//! that lookup. Its master of 2026-12-28 differs in one thing, a count and
//! a name with a tab between; a list of ours never has a tab
//! ([`paste`] checks), so both read it alike.

use std::collections::{BTreeMap, BTreeSet};

use icu_normalizer::DecomposingNormalizerBorrowed;
use quick_xml::events::Event;

use super::export::{Export, to_cod, to_text};
use super::*;
use crate::cockatrice_ids::SetIds;
use crate::lang::{Locale, Translation};
use crate::{Card, Face, SetMeta, cockatrice};

/// A card of a deck as Cockatrice has it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Line {
    side: bool,
    count: u32,
    name: String,
    set: String,
    number: String,
    /// The printing's ID, if it goes by one.
    uuid: String,
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The printing Cockatrice sees first in `text`: where it starts, the set
/// and the number. `(SWE) 12` or `(PLST) ABC-12`, the codes of three
/// characters or more, the number digits and the signs after them: it ends
/// at a letter or a digit after a sign.
fn printing_in(text: &str) -> Option<(usize, String, String)> {
    let number = |text: &str| {
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let signs = text[digits..].chars().take_while(|&c| !word(c) && !c.is_ascii_whitespace());
        (digits > 0).then(|| text[..digits].to_owned() + &signs.collect::<String>())
    };
    let opened = |at: usize| {
        let (code, rest) = text[at + 1..].split_once(')')?;
        let after = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        (code.len() >= 3 && code.chars().all(word) && after.len() < rest.len()).then_some((code, after))
    };
    let starts = || text.match_indices('(').map(|(at, _)| at);
    let hyphened = starts().find_map(|at| {
        let (_, after) = opened(at)?;
        let (code, rest) = after.split_once('-')?;
        (code.len() >= 3 && code.chars().all(word)).then_some(())?;
        Some((at, code.to_uppercase(), number(rest)?))
    });
    hyphened.or_else(|| {
        starts().find_map(|at| opened(at).and_then(|(code, after)| Some((at, code.to_uppercase(), number(after)?))))
    })
}

/// `text` without what is between each `open` and the next `close` that
/// `is` holds for, and without a space on either side of it.
fn without(text: &str, open: &[char], close: &[char], is: impl Fn(&str) -> bool) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find(open) {
        let inner = &rest[at + 1..];
        match inner.find(close).filter(|&end| is(&inner[..end])) {
            Some(end) => {
                out.push_str(rest[..at].strip_suffix(' ').unwrap_or(&rest[..at]));
                rest = &inner[end + 1..];
                rest = rest.strip_prefix(' ').unwrap_or(rest);
            }
            None => {
                out.push_str(&rest[..=at]);
                rest = inner;
            }
        }
    }
    out + rest
}

/// What Cockatrice makes of a pasted card's name before it looks for it.
fn normalized(name: &str) -> String {
    let faces = |text: &str| {
        let parts: Vec<&str> = text.split("//").collect();
        let last = parts.len() - 1;
        let trim = |(ix, part): (usize, &&str)| {
            let part = if ix > 0 { part.strip_prefix(' ').unwrap_or(part) } else { part };
            (if ix < last { part.strip_suffix(' ').unwrap_or(part) } else { part }).to_owned()
        };
        parts.iter().enumerate().map(trim).collect::<Vec<_>>().join(" // ")
    };
    let mut name = faces(name);
    if let Some(at) = name.find("(Transform)") {
        name = name[..at].trim().to_owned();
    }
    name = without(&name, &['[', '{'], &[']', '}'], |_| true);
    if name.starts_with('(')
        && let Some(end) = name.find(')')
    {
        let rest = &name[end + 1..];
        name = rest.strip_prefix(' ').unwrap_or(rest).to_owned();
    }
    name = without(&name, &['('], &[')'], |inner| inner.chars().all(|c| c.is_ascii_digit()));
    // A code of one or two characters and a number, at the end.
    let short = name.rfind('(').and_then(|at| {
        let (code, number) = name[at + 1..].split_once(')')?;
        let number = number.trim_start_matches(' ');
        let code = !code.is_empty() && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        let number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
        (code && number).then_some(at)
    });
    if let Some(at) = short {
        name = name[..at].strip_suffix(' ').unwrap_or(&name[..at]).to_owned();
    }
    name = name.replace('’', "'").replace('Æ', "Ae").replace('æ', "ae");
    // Any run of | and / parts two faces.
    let mut out = String::new();
    let mut rest = name.as_str();
    while let Some(at) = rest.find(['|', '/']) {
        out.push_str(rest[..at].strip_suffix(' ').unwrap_or(&rest[..at]));
        out.push_str(" // ");
        rest = rest[at..].trim_start_matches(['|', '/']);
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    out + rest
}

/// The name Cockatrice compares when no card has the whole one: letters a
/// to z and digits, of the first half of a split card.
fn simple(name: &str) -> String {
    let lower = name.to_lowercase();
    let first: String = lower.split_whitespace().collect();
    let first = first.split("//").next().unwrap_or_default().replace('æ', "ae");
    let plain = DecomposingNormalizerBorrowed::new_nfkd().normalize(&first).into_owned();
    plain.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// Cockatrice's card database: names, and each one's printings; and the
/// printings with their IDs, the set a person prefers first.
#[derive(Default)]
struct Database(BTreeMap<String, BTreeSet<(String, String)>>, Vec<Printing>);

/// A `<set>` of a card: the card's name, the set, the number and the ID.
#[derive(Clone, Debug, PartialEq)]
struct Printing {
    name: String,
    set: String,
    number: String,
    uuid: String,
}

impl Database {
    /// The database of what exporting `sets` to Cockatrice writes.
    fn new(
        cards: &BTreeMap<String, Card>,
        sets: &BTreeMap<String, SetMeta>,
        ids: &BTreeMap<String, SetIds>,
    ) -> Database {
        let mut out = Database::default();
        for (code, meta) in sets {
            let of_set = cards.iter().filter_map(|(key, card)| {
                let (of, id) = key.split_once(':')?;
                (of == code).then(|| (id.to_owned(), meta.bind(card).into_owned()))
            });
            let (files, of_set): (Vec<String>, Vec<Card>) = of_set.unzip();
            let uuid = |ix: usize, face| Some(ids.get(code)?.card(&files[ix], face));
            out.read(&cockatrice::write_xml(meta, &of_set, |_, _| None, uuid));
        }
        out
    }

    fn read(&mut self, xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        let (mut path, mut name, mut num, mut text) = (Vec::new(), String::new(), String::new(), String::new());
        let mut uuid = String::new();
        loop {
            match reader.read_event().unwrap() {
                Event::Start(tag) => {
                    path.push(String::from_utf8(tag.name().as_ref().to_vec()).unwrap());
                    text.clear();
                    let id = tag.try_get_attribute("uuid").unwrap();
                    uuid = id.map(|id| String::from_utf8(id.value.to_vec()).unwrap()).unwrap_or_default();
                    if let Some(found) = tag.try_get_attribute("num").unwrap() {
                        num = quick_xml::escape::unescape(std::str::from_utf8(&found.value).unwrap())
                            .unwrap()
                            .into_owned();
                    }
                }
                Event::Text(part) => text.push_str(&part.decode().unwrap()),
                Event::GeneralRef(part) => match part.resolve_char_ref().unwrap() {
                    Some(c) => text.push(c),
                    None => text.push_str(quick_xml::escape::resolve_xml_entity(&part.decode().unwrap()).unwrap()),
                },
                Event::End(_) => {
                    let at: Vec<&str> = path.iter().map(String::as_str).collect();
                    match at[..] {
                        [_, "cards", "card", "name"] => name = text.clone(),
                        [_, "cards", "card", "set"] => {
                            self.0.entry(name.clone()).or_default().insert((text.clone(), num.clone()));
                            let (name, set, number) = (name.clone(), text.clone(), num.clone());
                            self.1.push(Printing { name, set, number, uuid: uuid.clone() });
                        }
                        _ => {}
                    }
                    path.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        assert!(!self.0.is_empty(), "{xml}");
    }

    /// The printing Cockatrice shows of a card of a deck: the one of its
    /// ID; without one, or with one it doesn't know, that of the set the
    /// person prefers. A `.cod`'s set and number don't count.
    fn shown(&self, line: &Line) -> Option<&Printing> {
        let mut named = self.1.iter().filter(|printing| printing.name == line.name);
        let by_id = named.clone().find(|printing| !line.uuid.is_empty() && printing.uuid == line.uuid);
        by_id.or_else(|| named.next())
    }

    /// The ID a pasted card gets, by its set and number, or by its set
    /// alone when the list has no number.
    fn resolve(&self, name: &str, set: &str, number: &str) -> String {
        let is = |p: &&Printing| p.name == name && p.set == set && (number.is_empty() || p.number == number);
        self.1.iter().find(is).map(|printing| printing.uuid.clone()).unwrap_or_default()
    }

    /// The card a pasted name becomes: by its whole name, else by its
    /// simple one. Where several share that, Cockatrice takes any: none
    /// here. A name it doesn't find stays as it is.
    fn look_up(&self, name: &str) -> String {
        if self.0.contains_key(name) {
            return name.to_owned();
        }
        let short = simple(name);
        let mut found = self.0.keys().filter(|other| simple(other) == short);
        match (found.next(), found.next()) {
            (Some(card), None) if !short.is_empty() => card.clone(),
            _ => name.to_owned(),
        }
    }
}

/// `text` pasted into Cockatrice (Load Deck from Clipboard), or opened as
/// a file of text.
fn paste(text: &str, cards: &Database) -> Vec<Line> {
    assert!(!text.contains('\t'), "3.0.2 and later versions read a tab differently: {text:?}");
    let begins = |c: char| c.is_alphanumeric() || matches!(c, '_' | '[' | '(' | '{');
    let is_card = |line: &str| line.trim_start().starts_with(begins);
    let is_empty = |line: &str| line.trim().is_empty();
    // `word` at the start of a line, in any case, and not of a longer one.
    let headed = |line: &str, heading: &str| {
        line.get(..heading.len()).is_some_and(|start| start.eq_ignore_ascii_case(heading))
            && !line[heading.len()..].starts_with(word)
    };
    let marked = |line: &str| line.trim_start().get(..3).is_some_and(|start| start.eq_ignore_ascii_case("sb:"));
    let lines: Vec<&str> = text.trim().split('\n').collect();
    let find = |from: usize, is: &dyn Fn(&str) -> bool| (from..lines.len()).find(|&ix| is(lines[ix]));

    let Some(first) = find(0, &is_card) else { return Vec::new() };
    let start = (0..=first).rev().find(|&ix| is_empty(lines[ix])).unwrap_or(0);
    assert!(find(start, &marked).is_none(), "a list of ours marks no lines");
    let side = find(start, &|line| headed(line, "sideboard")).unwrap_or_else(|| {
        // Without the heading, what follows the only empty line.
        let empty = find(start + 1, &is_empty).unwrap_or(lines.len());
        let card = find(empty + 1, &is_card).map_or(0, |card| card + 1);
        if find(card, &is_empty).is_some() { lines.len() } else { empty }
    });
    let mut at = find(start, &|line| !is_empty(line)).unwrap();
    if ["deck", "decklist", "maindeck", "maindecklist", "mainboard"].iter().any(|word| headed(lines[at], word)) {
        at += 1;
    }
    let mut out = Vec::new();
    for (ix, line) in lines.iter().enumerate().skip(at) {
        if ix == side || !is_card(line) {
            continue;
        }
        let mut name = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.to_lowercase().ends_with("*f*") {
            name.truncate(name.len() - 3);
        }
        let (mut set, mut number) = (String::new(), String::new());
        if let Some((start, code, collector)) = printing_in(&name) {
            (set, number) = (code, collector);
            name = name[..start].trim().to_owned();
        }
        // The count, with an x or brackets around it.
        let digits = name.trim_start_matches(['x', 'X', '(', '[']);
        let rest = digits.trim_start_matches(|c: char| c.is_ascii_digit());
        let mut count = 1;
        if rest.len() < digits.len() {
            let after = rest.trim_start_matches(['x', 'X', '*', ')', ']']);
            let after = after.strip_prefix(' ').unwrap_or(after);
            assert!(!after.is_empty(), "a count and no name: {line:?}");
            count = digits[..digits.len() - rest.len()].parse().unwrap();
            name = after.to_owned();
        }
        let name = cards.look_up(&normalized(&name));
        let uuid = cards.resolve(&name, &set, &number);
        out.push(Line { side: ix > side, count, name, set, number, uuid });
    }
    out
}

/// A `.cod` opened in Cockatrice: the cards of its zones as they are
/// written, whatever they are called.
fn open(xml: &str) -> Vec<Line> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let (mut out, mut zone, mut path) = (Vec::new(), String::new(), Vec::new());
    loop {
        let event = reader.read_event().unwrap();
        match &event {
            Event::Start(tag) | Event::Empty(tag) => {
                let value = |name: &str| {
                    let found = tag.try_get_attribute(name).unwrap();
                    let raw = found.map(|a| String::from_utf8(a.value.to_vec()).unwrap()).unwrap_or_default();
                    quick_xml::escape::unescape(&raw).unwrap().into_owned()
                };
                let name = String::from_utf8(tag.name().as_ref().to_vec()).unwrap();
                match (path.len(), name.as_str()) {
                    (0, root) => assert_eq!(root, "cockatrice_deck"),
                    (1, "zone") => zone = value("name"),
                    (2, "card") => out.push(Line {
                        // The names of its zones, in lower case.
                        side: match zone.as_str() {
                            "main" => false,
                            "side" => true,
                            other => panic!("no zone of Cockatrice's: {other}"),
                        },
                        count: value("number").parse().unwrap(),
                        name: value("name"),
                        set: value("setShortName"),
                        number: value("collectorNumber"),
                        uuid: value("uuid"),
                    }),
                    (1, "deckname" | "comments") => {}
                    other => panic!("nothing Cockatrice reads: {other:?}"),
                }
                if matches!(event, Event::Start(_)) {
                    path.push(name);
                }
            }
            Event::End(_) => drop(path.pop()),
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

fn numbered(name: &str, number: &str) -> Card {
    Card { collector_number: Some(number.into()), ..Card::named(name) }
}

fn faced(layout: &str, front: &str, back: &str, number: &str) -> Card {
    let faces = vec![Face { name: back.into(), ..Face::default() }];
    Card { layout: Some(layout.into()), faces, ..numbered(front, number) }
}

fn swedish(name: &str) -> BTreeMap<String, Translation> {
    BTreeMap::from([("sv".to_owned(), Translation { name: Some(name.into()), ..Translation::default() })])
}

fn set(code: &str) -> SetMeta {
    SetMeta { code: code.into(), name: format!("{code} Set"), ..SetMeta::default() }
}

/// The sets' cards and the decks made of them.
struct Game {
    cards: BTreeMap<String, Card>,
    sets: BTreeMap<String, SetMeta>,
    ids: BTreeMap<String, SetIds>,
}

/// The IDs of the set `code`, as those of a set with a history of its own.
fn ids(code: &str) -> (String, SetIds) {
    (code.to_owned(), SetIds::from_first_commit(code))
}

impl Game {
    /// One set, SWE, of `cards`, by keys `SWE:0`, `SWE:1`…
    fn of(cards: Vec<Card>) -> Game {
        let cards = cards.into_iter().enumerate().map(|(ix, card)| (format!("SWE:c{ix}"), card)).collect();
        Game { cards, sets: BTreeMap::from([("SWE".into(), set("SWE"))]), ids: BTreeMap::from([ids("SWE")]) }
    }

    /// One set of a card for each of `names`, numbered from 1.
    fn named(names: &[&str]) -> Game {
        Game::of(names.iter().enumerate().map(|(ix, name)| numbered(name, &(ix + 1).to_string())).collect())
    }

    /// A deck of every card, two of each.
    fn all(&self) -> DeckFile {
        DeckFile { main: self.cards.keys().map(|key| format!("2 {key}")).collect(), ..DeckFile::named("All") }
    }

    fn database(&self) -> Database {
        Database::new(&self.cards, &self.sets, &self.ids)
    }

    fn text(&self, deck: &DeckFile) -> Export {
        to_text(deck, &self.cards, &self.sets)
    }

    /// The deck as the `.cod` says it, which is checked to be all of it:
    /// each card by a name the database has, or one no set here has.
    fn cod(&self, deck: &DeckFile) -> Vec<Line> {
        let cod = open(&to_cod(deck, &self.cards, &self.sets, &self.ids).text);
        let database = self.database();
        for part in [Part::Main, Part::Sideboard] {
            let count: u32 = cod.iter().filter(|l| l.side == (part == Part::Sideboard)).map(|l| l.count).sum();
            assert_eq!(count as usize, deck.part_count(part));
        }
        for line in cod.iter().filter(|line| !line.set.is_empty()) {
            let printings = database.0.get(&line.name);
            let printing = (line.set.clone(), line.number.clone());
            let has = |found: &BTreeSet<(String, String)>| {
                found.contains(&printing) || line.number.is_empty() && found.iter().any(|(set, _)| *set == line.set)
            };
            assert!(printings.is_some_and(has), "{line:?} is no card of the database");
        }
        cod
    }

    /// Checks that `deck`, copied and pasted into Cockatrice, is the deck:
    /// the cards, copies and sections, and each printing the right one or
    /// none. Gives the text.
    fn pastes(&self, deck: &DeckFile) -> String {
        let out = self.text(deck);
        let (read, meant) = (paste(&out.text, &self.database()), self.cod(deck));
        let plain = |lines: &[Line]| -> Vec<(bool, u32, String)> {
            lines.iter().map(|line| (line.side, line.count, line.name.clone())).collect()
        };
        assert_eq!(plain(&read), plain(&meant), "{}", out.text);
        for (read, meant) in read.iter().zip(&meant) {
            let printing = (read.set.as_str(), read.number.as_str());
            assert!(
                printing == ("", "") || printing == (&meant.set, &meant.number),
                "{read:?} is another printing than {meant:?}: {}",
                out.text
            );
            // Set and number lead to the ID the `.cod` has.
            let unique = self.cards.values().filter(|card| card.collector_number.as_deref() == Some(&*read.number));
            if !read.number.is_empty() && unique.count() == 1 {
                assert_eq!(read.uuid, meant.uuid, "{}", out.text);
            }
        }
        // Windows' ends of lines, and none after the last, read the same.
        assert_eq!(paste(&out.text.replace('\n', "\r\n"), &self.database()), read);
        assert_eq!(paste(out.text.trim_end(), &self.database()), read);
        out.text
    }

    /// Checks that `deck`, copied and pasted in the app, is the deck.
    fn comes_back(&self, deck: &DeckFile) {
        let text = self.text(deck).text;
        let list = parse(&text).unwrap();
        let catalog = Catalog::new(&self.cards, &self.sets);
        let picks: Vec<Pick> = list
            .entries
            .iter()
            .map(|entry| match catalog.find(entry) {
                Found::Card(key) => Pick::Card(key),
                Found::Basic(index) => Pick::Basic(index),
                Found::Choose(keys) => panic!("{entry:?} is several: {keys:?}"),
                Found::Missing(_) => Pick::NameOnly,
            })
            .collect();
        let back = build(&list, &picks).0;
        assert_eq!((back.main, back.sideboard), (deck.main.clone(), deck.sideboard.clone()), "{text}");
        assert_eq!((back.basics, back.side_basics), (deck.basics, deck.side_basics), "{text}");
    }
}

fn deck(text: &str) -> DeckFile {
    DeckFile::parse(text).unwrap()
}

/// The printings Cockatrice reads of `text`.
fn printings(game: &Game, text: &str) -> Vec<String> {
    paste(text, &game.database()).iter().map(|l| format!("{} {}", l.set, l.number).trim().to_owned()).collect()
}

#[test]
fn the_reader_here_reads_as_cockatrice_does() {
    let none = Database::default();
    let read = |text: &str| -> Vec<String> {
        let mark = |line: &Line| if line.side { "SB " } else { "" };
        let shown = |l: &Line| format!("{}{} {}|{} {}", mark(l), l.count, l.name, l.set, l.number);
        paste(text, &none).iter().map(|line| shown(line).trim_end().trim_end_matches('|').to_owned()).collect()
    };
    assert_eq!(read("Deck\n4 Shock (SWE) 12\n\nSideboard\n1 Owl"), ["4 Shock|SWE 12", "SB 1 Owl"]);
    assert_eq!(read("4x Shock\n[2] Owl\nBear\n\n1 Elk"), ["4 Shock", "2 Owl", "1 Bear", "SB 1 Elk"]);
    assert_eq!(read("// Name\n\n1 A (PLST) ABC-12\n1 B *F*"), ["1 A|ABC 12", "1 B "]);
    // Numbers with letters are cut, and codes of two aren't codes.
    assert_eq!(read("1 A (SWE) 12a\n1 B (SWE) 12/280\n1 C (SWE) 12★"), ["1 A|SWE 12", "1 B|SWE 12/", "1 C|SWE 12★"]);
    assert_eq!(read("1 A (SWE) T3\n1 B (SW) 3"), ["1 A (SWE) T3", "1 B"]);
    // What is done to names.
    assert_eq!(read("1 Fire/Ice\n1 A|B\n1 SP//dr"), ["1 Fire // Ice", "1 A // B", "1 SP // dr"]);
    assert_eq!(read("1 A [B] C\n1 (A) B\n1 A (3) B\n1 A (B)"), ["1 AC", "1 B", "1 AB", "1 A (B)"]);
    assert_eq!(read("1 Æther’s\n1 A (Transform) B"), ["1 Aether's", "1 A"]);
    assert_eq!((simple("Jötun Æther-Grunt // Ice"), simple("Smørbrød")), ("jotunaethergrunt".into(), "smrbrd".into()));
}

#[test]
fn a_deck_is_pasted_with_its_sections() {
    let mountain = Card { type_line: Some("Basic Land — Mountain".into()), ..numbered("Mountain", "270") };
    let game = Game::of(vec![numbered("Shock", "12"), numbered("Owl", "13"), mountain, Card::named("Bear")]);
    for text in [
        "main = ['4 SWE:c0', '1 SWE:c1']",
        "sideboard = ['4 SWE:c0', '1 SWE:c1']",
        "main = ['4 SWE:c0']\nsideboard = ['2 SWE:c0', '1 SWE:c1']",
        "main = ['1 SWE:c0']",
        "sideboard = ['1 SWE:c0']",
        "main = ['7 SWE:c2', '1 SWE:c3']\n[basics]\nmountain = 9\nforest = 3\n[sideboard_basics]\nisland = 1",
        "[basics]\nplains = 1",
        "main = ['4 \"Lightning Bolt\"', '1 \"Kongming, \"Sleeping Dragon\"\"', '1 \"Fire // Ice\"', '1 \"+2 Mace\"']\nsideboard = ['1 \"Circle of Protection: Red\"', '2 \"Deck of Many Things\"', '1 \"Sideboard Sage\"']",
    ] {
        let deck = deck(text);
        game.pastes(&deck);
        game.comes_back(&deck);
        assert_eq!(game.text(&deck).may_miss, Vec::<String>::new());
    }
    let text = game.pastes(&deck("main = ['4 SWE:c0', '7 SWE:c2', '1 SWE:c3']"));
    assert_eq!(printings(&game, &text), ["SWE 12", "SWE 270", ""]);
}

#[test]
fn a_deck_of_250_cards_is_pasted_whole() {
    let names: Vec<String> = (1..=200).map(|n| format!("Card {n}")).collect();
    let game = Game::named(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let deck = DeckFile {
        main: (0..200).map(|ix| format!("1 SWE:c{ix}")).collect(),
        basics: crate::decks::Basics::from_counts([10; 5]),
        ..DeckFile::named("Tall")
    };
    let read = paste(&game.pastes(&deck), &game.database());
    assert_eq!(read.iter().map(|line| line.count).sum::<u32>(), 250);
}

#[test]
fn cards_with_faces_are_pasted() {
    let game = Game::of(vec![
        faced("split", "Fire", "Ice", "1"),
        faced("transform", "Village Smith", "Night Howler", "2"),
        faced("adventure", "Giant Killer", "Chop Down", "3"),
        faced("split", "Dazzling Theater", "Prop Room", "4"),
        faced("meld", "Gisela", "Brisela", "5"),
        faced("flip", "Akki", "Tok-Tok", "6"),
        faced("modal_dfc", "Bala Ged", "Sanctuary", "7"),
        // The first halves alike, and as a card of its own.
        faced("split", "Fire", "Smoke", "8"),
        numbered("Fire", "9"),
        faced("split", "Æther", "Ash [Old]", "10"),
    ]);
    let text = game.pastes(&game.all());
    assert!(text.contains("2 Fire // Ice (SWE) 1\n") && text.contains("2 Village Smith (SWE) 2\n"), "{text}");
    game.comes_back(&game.all());
    assert_eq!(game.text(&game.all()).may_miss, Vec::<String>::new());
}

/// Names that Cockatrice reads as something else, or could.
const NAMES: &[&str] = &[
    "Bjäras gåva",
    "Älvkungens Öde",
    "Smörgåsbord på Ön",
    "2nd Regiment",
    "4 Horsemen",
    "1996 World Champion",
    "X Marks the Spot",
    "xX Slayer Xx",
    "x2 Strike",
    "+2 Mace",
    "_____",
    "\"Ach! Hans, Run!\"",
    "’Tis a Trap",
    "Kongming, \"Sleeping Dragon\"",
    "Look at Me, I'm the DCI",
    "Bjära’s Gift",
    "B.F.M. (Big Furry Monster)",
    "Hazmat Suit (Used)",
    "Banner (RED)",
    "Shield (SWE) 12",
    "Relic (SWE) ABC-12 of Old",
    "Unit (AB) 7",
    "Take (2) Steps",
    "Pause () Here",
    "Moon (Transform) Rite",
    "(Untitled) Song",
    "Sector 7",
    "Borrowing 100,000 Arrows",
    "Rune [Ancient]",
    "[Redacted]",
    "Rune {T} Stone",
    "Broken [Rune",
    "And/Or",
    "Left | Right",
    "SP//dr, Piloted by Peni",
    "Who / What // When",
    "Æther Storm",
    "Hidden Cæsar",
    "Night *F*",
    "Day *e*",
    "Two  Spaces",
    "Deck",
    "Sideboard",
    "SB: Scout",
    "Déjà Vu—Again",
    "Smørrebrød",
    "Straße",
    "火の鳥",
];

#[test]
fn hard_names_are_pasted_as_the_cards_they_are() {
    let game = Game::named(NAMES);
    game.pastes(&game.all());
    game.comes_back(&game.all());
    assert_eq!(game.text(&game.all()).may_miss, Vec::<String>::new());
    // The same without printings after the names.
    let bare = Game::of(NAMES.iter().map(|name| Card::named(*name)).collect());
    bare.pastes(&bare.all());
    bare.comes_back(&bare.all());
}

#[test]
fn an_ordinary_name_is_written_as_it_is() {
    let names = ["B.F.M. (Big Furry Monster)", "Bjära’s Gift", "Æther Storm", "SP//dr, Piloted by Peni", "Sector 7"];
    let game = Game::named(&names);
    let text = game.pastes(&game.all());
    for name in names {
        assert!(text.contains(&format!("2 {name} (SWE)")), "{text}");
    }
    // A card with only a name may be Magic's own: `Fire/Ice` is found.
    let deck = deck("main = ['1 \"Fire/Ice\"']");
    assert_eq!(game.text(&deck).text, "Deck\n1 Fire/Ice\n");
}

#[test]
fn a_set_in_swedish_is_pasted_by_its_swedish_names() {
    let split = Card {
        lang: swedish("Eld/Låga"),
        faces: vec![Face { name: "Ice".into(), lang: swedish("Is på Ån"), ..Face::default() }],
        ..faced("split", "Fire", "Ice", "2")
    };
    let mut game = Game::of(vec![Card { lang: swedish("Ödets Åska [Gammal]"), ..numbered("Doom", "1") }, split]);
    game.sets.get_mut("SWE").unwrap().locale = Locale::from_texts("sv", None).unwrap();
    let text = game.pastes(&game.all());
    assert!(text.contains("2 Ödets Åska Gammal (SWE) 1\n"), "{text}");
    game.comes_back(&game.all());
}

#[test]
fn a_printing_is_written_only_when_it_is_read_as_that_one() {
    let numbers =
        ["12", "007", "12★", "12†", "12a", "12/280", "T3", "★", "12-45", "123-45", "12 b", "1_2", " 9 ", "Å1"];
    let names: Vec<String> = numbers.iter().enumerate().map(|(ix, _)| format!("Card {ix}")).collect();
    let game = Game::of(names.iter().zip(numbers).map(|(name, number)| numbered(name, number)).collect());
    let deck = DeckFile { main: (0..numbers.len()).map(|ix| format!("1 SWE:c{ix}")).collect(), ..DeckFile::named("N") };
    let read = printings(&game, &game.pastes(&deck));
    let mut expected = vec![""; numbers.len()];
    (expected[0], expected[1], expected[2], expected[3], expected[12]) =
        ("SWE 12", "SWE 007", "SWE 12★", "SWE 12†", "SWE 9");
    assert_eq!(read, expected);
    game.comes_back(&deck);
}

#[test]
fn a_code_cockatrice_does_not_read_is_left_out() {
    let mut game = Game::named(&["Shock"]);
    for (code, printing) in
        [("AB", ""), ("A", ""), ("N-2", ""), ("N-26", "N26 1"), ("swe", "SWE 1"), ("LONGCODE99", "LONGCODE 1")]
    {
        game.sets.insert("SWE".into(), set(code));
        assert_eq!(printings(&game, &game.pastes(&game.all())), [printing], "{code}");
        game.comes_back(&game.all());
    }
}

#[test]
fn a_name_in_two_sets_keeps_each_ones_printing() {
    let mut game = Game::named(&["Shock", "And/Or"]);
    game.sets.insert("NOR".into(), set("NOR"));
    game.cards.insert("NOR:shock".into(), numbered("Shock", "40"));
    game.cards.insert("NOR:andor".into(), numbered("And/Or", "41"));
    let deck = deck("main = ['4 SWE:c0', '2 NOR:shock', '1 SWE:c1', '3 NOR:andor']");
    assert_eq!(printings(&game, &game.pastes(&deck)), ["SWE 1", "NOR 40", "SWE 2", "NOR 41"]);
    game.comes_back(&deck);
}

#[test]
fn cards_no_list_can_name_are_said_and_open_from_a_cod() {
    // Nothing to compare but letters a to z, and names that become others'.
    let names = ["火/水", "Æther Vial", "Aether Vial", "A/B", "A B", "Shock", "// Comment"];
    let game = Game::named(&names);
    let out = game.text(&game.all());
    assert_eq!(out.may_miss, ["火/水", "Æther Vial", "A/B", "// Comment"]);
    let read: Vec<String> = paste(&out.text, &game.database()).into_iter().map(|line| line.name).collect();
    for (name, read) in names.iter().zip(&read) {
        assert_eq!(name != read, out.may_miss.iter().any(|missed| missed == name), "{name}: {read}");
    }
    let cod: Vec<String> = game.cod(&game.all()).into_iter().map(|line| line.name).collect();
    assert_eq!(cod, names);
    assert_eq!(to_cod(&game.all(), &game.cards, &game.sets, &game.ids).may_miss, Vec::<String>::new());
}

#[test]
fn a_cod_has_every_name_and_number_as_it_is() {
    let mut names = NAMES.to_vec();
    names.extend(["Salt & <Pepper>", "It's \"quoted\""]);
    let numbers = ["12a", "12/280", "T3", "★", "1 & \"2\""];
    let cards = names.iter().enumerate().map(|(ix, name)| numbered(name, numbers[ix % numbers.len()])).collect();
    let game = Game::of(cards);
    let all = game.all();
    // The deck is in the order of its lines, the keys'.
    let expected: Vec<&str> = game.cards.values().map(|card| card.name.as_str()).collect();
    let read = game.cod(&all);
    assert_eq!(read.iter().map(|line| line.name.as_str()).collect::<Vec<_>>(), expected);
    let numbers: Vec<&str> = game.cards.values().map(|card| card.collector_number.as_deref().unwrap()).collect();
    assert_eq!(read.iter().map(|line| line.number.as_str()).collect::<Vec<_>>(), numbers);
    let both =
        deck("main = ['4 SWE:c0', '4 \"Lightning Bolt\"']\nsideboard = ['2 SWE:c1']\n[sideboard_basics]\nisland = 3");
    assert_eq!(game.cod(&both).iter().filter(|line| line.side).count(), 2);
}

/// SWE and NOR, each with a Shock and a Smith with a back; SWE preferred.
fn two_shocks() -> (Game, DeckFile) {
    let mut game = Game::of(vec![numbered("Shock", "1"), faced("transform", "Smith", "Howler", "2")]);
    game.sets.insert("NOR".into(), set("NOR"));
    game.ids.extend([ids("NOR")]);
    game.cards.insert("NOR:shock".into(), numbered("Shock", "40"));
    game.cards.insert("NOR:smith".into(), faced("transform", "Smith", "Howler", "41"));
    (game, deck("main = ['4 SWE:c0', '2 NOR:shock', '1 SWE:c1']\nsideboard = ['3 NOR:smith']"))
}

/// The set and number of the printing shown for each card of a deck.
fn seen(lines: &[Line], database: &Database) -> Vec<String> {
    let shown = lines.iter().map(|line| database.shown(line).unwrap());
    shown.map(|printing| format!("{} {}", printing.set, printing.number)).collect()
}

#[test]
fn a_deck_shows_its_own_sets_printing_of_a_name_two_sets_have() {
    let (game, deck) = two_shocks();
    // Whichever set the person prefers.
    let mut other = game.database();
    other.1.reverse();
    for database in [game.database(), other] {
        assert_eq!(seen(&game.cod(&deck), &database), ["SWE 1", "NOR 40", "SWE 2", "NOR 41"]);
        let pasted = paste(&game.text(&deck).text, &database);
        assert_eq!(seen(&pasted, &database), ["SWE 1", "NOR 40", "SWE 2", "NOR 41"], "pasted");
    }
}

#[test]
fn a_database_from_before_ids_shows_what_it_did() {
    let (mut game, deck) = two_shocks();
    let cod = game.cod(&deck);
    game.ids.clear();
    let (old, without) = (game.database(), game.cod(&deck));
    assert!(old.1.iter().all(|printing| printing.uuid.is_empty()) && without.iter().all(|line| line.uuid.is_empty()));
    assert_eq!(seen(&cod, &old), seen(&without, &old));
}

#[test]
fn only_cards_of_a_persons_own_sets_go_by_an_id() {
    let (mut game, _) = two_shocks();
    let deck = deck("main = ['4 SWE:c0', '2 NOR:shock', '1 \"Shock\"']\n[basics]\nisland = 2");
    let uuids = |game: &Game| game.cod(&deck).into_iter().map(|line| line.uuid).collect::<Vec<_>>();
    let expected = [game.ids["SWE"].card("c0", 0), game.ids["NOR"].card("shock", 0), String::new(), String::new()];
    assert_eq!(uuids(&game), expected);
    let out = to_cod(&deck, &game.cards, &game.sets, &game.ids);
    assert_eq!(out.uuids["NOR"], [expected[1].clone()]);
    // NOR a real Magic set.
    let mark = toml::from_str("scryfall = { set = 'nor' }").unwrap();
    game.sets.get_mut("NOR").unwrap().extra = mark;
    assert_eq!(uuids(&game), [expected[0].as_str(), "", "", ""]);
}

/// The fixture's real cards as a set called `code` here and `DSK` at
/// Scryfall, and Cockatrice's own database of them: its Oracle makes a card
/// of each side, each with Scryfall's ID of the printing; and each card is
/// in another set too, which the person prefers.
fn magic(code: &str) -> (Game, Database) {
    let page = include_str!("../../tests/fixtures/scryfall/layouts.json");
    let cards = crate::magic_set::scryfall::Page::parse(page).unwrap().data;
    let cards = crate::magic_set::mapped(&cards);
    let mut own = Database::default();
    for card in cards.iter().map(|mapped| &mapped.card) {
        let sides = if card.card_layout().double_faced() { card.face_count() } else { 1 };
        for face in 0..sides {
            let side = card.face(face).unwrap();
            let name = if sides > 1 { side.name } else { cockatrice::exported_name(card, &set("DSK")) };
            let number = card.collector_number.clone().unwrap();
            let printing = |set: &str, uuid: String| Printing {
                name: name.clone(),
                set: set.into(),
                number: number.clone(),
                uuid,
            };
            own.0.entry(name.clone()).or_default().insert(("DSK".into(), number.clone()));
            own.1.extend([printing("OLD", format!("old {number}")), printing("DSK", side.scryfall_id.unwrap())]);
        }
    }
    let mut game = Game { cards: BTreeMap::new(), sets: BTreeMap::new(), ids: BTreeMap::from([ids(code)]) };
    game.cards.extend(cards.into_iter().map(|mapped| (format!("{code}:{}", mapped.file), mapped.card)));
    let extra = toml::from_str("scryfall = { set = 'dsk' }").unwrap();
    game.sets.insert(code.into(), SetMeta { extra, ..set(code) });
    (game, own)
}

#[test]
fn a_magic_sets_cards_show_their_printing_from_cockatrices_own_database() {
    // Called something else here, as when one's own set has the code.
    for code in ["DSK", "DSK2"] {
        let (game, own) = magic(code);
        let all = game.all();
        let read = open(&to_cod(&all, &game.cards, &game.sets, &game.ids).text);
        assert_eq!(read.len(), game.cards.len());
        for lines in [&read, &paste(&game.text(&all).text, &own)] {
            for (line, card) in lines.iter().zip(game.cards.values()) {
                let shown = own.shown(line).unwrap();
                assert_eq!((shown.set.as_str(), &shown.uuid), ("DSK", card.scryfall_id.as_ref().unwrap()), "{line:?}");
            }
        }
        game.comes_back(&all);
        assert!(to_cod(&all, &game.cards, &game.sets, &game.ids).uuids.is_empty(), "nothing to export first");
    }
}

#[test]
fn a_magic_card_without_its_id_and_ones_own_card_with_one_go_by_neither() {
    let (mut game, _) = magic("DSK");
    let all = game.all();
    for card in game.cards.values_mut() {
        card.scryfall_id = None;
    }
    let read = |game: &Game| open(&to_cod(&all, &game.cards, &game.sets, &game.ids).text);
    assert!(read(&game).iter().all(|line| line.uuid.is_empty()), "added before IDs were kept");
    // Copied into a set of one's own by hand, ID and all.
    let (mut game, _) = magic("DSK");
    game.sets.insert("DSK".into(), set("DSK"));
    for (line, key) in read(&game).iter().zip(game.cards.keys()) {
        assert_eq!(line.uuid, game.ids["DSK"].card(key.split_once(':').unwrap().1, 0));
    }
}
