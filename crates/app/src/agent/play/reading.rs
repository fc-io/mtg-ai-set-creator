//! Any deck of the library read for the agent, open or not (the `read_decks`
//! tool): one whole, as a request has the open deck; several side by side,
//! counted by the app; or a line on every deck of a collection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use anyhow::ensure;
use card::decks::{DeckFile, Part, Slot, in_dir};
use card::play::{Pool, split_key};

use super::desk::{Desk, name_in};
use super::{OpenDeck, PlayContext, colors_text, deck_text, list_text};
use crate::agent::tools::{For, some_of};
use crate::deck_view::DeckFacts;
use crate::ui::count;

/// The most decks read at a time.
pub const MOST: usize = 8;
/// The most decks one list has.
const LISTED: usize = 60;
/// The most cards a comparison's lists name, for the model and a person.
const SHARED: usize = 100;
const SHOWN: usize = 12;

/// A deck of the library with what is needed to say what it is.
pub(super) struct Read {
    /// What the library calls it, with its folder and collection.
    pub(super) title: String,
    /// "Burn in Modern".
    pub(super) name: String,
    pub(super) deck: DeckFile,
    pub(super) facts: DeckFacts,
    /// The library as that deck's agent would see it.
    play: PlayContext,
}

impl Read {
    fn pool(&self) -> &Pool {
        &self.play.pool
    }

    /// The mean mana value of its main deck's spells.
    fn mean(&self) -> Option<f64> {
        let (mut sum, mut spells) = (0, 0);
        for line in self.deck.lines(Part::Main).0 {
            let card = self.pool().get(&line.key()).filter(|card| !card::stats::is_land(card));
            sum += card.map_or(0, |card| card.mana_value() * line.count);
            spells += card.map_or(0, |_| line.count);
        }
        (spells > 0).then(|| f64::from(sum) / f64::from(spells))
    }

    /// The copies of each card its main deck and sideboard hold.
    fn held(&self) -> BTreeMap<String, u32> {
        let mut held = BTreeMap::new();
        for part in [Part::Main, Part::Sideboard] {
            for line in self.deck.lines(part).0 {
                *held.entry(line.key()).or_default() += line.count;
            }
        }
        held
    }
}

/// The deck `name` of the library, by its name (with its folder, or its key
/// when several have it).
pub(super) fn read(play: &PlayContext, name: &str) -> anyhow::Result<Read> {
    let mut desk = Desk::on(play);
    let at = desk.deck_called(name)?;
    let (key, deck) = desk.deck_at(at);
    Ok(of_deck(play, &mut desk, key, deck))
}

/// The key of the deck called `name`.
pub fn key_of(play: &PlayContext, name: &str) -> anyhow::Result<String> {
    let mut desk = Desk::on(play);
    let at = desk.deck_called(name)?;
    Ok(desk.deck_at(at).0)
}

fn of_deck(play: &PlayContext, desk: &mut Desk, key: String, deck: DeckFile) -> Read {
    let folder = key.split('/').next().unwrap_or_default().to_owned();
    let pool: Arc<Pool> = desk.pool(&folder, &deck);
    let facts = DeckFacts::of(&key, &deck, &play.sets, &pool, play.collection_in(&folder));
    let own = PlayContext {
        root: play.root.clone(),
        sets: play.sets.clone(),
        collections: play.collections.clone(),
        collection: Some(folder),
        open: Some(OpenDeck::of(key, deck.clone())),
        pool,
        ..Default::default()
    };
    let name = own.open.as_ref().map(|open| own.deck_name(open)).unwrap_or_default();
    let title = own.open.as_ref().map(|open| super::deck_title(&own, open)).unwrap_or_default();
    Read { title, name, deck, facts, play: own }
}

/// A deck to draw cards from.
pub struct Drawn {
    pub title: String,
    pub deck: DeckFile,
    pub pool: Arc<Pool>,
}

impl Drawn {
    pub fn name(&self, slot: &Slot) -> String {
        name_in(&self.pool, slot)
    }

    /// The key (or the basic land's name) of the card of its main deck called
    /// `asked`.
    pub fn held(&self, asked: &str) -> anyhow::Result<String> {
        let fold = |text: &str| card::fold::fold(text.trim()).to_lowercase();
        let wanted = fold(asked);
        for slot in card::odds::copies(&self.deck) {
            let (key, own) = match &slot {
                Slot::Card(key) => (key.clone(), self.pool.get(key)),
                Slot::Basic(index) => (card::decks::basic_name(*index).to_owned(), None),
            };
            let face = |card: &card::Card| card.face_cards().iter().any(|face| fold(&face.name) == wanted);
            if fold(&key) == wanted || fold(&self.name(&slot)) == wanted || own.is_some_and(face) {
                return Ok(key);
            }
        }
        anyhow::bail!("The main deck of {} has no {asked}.", self.title)
    }
}

