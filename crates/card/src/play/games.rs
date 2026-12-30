//! Constructed games: two of the library's decks shuffled up and kept in
//! the library's `games/` ([`crate::game::store`]). The game's pool is the
//! sets of both decks' collections and every set their cards name. Each seat
//! records the deck it played ([`SavedDeck`]: its key), for statistics
//! afterwards.
//!
//! What a game freezes besides the decks: the tokens of every set in its
//! pool (`~set/SWE/goblin`), and those sets' keywords merged
//! ([`merge_keywords`]).
//!
//! Deleting a game moves its file into the library's archive
//! (`.mtg/archive/`, [`crate::archive`]), as deleting a deck does, from
//! where it can be restored under its own ID.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail, ensure};

use super::{Library, Pool, Sets};
use crate::archive::{self, Archive};
use crate::decks as files;
use crate::game::store::GamesReport;
use crate::game::{self, Control, Game, SEATS, SavedDeck, setup, store};

/// Who sits at one side of a constructed game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructedSeat {
    /// The deck's key in the library ([`super::deck_key`]).
    pub deck: String,
    /// The player's name, as the table shows it.
    pub name: String,
    pub control: Control,
}

/// Keywords of several sets as one game's, `sets` being each set's code
/// and keywords ([`setup::keywords`]). A keyword is one entry whatever its
/// case, under its first spelling, in code order. When the sets that
/// define it don't all say the same, its text keeps each version, labeled
/// with the codes that use it (`SWE: …`, then a blank line, then
/// `NOR, DAN: …`); a set that gives no text adds no version.
pub fn merge_keywords(sets: &[(String, BTreeMap<String, String>)]) -> BTreeMap<String, String> {
    let mut sets: Vec<&(String, BTreeMap<String, String>)> = sets.iter().collect();
    sets.sort_by(|a, b| a.0.cmp(&b.0));
    // Each text a keyword has, with the codes that give it.
    type Versions = Vec<(String, Vec<String>)>;
    // Lowercase name → (name, versions).
    let mut merged: BTreeMap<String, (String, Versions)> = BTreeMap::new();
    for (code, keywords) in sets {
        for (name, text) in keywords {
            let (_, versions) = merged.entry(name.to_lowercase()).or_insert_with(|| (name.clone(), Vec::new()));
            let text = text.trim();
            match versions.iter_mut().find(|(seen, _)| seen == text) {
                Some((_, codes)) => codes.push(code.clone()),
                None => versions.push((text.to_owned(), vec![code.clone()])),
            }
        }
    }
    merged
        .into_values()
        .map(|(name, versions)| {
            let versions: Vec<_> = versions.into_iter().filter(|(text, _)| !text.is_empty()).collect();
            let text = match versions.as_slice() {
                [] => String::new(),
                [(text, _)] => text.clone(),
                many => many
                    .iter()
                    .map(|(text, codes)| format!("{}: {text}", codes.join(", ")))
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            };
            (name, text)
        })
        .collect()
}

