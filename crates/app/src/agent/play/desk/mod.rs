//! Reads an answer's deck and collection actions ([`super::system_prompt`]) and
//! works out what each deck and collection becomes, before anything is
//! written: [`read`] makes them on copies of the decks, in the answer's
//! order, and gives one [`PlayEdit`] a deck or collection, however many
//! actions were on it.
//!
//! A deck or collection is found by its name (or key) among those the library
//! has and those the answer makes; a card by its key, or its name, among
//! the cards of the deck's collection. So nothing in an answer is ever a path,
//! and what isn't found isn't written: a whole action on something unknown
//! is an error of the answer, one bad card of a deck's list is left out and
//! kept with the deck's change ([`PlayEdit::refused`]).

use std::collections::HashMap;

use anyhow::{Context as _, anyhow, bail, ensure};
use card::decks::{BasicLands, DeckFile, Drawn, Part, Slot, Sort, Spread, base_of, basic_name, in_dir};
use card::play::{
    Collection, Collections, DeckOp, Format, Laying, Library, PlaceCards, PlayChange, Pool, auto_name, deck_rel,
    folder_for, slot_of,
};
use serde_json::Value;

mod find;
mod outcome;
pub mod pasted;
mod places;
pub mod swap;

pub(super) use find::list;
pub(super) use outcome::change;
pub use outcome::deck_changes;
pub(super) use outcome::name_in;

use super::{PlayContext, PlayEdit, placing, sorting};
use crate::agent::{AgentAction, AgentReply};

/// A collection as the answer leaves it.
pub(super) struct CollectionDraft {
    /// The folder the library has it in, or a new one is to get.
    pub(super) folder: String,
    collection: Collection,
    before: Option<Collection>,
    changed: bool,
    /// The answer gives it a name.
    renamed: bool,
}

/// A deck as the answer leaves it.
struct DeckDraft {
    /// Its key in the library, or a new one's until it is written.
    key: String,
    folder: String,
    /// The folder of the collection's decks it is in, `""` for `decks/` itself.
    dir: String,
    deck: DeckFile,
    /// None for a deck the answer makes.
    before: Option<DeckFile>,
    ops: Vec<DeckOp>,
    archived: bool,
    refused: Vec<String>,
    touched: bool,
    /// The cards put in places, for its list of changes.
    placed: Vec<placing::Section>,
    /// The size its lands were suggested to.
    lands: Option<usize>,
    /// When the earlier version it was brought back to is from.
    earlier: Option<String>,
    /// The cards of the list it was made of, or of an earlier version.
    listed: Option<usize>,
    /// The cards added and not laid out yet.
    laying: Laying,
}

impl DeckDraft {
    fn name(&self) -> &str {
        match self.deck.name.trim() {
            "" => base_of(&self.key),
            name => name,
        }
    }

    /// Whether an answer's `name` is this deck: its name, or that in its
    /// folder (`Aggro/Burn`), as the library's list gives it.
    fn called(&self, name: &str) -> bool {
        self.name().eq_ignore_ascii_case(name) || in_dir(&self.dir, self.name()).eq_ignore_ascii_case(name)
    }
}

pub(super) struct Desk<'a> {
    pub(super) context: &'a PlayContext,
    pub(super) library: Library,
    pub(super) collections: Vec<CollectionDraft>,
    /// The decks the answer has named so far.
    decks: Vec<DeckDraft>,
    /// Pools read for decks of other collections, by their sets' codes.
    pools: HashMap<Vec<String>, std::sync::Arc<Pool>>,
    /// The basic lands of the formats of the decks it changes, by their
    /// sets' codes.
    lands: HashMap<Vec<String>, std::sync::Arc<BasicLands>>,
    /// What the answer asked for that is so already or can't be, a
    /// sentence each.
    pub(super) said: Vec<String>,
    /// The folders of decks, as the answer leaves them.
    dirs: Vec<places::Dir>,
    /// What moves decks and folders, in the answer's order.
    pub(super) steps: Vec<PlayEdit>,
}

