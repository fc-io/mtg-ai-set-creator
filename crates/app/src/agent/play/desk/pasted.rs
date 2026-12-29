//! A deck of a list pasted in the chat (`deck_from_list`): read and matched
//! as the import dialog does it (`card::deck_list`), from the player's own
//! message, so no line of it goes through the model. What no set of the
//! format has is kept as a card with only a name, and said.

use std::collections::BTreeMap;

use anyhow::{Context as _, ensure};
use card::deck_list::{Catalog, Choices, Draft, Found, Pick, matching::normal, parse};
use card::decks::DeckFile;
use card::play::Pool;
use serde_json::Value;

use super::{Desk, change, text_of};
use crate::agent::play::PlayContext;
use crate::agent::tools::some_of;
use crate::ui::count;

/// The field of a change that says the deck is from a list, whose size and
/// cards with only a name are as they were asked for.
pub const LISTED: &str = "From your list";

/// The same of a deck brought back to an earlier version.
pub const EARLIER: &str = "As it was";

/// The most names said of a kind.
const SAID: usize = 15;

/// Whether `line` is one of a deck list: copies and a card, a section's name,
/// or a comment.
fn is_of_list(line: &str) -> bool {
    let line = line.trim();
    let first = line.split_whitespace().next().unwrap_or_default();
    let digits = first.trim_end_matches(['x', 'X']);
    let counted = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && line.split_whitespace().nth(1).is_some_and(|word| word.chars().any(char::is_alphabetic));
    let bare = line.trim_end_matches(':').to_lowercase();
    // "Sideboard (15)".
    let bare = bare.split(" (").next().unwrap_or_default().trim();
    let sections = ["deck", "main", "main deck", "mainboard", "sideboard", "maybeboard", "commander", "companion"];
    counted || line.starts_with("SB:") || line.starts_with("//") || sections.contains(&bare)
}

/// The deck list in `message`: from its first line of one to its last, what
/// is written around it left out. `None` when it has none.
pub fn list_in(message: &str) -> Option<String> {
    let message = message.trim();
    if message.starts_with('<') {
        return Some(message.to_owned());
    }
    let lines: Vec<&str> = message.lines().collect();
    let first = lines.iter().position(|line| is_of_list(line))?;
    let last = lines.iter().rposition(|line| is_of_list(line))?;
    let cards = lines[first..=last].iter().filter(|line| line.trim().starts_with(|c: char| c.is_ascii_digit()));
    (cards.count() > 0).then(|| lines[first..=last].join("\n"))
}

/// The cards of the sets `codes`, to look a list up among.
fn catalog(play: &PlayContext, codes: &[String]) -> (Pool, Catalog) {
    let pool = Pool::load_unstamped(&play.sets, codes);
    let metas = play.sets.roots_of(codes).into_iter();
    let metas: BTreeMap<_, _> =
        metas.filter_map(|(code, root)| Some((code, card::project::load_set(&root).ok()?))).collect();
    let catalog = Catalog::new(&pool.cards, &metas);
    (pool, catalog)
}

