//! `read_card` and `search_cards` in Constructed (`docs/agent.md`, "Decks"),
//! over the format's cards as a request has them: its pool, read once a
//! process and kept while its files are as read
//! ([`crate::agent::play::pools`]), a card once however many of the
//! format's sets print it ([`crate::agent::play::index`]), and what a search
//! reads of each taken once ([`Searchable`]). A search answers a page at a
//! time, and only the lines on it are made.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use card::play::{Library, Pool, Sets};
use serde_json::Value;

use super::calls::{Filter, MAX_RESULTS, Searchable, card_line, limit, str_arg};
use crate::agent::play::index::{self, CardIndex, Entry};
use crate::agent::play::pools::{self, PerPool};

/// The cards a collection's tools look in.
pub(super) struct Cards {
    sets: Sets,
    pool: Arc<Pool>,
    index: Arc<CardIndex>,
    /// What a search reads of each entry of the index, in its order.
    searchable: Arc<Vec<Searchable>>,
}

static SEARCHABLE: PerPool<Vec<String>, Vec<Searchable>> = PerPool::new();

impl Cards {
    /// The cards of the collection in `folder` of the library at `library`
    /// (none: of every collection's sets), tokens left out. The library is
    /// only read.
    pub(super) fn load(library: &Path, folder: Option<&str>) -> anyhow::Result<Cards> {
        let library = Library::at(library);
        let (sets, _) = library.sets();
        let (mut codes, format) = match folder {
            Some(folder) => {
                let format = library.collection(folder)?.format;
                (format.sets.clone(), Some(format))
            }
            None => (library.collections().0.list.into_iter().flat_map(|c| c.format.sets).collect(), None),
        };
        codes.sort();
        codes.dedup();
        let sets = sets.for_format(format.as_ref());
        let pool = pools::current(&sets, &codes, None);
        let index = index::of(&pool, Some(&codes));
        let searchable = SEARCHABLE.get(&pool, codes, || {
            let of = |entry: &Entry| pool.get(entry.key()).map(Searchable::of).unwrap_or_default();
            index.entries.iter().map(of).collect()
        });
        Ok(Cards { sets, pool, index, searchable })
    }

    /// The key of the card a `file` (`SWE:shock`, with `card/` or `.toml`
    /// or not, any case) or `name` (any case, accents folded) names: the
    /// printing a file names, the first of a card's by its name.
    fn find(&self, file: Option<&str>, name: Option<&str>) -> anyhow::Result<&str> {
        if let Some(file) = file.map(str::trim).filter(|file| !file.is_empty()) {
            let file = file.replace('\\', "/");
            let file = file.trim_start_matches("./");
            let file = file.strip_prefix("card/").or_else(|| file.strip_prefix("cards/")).unwrap_or(file);
            let bare = file.trim_end_matches(".toml");
            let keys = self.index.entries.iter().flat_map(|entry| &entry.keys);
            if let Some(key) = keys.into_iter().find(|key| key.eq_ignore_ascii_case(bare)) {
                return Ok(key);
            }
            if name.is_none() {
                bail!("There is no card file {file} in this set.");
            }
        }
        let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
            bail!("Give a file or a name.");
        };
        let wanted = card::fold::fold(name).to_lowercase();
        let at = self.searchable.iter().position(|card| card.is_named(&wanted));
        at.map(|at| self.index.entries[at].key()).with_context(|| format!("No card in this set is named {name}."))
    }

    /// The text of the card file of `key`, as the pool read it: none
    /// behind a link out of its set nobody allowed.
    fn text_of(&self, key: &str) -> Option<String> {
        let (code, id) = card::decks::split_key(key)?;
        let (_, root) = self.sets.roots_of(&[code.to_owned()]).into_iter().next()?;
        let path = card::card_ids::ids(&root).into_iter().find(|card| card.id == id)?.path;
        card::links::may_take(&path).then(|| card::platform::read_text(&path).ok()).flatten()
    }
}

/// A card's whole file, by its key or name.
pub(super) fn read_card(cards: &Cards, args: &Value) -> anyhow::Result<String> {
    let key = cards.find(str_arg(args, "file"), str_arg(args, "name"))?;
    let text = cards.text_of(key).with_context(|| format!("The file of {key} can't be read."))?;
    Ok(format!("# {key}\n```toml\n{}\n```", text.trim_end()))
}

/// The format's cards that match every filter, a card a line: by its key
/// (of the set asked for, else its first printing's) with the other sets
/// that print it. `page` 2 and on are the matches after the first
/// `limit`s; without filters, every card.
pub(super) fn search(cards: &Cards, args: &Value) -> anyhow::Result<String> {
    let filter = Filter::of(args);
    let set = str_arg(args, "set").map(|code| format!("{}:", code.to_uppercase()));
    let in_set = |key: &&String| set.as_ref().is_none_or(|set| key.to_uppercase().starts_with(set.as_str()));
    let rarity = |key: &String| cards.pool.get(key).and_then(|card| card.rarity.as_deref());
    let found: Vec<(&Entry, &String)> = (cards.index.entries.iter().zip(cards.searchable.iter()))
        .filter_map(|(entry, card)| {
            let key = entry.keys.iter().find(in_set)?;
            let printings = entry.keys.iter().filter(in_set);
            filter.matches(card, printings.filter_map(rarity)).then_some((entry, key))
        })
        .collect();
    if found.is_empty() {
        return Ok("No cards match.".into());
    }
    let shown = limit(args);
    let page = args.get("page").and_then(Value::as_u64).map_or(1, |page| page.max(1) as usize);
    let pages = found.len().div_ceil(shown);
    let on_page = found.iter().skip((page - 1).saturating_mul(shown)).take(shown);
    let mut out = format!(
        "{} of {} cards match{}: card (as decks name it) | name | cost (mana value) | type | rarity | P/T | rules | \
         other sets that print it\n",
        found.len(),
        cards.index.len(),
        match pages > 1 {
            true => format!(" (page {page} of {pages})"),
            false => String::new(),
        }
    );
    let mut lines = 0;
    for (entry, key) in on_page {
        let Some(card) = cards.pool.get(key.as_str()) else { continue };
        let mut line = card_line(key, card);
        let others: Vec<&str> =
            entry.keys.iter().filter(|other| other != key).filter_map(|other| other.split(':').next()).collect();
        if !others.is_empty() {
            let _ = write!(line, " | also {}", others.join(", "));
        }
        let _ = writeln!(out, "{line}");
        lines += 1;
    }
    if lines == 0 {
        let _ = writeln!(out, "Page {page} is past the last ({pages}).");
    } else if page < pages {
        let more = found.len() - page * shown;
        let _ = writeln!(
            out,
            "… {more} more: page {} has the next (or narrow the search, or raise limit up to {MAX_RESULTS})",
            page + 1
        );
    }
    Ok(out)
}
