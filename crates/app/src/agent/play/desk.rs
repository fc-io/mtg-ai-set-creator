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

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context as _, anyhow, bail, ensure};
use card::decks::{DeckFile, Part, Slot, Sort, base_of, basic_name, dir_of, in_dir};
use card::play::{
    Collection, Collections, DeckOp, Format, Library, PlayChange, Pool, apply_ops, auto_name, deck_key, deck_rel,
    folder_for, slot_of,
};
use serde_json::Value;

use super::{PlayContext, PlayEdit, sorting};
use crate::agent::review::{FieldChange, WARNING};
use crate::agent::{AgentAction, AgentReply};

/// A collection as the answer leaves it.
struct CollectionDraft {
    /// The folder the library has it in, or a new one is to get.
    folder: String,
    collection: Collection,
    before: Option<Collection>,
    changed: bool,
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

struct Desk<'a> {
    context: &'a PlayContext,
    library: Library,
    collections: Vec<CollectionDraft>,
    /// The decks the answer has named so far.
    decks: Vec<DeckDraft>,
    /// Pools read for decks of other collections, by their sets' codes.
    pools: HashMap<Vec<String>, std::sync::Arc<Pool>>,
    /// What the answer asked for that is so already, a sentence each.
    already: Vec<String>,
}

/// Reads `actions` into `reply`: its [`AgentAction::Play`]s and errors.
pub fn read(context: &PlayContext, actions: &[Value], reply: &mut AgentReply) {
    let collections = context.collections.iter().map(|collection| CollectionDraft {
        folder: collection.folder.clone(),
        collection: collection.clone(),
        before: Some(collection.clone()),
        changed: false,
    });
    let mut desk = Desk {
        context,
        library: Library::at(&context.root),
        collections: collections.collect(),
        decks: Vec::new(),
        pools: HashMap::new(),
        already: Vec::new(),
    };
    for action in actions {
        let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if let Err(err) = desk.action(kind, action) {
            reply.errors.push(match kind {
                "" => format!("{err:#}"),
                kind => format!("{kind}: {err:#}"),
            });
        }
    }
    for said in std::mem::take(&mut desk.already) {
        reply.text = format!("{}\n\n{said}", reply.text).trim().to_owned();
    }
    reply.actions.extend(desk.edits().into_iter().map(|edit| AgentAction::Play(Box::new(edit))));
}

/// The collection an action names; `format`, what it was called before
/// (answers kept from then).
fn collection_named(action: &Value) -> Option<&str> {
    text_of(action, "collection").or_else(|| text_of(action, "format"))
}

fn text_of<'v>(action: &'v Value, key: &str) -> Option<&'v str> {
    action.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// The name an action gives a deck, as the library will keep it.
fn deck_name_in(action: &Value) -> Option<&str> {
    text_of(action, "name").map(card::decks::without_ending).filter(|name| !name.is_empty())
}

fn part_of(action: &Value, key: &str) -> anyhow::Result<Option<Part>> {
    text_of(action, key).map(part_named).transpose()
}

