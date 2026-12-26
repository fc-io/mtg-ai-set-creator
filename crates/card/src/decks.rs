//! Constructed decks: `decks/<stem>.toml` in a set (or in any folder of
//! decks that belongs to no set), written by hand or by the deck builder.
//! A deck names cards by id ([`crate::card_ids`]) with a count in front, as
//! a print run's lists do (`4 shock`); a card of another set carries that
//! set's code (`2 SWE:shock`); and it may add ordinary basic lands.
//! The cards are read when a deck is opened or shuffled up for a game,
//! so a deck follows its cards as they change; a game freezes them.
//!
//! Sixty cards, four copies and a fifteen-card sideboard are what
//! [`check`] hints at, never what saving or playing requires.
//!
//! The deck builder keeps where it shows each card in `[layout]`
//! ([`DeckLayout`]): each area's sort and, when arranged by hand, its
//! columns. The lists stay the truth for what the deck holds, in the
//! layout's order. The file format: `docs/deck-format.md`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::draft::deck::BASICS;
use crate::game::setup;
use crate::{Card, stats};

/// The folder the decks live in, beside `drafts/` and `games/`.
pub const DIR: &str = "decks";
pub const MIN_MAIN: usize = 60;
pub const MAX_COPIES: u32 = 4;
pub const MAX_SIDEBOARD: usize = 15;
/// The most copies one line, or added basics of one type, may ask for.
pub const MAX_COUNT: u32 = 250;
/// The longest name a deck is given when it is made or renamed, in bytes.
pub const MAX_NAME: usize = 200;
const MAX_LINES: usize = 500;

const HEADER: &str = "# A constructed deck for Play Mode. Each line is a count and a card: its set's\n# code and its id, its file name in card/ without .toml (2 SWE:shock). main is\n# the main deck, interest the cards of interest. [basics] are ordinary lands.\n";

/// Ordinary basic lands that aren't cards of the set, as a draft build's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basics {
    #[serde(default)]
    pub plains: u32,
    #[serde(default)]
    pub island: u32,
    #[serde(default)]
    pub swamp: u32,
    #[serde(default)]
    pub mountain: u32,
    #[serde(default)]
    pub forest: u32,
}

impl Basics {
    /// In WUBRG order, as [`BASICS`].
    pub fn counts(self) -> [u32; 5] {
        [self.plains, self.island, self.swamp, self.mountain, self.forest]
    }

    pub fn from_counts(n: [u32; 5]) -> Self {
        Basics { plains: n[0], island: n[1], swamp: n[2], mountain: n[3], forest: n[4] }
    }

    pub fn total(self) -> usize {
        self.counts().iter().map(|&n| n as usize).sum()
    }

    fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// One line of a list: copies of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub count: u32,
    /// The code of the set the card is from, when it isn't the set the
    /// deck lives in: `SWE:shock`, as the agent's `@SWE:` references.
    pub set: Option<String>,
    /// The card's id in its set.
    pub card: String,
}