/// Reads `actions` into `reply`: its [`AgentAction::Play`]s and errors.
pub fn read(context: &PlayContext, actions: &[Value], reply: &mut AgentReply) {
    let mut desk = Desk::on(context);
    for action in actions {
        let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if let Err(err) = desk.action(kind, action) {
            reply.errors.push(match kind {
                "" => format!("{err:#}"),
                kind => format!("{kind}: {err:#}"),
            });
        }
    }
    for said in std::mem::take(&mut desk.said) {
        reply.text = format!("{}\n\n{said}", reply.text).trim().to_owned();
    }
    reply.actions.extend(desk.edits().into_iter().map(|edit| AgentAction::Play(Box::new(edit))));
}

/// The collection an action names; `format`, what it was called before
/// (answers kept from then).
fn collection_named(action: &Value) -> Option<&str> {
    text_of(action, "collection").or_else(|| text_of(action, "format"))
}

pub(in crate::agent) fn text_of<'v>(action: &'v Value, key: &str) -> Option<&'v str> {
    action.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// The name an action gives a deck, as the library will keep it.
fn deck_name_in(action: &Value) -> Option<&str> {
    text_of(action, "name").map(card::decks::without_ending).filter(|name| !name.is_empty())
}

fn part_of(action: &Value, key: &str) -> anyhow::Result<Option<Part>> {
    text_of(action, key).map(part_named).transpose()
}

pub(in crate::agent) fn part_named(name: &str) -> anyhow::Result<Part> {
    let name = name.to_lowercase();
    Ok(match name.as_str() {
        "main" | "main deck" | "maindeck" | "main_deck" | "deck" => Part::Main,
        "sideboard" | "side" => Part::Sideboard,
        "interest" | "cards of interest" | "cards_of_interest" | "maybeboard" => Part::Interest,
        _ => bail!("there is no section {name} (main, sideboard or interest)"),
    })
}

/// How many copies a line asks for: a number, or every one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::agent) enum Copies {
    Some(u32),
    All,
}

/// `"4 SWE:shock"`, `"4x Shock"`, `"all Shock"`, `"Shock"` (one copy).
pub(in crate::agent) fn line_of(text: &str) -> anyhow::Result<(Copies, String)> {
    let text = text.trim();
    ensure!(!text.is_empty(), "a line names no card");
    let Some((first, rest)) = text.split_once(char::is_whitespace) else { return Ok((Copies::Some(1), text.into())) };
    let rest = rest.trim().to_owned();
    if first.eq_ignore_ascii_case("all") {
        return Ok((Copies::All, rest));
    }
    let digits = first.strip_suffix(['x', 'X']).unwrap_or(first);
    if digits.starts_with('-') && digits[1..].bytes().all(|c| c.is_ascii_digit()) && digits.len() > 1 {
        bail!("{text}: a count can't be less than 0");
    }
    match digits.bytes().all(|c| c.is_ascii_digit()) && !digits.is_empty() {
        true => {
            let count = digits.parse().map_err(|_| anyhow!("{text}: that isn't a count"))?;
            Ok((Copies::Some(count), rest))
        }
        false => Ok((Copies::Some(1), text.into())),
    }
}

/// The lines of a list of cards: strings, or a table of counts by card.
pub(in crate::agent) fn lines_of(value: Option<&Value>) -> anyhow::Result<Vec<String>> {
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(line)) => Ok(vec![line.clone()]),
        Some(Value::Array(lines)) => lines
            .iter()
            .map(|line| match line {
                Value::String(line) => Ok(line.clone()),
                Value::Object(line) => {
                    let card = line.get("card").and_then(Value::as_str).context("a card's line without its card")?;
                    let count = line.get("count").map_or(Value::from(1), Value::clone);
                    Ok(format!("{} {card}", count.to_string().trim_matches('"')))
                }
                other => bail!("{other} isn't a count and a card"),
            })
            .collect(),
        Some(Value::Object(counts)) => {
            Ok(counts.iter().map(|(card, count)| format!("{} {card}", count.to_string().trim_matches('"'))).collect())
        }
        Some(other) => bail!("{other} isn't a list of cards"),
    }
}

/// `{"mountain": 10}`: how many of which basic lands.
pub(in crate::agent) fn basics_of(value: &Value) -> anyhow::Result<Vec<(usize, u32)>> {
    let counts = value.as_object().context("basics isn't a table such as {\"mountain\": 10}")?;
    counts
        .iter()
        .map(|(name, count)| {
            let Slot::Basic(index) = slot_of(name.trim()) else {
                bail!("{name} isn't a basic land (plains, island, swamp, mountain or forest)")
            };
            let count = count.as_u64().and_then(|n| u32::try_from(n).ok());
            let count = count.with_context(|| format!("the count of {name} isn't a whole number"))?;
            Ok((index, count))
        })
        .collect()
}

