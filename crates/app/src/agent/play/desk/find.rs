//! What an answer's actions name, found among what the library has and what
//! the answer makes ([`super`]): collections, decks, cards, folders and sets.

use anyhow::{Context as _, bail, ensure};
use card::decks::{DeckFile, Part, Slot, dir_of, in_dir};
use card::play::{Collection, Laying, Pool, deck_rel, slot_of};
use serde_json::Value;

use super::{CollectionDraft, DeckDraft, Desk, text_of};
use crate::agent::play::Listed;

impl Desk<'_> {
    /// The collection called `name` (or in that folder), else the open one.
    pub(in crate::agent::play) fn collection(&self, name: Option<&str>) -> anyhow::Result<usize> {
        let Some(name) = name else {
            let open = self.context.collection.as_deref();
            let found = self.collections.iter().position(|draft| Some(draft.folder.as_str()) == open);
            // A collection the answer just made, when none is open.
            let made = || self.collections.iter().rposition(|draft| draft.before.is_none());
            return found.or_else(made).context("no collection is open: say which");
        };
        let by = |is: &dyn Fn(&CollectionDraft) -> bool| self.collections.iter().position(is);
        by(&|draft| draft.folder == name)
            .or_else(|| by(&|draft| draft.collection.name.eq_ignore_ascii_case(name)))
            .or_else(|| by(&|draft| draft.before.as_ref().is_some_and(|old| old.name.eq_ignore_ascii_case(name))))
            .with_context(|| {
                let names: Vec<&str> = self.collections.iter().map(|draft| draft.collection.name.as_str()).collect();
                format!("there is no collection {name} (there are: {})", list(&names))
            })
    }

    /// The deck `action` names, taken on the desk: one the answer has
    /// named already, one of the open collection, else of any; the open deck
    /// when it names none.
    pub(super) fn deck(&mut self, action: &Value) -> anyhow::Result<usize> {
        let Some(name) = text_of(action, "deck") else {
            let open = self.context.open.as_ref().context("no deck is open: say which")?;
            return self.take(&open.key.clone());
        };
        self.deck_called(name)
    }

    /// The deck called `name`, or as its file is (`Burn.toml`).
    pub(in crate::agent::play) fn deck_called(&mut self, name: &str) -> anyhow::Result<usize> {
        // Its file as an answer may give it back: `collections/SWE/decks/Burn.toml`.
        let key = card::play::key_of_rel(name).unwrap_or_else(|| name.to_owned());
        let on_desk = |draft: &DeckDraft| !draft.archived && (draft.key == key || draft.called(name));
        let open = self.context.collection.as_deref();
        let mut named: Vec<usize> = (0..self.decks.len()).filter(|&at| on_desk(&self.decks[at])).collect();
        if let Some(&at) = named.iter().find(|&&at| self.decks[at].key == key) {
            return Ok(at);
        }
        // Those of the library not on the desk; an open one goes by the
        // name it has in its preview.
        let taken = |key: &str| self.decks.iter().any(|draft| draft.key == key);
        let listed: Vec<String> =
            self.context.decks.iter().map(|deck| deck.key.clone()).filter(|key| !taken(key)).collect();
        if listed.contains(&key) {
            return self.take(&key);
        }
        let called = |deck: &&Listed| {
            let live = self.context.open.iter().chain(&self.context.tabs).find(|open| open.key == deck.key);
            let live = live.map(|open| open.deck.name.trim()).filter(|name| !name.is_empty());
            let own = live.unwrap_or(&deck.name);
            own.eq_ignore_ascii_case(name) || in_dir(folder_of(&deck.key), own).eq_ignore_ascii_case(name)
        };
        let mut found: Vec<&Listed> =
            self.context.decks.iter().filter(|deck| listed.contains(&deck.key)).filter(called).collect();
        if named.len() + found.len() > 1 {
            // The open collection's own first.
            let here = |folder: &str| Some(folder) == open;
            let (n, f): (Vec<usize>, Vec<&Listed>) = (
                named.iter().copied().filter(|&at| here(&self.decks[at].folder)).collect(),
                found.iter().copied().filter(|deck| here(deck.key.split('/').next().unwrap_or_default())).collect(),
            );
            if n.len() + f.len() >= 1 {
                (named, found) = (n, f);
            }
        }
        match (named.as_slice(), found.as_slice()) {
            ([at], []) => Ok(*at),
            ([], [deck]) => {
                let key = deck.key.clone();
                self.take(&key)
            }
            ([], []) if key == name && card::decks::without_ending(name) != name => {
                self.deck_called(card::decks::without_ending(name))
            }
            ([], []) => {
                let names: Vec<String> =
                    self.context.decks.iter().map(|deck| in_dir(folder_of(&deck.key), &deck.name)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                bail!("there is no deck {name} (there are: {})", list(&names))
            }
            (named, found) => {
                let keys = named.iter().map(|&at| self.decks[at].key.clone());
                let keys: Vec<String> = keys.chain(found.iter().map(|deck| deck.key.clone())).collect();
                bail!("several decks are called {name}: say which by its key ({})", keys.join(", "))
            }
        }
    }

    /// Takes the library's deck `key` on the desk, as its preview has it
    /// when it is open.
    pub(super) fn take(&mut self, key: &str) -> anyhow::Result<usize> {
        if let Some(at) = self.decks.iter().position(|draft| draft.key == key) {
            ensure!(!self.decks[at].archived, "the answer archives {}", self.decks[at].name());
            return Ok(at);
        }
        let live = self.context.open.iter().chain(&self.context.tabs).find(|open| open.key == key);
        let deck = match live {
            Some(open) => open.deck.clone(),
            None => self.library.deck(key)?,
        };
        self.library.own_file(&deck_rel(key))?;
        self.decks.push(DeckDraft {
            key: key.to_owned(),
            folder: key.split('/').next().unwrap_or_default().to_owned(),
            dir: folder_of(key).to_owned(),
            before: Some(deck.clone()),
            deck,
            ops: Vec::new(),
            archived: false,
            refused: Vec::new(),
            touched: false,
            placed: Vec::new(),
            lands: None,
            listed: None,
            earlier: None,
            laying: Laying::default(),
        });
        Ok(self.decks.len() - 1)
    }

    /// The cards a deck of the collection `folder` may hold and those `deck`
    /// names anyway.
    pub(in crate::agent::play) fn pool(&mut self, folder: &str, deck: &DeckFile) -> std::sync::Arc<Pool> {
        let mut codes = crate::deck_view::deck_codes(deck);
        if let Some(draft) = self.collections.iter().find(|draft| draft.folder == folder) {
            codes.extend(draft.collection.format.sets.iter().cloned());
        }
        codes.sort();
        codes.dedup();
        let have = self.context.pool.codes();
        if !have.is_empty() && codes.iter().all(|code| have.contains(code)) {
            return self.context.pool.clone();
        }
        let sets = &self.context.sets;
        self.pools.entry(codes).or_insert_with_key(|codes| Pool::load_unstamped(sets, codes).into()).clone()
    }

    /// The card `asked` names for a deck of the collection in `folder`: a basic
    /// land's name (the printing the deck has or gets), a card's key, or a name only one card has. `held`: a
    /// card the deck holds may be named whatever set it is of (to take it
    /// out).
    pub(in crate::agent::play) fn card(&mut self, at: usize, asked: &str, held: bool) -> Result<String, String> {
        if let Slot::Basic(index) = slot_of(asked) {
            let deck = self.decks[at].deck.clone();
            let has = |card: &Slot| Part::ALL.iter().any(|&part| deck.stack_count(part, card) > 0);
            let pick = match held && has(&Slot::Basic(index)) {
                true => Slot::Basic(index),
                false => self.land_picks(at)[index].clone(),
            };
            return Ok(super::card_name(&pick));
        }
        let (folder, deck) = (self.decks[at].folder.clone(), self.decks[at].deck.clone());
        let pool = self.pool(&folder, &deck);
        let collection =
            self.collections.iter().find(|draft| draft.folder == folder).map(|draft| draft.collection.clone());
        let collection = collection.unwrap_or_default();
        let fold = |text: &str| card::fold::fold(text.trim()).to_lowercase();
        let own: Vec<String> =
            Part::ALL.into_iter().flat_map(|part| deck.lines(part).0).map(|line| line.key()).collect();
        let bare = asked.trim().trim_end_matches(".toml");
        // A card with only a name is called by it, in its quotes or not.
        let is_held = |key: &&String| {
            key.eq_ignore_ascii_case(bare) || card::decks::name_of(key).is_some_and(|name| fold(name) == fold(bare))
        };
        if held && let Some(key) = own.iter().find(is_held) {
            return Ok(key.clone());
        }
        let named = |card: &card::Card, name: &str| {
            fold(&card.full_name()) == name || card.face_cards().iter().any(|face| fold(&face.name) == name)
        };
        // `SWE:Shock`: the name in that set.
        let (code, name) = match bare.split_once(':') {
            Some((code, name)) => (Some(code.trim()), fold(name)),
            None => (None, fold(bare)),
        };
        let mut found: Vec<card::play::PoolCard> =
            pool.iter().filter(|card| card.key.eq_ignore_ascii_case(bare)).collect();
        if found.is_empty() {
            let in_set = |card: &card::play::PoolCard| code.is_none_or(|code| card.set.eq_ignore_ascii_case(code));
            found = pool.iter().filter(|card| in_set(card) && !card.is_token() && named(card.card, &name)).collect();
        }
        if held && found.iter().any(|card| own.iter().any(|key| key == card.key)) {
            found.retain(|card| own.iter().any(|key| key == card.key));
        }
        let legal = |card: &card::play::PoolCard| held || collection.format.allows(card.key);
        if let [card] = found.as_slice() {
            return match () {
                _ if card.is_token() && !held => {
                    Err(format!("{} is a token: a deck can't hold it", card.card.full_name()))
                }
                _ if !legal(card) => Err(format!(
                    "{} ({}) isn't in the sets of {} ({})",
                    card.card.full_name(),
                    card.key,
                    collection.name,
                    collection.format.sets.join(", ")
                )),
                _ => Ok(card.key.to_owned()),
            };
        }
        found.retain(legal);
        match found.as_slice() {
            [card] => Ok(card.key.to_owned()),
            [] => {
                let close = close_names(&pool, &collection, &name);
                let hint =
                    if close.is_empty() { String::new() } else { format!(". Did you mean {}?", close.join(" or ")) };
                Err(format!(
                    "no card {asked} in the sets of {} ({}){hint}",
                    collection.name,
                    collection.format.sets.join(", ")
                ))
            }
            cards => {
                let keys: Vec<&str> = cards.iter().map(|card| card.key).collect();
                Err(format!("{} cards are called {asked}: say which ({})", cards.len(), keys.join(", ")))
            }
        }
    }
}