fn is_code(code: &str) -> bool {
    (1..=16).contains(&code.len()) && code.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl Line {
    /// Reads `4 shock`, `4x shock`, `shock` (one copy) or `2 SWE:shock`.
    pub fn parse(line: &str) -> Result<Line, String> {
        let line = line.trim();
        let (first, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(a, b)| (a, b.trim()));
        let digits = first.strip_suffix(['x', 'X']).unwrap_or(first);
        let (count, name) = match digits.parse::<u32>() {
            Ok(count) if !rest.is_empty() => (count, rest),
            _ => (1, line),
        };
        if count == 0 || count > MAX_COUNT {
            return Err(format!("\"{line}\": a count is 1 to {MAX_COUNT}"));
        }
        let (set, card) = match name.split_once(':') {
            Some((code, card)) if is_code(code) => (Some(code.to_owned()), card),
            Some(_) => return Err(format!("\"{line}\" doesn't start with a set code")),
            None => (None, name),
        };
        let card = card.strip_suffix(".toml").unwrap_or(card);
        // A card in a subfolder may go by its path there: `red/bolt`.
        if card.is_empty()
            || card.contains(['\\', ':', '\0'])
            || card.split('/').any(|part| part.is_empty() || part.starts_with('.'))
            || card.contains(char::is_whitespace)
        {
            return Err(format!("\"{line}\" is not a count and a card id"));
        }
        Ok(Line { count, set, card: card.to_owned() })
    }

    /// A line for `count` copies of the card a [`key`](Line::key) names.
    pub fn of(key: &str, count: u32) -> Line {
        let (set, card) = match key.split_once(':') {
            Some((code, card)) => (Some(code.to_owned()), card),
            None => (None, key),
        };
        Line { count, set, card: card.to_owned() }
    }

    /// What the card goes by in a pool of cards ([`pool`]): `shock`, or
    /// `SWE:shock` for a card of another set.
    pub fn key(&self) -> String {
        match &self.set {
            Some(code) => format!("{code}:{}", self.card),
            None => self.card.clone(),
        }
    }

    fn text(&self) -> String {
        format!("{} {}", self.count, self.key())
    }
}

/// A pool key as a game's card stem. A stem is path-like, so another
/// set's card goes under a synthetic prefix instead of `CODE:`.
pub fn stem_for(key: &str) -> String {
    match key.split_once(':') {
        Some((code, card)) => format!("{}set/{code}/{card}", crate::game::SYNTHETIC),
        None => key.to_owned(),
    }
}

/// The cards decks may name. `home` is the set the decks live in, whose
/// cards go by their plain ids; each of `others` is another set with the
/// code its cards are prefixed with. Cards are frozen as a game keeps them.
pub fn pool(home: Option<&Path>, others: &[(String, PathBuf)]) -> BTreeMap<String, Card> {
    let mut cards = home.map(setup::set).unwrap_or_default();
    for (code, root) in others {
        if is_code(code) {
            cards.extend(setup::set(root).into_iter().map(|(id, card)| (format!("{code}:{id}"), card)));
        }
    }
    cards
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeckFile {
    #[serde(default)]
    pub name: String,
    /// What the deck is trying to do. A bot playing it is told this.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// `4 shock`: see [`Line`].
    #[serde(default)]
    pub main: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sideboard: Vec<String>,
    /// Cards of interest: cards to keep in mind for the deck, neither
    /// played nor in the sideboard. Lines as `main`'s.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interest: Vec<String>,
    #[serde(default, skip_serializing_if = "Basics::is_empty")]
    pub basics: Basics,
    /// Ordinary basic lands in the sideboard, as `basics` in the main deck.
    #[serde(default, rename = "sideboard_basics", skip_serializing_if = "Basics::is_empty")]
    pub side_basics: Basics,
    /// Ordinary basic lands among the cards of interest.
    #[serde(default, skip_serializing_if = "Basics::is_empty")]
    pub interest_basics: Basics,
    /// Where the deck builder shows each card ([`DeckLayout`]).
    #[serde(default, skip_serializing_if = "DeckLayout::is_empty")]
    pub layout: DeckLayout,
    /// Fields this version doesn't know are kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

/// Which of a deck's three lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Main,
    Sideboard,
    /// Cards of interest ([`DeckFile::interest`]).
    Interest,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Main, Part::Sideboard, Part::Interest];

    /// What the deck's sections are called: "Main Deck", "Sideboard",
    /// "Cards of Interest".
    pub fn title(self) -> &'static str {
        match self {
            Part::Main => "Main Deck",
            Part::Sideboard => "Sideboard",
            Part::Interest => "Cards of Interest",
        }
    }

    /// Its list's key in the file: `main`, `sideboard`, `interest`.
    pub fn key(self) -> &'static str {
        match self {
            Part::Main => "main",
            Part::Sideboard => "sideboard",
            Part::Interest => "interest",
        }
    }
}

impl DeckFile {
    pub fn named(name: impl Into<String>) -> Self {
        DeckFile { name: name.into(), ..DeckFile::default() }
    }

    pub fn parse(text: &str) -> Result<DeckFile> {
        let deck: DeckFile = toml::from_str(text)?;
        ensure!(Part::ALL.iter().all(|&part| deck.list(part).len() <= MAX_LINES), "That deck has too many lines.");
        ensure!(
            Part::ALL.iter().all(|&part| deck.basics_of(part).counts().iter().all(|&n| n <= MAX_COUNT)),
            "Too many added basic lands."
        );
        Ok(deck)
    }