/// A stack as a [`DeckOp`] names it.
fn card_name(slot: &Slot) -> String {
    match slot {
        Slot::Card(key) => key.clone(),
        Slot::Basic(index) => basic_name(*index).to_owned(),
    }
}

impl<'a> Desk<'a> {
    /// An empty desk in the library `context` tells of.
    pub(super) fn on(context: &'a PlayContext) -> Desk<'a> {
        let collections = context.collections.iter().map(|collection| CollectionDraft {
            folder: collection.folder.clone(),
            collection: collection.clone(),
            before: Some(collection.clone()),
            changed: false,
            renamed: false,
        });
        Desk {
            context,
            library: Library::at(&context.root),
            collections: collections.collect(),
            decks: Vec::new(),
            pools: HashMap::new(),
            lands: HashMap::new(),
            said: Vec::new(),
            dirs: context.dirs.iter().map(|key| places::Dir { name: key.clone(), now: key.clone() }).collect(),
            steps: Vec::new(),
        }
    }

    /// The deck at `at` on the desk: its key and what it holds.
    pub(super) fn deck_at(&self, at: usize) -> (String, DeckFile) {
        (self.decks[at].key.clone(), self.decks[at].deck.clone())
    }
}

impl Desk<'_> {
    fn action(&mut self, kind: &str, action: &Value) -> anyhow::Result<()> {
        match kind {
            "create_deck" => self.create_deck(action),
            "restore_version" => self.restore_version(action),
            "swap_card" => self.swap_card(action),
            "deck_from_list" => self.deck_from_list(action),
            "add_cards" | "remove_cards" | "set_cards" | "move_cards" => {
                let at = self.deck(action)?;
                let list = action.get("cards").or_else(|| action.get("card"));
                let lines = lines_of(list)?;
                ensure!(!lines.is_empty(), "no cards given");
                let (from, to) = match kind {
                    "move_cards" => {
                        let from = part_of(action, "from")?.unwrap_or(Part::Main);
                        (from, part_of(action, "to")?.context("no section to move them to")?)
                    }
                    _ => {
                        let part = part_of(action, "section")?.unwrap_or(Part::Main);
                        (part, part)
                    }
                };
                self.change_cards(at, kind, from, to, &lines);
                Ok(())
            }
            "set_basics" => {
                let at = self.deck(action)?;
                let part = part_of(action, "section")?.unwrap_or(Part::Main);
                let counts = basics_of(action.get("basics").context("no basics given")?)?;
                counts.into_iter().for_each(|(index, count)| self.set_land(at, part, index, count));
                Ok(())
            }
            "suggest_lands" => {
                let total = match action.get("total").filter(|total| !total.is_null()) {
                    None => card::decks::MIN_MAIN,
                    Some(total) => {
                        let read = total.as_u64().or_else(|| total.as_str()?.trim().parse().ok());
                        read.and_then(|n| usize::try_from(n).ok())
                            .with_context(|| format!("the total {total} isn't a number of cards"))?
                    }
                };
                let at = self.deck(action)?;
                self.suggest_lands(at, total);
                Ok(())
            }
            "sort_deck" => {
                let (parts, asked) = (sorting::parts_of(action)?, sorting::asked(action)?);
                let at = self.deck(action)?;
                parts.into_iter().for_each(|part| self.sort(at, part, asked));
                Ok(())
            }
            "place_cards" => {
                let (parts, places) = (sorting::parts_of(action)?, placing::places_of(action)?);
                let [part] = parts[..] else { bail!("cards are placed in one section at a time") };
                let at = self.deck(action)?;
                self.place(at, part, places);
                Ok(())
            }
            "set_deck_notes" => {
                let at = self.deck(action)?;
                let text = action.get("notes").and_then(Value::as_str).context("no notes given")?.trim().to_owned();
                self.make(at, DeckOp::Notes { text });
                Ok(())
            }
            // As a card's `"flag"`: a note, "" to clear, true or false.
            "set_deck_flag" => {
                let at = self.deck(action)?;
                let note = match action.get("flag").context("no flag given: a note, or \"\" to clear it")? {
                    Value::Bool(true) => Some(String::new()),
                    Value::Bool(false) | Value::Null => None,
                    Value::String(note) => Some(note.trim().to_owned()).filter(|note| !note.is_empty()),
                    other => bail!("{other} isn't a flag's note"),
                };
                self.make(at, DeckOp::Flag { note });
                Ok(())
            }
            "reply_to_review" => {
                let text = text_of(action, "text").context("the reply has no text")?.to_owned();
                let at = self.deck(action)?;
                let draft = &self.decks[at];
                let (key, title) = (draft.key.clone(), draft.name().to_owned());
                ensure!(draft.before.is_some(), "a new deck has no review to reply in");
                let line = outcome::change("comment", None, Some(text.clone()));
                self.step(PlayChange::Comment { key: key.clone(), text }, &title, deck_rel(&key), vec![line]);
                Ok(())
            }
            "rename_deck" => {
                let name = deck_name_in(action).context("no new name given")?;
                let at = self.deck(action)?;
                self.decks[at].deck.name = name.to_owned();
                self.decks[at].touched = true;
                Ok(())
            }
            "duplicate_deck" => {
                let name = deck_name_in(action).context("the copy has no name")?;
                let at = self.deck(action)?;
                let draft = &self.decks[at];
                let (folder, dir, deck) = (draft.folder.clone(), draft.dir.clone(), draft.deck.clone());
                let laying = draft.laying.clone();
                let copy = self.new_deck(folder, dir, name, deck);
                self.decks[copy].laying = laying;
                Ok(())
            }
            "move_deck" | "copy_deck" => self.transfer_deck(kind == "move_deck", action),
            "move_folder" | "copy_folder" => self.transfer_folder(kind == "move_folder", action),
            "create_folder" => self.create_folder(action),
            "rename_folder" => self.rename_folder(action),
            "remove_folder" | "delete_folder" => self.remove_folder(action),
            "rename_collection" => self.rename_collection(action),
            "restore_deck" => self.restore_deck(action),
            "archive_deck" => {
                let at = self.deck(action)?;
                self.decks[at].archived = true;
                self.decks[at].touched = true;
                Ok(())
            }
            "create_collection" | "create_format" => self.create_collection(action),
            "set_format_sets" => {
                let at = self.collection(collection_named(action))?;
                let sets = self.sets_of(action)?;
                let draft = &self.collections[at];
                let named = !draft.renamed && card::play::sets_rename(&draft.collection, &sets);
                let name = named.then(|| self.free_name(&auto_name(&sets), Some(at)));
                let draft = &mut self.collections[at];
                ensure!(
                    draft.collection.format.error.is_none(),
                    "{}'s format.toml doesn't read",
                    draft.collection.name
                );
                if let Some(name) = name {
                    draft.collection.name = name;
                }
                draft.collection.format.sets = sets;
                draft.changed = true;
                Ok(())
            }
            "" => bail!("The agent asked for an action without a type"),
            _ => bail!("the agent can't do that here: it changes only decks and collections"),
        }
    }