/// The deck `name`, to draw from.
pub fn drawn(play: &PlayContext, name: &str) -> anyhow::Result<Drawn> {
    let Read { name, deck, play, .. } = read(play, name)?;
    Ok(Drawn { title: name, deck, pool: play.pool })
}

/// What `read_decks` answers for `names`: one deck whole, several compared.
pub fn decks(play: &PlayContext, names: &[String], reader: For) -> anyhow::Result<String> {
    ensure!(names.len() <= MOST, "at most {MOST} decks at a time");
    let mut read_all = Vec::new();
    let mut unread = Vec::new();
    for name in names {
        match read(play, name) {
            Ok(deck) => read_all.push(deck),
            Err(err) if names.len() == 1 => return Err(err),
            Err(err) => unread.push(format!("Not read: {err:#}")),
        }
    }
    let mut seen = BTreeSet::new();
    read_all.retain(|deck| seen.insert(deck.title.clone()));
    let mut out = match (read_all.as_slice(), reader) {
        ([], _) => String::new(),
        ([deck], For::Model) => deck_text(&deck.play, "The deck", true),
        ([deck], For::Person) => shown(deck),
        (several, _) => compared(several, reader),
    };
    if !unread.is_empty() {
        let _ = write!(out, "\n{}", unread.join("\n"));
    }
    Ok(out.trim().to_owned())
}

/// What the decks are called beside each other: by name alone while that
/// tells them apart.
fn short_names(decks: &[Read]) -> Vec<String> {
    let own = |deck: &Read| match deck.name.rsplit_once(" in ") {
        Some((name, _)) => card::decks::base_of(name).to_owned(),
        None => deck.name.clone(),
    };
    let alone = |name: &str| decks.iter().filter(|deck| own(deck).eq_ignore_ascii_case(name)).count() == 1;
    decks.iter().map(|deck| Some(own(deck)).filter(|name| alone(name)).unwrap_or_else(|| deck.name.clone())).collect()
}

/// The decks' numbers side by side, a column each, those every deck has none
/// of left out.
fn figures(decks: &[Read]) -> String {
    let mut out = format!("| | {} |\n|---|{}\n", short_names(decks).join(" | "), "---|".repeat(decks.len()));
    let mut row = |label: &str, value: &dyn Fn(&Read) -> String| {
        let cells: Vec<String> = decks.iter().map(value).collect();
        if cells.iter().any(|cell| cell != "0") {
            let _ = writeln!(out, "| {label} | {} |", cells.join(" | "));
        }
    };
    row("Cards", &|deck| deck.facts.main.to_string());
    row("Lands", &|deck| deck.facts.lands.to_string());
    row("Average mana value", &|deck| deck.mean().map_or_else(|| "–".into(), |mean| format!("{mean:.2}")));
    for value in 0..7 {
        let label = format!("Mana value {value}{}", if value == 6 { "+" } else { "" });
        row(&label, &|deck| deck.facts.curve[value].to_string());
    }
    for (ix, color) in ["White", "Blue", "Black", "Red", "Green", "Colorless"].into_iter().enumerate() {
        row(color, &|deck| deck.facts.colors[ix].to_string());
    }
    row("Creatures", &|deck| deck.facts.creatures.to_string());
    row("Other spells", &|deck| deck.facts.main.saturating_sub(deck.facts.lands + deck.facts.creatures).to_string());
    row("Sideboard", &|deck| deck.facts.sideboard.to_string());
    out
}

/// A deck's numbers in one line, in the order [`figures`] has them.
fn in_a_line(deck: &Read) -> String {
    let facts = &deck.facts;
    let curve: Vec<String> = (facts.curve.iter().enumerate())
        .filter(|(_, n)| **n > 0)
        .map(|(value, n)| format!("{n} at {value}{}", if value == 6 { "+" } else { "" }))
        .collect();
    let mean = deck.mean().map(|mean| format!("average mana value {mean:.2} ({}), ", curve.join(", ")));
    format!(
        "{}, {}, {}{}, {}, {}",
        count(facts.main, "card", "cards"),
        count(facts.lands, "land", "lands"),
        mean.unwrap_or_default(),
        colors_text(&facts.colors),
        count(facts.creatures, "creature", "creatures"),
        count(facts.main.saturating_sub(facts.lands + facts.creatures), "other spell", "other spells"),
    )
}