    pub fn to_toml(&self) -> String {
        format!("{HEADER}{}", toml::to_string_pretty(self).unwrap_or_default())
    }

    /// The deck as its file holds it once written: what [`Self::parse`]
    /// reads back from [`Self::to_toml`] (a sorted area without columns,
    /// an entry of a newer version where it goes back). What an editor
    /// remembers of its last write, to tell another's from its own.
    pub fn as_written(&self) -> DeckFile {
        DeckFile::parse(&self.to_toml()).unwrap_or_else(|_| self.clone())
    }

    /// The deck called `name` with the edits that couldn't be saved when
    /// its editor went, as it is kept in the archive: "Burn (unsaved
    /// edits)", within [`MAX_NAME`] bytes.
    pub fn unsaved_name(name: &str) -> String {
        let suffix = " (unsaved edits)";
        let room = MAX_NAME - suffix.len();
        format!("{}{suffix}", name[..name.floor_char_boundary(room)].trim_end())
    }

    /// Whether `self` and `other` are written as the same file. Unlike
    /// `==`, a field of a newer version holding `nan` is the same as itself.
    pub fn same_file(&self, other: &DeckFile) -> bool {
        self.to_toml() == other.to_toml()
    }

    fn list(&self, part: Part) -> &Vec<String> {
        match part {
            Part::Main => &self.main,
            Part::Sideboard => &self.sideboard,
            Part::Interest => &self.interest,
        }
    }

    fn list_mut(&mut self, part: Part) -> &mut Vec<String> {
        match part {
            Part::Main => &mut self.main,
            Part::Sideboard => &mut self.sideboard,
            Part::Interest => &mut self.interest,
        }
    }

    /// The added basics of a part: `[basics]` are the main deck's.
    pub fn basics_of(&self, part: Part) -> Basics {
        match part {
            Part::Main => self.basics,
            Part::Sideboard => self.side_basics,
            Part::Interest => self.interest_basics,
        }
    }

    fn basics_mut(&mut self, part: Part) -> &mut Basics {
        match part {
            Part::Main => &mut self.basics,
            Part::Sideboard => &mut self.side_basics,
            Part::Interest => &mut self.interest_basics,
        }
    }

    /// A list as written, lines that don't read included.
    pub fn list_text(&self, part: Part) -> &[String] {
        self.list(part)
    }

    /// A list's lines that read, in order, with the same card's lines
    /// added up; and the lines that don't read, as messages. Linear in the
    /// list: a card's first line is found by its key.
    pub fn lines(&self, part: Part) -> (Vec<Line>, Vec<String>) {
        let (mut lines, mut problems) = (Vec::<Line>::new(), Vec::new());
        let mut first: HashMap<String, usize> = HashMap::new();
        for text in self.list(part) {
            match Line::parse(text) {
                Ok(line) => match first.entry(line.key()) {
                    std::collections::hash_map::Entry::Occupied(at) => {
                        let old = &mut lines[*at.get()];
                        old.count = old.count.saturating_add(line.count).min(MAX_COUNT);
                    }
                    std::collections::hash_map::Entry::Vacant(at) => {
                        at.insert(lines.len());
                        lines.push(line);
                    }
                },
                Err(problem) => problems.push(problem),
            }
        }
        (lines, problems)
    }

    /// How many copies of each card (by pool key) a list holds.
    pub fn counts(&self, part: Part) -> HashMap<String, u32> {
        self.lines(part).0.into_iter().map(|line| (line.key(), line.count)).collect()
    }

    /// How many copies of a card (by pool key) a list holds. Reads the
    /// list: to count many cards, take [`Counts::of`] once.
    pub fn count_of(&self, part: Part, key: &str) -> u32 {
        self.lines(part).0.iter().find(|l| l.key() == key).map_or(0, |l| l.count)
    }

    /// Sets a card's copies in a list: zero removes it, a new card goes
    /// last. Lines that don't read are left alone.
    pub fn set_count(&mut self, part: Part, key: &str, count: u32) {
        let count = count.min(MAX_COUNT);
        let list = self.list_mut(part);
        let is_card = |text: &String| Line::parse(text).is_ok_and(|l| l.key() == key);
        let first = list.iter().position(is_card);
        let mut index = 0;
        list.retain(|text| {
            let keep = !is_card(text) || (Some(index) == first && count > 0);
            index += 1;
            keep
        });
        match first {
            Some(at) if count > 0 => list[at] = Line::of(key, count).text(),
            None if count > 0 && list.len() < MAX_LINES => list.push(Line::of(key, count).text()),
            _ => {}
        }
    }