    // ---- Changing them ----

    /// Sorts `part` of the deck at `at`, or lays it out otherwise, or says
    /// that it is so already.
    fn sort(&mut self, at: usize, part: Part, asked: sorting::Asked) {
        let draft = &self.decks[at];
        let pool = self.pool(&draft.folder.clone(), &draft.deck.clone());
        let draft = &self.decks[at];
        let is = draft.deck.layout.area(part);
        let (sort, spread) = asked.of(is.sort, is.spread);
        let mut sorted = draft.deck.clone();
        sorted.arrange(part, Some(sort), Some(spread), None, &pool.cards);
        let same = (is.sort, is.spread) == (sort, spread) && sorted.layout.area(part) == is;
        if same {
            // A deck the answer makes starts sorted by mana value.
            if draft.before.is_some() {
                let how = asked.words();
                self.said.push(format!("The {} of {} is already {how}.", part.title(), draft.name()));
            }
            return;
        }
        // As wide as the request said it is drawn, so that places counted
        // after it are the ones meant.
        let across = self.across(at, part).filter(|_| (sort, spread) == (Sort::Custom, Spread::Columns));
        self.make(at, DeckOp::Sort { part, sort: Some(sort), spread: Some(spread), across });
    }

    /// The columns `part` of the deck at `at` is drawn with, if it is open.
    fn across(&self, at: usize, part: Part) -> Option<usize> {
        let key = &self.decks[at].key;
        self.context.open.iter().chain(&self.context.tabs).find(|open| open.key == *key)?.across(part)
    }