/// Several decks side by side, the differences first: their numbers, the
/// cards more than one has, then those only one has. For the model each by
/// its key, all of them, with what else there is to say of each deck.
fn compared(decks: &[Read], reader: For) -> String {
    let names = short_names(decks);
    let mut out = match reader {
        For::Model => format!("# The decks compared, counted by the app\n{}", figures(decks)),
        // A column a deck fits the chat's width for two of them.
        For::Person if decks.len() == 2 => figures(decks),
        For::Person => {
            decks.iter().zip(&names).map(|(deck, name)| format!("- **{name}:** {}\n", in_a_line(deck))).collect()
        }
    };
    // By key for the model, by name for a person: another set's printing of a
    // card is the same card to them.
    let called = |deck: &Read, key: &str| {
        let name = name_in(deck.pool(), &Slot::Card(key.to_owned()));
        if reader == For::Model { format!("{key} {name}") } else { name }
    };
    let held: Vec<BTreeMap<String, u32>> = decks
        .iter()
        .map(|deck| {
            let mut held = BTreeMap::new();
            for (key, count) in deck.held() {
                *held.entry(called(deck, &key)).or_default() += count;
            }
            held
        })
        .collect();
    let most = if reader == For::Model { SHARED } else { SHOWN };
    let every: BTreeSet<&String> = held.iter().flat_map(|held| held.keys()).collect();
    let shared: Vec<String> = every
        .iter()
        .filter(|name| held.iter().filter(|held| held.contains_key(**name)).count() > 1)
        .map(|name| {
            let counts = held.iter().map(|held| held.get(*name).copied().unwrap_or_default().to_string());
            format!("{name} ({})", counts.collect::<Vec<_>>().join(" / "))
        })
        .collect();
    let both = if decks.len() == 2 { "In both" } else { "In more than one" };
    let _ = match shared.is_empty() {
        true => writeln!(out, "\n**{both}:** no cards but basic lands."),
        false => writeln!(out, "\n**{both}** ({}): {}", names.join(" / "), some_of(&shared, most)),
    };
    for (ix, own) in held.iter().enumerate() {
        let alone = own.iter().filter(|(name, _)| held.iter().filter(|held| held.contains_key(*name)).count() == 1);
        let mut alone: Vec<(&String, &u32)> = alone.collect();
        alone.sort_by_key(|(name, count)| (std::cmp::Reverse(**count), *name));
        let alone: Vec<String> = alone.into_iter().map(|(name, count)| format!("{count} {name}")).collect();
        let _ = match alone.is_empty() {
            true => writeln!(out, "\n**Only in {}:** nothing.", names[ix]),
            false => writeln!(out, "\n**Only in {}:** {}", names[ix], some_of(&alone, most)),
        };
    }
    for (deck, name) in decks.iter().zip(&names) {
        let checks = checks(&deck.facts);
        if reader == For::Person {
            if !checks.is_empty() {
                let _ = writeln!(out, "\n**To look at in {name}:** {}", some_of(&checks, 3));
            }
            continue;
        }
        let _ = write!(out, "\n# {}\n{}", deck.title, list_text(&deck.play, &deck.deck, false));
        let notes = &deck.deck.notes;
        if !notes.trim().is_empty() {
            let _ = writeln!(out, "Its notes: {}", super::cut(&notes.trim().replace('\n', " / "), 600));
        }
        if !checks.is_empty() {
            let _ = writeln!(out, "The app's checks: {}", checks.join("; "));
        }
    }
    out
}

/// One deck for a person: its numbers, its lists by name, notes and checks.
fn shown(deck: &Read) -> String {
    let (facts, own) = (&deck.facts, &deck.deck);
    let spells = facts.main.saturating_sub(facts.lands + facts.creatures);
    let mean = deck.mean().map(|mean| format!(" Average mana value {mean:.2}.")).unwrap_or_default();
    let mut out = format!(
        "**{}**\n\n{}: {}, {}, {}.{mean} Colors: {}.\n",
        deck.name,
        count(facts.main, "card", "cards"),
        count(facts.lands, "land", "lands"),
        count(facts.creatures, "creature", "creatures"),
        count(spells, "other spell", "other spells"),
        colors_text(&facts.colors),
    );
    for part in Part::ALL {
        let mut cards: Vec<String> = Vec::new();
        for line in own.lines(part).0 {
            cards.push(format!("{} {}", line.count, name_in(deck.pool(), &Slot::Card(line.key()))));
        }
        cards.extend(super::basics_text(own.basics_of(part)));
        if !cards.is_empty() {
            let _ = writeln!(out, "\n**{}** ({}): {}", part.title(), own.part_count(part), some_of(&cards, 40));
        }
    }
    if !own.notes.trim().is_empty() {
        let _ = writeln!(out, "\n**Notes:** {}", super::cut(own.notes.trim(), 600));
    }
    let checks = checks(facts);
    if !checks.is_empty() {
        let _ = writeln!(out, "\n**To look at:** {}", some_of(&checks, 5));
    }
    out
}