impl Library {
    /// Starts a constructed game between two of the library's decks, read
    /// now against the pool, and saves and commits it ("Start game Burn
    /// against Control"). A deck naming cards of a set outside the pool,
    /// or a card that isn't there, is an error naming it.
    pub fn new_constructed_game(
        &self,
        seats: [ConstructedSeat; SEATS],
        first: usize,
        seed: u64,
        at: i64,
    ) -> Result<Game> {
        let (local, _) = self.sets();
        let mut sets = local.clone();
        let (collections, _) = self.collections();
        let mut bound = BTreeMap::new();
        let mut codes: Vec<String> = Vec::new();
        let mut read = Vec::new();
        for seat in &seats {
            let file = self.deck(&seat.deck)?;
            let collection = super::split_key(&seat.deck).and_then(|(folder, _)| collections.get(folder));
            let resolved = local.clone().for_format(collection.map(|c| &c.format));
            for code in super::decks::codes_of(&file) {
                if let Some(src) = resolved.get(&code)
                    && let Some(previous) = bound.insert(code.clone(), src.path.clone())
                {
                    ensure!(
                        previous == src.path,
                        "The decks use {code} for different sets. Resolve that conflict before playing."
                    );
                }
            }
            sets = sets.for_format(collection.map(|c| &c.format));
            codes.extend(collection.map(|collection| collection.format.sets.clone()).unwrap_or_default());
            codes.extend(super::decks::codes_of(&file));
            read.push(file);
        }
        codes.sort();
        codes.dedup();
        let pool = Pool::load(&sets, &codes);
        let mut saved = Vec::new();
        let mut built = Vec::new();
        for (seat, file) in seats.into_iter().zip(read) {
            let shown = super::decks::shown(&file, &seat.deck);
            let format =
                super::split_key(&seat.deck).and_then(|(folder, _)| collections.get(folder)).map(|c| &c.format);
            if let Some(why) = pool.source_problems(&file, format).first() {
                bail!("Can't play {shown}: {why}");
            }
            // Of its cards of interest, none is played.
            let played = super::decks::codes_of(&file);
            let gone = super::decks::set_hints(&file, &sets).into_iter().find(|(code, _)| played.contains(code));
            if let Some((_, hint)) = gone {
                bail!("Can't play {shown}: {hint}");
            }
            let mut deck = files::to_game_deck(&file, &pool.cards).with_context(|| format!("Can't play {shown}"))?;
            let most = 4 * game::MAX_TEXT;
            deck.brief.truncate(deck.brief.floor_char_boundary(most));
            let name = shown[..shown.floor_char_boundary(game::MAX_TEXT)].to_owned();
            saved.push(SavedDeck { stem: seat.deck, name });
            built.push(setup::Seat { name: seat.name.trim().to_owned(), control: seat.control, deck });
        }
        let seats: [setup::Seat; SEATS] = built.try_into().map_err(|_| anyhow::anyhow!("A game has two seats."))?;
        let mut game = setup::new_game(seed, first, seats, pool.tokens(), keywords(&sets, &codes), None, at)?;
        for (player, deck) in game.players.iter_mut().zip(saved) {
            player.saved_deck = Some(deck);
        }
        // Each set's cards are drawn as of the set's version now.
        crate::frozen::pin_constructed(&mut game, &sets);
        store::save(&self.root, &game)?;
        let names: Vec<&str> =
            game.players.iter().filter_map(|p| p.saved_deck.as_ref()).map(|d| d.name.as_str()).collect();
        let message = format!("Start game {}", names.join(" against "));
        self.record(&message, &[game_file(&game.id)]);
        Ok(game)
    }

    /// Why no game starts with the deck `key`, for the person, as
    /// [`Self::new_constructed_game`] would refuse it; none when one does.
    pub fn why_unplayable(&self, key: &str) -> Option<String> {
        let Ok(file) = self.deck(key) else { return Some("It can't be read.".into()) };
        let (sets, _) = self.sets();
        let (collections, _) = self.collections();
        let collection = super::split_key(key).and_then(|(folder, _)| collections.get(folder));
        let sets = sets.for_format(collection.map(|c| &c.format));
        let played = super::decks::codes_of(&file);
        let hints = super::decks::set_hints(&file, &sets).into_iter().filter(|(code, _)| played.contains(code));
        let gone: Vec<String> = hints.map(|(_, hint)| hint).collect();
        if !gone.is_empty() {
            return Some(gone.join(" "));
        }
        let mut codes = collection.map(|collection| collection.format.sets.clone()).unwrap_or_default();
        codes.extend(played);
        codes.sort();
        codes.dedup();
        let pool = Pool::load_unstamped(&sets, &codes);
        if let Some(why) = pool.source_problems(&file, collection.map(|c| &c.format)).into_iter().next() {
            return Some(why);
        }
        let why = files::to_game_deck(&file, &pool.cards).err()?;
        let (lines, problems) = file.lines(files::Part::Main);
        let lost: Vec<String> = lines
            .iter()
            .filter(|line| line.set.is_some() && pool.get(&line.key()).is_none())
            .map(|line| line.key().rsplit([':', '/']).next().unwrap_or_default().to_owned())
            .collect();
        Some(if lines.is_empty() && problems.is_empty() {
            "It has no cards in its main deck.".into()
        } else if !lost.is_empty() {
            format!("Its sets don't have these cards any more: {}.", lost.join(", "))
        } else {
            format!("{}.", why.to_string().trim_end_matches('.'))
        })
    }

    /// The library's games that read, newest first; [`Self::games_report`]
    /// also says which didn't. Never an error.
    pub fn games(&self) -> Result<Vec<Game>> {
        Ok(self.games_report().games)
    }

    /// Every game in the library's `games/` that reads, newest first, and
    /// each file that doesn't with why ([`store::report`]).
    pub fn games_report(&self) -> GamesReport {
        store::report(&self.root)
    }

    pub fn game(&self, id: &str) -> Result<Game> {
        store::read(&self.root, id)
    }