    /// How the sections of the deck at `at` are drawn, if it is open.
    fn drawn(&self, at: usize) -> [Option<Drawn>; 3] {
        Part::ALL.map(|part| Some(Drawn { columns: self.across(at, part)?, ..Drawn::default() }))
    }

    /// Puts cards of `part` of the deck at `at` in `places`: with those the
    /// answer put in the part just before, as one step, so that no place
    /// takes the copies of another.
    fn place(&mut self, at: usize, part: Part, places: Vec<placing::Asked>) {
        let name = self.decks[at].name().to_owned();
        if self.decks[at].deck.layout.area(part).is_free() {
            let how = "is arranged freely, without columns, so its cards stay where they are";
            return self.said.push(format!("The {} of {name} {how}.", part.title()));
        }
        let mut wanted = Vec::new();
        for place in places {
            let mut cards = Vec::new();
            for line in &place.cards {
                let read = line_of(line).and_then(|(copies, asked)| {
                    let card = self.card(at, &asked, true).map_err(|why| anyhow!(why))?;
                    let held = self.decks[at].deck.stack_count(part, &slot_of(&card));
                    ensure!(held > 0, "{} has no {card}", part.title());
                    // A card alone is every copy of it.
                    let counted = line.trim_start().starts_with(|c: char| c.is_ascii_digit());
                    match copies {
                        Copies::Some(count) if counted => {
                            ensure!(count > 0, "a count of {card} is at least 1");
                            ensure!(count <= held, "{} has {held} {card}, not {count}", part.title());
                            Ok((card, Some(count)))
                        }
                        _ => Ok((card, None)),
                    }
                });
                match read {
                    Ok(card) => cards.push(card),
                    Err(err) => self.refuse(at, format!("{err:#}")),
                }
            }
            if !cards.is_empty() {
                wanted.push(PlaceCards { cards, row: place.row, column: place.column });
            }
        }
        if wanted.is_empty() {
            return;
        }
        let across = self.across(at, part);
        let pool = self.pool(&self.decks[at].folder.clone(), &self.decks[at].deck.clone());
        let drawn = self.drawn(at);
        let draft = &mut self.decks[at];
        draft.laying.drawn = drawn;
        draft.laying.settle(&mut draft.deck, &pool.cards);
        let earlier = matches!(draft.ops.last(), Some(DeckOp::Place { part: own, .. }) if *own == part);
        let (mut deck, mut all) = match draft.placed.last().filter(|_| earlier) {
            Some(last) => (DeckFile { name: draft.deck.name.clone(), ..last.from.clone() }, last.places.clone()),
            None => (draft.deck.clone(), Vec::new()),
        };
        let from = deck.clone();
        all.extend(wanted);
        let places: Vec<_> = all.iter().map(PlaceCards::place).collect();
        let done = match deck.place_cards(part, &places, across, &pool.cards) {
            Ok(done) => done,
            Err(err) => return self.refuse(at, format!("{err:#}")),
        };
        let section = placing::Section { part, from, places: all, done };
        if section.done.iter().all(|placed| !placed.moved) {
            self.said.push(format!("Those cards are in that place in the {} of {name} already.", part.title()));
            return;
        }
        if let Some(why) = section.nearer() {
            self.said.push(why);
        }
        if earlier {
            draft.ops.pop();
            draft.placed.pop();
        }
        draft.ops.push(DeckOp::Place { part, places: section.places.clone(), across });
        draft.placed.push(section);
        draft.deck = deck;
        draft.touched = true;
    }

    /// Gives the deck at `at` the lands Suggest Lands does, to `total` cards,
    /// and says when that isn't what comes of it.
    fn suggest_lands(&mut self, at: usize, total: usize) {
        let refused = self.decks[at].refused.len();
        let before = self.decks[at].deck.clone();
        let touched = self.decks[at].touched;
        let lands = self.land_picks(at).map(|slot| card_name(&slot)).to_vec();
        self.make(at, DeckOp::Lands { total, lands });
        let draft = &mut self.decks[at];
        if draft.refused.len() > refused {
            return;
        }
        draft.lands = Some(total);
        let (name, main) = (draft.name().to_owned(), draft.deck.main_count());
        let same = (draft.deck.basics, &draft.deck.main) == (before.basics, &before.main);
        if same {
            draft.ops.pop();
            draft.touched = touched;
        }
        let cards = crate::ui::count(main, "card", "cards");
        if main > total {
            self.said.push(format!(
                "{name} has {cards} without added basic lands, more than {total}, so Suggest Lands gives it none."
            ));
        } else if main < total {
            self.said.push(format!(
                "The spells of {name} ask for no color, so Suggest Lands leaves its lands as they are ({cards})."
            ));
        } else if same {
            self.said.push(format!("{name} already has the lands Suggest Lands gives it ({cards})."));
        }
    }

