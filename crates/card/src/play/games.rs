//! Constructed games: two of the library's decks shuffled up against the
//! constructed pool and kept in the library's `games/`
//! ([`crate::game::store`]). Each seat records the deck it played
//! ([`SavedDeck`]), for statistics afterwards.
//!
//! What a game freezes besides the decks: the tokens of every set in the
//! pool (`~set/SWE/goblin`), and those sets' keywords merged
//! ([`merge_keywords`]).

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};

use super::{Library, Pool, Sets};
use crate::decks as files;
use crate::game::{self, Control, Game, SEATS, SavedDeck, setup, store};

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
        self.commit_only(&message, &[game_file(&game.id)])?;
        Ok(game)
    }

    /// The library's games, newest first ([`store::load`]).
    pub fn games(&self) -> Result<Vec<Game>> {
        store::load(&self.root)
    }

    pub fn game(&self, id: &str) -> Result<Game> {
        store::read(&self.root, id)
    }

    /// Saves a game as it goes ([`store::save`]: its log only grows),
    /// without committing: [`Self::commit`] records it once play settles.
    pub fn save_game(&self, game: &Game) -> Result<()> {
        store::save(&self.root, game)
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
