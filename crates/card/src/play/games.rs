//! Constructed games: two of the library's decks shuffled up against the
//! constructed pool and kept in the library's `games/`
//! ([`crate::game::store`]). Each seat records the deck it played
//! ([`SavedDeck`]), for statistics afterwards.
//!
//! What a game freezes besides the decks: the tokens of every set in the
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
use crate::game::{self, Control, Game, SEATS, SavedDeck, setup, store};

/// A file in the library's `games/` that doesn't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenFile {
    /// Relative to the library: `games/x.json`.
    pub file: String,
    pub error: String,
}

/// The library's games ([`Library::games_report`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GamesReport {
    /// Newest first.
    pub games: Vec<Game>,
    /// The files that don't read, by name: shown, not fatal.
    pub broken: Vec<BrokenFile>,
}

/// Who sits at one side of a constructed game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructedSeat {
    /// The deck's stem in the library.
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
        let (sets, _) = self.sets();
        let pool = Pool::load(&sets);
        let mut saved = Vec::new();
        let mut built = Vec::new();
        for seat in seats {
            let file = self.deck(&seat.deck)?;
            let shown = super::decks::shown(&file, &seat.deck);
            if let Some((_, hint)) = super::decks::set_hints(&file, &sets).into_iter().next() {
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
        let mut game = setup::new_game(seed, first, seats, pool.tokens(), keywords(&sets), None, at)?;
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

    /// The library's games that read, newest first; [`Self::games_report`]
    /// also says which didn't. Never an error.
    pub fn games(&self) -> Result<Vec<Game>> {
        Ok(self.games_report().games)
    }

    /// Every game in `games/` that reads ([`store::read`]), newest first,
    /// and each file that doesn't with why: one broken file (a newer
    /// version's, a hand edit, a half-synced copy) never hides the rest.
    /// Hidden files (a save under way) and other files are left out.
    pub fn games_report(&self) -> GamesReport {
        let mut report = GamesReport::default();
        let dir = self.root.join(store::DIR);
        let broken = |file: String, error: String| BrokenFile { file, error };
        let entries = match dir.symlink_metadata() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return report,
            Ok(meta) if meta.is_dir() => std::fs::read_dir(&dir),
            Ok(_) => Err(std::io::Error::other("it isn't a folder")),
            Err(err) => Err(err),
        };
        let entries = match entries {
            Ok(entries) => entries,
            Err(err) => {
                report.broken.push(broken(store::DIR.to_owned(), format!("Can't list {}: {err}", store::DIR)));
                return report;
            }
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                let file = format!("{}/{}", store::DIR, name.to_string_lossy());
                report.broken.push(broken(file, "Its file name isn't UTF-8.".into()));
                continue;
            };
            let Some(id) = name.strip_suffix(".json").filter(|_| !name.starts_with('.')) else { continue };
            match store::read(&self.root, id) {
                Ok(game) => report.games.push(game),
                Err(err) => report.broken.push(broken(game_file(id), format!("{err:#}"))),
            }
        }
        report.games.sort_unstable_by(|a, b| b.id.cmp(&a.id));
        report.broken.sort_by(|a, b| a.file.cmp(&b.file));
        report
    }

    pub fn game(&self, id: &str) -> Result<Game> {
        store::read(&self.root, id)
    }

    /// Saves a game as it goes ([`store::save`]: its log only grows),
    /// without committing: [`Self::commit`] records it once play settles.
    pub fn save_game(&self, game: &Game) -> Result<()> {
        store::save(&self.root, game)
    }

    /// Moves the game's file into the library's archive, committed as
    /// "Delete game Burn against Green"; the archive entry's id, for
    /// [`Self::restore_game`]. A file that doesn't read
    /// ([`Self::games_report`]) can be deleted too.
    pub fn delete_game(&self, id: &str) -> Result<String> {
        ensure!(is_game_id(id), "Invalid game ID: {id}");
        let label = self.game(id).map(|game| label(&game)).unwrap_or_else(|_| id.to_owned());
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
fn is_game_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        && !crate::platform::is_device_name(id)
}

/// What a game is called in messages: its decks ("Burn against Green"),
/// else its players, else its ID.
fn label(game: &Game) -> String {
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

/// The keywords of the pool's sets, merged.
fn keywords(sets: &Sets) -> BTreeMap<String, String> {
    let each: Vec<(String, BTreeMap<String, String>)> =
        sets.pool_sets().into_iter().map(|(code, root)| (code, setup::keywords(&root))).collect();
    merge_keywords(&each)
}