    /// What the deck at `at` gets for each basic land: its format's own card
    /// if a set has one, as the land icons add.
    fn land_picks(&mut self, at: usize) -> [Slot; 5] {
        let (folder, deck) = (self.decks[at].folder.clone(), self.decks[at].deck.clone());
        let pool = self.pool(&folder, &deck);
        let format = self.collections.iter().find(|draft| draft.folder == folder);
        let codes = format.map(|draft| draft.collection.format.sets.clone()).unwrap_or_default();
        let sets = &self.context.sets;
        let lands = self.lands.entry(codes).or_insert_with_key(|codes| {
            let roots = sets.roots_of(codes).into_iter();
            let metas = roots.map(|(code, root)| (code, card::project::load_set(&root).unwrap_or_default()));
            BasicLands::new(&pool.cards, &metas.collect(), codes).into()
        });
        lands.picks(&deck, &pool.cards)
    }

    /// Gives `part` of the deck at `at` exactly `count` of the basic land
    /// `index`, whichever printings it has.
    fn set_land(&mut self, at: usize, part: Part, index: usize, count: u32) {
        let to = self.land_picks(at)[index].clone();
        let deck = self.decks[at].deck.clone();
        let pool = self.pool(&self.decks[at].folder.clone(), &deck);
        let steps = deck.lands_set(part, index, count, &to, &pool.cards);
        if steps.is_empty() {
            // So already, said as any count that is.
            let own = deck.stack_count(part, &to);
            return self.make(at, DeckOp::Set { part, card: card_name(&to), count: own });
        }
        for (slot, count) in steps {
            self.make(at, DeckOp::Set { part, card: card_name(&slot), count });
        }
    }

    /// Takes `count` of the basic land `index` (all for `None`) out of
    /// `part`, whichever printings it has, to the part `to` if there is one.
    fn take_lands(&mut self, at: usize, (part, to): (Part, Option<Part>), index: usize, count: Option<u32>) {
        let pick = self.land_picks(at)[index].clone();
        let deck = self.decks[at].deck.clone();
        let pool = self.pool(&self.decks[at].folder.clone(), &deck);
        let held = deck.land_counts(part, &pool.cards)[index];
        let count = count.unwrap_or(held);
        let name = basic_name(index);
        if held == 0 || count == 0 || count > held {
            let part = part.title();
            return self.refuse(
                at,
                match (held, count) {
                    (0, _) => format!("{part} has no {name}"),
                    (_, 0) => format!("a count of {name} is at least 1"),
                    _ => format!("{part} has {held} {name}, not {count}"),
                },
            );
        }
        for (slot, count) in deck.lands_taken(part, index, count, &pick, &pool.cards) {
            let (card, count) = (card_name(&slot), Some(count));
            self.make(
                at,
                match to {
                    Some(to) => DeckOp::Move { from: part, to, card, count },
                    None => DeckOp::Remove { part, card, count },
                },
            );
        }
    }

    /// Makes `op` on the deck at `at`; one that can't be made is refused.
    fn make(&mut self, at: usize, op: DeckOp) {
        // Only a sort and the lands look at the cards.
        let pool = matches!(op, DeckOp::Sort { .. } | DeckOp::Lands { .. } | DeckOp::Become { .. }).then(|| {
            let draft = &self.decks[at];
            self.pool(&draft.folder.clone(), &draft.deck.clone())
        });
        let (pool, drawn) = (pool.unwrap_or_default(), self.drawn(at));
        let draft = &mut self.decks[at];
        draft.touched = true;
        draft.laying.drawn = drawn;
        let mut deck = draft.deck.clone();
        match draft.laying.step(&op, &mut deck, &pool.cards) {
            Ok(()) => {
                draft.deck = deck;
                draft.ops.push(op);
            }
            Err(err) => draft.refused.push(format!("{err:#}")),
        }
    }