    /// One copy more or fewer.
    pub fn add(&mut self, part: Part, key: &str, delta: i32) {
        let count = self.count_of(part, key).saturating_add_signed(delta);
        self.set_count(part, key, count);
    }

    /// Cards in the main deck, added basics included.
    pub fn main_count(&self) -> usize {
        self.part_count(Part::Main)
    }

    /// Cards in the sideboard, its added basics included.
    pub fn sideboard_count(&self) -> usize {
        self.part_count(Part::Sideboard)
    }

    /// Cards in a part, its added basics included.
    pub fn part_count(&self, part: Part) -> usize {
        self.lines(part).0.iter().map(|l| l.count as usize).sum::<usize>() + self.basics_of(part).total()
    }
}

#[path = "decks_layout.rs"]
mod layout;
pub use layout::{Area, DeckLayout, FREE_STEP, MAX_COLUMNS, Slot, Sort, heading};

/// How many copies each card and each stack of a deck stand for, worked
/// out once: the deck builder takes them when the deck changes, not for
/// each card it draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    main: HashMap<String, u32>,
    sideboard: HashMap<String, u32>,
    interest: HashMap<String, u32>,
    basics: [Basics; 3],
}

impl Counts {
    pub fn of(deck: &DeckFile) -> Counts {
        Counts {
            main: deck.counts(Part::Main),
            sideboard: deck.counts(Part::Sideboard),
            interest: deck.counts(Part::Interest),
            basics: Part::ALL.map(|part| deck.basics_of(part)),
        }
    }

    /// A card's copies in `part`, by pool key ([`DeckFile::count_of`]).
    pub fn get(&self, part: Part, key: &str) -> u32 {
        let counts = match part {
            Part::Main => &self.main,
            Part::Sideboard => &self.sideboard,
            Part::Interest => &self.interest,
        };
        counts.get(key).copied().unwrap_or(0)
    }

    /// What a stack in `part` stands for ([`DeckFile::stack_count`]).
    pub fn stack(&self, part: Part, slot: &Slot) -> u32 {
        match slot {
            Slot::Card(key) => self.get(part, key),
            Slot::Basic(index) => self.basics[part as usize].counts()[index % BASICS.len()],
        }
    }
}

/// A card a deck may hold any number of.
fn unlimited(card: &Card) -> bool {
    stats::is_basic_land(card)
        || card
            .rules_text
            .as_deref()
            .is_some_and(|t| t.to_lowercase().contains("a deck can have any number of cards named"))
}

/// What kind of hint a [`Hint`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HintKind {
    /// A line that isn't a count and a card.
    Line,
    /// No card of the sets the deck may name.
    Unknown,
    Token,
    /// More than [`MAX_COPIES`] of a card.
    Copies,
    /// Fewer than [`MIN_MAIN`] cards in the main deck.
    MainSize,
    /// More than [`MAX_SIDEBOARD`] cards in the sideboard.
    SideboardSize,
}

/// Something a constructed deck usually respects and this one doesn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub kind: HintKind,
    /// The card it is about, by key.
    pub card: Option<String>,
    pub message: String,
}

/// [`check_kinds`]' messages.
pub fn check(deck: &DeckFile, cards: &BTreeMap<String, Card>) -> Vec<String> {
    check_kinds(deck, cards).into_iter().map(|hint| hint.message).collect()
}