pub(super) fn part_named(name: &str) -> anyhow::Result<Part> {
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
enum Copies {
    Some(u32),
    All,
}

/// `"4 SWE:shock"`, `"4x Shock"`, `"all Shock"`, `"Shock"` (one copy).
fn line_of(text: &str) -> anyhow::Result<(Copies, String)> {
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
fn lines_of(value: Option<&Value>) -> anyhow::Result<Vec<String>> {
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

/// `{"mountain": 10}` as steps setting a part's basic lands.
fn basics_of(value: &Value, part: Part) -> anyhow::Result<Vec<DeckOp>> {
    let counts = value.as_object().context("basics isn't a table such as {\"mountain\": 10}")?;
    counts
        .iter()
        .map(|(name, count)| {
            let Slot::Basic(index) = slot_of(name.trim()) else {
                bail!("{name} isn't a basic land (plains, island, swamp, mountain or forest)")
            };
            let count = count.as_u64().and_then(|n| u32::try_from(n).ok());
            let count = count.with_context(|| format!("the count of {name} isn't a whole number"))?;
            Ok(DeckOp::Set { part, card: basic_name(index).to_owned(), count })
        })
        .collect()
}

impl Desk<'_> {
    fn action(&mut self, kind: &str, action: &Value) -> anyhow::Result<()> {
        match kind {
            "create_deck" => self.create_deck(action),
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
                let ops = basics_of(action.get("basics").context("no basics given")?, part)?;
                ops.into_iter().for_each(|op| self.make(at, op));
                Ok(())
            }
            "sort_deck" => {
                let (parts, sort) = (sorting::parts_of(action)?, sorting::asked(action)?);
                let at = self.deck(action)?;
                parts.into_iter().for_each(|part| self.sort(at, part, sort));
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
                self.new_deck(folder, dir, name, deck);
                Ok(())
            }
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
                let named = card::play::sets_rename(&self.collections[at].collection, &sets);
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

    // ---- Finding things ----

    /// The collection called `name` (or in that folder), else the open one.
    fn collection(&self, name: Option<&str>) -> anyhow::Result<usize> {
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
    fn deck(&mut self, action: &Value) -> anyhow::Result<usize> {
        let Some(name) = text_of(action, "deck") else {
            let open = self.context.open.as_ref().context("no deck is open: say which")?;
            return self.take(&open.key.clone());
        };
        self.deck_called(name)
    }

    /// The deck called `name`, or as its file is (`Burn.toml`).
    fn deck_called(&mut self, name: &str) -> anyhow::Result<usize> {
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
        let called = |deck: &&super::Listed| {
            let live = self.context.open.iter().chain(&self.context.tabs).find(|open| open.key == deck.key);
            let live = live.map(|open| open.deck.name.trim()).filter(|name| !name.is_empty());
            let own = live.unwrap_or(&deck.name);
            own.eq_ignore_ascii_case(name) || in_dir(folder_of(&deck.key), own).eq_ignore_ascii_case(name)
        };
        let mut found: Vec<&super::Listed> =
            self.context.decks.iter().filter(|deck| listed.contains(&deck.key)).filter(called).collect();
        if named.len() + found.len() > 1 {
            // The open collection's own first.
            let here = |folder: &str| Some(folder) == open;
            let (n, f): (Vec<usize>, Vec<&super::Listed>) = (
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
    fn take(&mut self, key: &str) -> anyhow::Result<usize> {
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
        });
        Ok(self.decks.len() - 1)
    }

    /// The cards a deck of the collection `folder` may hold and those `deck`
    /// names anyway.
    fn pool(&mut self, folder: &str, deck: &DeckFile) -> std::sync::Arc<Pool> {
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
    /// land's name, a card's key, or a name only one card has. `held`: a
    /// card the deck holds may be named whatever set it is of (to take it
    /// out).
    fn card(&mut self, at: usize, asked: &str, held: bool) -> Result<String, String> {
        if let Slot::Basic(index) = slot_of(asked) {
            return Ok(basic_name(index).to_owned());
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

    // ---- Changing them ----

    /// Sorts `part` of the deck at `at`, or says that it is sorted so.
    fn sort(&mut self, at: usize, part: Part, sort: Sort) {
        let draft = &self.decks[at];
        let pool = self.pool(&draft.folder.clone(), &draft.deck.clone());
        let draft = &self.decks[at];
        let mut sorted = draft.deck.clone();
        sorted.sort_area(part, sort, &pool.cards);
        let same =
            draft.deck.layout.area(part).sort == sort && sorted.layout.area(part) == draft.deck.layout.area(part);
        if same {
            // A deck the answer makes starts sorted by mana value.
            if draft.before.is_some() {
                let how = sorting::laid_out(sort);
                self.already.push(format!("The {} of {} is already {how}.", part.title(), draft.name()));
            }
            return;
        }
        self.make(at, DeckOp::Sort { part, sort, across: None });
    }

    /// Makes `op` on the deck at `at`; one that can't be made is refused.
    fn make(&mut self, at: usize, op: DeckOp) {
        // Only a sort looks at the cards.
        let pool = matches!(op, DeckOp::Sort { .. }).then(|| {
            let draft = &self.decks[at];
            self.pool(&draft.folder.clone(), &draft.deck.clone())
        });
        let pool = pool.unwrap_or_default();
        let draft = &mut self.decks[at];
        draft.touched = true;
        let mut deck = draft.deck.clone();
        match op.apply(&mut deck, &pool.cards) {
            Ok(()) => {
                draft.deck = deck;
                draft.ops.push(op);
            }
            Err(err) => draft.refused.push(format!("{err:#}")),
        }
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
                steps.extend(basics_of(value, part)?);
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
        steps.into_iter().for_each(|op| self.make(at, op));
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
        if let Some(there) = self.context.dirs.iter().find_map(|key| {
            let (collection, dir) = card::play::split_key(key)?;
            (collection == folder && dir.eq_ignore_ascii_case(asked)).then_some(dir)
        }) {
            return Ok(there.to_owned());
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
        self.collections.push(CollectionDraft { folder, collection, before: None, changed: true });
        Ok(())
    }

    // ---- What becomes of it ----

    fn edits(mut self) -> Vec<PlayEdit> {
        let mut out = Vec::new();
        // The folder each collection has once written.
        let mut folders = BTreeMap::new();
        for draft in self.collections.iter().filter(|draft| draft.changed) {
            let mut changes = Vec::new();
            let old = draft.before.clone().unwrap_or_default();
            let mut field = |field: &str, before: String, after: String| {
                if before != after {
                    changes.push(change(field, Some(before).filter(|text| !text.is_empty()), Some(after)));
                }
            };
            field("name", old.name.clone(), draft.collection.name.clone());
            field("sets", old.format.sets.join(", "), draft.collection.format.sets.join(", "));
            if draft.before.is_some() && old.format.sets == draft.collection.format.sets {
                continue;
            }
            let folder = match old.name == draft.collection.name || draft.before.is_none() {
                true => draft.folder.clone(),
                false => {
                    let taken =
                        self.collections.iter().map(|other| other.folder.clone()).filter(|f| *f != draft.folder);
                    folder_for(&draft.collection.name, &taken.collect::<Vec<_>>())
                }
            };
            folders.insert(draft.folder.clone(), folder.clone());
            let (named, sets) = (draft.collection.name.clone(), draft.collection.format.sets.clone());
            let what = match draft.before {
                Some(_) => PlayChange::FormatSets { folder: draft.folder.clone(), sets },
                None => PlayChange::NewCollection {
                    folder: draft.folder.clone(),
                    name: Some(named.clone()).filter(|name| *name != auto_name(&sets)),
                    sets,
                },
            };
            let file = match draft.before {
                Some(_) => Library::format_rel(&folder),
                None => Library::collection_rel(&folder),
            };
            out.push(PlayEdit { change: what, title: named, file, changes, refused: Vec::new() });
        }
        for at in 0..self.decks.len() {
            let draft = &self.decks[at];
            // Made and archived by the same answer: nothing.
            if !draft.touched || (draft.archived && draft.before.is_none()) {
                continue;
            }
            let (folder, deck) = (draft.folder.clone(), draft.deck.clone());
            let pool = self.pool(&folder, &deck);
            out.push(finished(&self.library, &self.decks[at], &pool, folders.get(&folder).unwrap_or(&folder)));
        }
        out
    }
}

/// The folder of its collection's decks the deck `key` is in.
fn folder_of(key: &str) -> &str {
    card::play::split_key(key).map_or("", |(_, stem)| dir_of(stem))
}

fn change(field: impl Into<String>, before: Option<String>, after: Option<String>) -> FieldChange {
    FieldChange { field: field.into(), before, after }
}

/// The change that makes `draft`'s deck, in the collection whose folder is
/// `folder` once written.
fn finished(library: &Library, draft: &DeckDraft, pool: &Pool, folder: &str) -> PlayEdit {
    let title = draft.name().to_owned();
    if draft.archived {
        let key = draft.key.clone();
        return PlayEdit {
            file: deck_rel(&key),
            change: PlayChange::ArchiveDeck { key },
            title: draft.before.as_ref().map(|deck| deck.name.clone()).filter(|name| !name.is_empty()).unwrap_or(title),
            changes: vec![change("•", None, Some("Moved to the archive, where it can be restored".into()))],
            refused: draft.refused.clone(),
        };
    }
    let mut deck = draft.deck.clone();
    let old = draft.before.clone().unwrap_or_default();
    let mut changes = deck_changes(&old, &deck, pool);
    changes.extend(draft.refused.iter().map(|why| change(WARNING, None, Some(format!("Not made: {why}")))));
    let stem =
        |but: Option<&str>| card::play::deck_stem_for(&library.collection_dir(&draft.folder), &draft.dir, &title, but);
    match draft.before {
        Some(_) => {
            let renamed = old.name != deck.name;
            let own = card::play::split_key(&draft.key).map_or(draft.key.as_str(), |(_, stem)| stem);
            let stem = if renamed { stem(Some(own)) } else { own.to_owned() };
            PlayEdit {
                file: deck_rel(&deck_key(folder, &stem)),
                change: PlayChange::EditDeck {
                    key: draft.key.clone(),
                    rename: renamed.then(|| deck.name.clone()),
                    ops: draft.ops.clone(),
                },
                title,
                changes,
                refused: draft.refused.clone(),
            }
        }
        None => {
            // Its lists in the order they show.
            apply_ops(&mut deck, &[], &pool.cards).ok();
            PlayEdit {
                file: deck_rel(&deck_key(folder, &stem(None))),
                change: PlayChange::NewDeck {
                    folder: draft.folder.clone(),
                    dir: draft.dir.clone(),
                    name: title.clone(),
                    text: deck.to_toml(),
                },
                title,
                changes,
                refused: draft.refused.clone(),
            }
        }
    }
}

/// What differs between two versions of a deck: its name and notes, each
/// section's sort and size, and each card's copies ("Main Deck: Shock",
/// 2 → 4).
pub fn deck_changes(old: &DeckFile, new: &DeckFile, pool: &Pool) -> Vec<FieldChange> {
    let mut out = Vec::new();
    let some = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    for (field, before, after) in [("name", &old.name, &new.name), ("notes", &old.notes, &new.notes)] {
        if before != after {
            out.push(change(field, some(before), some(after)));
        }
    }
    if old.flag != new.flag {
        let flag = |deck: &DeckFile| {
            deck.flag.as_deref().map(|note| if note.is_empty() { "for review".into() } else { note.to_owned() })
        };
        out.push(change("flag", flag(old), flag(new).or_else(|| Some("cleared".into()))));
    }
    for part in Part::ALL {
        let [was, now] = [old, new].map(|deck| deck.layout.area(part).sort);
        if was != now {
            let label = |sort: Sort| Some(sort.label().to_owned());
            out.push(change(format!("{} sort", part.title()), label(was), label(now)));
        }
        let cards = |n: usize| (n > 0).then(|| crate::ui::count(n, "card", "cards"));
        let (before, after) = (old.part_count(part), new.part_count(part));
        if before != after {
            out.push(change(part.title(), cards(before), cards(after).or_else(|| Some("no cards".into()))));
        }
        let mut stacks: Vec<Slot> = Vec::new();
        for deck in [old, new] {
            let lines = deck.lines(part).0.into_iter().map(|line| Slot::Card(line.key()));
            for slot in lines.chain((0..5).map(Slot::Basic)) {
                if !stacks.contains(&slot) {
                    stacks.push(slot);
                }
            }
        }
        for slot in stacks {
            let (before, after) = (old.stack_count(part, &slot), new.stack_count(part, &slot));
            if before == after {
                continue;
            }
            let name = match &slot {
                Slot::Basic(index) => basic_name(*index).to_owned(),
                Slot::Card(key) => match (pool.get(key), card::decks::name_of(key)) {
                    (Some(card), _) => card.full_name(),
                    (None, Some(name)) => name.to_owned(),
                    (None, None) => key.clone(),
                },
            };
            let count = |n: u32| (n > 0).then(|| n.to_string());
            out.push(change(format!("{}: {name}", part.title()), count(before), count(after).or(Some("0".into()))));
        }
    }
    out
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

fn list(names: &[&str]) -> String {
    match names {
        [] => "none".into(),
        names if names.len() > 20 => format!("{}, and {} more", names[..20].join(", "), names.len() - 20),
        names => names.join(", "),
    }
}