    /// `restore_version`: the deck as a version of its history has it.
    fn restore_version(&mut self, action: &Value) -> anyhow::Result<()> {
        use crate::agent::tools::history;
        let at = self.deck(action)?;
        let asked = text_of(action, "version").context("no version given: read_history gives them")?.to_owned();
        ensure!(self.decks[at].before.is_some(), "a new deck has no earlier version");
        let (history, file) = history::of_deck(&self.library, &self.decks[at].key)?;
        let entry = history::version(&history, &file, &asked)?;
        let text = history.version_at(&entry.id, &file)?.context("the deck wasn't there in that version")?;
        let text = String::from_utf8(text).context("that version isn't text")?;
        let (name, before) = (self.decks[at].name().to_owned(), self.decks[at].deck.clone());
        let (refused, touched) = (self.decks[at].refused.len(), self.decks[at].touched);
        self.make(at, DeckOp::Become { text });
        let (when, draft) = (history::at(entry.time), &mut self.decks[at]);
        if draft.refused.len() > refused {
            return Ok(());
        }
        if draft.deck == before {
            draft.ops.pop();
            draft.touched = touched;
            self.said.push(format!("{name} is as it was {when} already."));
            return Ok(());
        }
        // The size and the cards are that version's, not mistakes to repair.
        draft.listed = Some(draft.deck.main_count() + draft.deck.sideboard_count());
        draft.earlier = Some(when.clone());
        self.said
            .push(format!("{name} is as it was {when} again, as a new save: what came after is still in its history."));
        Ok(())
    }

    fn change_cards(&mut self, at: usize, kind: &str, from: Part, to: Part, lines: &[String]) {
        for line in lines {
            let (copies, asked) = match line_of(line) {
                Ok(line) => line,
                Err(err) => {
                    self.refuse(at, format!("{err:#}"));
                    continue;
                }
            };
            // A basic land by its name is any printing of it the deck has.
            if let Slot::Basic(index) = slot_of(asked.trim()) {
                match (kind, copies) {
                    ("set_cards", Copies::Some(count)) => {
                        self.set_land(at, to, index, count);
                        continue;
                    }
                    ("remove_cards" | "move_cards", _) if kind != "move_cards" || from != to => {
                        let count = match copies {
                            Copies::Some(count) => Some(count),
                            Copies::All => None,
                        };
                        self.take_lands(at, (from, (kind == "move_cards").then_some(to)), index, count);
                        continue;
                    }
                    _ => {}
                }
            }
            let taking = kind != "add_cards" && (kind != "set_cards" || copies == Copies::Some(0));
            let card = match self.card(at, &asked, taking) {
                Ok(card) => card,
                Err(why) => {
                    self.refuse(at, why);
                    continue;
                }
            };
            let count = match copies {
                Copies::Some(count) => Some(count),
                Copies::All => None,
            };
            let op = match (kind, count) {
                ("add_cards", Some(count)) => DeckOp::Add { part: to, card, count },
                ("set_cards", Some(count)) => DeckOp::Set { part: to, card, count },
                ("remove_cards", count) => DeckOp::Remove { part: from, card, count },
                ("move_cards", count) => DeckOp::Move { from, to, card, count },
                _ => {
                    self.refuse(at, format!("{line}: say how many copies"));
                    continue;
                }
            };
            self.make(at, op);
        }
    }

    fn refuse(&mut self, at: usize, why: String) {
        self.decks[at].refused.push(why);
        self.decks[at].touched = true;
    }

    /// A new deck on the desk, called `name`, in the collection in `folder`,
    /// in the folder `dir` of its decks.
    fn new_deck(&mut self, folder: String, dir: String, name: &str, mut deck: DeckFile) -> usize {
        deck.name = name.to_owned();
        let n = self.decks.len();
        self.decks.push(DeckDraft {
            // No deck's key has a colon.
            key: format!("{folder}/new:{n}"),
            folder,
            dir,
            deck,
            before: None,
            ops: Vec::new(),
            archived: false,
            refused: Vec::new(),
            touched: true,
            placed: Vec::new(),
            lands: None,
            listed: None,
            earlier: None,
            laying: Laying::default(),
        });
        n
    }