/// What a constructed deck usually respects and this one doesn't, as
/// hints. `cards` are those the deck may name ([`pool`]).
pub fn check_kinds(deck: &DeckFile, cards: &BTreeMap<String, Card>) -> Vec<Hint> {
    let mut hints = Vec::new();
    let mut hint = |kind, card: Option<&str>, message| {
        hints.push(Hint { kind, card: card.map(str::to_owned), message });
    };
    let mut copies = BTreeMap::<String, u32>::new();
    for part in Part::ALL {
        let (lines, problems) = deck.lines(part);
        for problem in problems {
            hint(HintKind::Line, None, problem);
        }
        for line in lines {
            let key = line.key();
            match cards.get(&key) {
                None => hint(HintKind::Unknown, Some(&key), format!("No card \"{key}\" in the sets this deck uses.")),
                Some(card) if setup::is_token(card) => {
                    hint(HintKind::Token, Some(&key), format!("{} is a token.", card.full_name()))
                }
                // Cards of interest aren't played: no copies to count.
                Some(_) if part == Part::Interest => {}
                Some(_) => *copies.entry(key).or_default() += line.count,
            }
        }
    }
    for (key, n) in copies {
        let card = &cards[&key];
        if n > MAX_COPIES && !unlimited(card) {
            let message = format!("{n} copies of {}: the usual limit is {MAX_COPIES}.", card.full_name());
            hint(HintKind::Copies, Some(&key), message);
        }
    }
    let main = deck.main_count();
    if main < MIN_MAIN {
        let message = format!("The main deck has {main} cards: a constructed deck usually has at least {MIN_MAIN}.");
        hint(HintKind::MainSize, None, message);
    }
    let side = deck.sideboard_count();
    if side > MAX_SIDEBOARD {
        let message = format!("The sideboard has {side} cards: the usual limit is {MAX_SIDEBOARD}.");
        hint(HintKind::SideboardSize, None, message);
    }
    hints
}

/// The colors of mana a land makes: by its basic land types (or name), or
/// what its rules text says it adds ("any color": every one).
fn land_colors(card: &Card) -> [bool; 5] {
    let types = card.type_line.as_deref().unwrap_or_default();
    let mut colors = BASICS.map(|name| {
        types.split(|c: char| !c.is_alphanumeric()).any(|word| word.eq_ignore_ascii_case(name))
            || card.name.eq_ignore_ascii_case(name)
    });
    let rules = card.rules_text.as_deref().unwrap_or_default().to_ascii_lowercase();
    for sentence in rules.split(['.', '\n']) {
        if let Some((_, output)) = sentence.split_once("add ") {
            if output.contains("any color") || output.contains("any one color") {
                return [true; 5];
            }
            for color in crate::mana::colors(output) {
                colors[color as usize] = true;
            }
        }
    }
    colors
}

/// Added basics that make the main deck `size` cards (60) with its other
/// cards, as the draft's builder suggests lands: a color the spells ask
/// for that no land makes yet comes first, then each land goes to the
/// color with the most colored mana symbols per land making it (a hybrid
/// symbol counting for the color it needs more). A deck already that big
/// gets none; one without colored symbols keeps the basics it has.
pub fn suggest_basics(deck: &DeckFile, cards: &BTreeMap<String, Card>, size: usize) -> Basics {
    use crate::mana::SymbolKind;
    let (mut demand, mut sources, mut hybrid, mut others) = ([0usize; 5], [0usize; 5], Vec::new(), 0);
    for line in deck.lines(Part::Main).0 {
        let n = line.count as usize;
        others += n;
        let Some(card) = cards.get(&line.key()) else { continue };
        if stats::is_land(card) {
            for (count, makes) in sources.iter_mut().zip(land_colors(card)) {
                *count += n * usize::from(makes);
            }
            continue;
        }
        for symbol in crate::mana::symbols(&card.colour_costs()) {
            match symbol.kind() {
                SymbolKind::Color(color) => demand[color as usize] += n,
                SymbolKind::Hybrid(a, b) => hybrid.push(((a as usize, b as usize), n)),
                _ => {}
            }
        }
    }
    for ((a, b), n) in hybrid {
        let i = if (demand[a], sources[a]) >= (demand[b], sources[b]) { a } else { b };
        demand[i] += n;
    }
    if demand.iter().all(|&d| d == 0) {
        return deck.basics;
    }
    let mut basics = [0u32; 5];
    for _ in others..size {
        let i = (0..5)
            .filter(|&i| demand[i] > 0)
            .max_by_key(|&i| (sources[i] == 0, demand[i] * 1000 / (2 * sources[i] + 1), std::cmp::Reverse(i)))
            .unwrap_or(0);
        sources[i] += 1;
        basics[i] += 1;
    }
    Basics::from_counts(basics)
}