/// The folder of its collection's decks the deck `key` is in.
pub(super) fn folder_of(key: &str) -> &str {
    card::play::split_key(key).map_or("", |(_, stem)| dir_of(stem))
}

/// Up to three of the format's cards whose names are most like `name`
/// (folded): "Shock (SWE:shock)".
fn close_names(pool: &Pool, collection: &Collection, name: &str) -> Vec<String> {
    let bigrams = |text: &str| -> Vec<(char, char)> {
        let chars: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
        chars.windows(2).map(|pair| (pair[0], pair[1])).collect()
    };
    let wanted = bigrams(name);
    let mut scored: Vec<(usize, String)> = pool
        .iter()
        .filter(|card| !card.is_token() && collection.format.allows(card.key))
        .filter_map(|card| {
            let have = bigrams(&card::fold::fold(&card.card.full_name()).to_lowercase());
            let shared = wanted.iter().filter(|pair| have.contains(pair)).count();
            let share = 200 * shared / (wanted.len() + have.len()).max(1);
            (share >= 50).then(|| (share, format!("{} ({})", card.card.full_name(), card.key)))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(3).map(|(_, name)| name).collect()
}

pub(in crate::agent::play) fn list(names: &[&str]) -> String {
    match names {
        [] => "none".into(),
        names if names.len() > 20 => format!("{}, and {} more", names[..20].join(", "), names.len() - 20),
        names => names.join(", "),
    }
}