    fn create_deck(&mut self, action: &Value) -> anyhow::Result<()> {
        let name = deck_name_in(action).context("the new deck has no name")?;
        let collection = self.collection(collection_named(action))?;
        let mut steps = Vec::new();
        for (key, part) in
            [("basics", Part::Main), ("sideboard_basics", Part::Sideboard), ("interest_basics", Part::Interest)]
        {
            if let Some(value) = action.get(key).filter(|value| !value.is_null()) {
                steps.extend(basics_of(value)?.into_iter().map(|(index, count)| (part, index, count)));
            }
        }
        let lists = [("main", Part::Main), ("sideboard", Part::Sideboard), ("interest", Part::Interest)]
            .map(|(key, part)| lines_of(action.get(key)).map(|lines| (part, lines)));
        let folder = self.collections[collection].folder.clone();
        let dir = self.dir_of_action(&folder, action)?;
        let at = self.new_deck(folder, dir, name, DeckFile::default());
        for list in lists {
            match list {
                Ok((part, lines)) => self.change_cards(at, "add_cards", part, part, &lines),
                Err(err) => self.refuse(at, format!("{err:#}")),
            }
        }
        // Given again with the lists ("10 Mountain" in main), they are what
        // this says.
        steps.into_iter().for_each(|(part, index, count)| self.set_land(at, part, index, count));
        if let Some(notes) = text_of(action, "notes") {
            self.make(at, DeckOp::Notes { text: notes.to_owned() });
        }
        Ok(())
    }

    /// The folder of the decks of the collection in `folder` that `action`
    /// names (`Aggro/Red`), one there is by whatever case, else a new one;
    /// `""` when it names none.
    fn dir_of_action(&self, folder: &str, action: &Value) -> anyhow::Result<String> {
        let Some(asked) = text_of(action, "folder") else { return Ok(String::new()) };
        let asked = asked.trim_end_matches('/');
        if let Some(there) = self.dir_called(folder, asked)? {
            return Ok(card::play::split_key(&there.now).map_or("", |(_, dir)| dir).to_owned());
        }
        ensure!(
            asked.split('/').all(card::play::is_folder_name) && asked.split('/').next() != Some("collections"),
            "{asked} can't be a folder of decks (a name, or names with / between them)"
        );
        Ok(asked.to_owned())
    }

    /// The codes `action`'s sets name, each a set the library knows and has.
    fn sets_of(&self, action: &Value) -> anyhow::Result<Vec<String>> {
        let named = action.get("sets").and_then(Value::as_array).context("no sets given")?;
        let mut codes: Vec<String> = Vec::new();
        for set in named {
            let name = set.as_str().map(str::trim).context("a set isn't a code")?;
            let known = self.context.sets.list();
            let found = known
                .iter()
                .find(|set| set.code == name)
                .or_else(|| known.iter().find(|set| set.code.eq_ignore_ascii_case(name)))
                .or_else(|| known.iter().find(|set| set.name.eq_ignore_ascii_case(name)));
            let found = found.with_context(|| {
                let codes: Vec<&str> = known.iter().map(|set| set.code.as_str()).collect();
                format!("there is no set {name} (there are: {})", list(&codes))
            })?;
            ensure!(!found.is_missing(), "the folder of {} is missing", found.label());
            if !codes.contains(&found.code) {
                codes.push(found.code.clone());
            }
        }
        ensure!(!codes.is_empty(), "a format needs a set");
        Ok(codes)
    }

    /// `name`, numbered when a collection but the one `at` has it, as the
    /// library does it.
    fn free_name(&self, name: &str, at: Option<usize>) -> String {
        let others = self.collections.iter().enumerate().filter(|(ix, _)| Some(*ix) != at);
        Collections { list: others.map(|(_, draft)| draft.collection.clone()).collect() }.free_name(name, None)
    }

    fn create_collection(&mut self, action: &Value) -> anyhow::Result<()> {
        let sets = self.sets_of(action)?;
        let name = text_of(action, "name").map_or_else(|| auto_name(&sets), str::to_owned);
        let name = self.free_name(&name, None);
        let taken: Vec<String> = self.collections.iter().map(|draft| draft.folder.clone()).collect();
        let folder = folder_for(&name, &taken);
        let format = Format::of(&sets);
        let collection = Collection { name, format, folder: folder.clone(), ..Default::default() };
        self.collections.push(CollectionDraft { folder, collection, before: None, changed: true, renamed: false });
        Ok(())
    }
}