/// The main deck as the table shuffles it up: the pool's cards as they
/// are now, plus the added basics. A line naming no card is an error
/// here, where [`check`] only hints.
pub fn to_game_deck(deck: &DeckFile, cards: &BTreeMap<String, Card>) -> Result<setup::Deck> {
    let (lines, problems) = deck.lines(Part::Main);
    if let Some(problem) = problems.first() {
        bail!("{problem}");
    }
    let mut out =
        setup::Deck { name: deck.name.clone(), brief: deck.notes.trim().to_owned(), ..setup::Deck::default() };
    for line in lines {
        let key = line.key();
        let card = cards.get(&key).with_context(|| format!("No card \"{key}\" in the sets this deck uses."))?;
        let stem = stem_for(&key);
        out.cards.insert(stem.clone(), card.clone());
        out.stems.extend(std::iter::repeat_n(stem, line.count as usize));
    }
    for (index, count) in deck.basics.counts().into_iter().enumerate() {
        let (stem, card) = setup::basic(index);
        if count > 0 {
            out.cards.insert(stem.clone(), card);
        }
        out.stems.extend(std::iter::repeat_n(stem, count as usize));
    }
    ensure!(!out.stems.is_empty(), "That deck has no cards.");
    Ok(out)
}

/// The name an added basic goes by: `Plains` … `Forest`.
pub fn basic_name(index: usize) -> &'static str {
    BASICS[index % BASICS.len()]
}

fn check_stem(stem: &str) -> Result<()> {
    ensure!(
        !stem.is_empty()
            && stem.len() <= 96
            && !stem.starts_with('.')
            && !stem.contains(['/', '\\', ':', '\0'])
            && stem != ".."
            && stem.trim() == stem,
        "Invalid deck file name: {stem}"
    );
    ensure!(!crate::platform::is_device_name(stem), "Reserved deck file name: {stem}");
    Ok(())
}

/// `<set>/decks/<stem>.toml`.
pub fn path(root: &Path, stem: &str) -> PathBuf {
    root.join(DIR).join(format!("{stem}.toml"))
}

/// The deck a path in the set is, if it is one.
pub fn stem_of(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root.join(DIR)).ok()?;
    let name = rel.to_str()?.strip_suffix(".toml")?;
    check_stem(name).ok().map(|()| name.to_owned())
}

/// The set's deck files by stem, sorted.
pub fn stems(root: &Path) -> Vec<String> {
    let mut stems: Vec<String> = std::fs::read_dir(root.join(DIR))
        .into_iter()
        .flatten()
        .filter_map(|entry| stem_of(root, &entry.ok()?.path()))
        .collect();
    stems.sort_by_key(|s| s.to_lowercase());
    stems
}

pub fn read(root: &Path, stem: &str) -> Result<DeckFile> {
    check_stem(stem)?;
    let file = path(root, stem);
    let meta = file.symlink_metadata().with_context(|| format!("Missing {DIR}/{stem}.toml"))?;
    ensure!(meta.is_file() && meta.len() <= 1 << 20, "{DIR}/{stem}.toml is not a deck file");
    let text = std::fs::read_to_string(&file).with_context(|| format!("Cannot read {DIR}/{stem}.toml"))?;
    DeckFile::parse(&text).with_context(|| format!("Cannot read {DIR}/{stem}.toml"))
}

pub fn write(root: &Path, stem: &str, deck: &DeckFile) -> Result<()> {
    check_stem(stem)?;
    crate::links::create_dir_all(&root.join(DIR))?;
    crate::project::atomic_write(&path(root, stem), &deck.to_toml())
        .with_context(|| format!("Cannot save {DIR}/{stem}.toml"))
}

/// A file stem for a new deck called `name` that no deck has yet, and
/// that every platform can save: a deck called "Con" is `con_deck`, as
/// `con` is a device on Windows ([`crate::platform::is_device_name`],
/// [`crate::fold::slug`]).
pub fn new_stem(root: &Path, name: &str) -> String {
    let slug = crate::fold::slug(name, '_', "deck");
    let base =
        if check_stem(&slug).is_ok() || crate::platform::is_device_name(&slug) { slug } else { "deck".to_owned() };
    let taken = stems(root);
    let usable = |stem: &String| check_stem(stem).is_ok() && !taken.iter().any(|t| t.eq_ignore_ascii_case(stem));
    std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(usable).unwrap_or(base)
}

#[cfg(test)]
#[path = "decks_tests.rs"]
mod tests;