    /// Saves a game as it goes ([`store::save`]: its log only grows),
    /// without committing: [`Self::commit`] records it once play settles.
    pub fn save_game(&self, game: &Game) -> Result<()> {
        store::save(&self.root, game)
    }

    /// Set a display name without moving the game file. Blank restores the matchup.
    pub fn rename_game(&self, id: &str, name: &str) -> Result<()> {
        if store::set_name(&self.root, id, name)? {
            self.record("Rename game", &[game_file(id)]);
        }
        Ok(())
    }

    /// Moves the game's file into the library's archive, committed as
    /// "Delete game Burn against Green"; the archive entry's id, for
    /// [`Self::restore_game`]. A file that doesn't read
    /// ([`Self::games_report`]) can be deleted too.
    pub fn delete_game(&self, id: &str) -> Result<String> {
        self.delete_game_as(id, None)
    }

    /// [`Self::delete_game`], the game called `name` in its archive entry
    /// and commit ("Ann vs Bo (Burn against Green, started Dec 26 09:32)",
    /// as the app lists it); else as [`Self::delete_game`] calls it.
    pub fn delete_game_as(&self, id: &str, name: Option<&str>) -> Result<String> {
        ensure!(is_game_id(id), "Invalid game ID: {id}");
        let label = match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => name.to_owned(),
            None => self.game(id).map(|game| label(&game)).unwrap_or_else(|_| id.to_owned()),
        };
        let rel = game_file(id);
        let entry = Archive::new(&self.root).archive(&rel, Some(label.clone()), Vec::new())?;
        self.record(&format!("Delete game {label}"), &[rel]);
        Ok(entry.id)
    }

    /// The deleted games, newest first; [`archive::Entry::card`] holds what
    /// the game was called ("Burn against Green").
    pub fn deleted_games(&self) -> Vec<archive::Entry> {
        let dir = format!("{}/", store::DIR);
        Archive::new(&self.root).list().into_iter().filter(|entry| entry.original.starts_with(&dir)).collect()
    }

    /// Puts a deleted game back, committed; its game ID. A game's file is
    /// named by its ID, so it goes back only to its own name: an error when
    /// a game with that ID is in the library again.
    pub fn restore_game(&self, id: &str) -> Result<String> {
        let archive = Archive::new(&self.root);
        let entry = Some(id)
            .filter(|id| super::decks::plain_id(id))
            .and_then(|id| archive.entry(id))
            .filter(|entry| entry.original.starts_with(&format!("{}/", store::DIR)))
            .context("That game isn't among the deleted ones.")?;
        let game = entry.original.strip_prefix(&format!("{}/", store::DIR)).and_then(|name| name.strip_suffix(".json"));
        let game = game.filter(|game| is_game_id(game)).context("That isn't a game file.")?.to_owned();
        let plan = archive.plan_restore(&entry, |_| None);
        ensure!(plan.target == entry.original, "A game with that ID is in the library again.");
        archive.finish_restore(&plan)?;
        let label = entry.card.as_deref().unwrap_or(&game);
        self.record(&format!("Restore game {label}"), &[game_file(&game)]);
        Ok(game)
    }
}

/// Whether `id` names a game file as [`store`] names them: never a
/// Windows device ([`crate::platform::is_device_name`]).
pub(super) fn is_game_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        && !crate::platform::is_device_name(id)
}

/// What a game is called in messages: its decks ("Burn against Green"),
/// else its players, else its ID.
fn label(game: &Game) -> String {
    if let Some(name) = &game.custom_name {
        return name.clone();
    }
    let decks: Vec<&str> =
        game.players.iter().filter_map(|p| p.saved_deck.as_ref()).map(|deck| deck.name.as_str()).collect();
    let players: Vec<&str> = game.players.iter().map(|p| p.name.trim()).filter(|name| !name.is_empty()).collect();
    match (decks.len(), players.len()) {
        (SEATS, _) => decks.join(" against "),
        (_, SEATS) => players.join(" against "),
        _ => game.id.clone(),
    }
}

/// `games/<id>.json`, relative to the library.
fn game_file(id: &str) -> String {
    format!("{}/{id}.json", store::DIR)
}

/// The keywords of the sets with `codes`, merged.
fn keywords(sets: &Sets, codes: &[String]) -> BTreeMap<String, String> {
    let each: Vec<(String, BTreeMap<String, String>)> =
        sets.roots_of(codes).into_iter().map(|(code, root)| (code, setup::keywords(&root))).collect();
    merge_keywords(&each)
}