fn checks(facts: &DeckFacts) -> Vec<String> {
    facts.illegal.iter().map(|illegal| illegal.message.clone()).chain(facts.hints.iter().cloned()).collect()
}

/// A line on each deck of the collection called `collection`, or of the whole
/// library: which are too small, flagged or not legal.
pub fn every(play: &PlayContext, collection: Option<&str>, reader: For) -> anyhow::Result<String> {
    let mut desk = Desk::on(play);
    let folder = match collection {
        Some(name) => Some(desk.collection(Some(name)).map(|at| desk.collections[at].folder.clone())?),
        None => None,
    };
    let own = |key: &str| folder.as_deref().is_none_or(|folder| split_key(key).is_some_and(|(own, _)| own == folder));
    let listed: Vec<_> = play.decks.iter().filter(|deck| own(&deck.key)).collect();
    let mut out = format!("{}\n\n", count(listed.len(), "deck", "decks"));
    out.push_str(match reader {
        For::Model => {
            "| Deck | Main deck | Sideboard | Lands | Spells by color | The app's checks |\n|---|---|---|---|---|---|\n"
        }
        For::Person => "| Deck | Cards | To look at |\n|---|---|---|\n",
    });
    let one = play.collections.len() < 2 || folder.is_some();
    for listed in listed.iter().take(LISTED) {
        let Some((folder, stem)) = split_key(&listed.key) else { continue };
        let name = in_dir(card::decks::dir_of(stem), &listed.name);
        let place = play.collection_in(folder).map_or(folder, |collection| &collection.name);
        let deck = match desk.library.deck(&listed.key) {
            Ok(deck) => deck,
            Err(err) => {
                let gap = if reader == For::Model { " | | |" } else { "" };
                let _ = writeln!(out, "| {name} in {place} | |{gap} it doesn't read: {err:#} |");
                continue;
            }
        };
        let flag = if listed.flagged { "FLAGGED for review; " } else { "" };
        let read = of_deck(play, &mut desk, listed.key.clone(), deck);
        let checks = checks(&read.facts);
        if reader == For::Person {
            let place = if one { String::new() } else { format!(" in {place}") };
            let mut notes = checks;
            if listed.flagged {
                notes.insert(0, "Flagged for review".into());
            }
            let notes = if notes.is_empty() { "Fine".into() } else { some_of(&notes, 3) };
            let _ = writeln!(out, "| {name}{place} | {} | {notes} |", read.facts.main);
            continue;
        }
        let _ = writeln!(
            out,
            "| {name} in {place} | {} | {} | {} | {} | {flag}{} |",
            read.facts.main,
            read.facts.sideboard,
            read.facts.lands,
            colors_text(&read.facts.colors),
            if checks.is_empty() { "fine".to_owned() } else { checks.join("; ") }
        );
    }
    if listed.len() > LISTED {
        let _ = writeln!(out, "… and {} more: ask for one collection", listed.len() - LISTED);
    }
    Ok(out)
}

/// The decks `message` names that no tab has, whole, for a request that has
/// no lookup tools; two at the most, the longest names first.
pub fn named(play: &PlayContext, message: &str) -> String {
    let shown: BTreeSet<&str> = play.open.iter().chain(&play.tabs).map(|open| open.key.as_str()).collect();
    let mut named: Vec<&super::Listed> = play
        .decks
        .iter()
        .filter(|deck| !shown.contains(deck.key.as_str()) && card::lore::mentions(message, &deck.name))
        .collect();
    named.sort_by_key(|deck| std::cmp::Reverse(deck.name.chars().count()));
    let mut out = String::new();
    for deck in named.into_iter().take(2) {
        if let Ok(read) = read(play, &deck.key) {
            let text = deck_text(&read.play, "A deck the message names", true);
            out.push_str(&text);
        }
    }
    out
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
