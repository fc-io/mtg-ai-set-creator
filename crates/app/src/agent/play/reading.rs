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
use crate::deck_view::DeckFacts;

/// The most decks read at a time.
pub const MOST: usize = 8;
/// The most decks one list has.
const LISTED: usize = 60;
/// The most cards a comparison's lists name.
const SHARED: usize = 40;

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
pub fn decks(play: &PlayContext, names: &[String]) -> anyhow::Result<String> {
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
    let mut out = match read_all.as_slice() {
        [] => String::new(),
        [deck] => deck_text(&deck.play, "The deck", true),
        several => compared(several),
    };
    if !unread.is_empty() {
        let _ = write!(out, "\n{}", unread.join("\n"));
    }
    Ok(out.trim().to_owned())
}

/// Several decks side by side, then each one's list, by name.
fn compared(decks: &[Read]) -> String {
    let mut out = String::from(
        "# The decks compared, counted by the app\n| Deck | Main deck | Sideboard | Lands | Creatures | Other spells | \
         Mean mana value | Spells by mana value 0, 1, … 6+ | Spells by color |\n|---|---|---|---|---|---|---|---|---|\n",
    );
    for deck in decks {
        let facts = &deck.facts;
        let curve: Vec<String> = facts.curve.iter().map(usize::to_string).collect();
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            deck.name,
            facts.main,
            facts.sideboard,
            facts.lands,
            facts.creatures,
            facts.main.saturating_sub(facts.lands + facts.creatures),
            deck.mean().map_or_else(|| "none".into(), |mean| format!("{mean:.2}")),
            curve.join(" "),
            colors_text(&facts.colors),
        );
    }
    let held: Vec<BTreeMap<String, u32>> = decks.iter().map(Read::held).collect();
    let every: BTreeSet<&String> = held.iter().flat_map(|held| held.keys()).collect();
    let name = |key: &str| {
        let pool = decks.iter().map(Read::pool).find(|pool| pool.get(key).is_some());
        format!("{key} {}", name_in(pool.unwrap_or(decks[0].pool()), &Slot::Card(key.to_owned())))
    };
    let shared: Vec<&String> =
        every.into_iter().filter(|key| held.iter().filter(|held| held.contains_key(*key)).count() > 1).collect();
    match shared.is_empty() {
        true => out.push_str("\nNo card is in two of them (basic lands aside).\n"),
        false => {
            let _ = writeln!(out, "\nCards in two or more of them ({}), copies in each in that order:", shared.len());
            for key in shared.iter().take(SHARED) {
                let counts: Vec<String> =
                    held.iter().map(|held| held.get(*key).copied().unwrap_or_default().to_string()).collect();
                let _ = writeln!(out, "- {}: {}", name(key), counts.join(", "));
            }
            if shared.len() > SHARED {
                let _ = writeln!(out, "- … and {} more", shared.len() - SHARED);
            }
        }
    }
    for deck in decks {
        let _ = write!(out, "\n# {}\n{}", deck.title, list_text(&deck.play, &deck.deck, false));
        let notes = &deck.deck.notes;
        if !notes.trim().is_empty() {
            let _ = writeln!(out, "Its notes: {}", super::cut(&notes.trim().replace('\n', " / "), 600));
        }
        let checks = checks(&deck.facts);
        if !checks.is_empty() {
            let _ = writeln!(out, "The app's checks: {}", checks.join("; "));
        }
    }
    out
}

fn checks(facts: &DeckFacts) -> Vec<String> {
    facts.illegal.iter().map(|illegal| illegal.message.clone()).chain(facts.hints.iter().cloned()).collect()
}

/// A line on each deck of the collection called `collection`, or of the whole
/// library: which are too small, flagged or not legal.
pub fn every(play: &PlayContext, collection: Option<&str>) -> anyhow::Result<String> {
    let mut desk = Desk::on(play);
    let folder = match collection {
        Some(name) => Some(desk.collection(Some(name)).map(|at| desk.collections[at].folder.clone())?),
        None => None,
    };
    let own = |key: &str| folder.as_deref().is_none_or(|folder| split_key(key).is_some_and(|(own, _)| own == folder));
    let listed: Vec<_> = play.decks.iter().filter(|deck| own(&deck.key)).collect();
    let mut out = format!(
        "{}\n\n| Deck | Main deck | Sideboard | Lands | Spells by color | The app's checks |\n|---|---|---|---|---|---|\n",
        crate::ui::count(listed.len(), "deck", "decks")
    );
    for listed in listed.iter().take(LISTED) {
        let Some((folder, stem)) = split_key(&listed.key) else { continue };
        let name = in_dir(card::decks::dir_of(stem), &listed.name);
        let place = play.collection_in(folder).map_or(folder, |collection| &collection.name);
        let deck = match desk.library.deck(&listed.key) {
            Ok(deck) => deck,
            Err(err) => {
                let _ = writeln!(out, "| {name} in {place} | | | | | it doesn't read: {err:#} |");
                continue;
            }
        };
        let flag = if listed.flagged { "FLAGGED for review; " } else { "" };
        let read = of_deck(play, &mut desk, listed.key.clone(), deck);
        let checks = checks(&read.facts);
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