impl Desk<'_> {
    pub(super) fn deck_from_list(&mut self, action: &Value) -> anyhow::Result<()> {
        let text = match text_of(action, "list") {
            Some(list) => list.to_owned(),
            None => list_in(&self.context.message)
                .context("the player's message has no deck list: give it as \"list\", a line a card")?,
        };
        let list = parse(&text).context("the list can't be read")?;
        ensure!(!list.entries.is_empty(), "the list has no cards");
        let at = self.collection(text_of(action, "collection"))?;
        let (folder, codes, format) = {
            let collection = &self.collections[at].collection;
            (self.collections[at].folder.clone(), collection.format.sets.clone(), collection.name.clone())
        };
        let (pool, own) = catalog(self.context, &codes);
        let mut choices = Choices::new();
        for (name, key) in action.get("choices").and_then(Value::as_object).into_iter().flatten() {
            let key = key.as_str().with_context(|| format!("the choice for {name} isn't a card"))?;
            choices.insert(normal(name), Pick::Card(key.to_owned()));
        }
        let draft = Draft::new(list, &own, &choices);
        let (mut deck, capped): (DeckFile, Vec<String>) = draft.deck();
        let name = text_of(action, "name").map(card::decks::without_ending).unwrap_or(deck.name.trim()).to_owned();
        let name = if name.is_empty() { "Pasted deck".to_owned() } else { name };
        deck.name.clone_from(&name);
        let dir = self.dir_of_action(&folder, action)?;
        let cards = deck.main_count() + deck.sideboard_count();
        let at = self.new_deck(folder, dir, &name, deck);
        // Basic lands the list names no set of: the format's own.
        let lands = self.land_picks(at);
        self.decks[at].deck.presets_to(&lands);
        self.decks[at].listed = Some(cards);

        let mut said = vec![format!("{name}: {} of the list.", count(cards, "card", "cards"))];
        let several: Vec<String> = draft
            .attention()
            .into_iter()
            .filter(|row| row.pick.is_none())
            .filter_map(|row| match &row.found {
                Found::Choose(keys) => {
                    let sets = keys.iter().filter_map(|key| self.context.sets.get(key.split(':').next()?));
                    let mut sets: Vec<String> = sets.map(|set| set.name.clone()).collect();
                    sets.dedup();
                    let of = if sets.len() == keys.len() { "in" } else { "more than one in" };
                    Some(format!("{} ({of} {})", row.entry.name, sets.join(" and ")))
                }
                _ => None,
            })
            .collect();
        if !several.is_empty() {
            said.push(format!(
                "Several cards have these names, so they are kept by name until you say which: {}.",
                some_of(&several, SAID)
            ));
        }
        let missing = draft.missing();
        if !missing.is_empty() {
            // Which of the library's other sets has it, for the person to add.
            let rest: Vec<String> = (self.context.sets.list().iter())
                .filter(|set| !set.is_missing() && !codes.contains(&set.code))
                .map(|set| set.code.clone())
                .collect();
            let (_, others) = catalog(self.context, &rest);
            let line = |row: &&card::deck_list::Row| {
                let name = &row.entry.name;
                let set = match others.look_up(name, None, None) {
                    Found::Card(key) => key.split(':').next().map(str::to_owned),
                    _ => None,
                };
                let close = match &row.found {
                    Found::Missing(close) => close.first().and_then(|key| pool.get(key)).map(|card| card.full_name()),
                    _ => None,
                };
                match (set, close) {
                    (Some(set), _) => {
                        let set = self.context.sets.get(&set).map_or(set.clone(), |set| set.name.clone());
                        format!("{name} (it is in {set})")
                    }
                    (None, Some(close)) => format!("{name} (did you mean {close}?)"),
                    (None, None) => name.clone(),
                }
            };
            let names: Vec<String> = missing.iter().map(line).collect();
            said.push(format!("{format} doesn't have these, so they are kept by name: {}.", some_of(&names, SAID)));
        }
        said.extend(capped);
        said.extend(draft.list.problems.iter().take(SAID).map(|problem| match problem.line {
            Some(line) => format!("Line {line}: {}", problem.message),
            None => problem.message.clone(),
        }));
        self.said.push(said.join("\n"));
        Ok(())
    }
}

/// For the change's list: that the deck is from a list.
pub(super) fn line(cards: usize) -> crate::agent::review::FieldChange {
    change(LISTED, None, Some(count(cards, "card", "cards")))
}

/// For the stub: "make a deck of this list", "make a deck named Burn of this
/// list", "gör en lek av den här listan", then the list.
pub fn request(message: &str) -> Option<Value> {
    let first = message.trim().lines().next()?.trim().trim_end_matches([':', '.']);
    list_in(message)?;
    let lower = first.to_lowercase();
    let ends = ["of this list", "from this list", "av den här listan", "av listan"];
    let rest = ends.iter().find_map(|end| lower.strip_suffix(end).map(|rest| &first[..rest.len()]))?;
    let starts = ["make a deck", "create a deck", "build a deck", "gör en lek", "skapa en lek"];
    let rest = starts.iter().find_map(|start| {
        let head = rest.get(..start.len())?;
        (head.to_lowercase() == **start).then(|| rest[start.len()..].trim())
    })?;
    let name = ["named ", "called ", "som heter "].iter().find_map(|word| rest.strip_prefix(word)).map(str::trim);
    Some(serde_json::json!({"type": "deck_from_list", "name": name}))
}

#[cfg(test)]
#[path = "pasted_tests.rs"]
mod tests;
