//! Changes to the library made as one step: what the agent's answers do in
//! Constructed (`docs/agent.md`, "Decks"). An answer is a list of
//! [`PlayChange`]s; [`Library::apply`] checks every one of them first and
//! writes nothing when one can't be made, then writes them without
//! committing (the caller records the whole answer as one step,
//! [`Library::commit_as`]) and says what it did ([`Done`]), which
//! [`Library::undo`] takes back.
//!
//! Only the library's decks and its collections' own files are ever written: a change
//! names a deck by its key and a collection by its folder, both looked up among
//! those there are, and [`Library::own_file`] refuses any path that isn't
//! one of theirs or goes through a link. Nothing is deleted: a deck taken
//! away goes to the library's archive.
//!
//! A deck's change is a list of steps ([`DeckOp`]) made on the deck as its
//! file holds it when it is written, not a whole new text: an edit made
//! while the agent was answering stays, and so does everything a step isn't
//! about (the layout, fields of a newer version).

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::collections::{
    COLLECTION_FILE, COLLECTIONS_DIR, collection_of_rel, deck_key, deck_rel, deck_stem_for, key_of_rel, split_key,
};
use super::decks::{clean_name, shown};
use super::format::FORMAT_FILE;
use super::steps::Names;
use super::{Collection, DeckSave, How, Library, Pool, Sets, Transferred};
use crate::Card;
use crate::archive::Archive;
use crate::decks::{self as files, CardSize, DeckFile, Drawn, MAX_COUNT, Part, Slot, Sort, Spread};
use crate::draft::deck::BASICS;

/// One step of a deck's change. `card` is a card's key (`SWE:shock`) or an
/// ordinary basic land's name (`Mountain`: the added basics).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeckOp {
    Add {
        part: Part,
        card: String,
        count: u32,
    },
    /// `count` copies fewer; every copy for `None`.
    Remove {
        part: Part,
        card: String,
        count: Option<u32>,
    },
    /// Exactly `count` copies; none for 0.
    Set {
        part: Part,
        card: String,
        count: u32,
    },
    /// `count` copies (every one for `None`) from a part to another.
    Move {
        from: Part,
        to: Part,
        card: String,
        count: Option<u32>,
    },
    /// Lays the part out by `sort`, on `spread`, or both, as the deck
    /// builder's Sort and Layout dropdowns do ([`DeckFile::arrange`]):
    /// `across`, the columns the part is drawn with, when they aren't those
    /// it is said to be ([`DeckOp::Drawn`]).
    Sort {
        part: Part,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "known_sort")]
        sort: Option<Sort>,
        #[serde(default, skip_serializing_if = "Option::is_none", rename = "layout")]
        spread: Option<Spread>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        across: Option<usize>,
    },
    /// Puts cards of the part in columns and rows of it
    /// ([`DeckFile::place_cards`]); `across`, the columns it was drawn with
    /// when they were counted.
    Place {
        part: Part,
        places: Vec<PlaceCards>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        across: Option<usize>,
    },
    /// The basic lands that make the main deck `total` cards, as the deck
    /// builder's Suggest Lands gives them ([`DeckFile::suggest_lands`]).
    /// `lands`, white to green, are the cards it gets for them
    /// ([`files::BasicLands`]), as `card` names them: a kind left out is the
    /// preset.
    Lands {
        total: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lands: Vec<String>,
    },
    /// How the part is drawn, when it is: what the steps after it add goes
    /// where it shows ([`Laying`]).
    Drawn {
        part: Part,
        columns: usize,
        points: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<CardSize>,
    },
    Notes {
        text: String,
    },
    /// The deck as the file `text` has it, an earlier version of it: its
    /// cards, notes and layout; its name and flag stay as they are.
    Become {
        text: String,
    },
    /// Flags the deck for review, with a note for its thread ("" for
    /// none), or clears its flag (`None`).
    Flag {
        note: Option<String>,
    },
}

/// A sort kept in a chat before Free was a layout reads as none: nothing of
/// the answer is lost for it.
fn known_sort<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Sort>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.as_deref().and_then(Sort::from_key))
}

/// Cards for one place of a section: a [`crate::decks::Place`] by its cards'
/// keys, as [`DeckOp`]s name them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceCards {
    pub cards: Vec<(String, Option<u32>)>,
    pub row: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
}

impl PlaceCards {
    pub fn place(&self) -> crate::decks::Place {
        let cards = self.cards.iter().map(|(card, count)| (slot_of(card), *count)).collect();
        crate::decks::Place { cards, row: self.row, column: self.column }
    }
}

/// The stack a [`DeckOp`]'s `card` names.
pub fn slot_of(card: &str) -> Slot {
    match BASICS.iter().position(|basic| basic.eq_ignore_ascii_case(card)) {
        Some(index) => Slot::Basic(index),
        None => Slot::Card(card.to_owned()),
    }
}

/// Gives `slot` exactly `count` copies in `part`.
fn set_slot(deck: &mut DeckFile, part: Part, slot: &Slot, card: &str, count: u32) -> Result<()> {
    ensure!(count <= MAX_COUNT, "{count} copies of {card}: a deck's line holds at most {MAX_COUNT}");
    match slot {
        Slot::Card(key) => deck.set_count(part, key, count),
        Slot::Basic(_) => deck.add_slot(part, slot, count as i32 - deck.stack_count(part, slot) as i32),
    }
    ensure!(deck.stack_count(part, slot) == count, "{} has no room for {card}", part.title());
    Ok(())
}

impl DeckOp {
    /// Makes this step on `deck`; an error when it can't be (more copies
    /// than there are to take, too many to hold), `deck` then half-changed.
    /// `cards`, the deck's, are what a sort goes by.
    fn apply(&self, deck: &mut DeckFile, shows: [Option<Drawn>; 3], cards: &BTreeMap<String, Card>) -> Result<()> {
        let have = |deck: &DeckFile, part: Part, card: &str| deck.stack_count(part, &slot_of(card));
        let taken = |deck: &DeckFile, part: Part, card: &str, count: Option<u32>| -> Result<u32> {
            let there = have(deck, part, card);
            let count = count.unwrap_or(there);
            ensure!(there > 0, "{} has no {card}", part.title());
            ensure!(count > 0, "a count of {card} is at least 1");
            ensure!(count <= there, "{} has {there} {card}, not {count}", part.title());
            Ok(count)
        };
        match self {
            DeckOp::Add { part, card, count } => {
                ensure!(*count > 0, "a count of {card} is at least 1");
                let now = have(deck, *part, card).saturating_add(*count);
                set_slot(deck, *part, &slot_of(card), card, now)
            }
            DeckOp::Remove { part, card, count } => {
                let count = taken(deck, *part, card, *count)?;
                let left = have(deck, *part, card) - count;
                set_slot(deck, *part, &slot_of(card), card, left)
            }
            DeckOp::Set { part, card, count } => set_slot(deck, *part, &slot_of(card), card, *count),
            DeckOp::Move { from, to, card, count } => {
                ensure!(from != to, "{card} is in {} already", to.title());
                let count = taken(deck, *from, card, *count)?;
                let (left, there) = (have(deck, *from, card) - count, have(deck, *to, card).saturating_add(count));
                set_slot(deck, *from, &slot_of(card), card, left)?;
                set_slot(deck, *to, &slot_of(card), card, there)
            }
            DeckOp::Sort { part, sort, spread, across } => {
                let drawn = across.map(|columns| Drawn { columns, ..shows[*part as usize].unwrap_or_default() });
                deck.arrange(*part, *sort, *spread, drawn.or(shows[*part as usize]), cards);
                Ok(())
            }
            DeckOp::Place { part, places, across } => {
                let places: Vec<_> = places.iter().map(PlaceCards::place).collect();
                deck.place_cards(*part, &places, *across, cards).map(drop)
            }
            DeckOp::Lands { total, lands } => {
                ensure!(
                    (1..=MAX_COUNT as usize).contains(total),
                    "a deck is suggested lands to 1 to {MAX_COUNT} cards"
                );
                let to = std::array::from_fn(|i| lands.get(i).map_or(Slot::Basic(i), |card| slot_of(card)));
                deck.suggest_lands(cards, *total, &to);
                Ok(())
            }
            DeckOp::Become { text } => {
                let old = DeckFile::parse(text).context("that version of the deck doesn't read")?;
                *deck = DeckFile { name: deck.name.clone(), flag: deck.flag.clone(), ..old };
                Ok(())
            }
            DeckOp::Drawn { .. } => Ok(()),
            DeckOp::Notes { text } => {
                deck.notes = text.clone();
                Ok(())
            }
            // The note goes into the thread as the deck is written.
            DeckOp::Flag { note } => {
                deck.flag = note.clone();
                Ok(())
            }
        }
    }

    /// The card it is about, if any.
    pub fn card(&self) -> Option<&str> {
        match self {
            DeckOp::Add { card, .. }
            | DeckOp::Remove { card, .. }
            | DeckOp::Set { card, .. }
            | DeckOp::Move { card, .. } => Some(card),
            DeckOp::Sort { .. }
            | DeckOp::Place { .. }
            | DeckOp::Lands { .. }
            | DeckOp::Become { .. }
            | DeckOp::Drawn { .. }
            | DeckOp::Notes { .. }
            | DeckOp::Flag { .. } => None,
        }
    }
}

/// The laying out of what steps add to a deck: everything added in a row at
/// once, before a step that sorts or places cards, so that its piles go
/// together ([`DeckFile::lay_added`]).
#[derive(Clone, Debug, Default)]
pub struct Laying {
    /// The deck before the cards not laid out yet.
    before: Option<DeckFile>,
    pub drawn: [Option<Drawn>; 3],
}

impl Laying {
    /// Makes `op` on `deck` ([`DeckOp::apply`]).
    pub fn step(&mut self, op: &DeckOp, deck: &mut DeckFile, cards: &BTreeMap<String, Card>) -> Result<()> {
        match op {
            DeckOp::Add { .. }
            | DeckOp::Remove { .. }
            | DeckOp::Set { .. }
            | DeckOp::Move { .. }
            | DeckOp::Lands { .. } => {
                let before = self.before.is_none().then(|| deck.clone());
                op.apply(deck, self.drawn, cards)?;
                self.before = self.before.take().or(before);
                return Ok(());
            }
            &DeckOp::Drawn { part, columns, points, card } => {
                self.drawn[part as usize] = Some(Drawn { columns, points, card });
            }
            DeckOp::Sort { .. } | DeckOp::Place { .. } => self.settle(deck, cards),
            // Another deck: what was added to this one is gone.
            DeckOp::Become { .. } => self.before = None,
            DeckOp::Notes { .. } | DeckOp::Flag { .. } => {}
        }
        op.apply(deck, self.drawn, cards)
    }

    /// Lays out what was added since the last time.
    pub fn settle(&mut self, deck: &mut DeckFile, cards: &BTreeMap<String, Card>) {
        if let Some(before) = self.before.take() {
            deck.lay_added(&before, self.drawn, cards);
        }
    }
}

/// Makes `ops` on `deck`, in order, then repairs its layout as any edit
/// does ([`DeckFile::repair_layout`]): each stack stays where it was put, new
/// ones go where they fit ([`Laying`]). All of them, or an error and `deck`
/// as it was.
pub fn apply_ops(deck: &mut DeckFile, ops: &[DeckOp], cards: &BTreeMap<String, Card>) -> Result<()> {
    let mut new = deck.clone();
    let mut laying = Laying::default();
    for op in ops {
        laying.step(op, &mut new, cards)?;
    }
    laying.settle(&mut new, cards);
    new.repair_layout(cards);
    *deck = new;
    Ok(())
}

/// One change of an answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum PlayChange {
    /// A new collection, called after its sets without a `name`. `folder` is
    /// what the answer's other changes call it by: the folder it gets,
    /// unless that is taken meanwhile.
    #[serde(alias = "new_format")]
    NewCollection { folder: String, name: Option<String>, sets: Vec<String> },
    /// The format of the collection in `folder` gets these sets.
    FormatSets { folder: String, sets: Vec<String> },
    /// The deck goes to the archive.
    ArchiveDeck { key: String },
    /// Steps on the deck `key`, and a new name.
    EditDeck {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rename: Option<String>,
        #[serde(default)]
        ops: Vec<DeckOp>,
    },
    /// A new deck called `name` in the collection `folder`, holding the deck
    /// `text` reads as; in the folder `dir` of its decks (`Aggro/Red`, made
    /// if it isn't there; `""` for `decks/` itself).
    NewDeck {
        folder: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        dir: String,
        name: String,
        text: String,
    },
    /// `text` as the agent's comment in the deck's review thread; its flag
    /// stays as it is.
    Comment { key: String, text: String },
    /// The deck or folder `key` moved or copied into the folder `into`
    /// (`Modern/` for a collection's `decks/`), of its collection or another
    /// ([`Library::transfer`]).
    Transfer {
        key: String,
        #[serde(default)]
        is_dir: bool,
        into: String,
        how: How,
    },
    /// A folder of decks made, with those it is in.
    NewFolder { key: String },
    /// The folder of decks `key` called `name` ([`Library::rename_folder_of_decks`]).
    RenameFolder { key: String, name: String },
    /// The folder of decks `key` removed, when nothing is in it.
    RemoveFolder { key: String },
    /// The archive's entry `id`, a deck or a folder of them, back
    /// ([`Library::restore`]).
    RestoreDeck { id: String },
    /// The collection in `folder` called `name`, and its folder after it, as
    /// [`Library::rename_collection`] does.
    RenameCollection { folder: String, name: String },
}

impl PlayChange {
    /// Puts `changes` in the order they are made in ([`Self::order`]).
    pub fn in_order(changes: &mut [PlayChange]) {
        changes.sort_by_key(PlayChange::order);
    }

    /// The order changes are made in: collections, then decks taken away, then
    /// renamed and edited, then moved in the answer's own order, then made, so
    /// a name is free when it is wanted.
    pub fn order(&self) -> usize {
        match self {
            PlayChange::NewCollection { .. } => 0,
            PlayChange::FormatSets { .. } => 1,
            PlayChange::RenameCollection { .. } => 2,
            PlayChange::ArchiveDeck { .. } => 3,
            PlayChange::EditDeck { .. } => 4,
            // In the answer's own order.
            PlayChange::Transfer { .. }
            | PlayChange::NewFolder { .. }
            | PlayChange::RenameFolder { .. }
            | PlayChange::RemoveFolder { .. }
            | PlayChange::RestoreDeck { .. } => 5,
            PlayChange::NewDeck { .. } => 6,
            PlayChange::Comment { .. } => 7,
        }
    }
}

/// What became of one file or folder, paths relative to the library with `/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Done {
    Created {
        file: String,
    },
    /// `before`: its text until then.
    Updated {
        file: String,
        before: String,
    },
    /// A deck's file, or a collection's whole folder.
    Renamed {
        from: String,
        to: String,
    },
    /// Into the archive, as entry `entry`.
    Archived {
        file: String,
        entry: String,
    },
    /// A comment in the thread of the deck `key`: its file, and that file's
    /// text.
    Commented {
        key: String,
        file: String,
        text: String,
    },
    /// Such a comment taken out again.
    Uncommented {
        key: String,
        file: String,
        text: String,
    },
    /// A deck or folder moved or copied.
    Transferred(Transferred),
    /// The folder of decks `key` is there: a new one, or (`filled`) one back
    /// from the archive with what was in it.
    FolderMade {
        key: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        filled: bool,
    },
    /// The decks `keys` are back from the archive; `folder`, the folder of
    /// them they were archived as.
    Restored {
        keys: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
    },
    /// A folder of decks renamed, by its keys.
    FolderRenamed {
        from: String,
        to: String,
    },
    /// The folder `key` is gone, what was in it in the archive as `entry`.
    FolderGone {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry: Option<String>,
    },
}

/// Why [`Library::apply`] stopped, and what it had done before (nothing,
/// when a change couldn't be made: they are checked first).
#[derive(Debug)]
pub struct Halted {
    pub done: Vec<Done>,
    pub error: anyhow::Error,
}

/// A deck's change worked out against its file, ready to write.
struct Ready {
    before: String,
    old: DeckFile,
    new: DeckFile,
}

impl Library {
    /// The library at `root` as it is: nothing is made, moved or recorded
    /// ([`Self::open`] does). For reading. Its root is resolved, as there.
    pub fn at(root: &std::path::Path) -> Library {
        Library { root: crate::platform::canonical_or_same(root), mark: None }
    }

    /// The path of `rel`, a deck of a collection or a collection's own file of this
    /// library, for writing: an error for any other path (`..`, absolute,
    /// `sets.toml`, a game) and for one that leads through a link, which
    /// could be out of the library.
    pub fn own_file(&self, rel: &str) -> Result<PathBuf> {
        let deck = key_of_rel(rel).is_some_and(|key| split_key(&key).is_some());
        ensure!(deck || collection_of_rel(rel).is_some(), "{rel} isn't a deck or a collection of the Play library");
        let mut path = self.root.clone();
        for part in rel.split('/') {
            path.push(part);
            let link = path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
            ensure!(!link, "{rel} is behind a link, so it isn't the Play library's own file");
        }
        Ok(path)
    }

    /// The text of the library's own file `rel`.
    fn own_text(&self, rel: &str) -> Result<String> {
        let path = self.own_file(rel)?;
        std::fs::read_to_string(&path).with_context(|| format!("Can't read {rel}"))
    }

    /// The deck `key` with `ops` made and its new name, as it would be written.
    fn ready(&self, sets: &Sets, codes: &[String], key: &str, rename: Option<&str>, ops: &[DeckOp]) -> Result<Ready> {
        let before = self.own_text(&deck_rel(key))?;
        let old = DeckFile::parse(&before).with_context(|| format!("Can't read {}", deck_rel(key)))?;
        let mut new = old.clone();
        if let Some(name) = rename {
            new.name = clean_name(name)?;
        }
        if !ops.is_empty() {
            let mut codes = codes.to_vec();
            let keys = Part::ALL.into_iter().flat_map(|part| old.lines(part).0).filter_map(|line| line.set);
            codes.extend(
                keys.chain(ops.iter().filter_map(|op| Some(crate::decks::split_key(op.card()?)?.0.to_owned()))),
            );
            // An earlier version's own cards.
            let earlier = ops.iter().filter_map(|op| match op {
                DeckOp::Become { text } => DeckFile::parse(text).ok(),
                _ => None,
            });
            for deck in earlier {
                codes.extend(Part::ALL.into_iter().flat_map(|part| deck.lines(part).0).filter_map(|line| line.set));
            }
            codes.sort();
            codes.dedup();
            let pool = Pool::load_unstamped(sets, &codes);
            apply_ops(&mut new, ops, &pool.cards).with_context(|| shown(&old, key))?;
        }
        Ok(Ready { before, old, new })
    }

    /// Makes `changes` without committing them: every one checked first,
    /// so one that can't be made leaves the library as it was; what a
    /// failing write stops partway is in [`Halted::done`]. What was done,
    /// in order, for [`Self::undo`].
    pub fn apply(&self, changes: &[PlayChange]) -> Result<Vec<Done>, Halted> {
        let mut changes: Vec<PlayChange> = changes.to_vec();
        PlayChange::in_order(&mut changes);
        self.check(&changes).map_err(|error| Halted { done: Vec::new(), error })?;
        self.apply_checked(&changes, &mut Names::default())
    }

    /// [`Self::apply`] of some of an answer's changes, in the order they are
    /// to be made ([`PlayChange::in_order`]), all of them checked before
    /// ([`Self::check`]). `names`: what the answer did so far.
    pub fn apply_checked(&self, changes: &[PlayChange], names: &mut Names) -> Result<Vec<Done>, Halted> {
        let mut done = Vec::new();
        for change in changes {
            let before = done.len();
            let result = self.apply_one(change, names, &mut done);
            done[before..].iter().for_each(|done| names.follow(done));
            if let Err(error) = result {
                return Err(Halted { done, error });
            }
        }
        Ok(done)
    }

    /// Whether every one of `changes` can be made, nothing written.
    pub fn check(&self, changes: &[PlayChange]) -> Result<()> {
        let (sets, _) = self.sets();
        let known = |codes: &[String]| -> Result<()> {
            ensure!(!codes.is_empty(), "A format needs a set.");
            match codes.iter().find(|code| sets.get(code).is_none()) {
                Some(code) => bail!("No set has the code {code}."),
                None => Ok(()),
            }
        };
        let mut new_collections = Vec::new();
        for change in changes {
            match change {
                PlayChange::NewCollection { folder, sets, .. } => {
                    known(sets)?;
                    new_collections.push(folder.as_str());
                }
                PlayChange::FormatSets { folder, sets } => {
                    self.own_text(&Library::format_rel(folder))?;
                    let format = self.collection(folder)?.format;
                    // One a shared format has and this computer hasn't may
                    // stay.
                    let new: Vec<String> = sets.iter().filter(|code| !format.sets.contains(code)).cloned().collect();
                    if sets.is_empty() || !new.is_empty() {
                        known(&new)?;
                    }
                    ensure!(format.error.is_none(), "{FORMAT_FILE} of {folder} doesn't read: fix it first.");
                }
                PlayChange::ArchiveDeck { key } => drop(self.own_text(&deck_rel(key))?),
                PlayChange::Comment { key, text } => {
                    ensure!(!text.trim().is_empty(), "The comment is empty.");
                    self.own_file(&deck_rel(key))?;
                }
                PlayChange::EditDeck { key, rename, ops } => {
                    drop(self.ready(&sets, &[], key, rename.as_deref(), ops)?)
                }
                PlayChange::NewDeck { folder, dir, name, text } => {
                    clean_name(name)?;
                    ensure!(
                        key_of_rel(&deck_rel(&deck_key(folder, &files::in_dir(dir, "Deck")))).is_some(),
                        "{dir} can't be a folder of decks."
                    );
                    DeckFile::parse(text).with_context(|| format!("The new deck {name}"))?;
                    if !new_collections.contains(&folder.as_str()) {
                        self.collection(folder)?;
                        self.own_file(&deck_rel(&deck_key(folder, &files::in_dir(dir, "Deck"))))?;
                    }
                }
                PlayChange::RenameCollection { folder, name } => {
                    super::collections::clean_name(name)?;
                    self.collection(folder)?;
                }
                PlayChange::Transfer { .. }
                | PlayChange::NewFolder { .. }
                | PlayChange::RenameFolder { .. }
                | PlayChange::RemoveFolder { .. }
                | PlayChange::RestoreDeck { .. } => self.check_step(change, &new_collections)?,
            }
        }
        Ok(())
    }

    fn apply_one(&self, change: &PlayChange, names: &mut Names, done: &mut Vec<Done>) -> Result<()> {
        match change {
            PlayChange::NewCollection { folder, name, sets } => {
                let collection = self.add_collection(sets, name.as_deref())?;
                names.made(folder, &collection.folder);
                done.push(Done::Created { file: Library::collection_rel(&collection.folder) });
            }
            PlayChange::FormatSets { folder, sets } => {
                self.collection_changed(&names.collection(folder), done, |folder| {
                    self.set_format_sets_quietly(folder, sets)
                })?
            }
            PlayChange::RenameCollection { folder, name } => {
                self.collection_changed(&names.collection(folder), done, |folder| {
                    let name = super::collections::clean_name(name)?;
                    let old = self.collection(folder)?;
                    match old.name == name && old.error.is_none() {
                        true => Ok(old),
                        false => self.rename_collection_quietly(old, &name),
                    }
                })?
            }
            PlayChange::ArchiveDeck { key } => done.push(self.archive_own(&deck_rel(&names.deck(key)))?),
            PlayChange::EditDeck { key, rename, ops } => {
                let mut key = names.deck(key);
                let (sets, _) = self.sets();
                let folder = split_key(&key).map(|(folder, _)| folder.to_owned()).unwrap_or_default();
                let codes = self.collection(&folder).map(|collection| collection.format.sets).unwrap_or_default();
                let Ready { before, old, mut new } = self.ready(&sets, &codes, &key, rename.as_deref(), ops)?;
                let note = if new.flag == old.flag { None } else { new.take_flag_note() };
                if old == new {
                    return note.map_or(Ok(()), |note| self.agent_note(&key, &note).map(drop));
                }
                if new.name != old.name {
                    let (root, stem) = self.deck_place(&key)?;
                    let to = deck_key(&folder, &deck_stem_for(&root, files::dir_of(&stem), &new.name, Some(&stem)));
                    if to != key {
                        self.own_file(&deck_rel(&key))?;
                        self.own_file(&deck_rel(&to))?;
                        self.move_deck_files(&key, &to)
                            .with_context(|| format!("Can't rename {} after the deck", deck_rel(&key)))?;
                        done.push(Done::Renamed { from: deck_rel(&key), to: deck_rel(&to) });
                        key = to;
                    }
                }
                match self.save_deck_checked(&key, &new, Some(&old))? {
                    DeckSave::Saved => done.push(Done::Updated { file: deck_rel(&key), before }),
                    _ => bail!("{} was changed elsewhere meanwhile. Ask again.", deck_rel(&key)),
                }
                if let Some(note) = note {
                    self.agent_note(&key, &note)?;
                }
            }
            PlayChange::NewDeck { folder, dir, name, text } => {
                let folder = &names.collection(folder);
                let mut deck = DeckFile::parse(text)?;
                deck.name = clean_name(name)?;
                let note = deck.take_flag_note();
                let key = self.free_key(folder, dir, &deck.name)?;
                self.own_file(&deck_rel(&key))?;
                self.add_deck(folder, &key, &deck)?;
                done.push(Done::Created { file: deck_rel(&key) });
                if let Some(note) = note {
                    self.agent_note(&key, &note)?;
                }
            }
            PlayChange::Comment { key, text } => {
                let key = names.deck(key);
                ensure!(self.own_file(&deck_rel(&key))?.is_file(), "{} isn't there any more", deck_rel(&key));
                let file = self.agent_note(&key, text)?;
                let text = std::fs::read_to_string(self.root.join(&file)).unwrap_or_default();
                done.push(Done::Commented { key, file, text });
            }
            PlayChange::Transfer { .. }
            | PlayChange::NewFolder { .. }
            | PlayChange::RenameFolder { .. }
            | PlayChange::RemoveFolder { .. }
            | PlayChange::RestoreDeck { .. } => done.extend(self.make_step(change, names)?),
        }
        Ok(())
    }

    /// Makes `change` on the collection in `folder`: its folder's new name and
    /// its files' texts from before go in `done`.
    fn collection_changed(
        &self,
        folder: &str,
        done: &mut Vec<Done>,
        change: impl FnOnce(&str) -> Result<Collection>,
    ) -> Result<()> {
        let texts = |folder: &str| Library::own_rels(folder).map(|file| (self.own_text(&file).ok(), file));
        let before = texts(folder);
        let collection = change(folder)?;
        if collection.folder != *folder {
            let dir = |folder: &str| format!("{COLLECTIONS_DIR}/{folder}");
            done.push(Done::Renamed { from: dir(folder), to: dir(&collection.folder) });
        }
        for ((before, _), (now, file)) in before.into_iter().zip(texts(&collection.folder)) {
            match before {
                Some(before) if now.as_ref() != Some(&before) => done.push(Done::Updated { file, before }),
                _ => {}
            }
        }
        Ok(())
    }

    /// The library's own file `rel` into the archive.
    pub(super) fn archive_own(&self, rel: &str) -> Result<Done> {
        self.own_file(rel)?;
        let name = match (key_of_rel(rel), collection_of_rel(rel)) {
            (Some(key), _) => self.deck_name(&key),
            (None, Some(folder)) => {
                self.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name)
            }
            (None, None) => rel.to_owned(),
        };
        let entry = match key_of_rel(rel) {
            Some(key) => self.archive_deck(&key, name)?.0,
            None => Archive::new(&self.root).archive(rel, Some(name), Vec::new())?,
        };
        Ok(Done::Archived { file: rel.to_owned(), entry: entry.id })
    }

    /// Takes back what [`Self::apply`] did, last first, without
    /// committing: a changed file has its text from before again, a renamed
    /// one its name, a new one goes to the archive, an archived one comes
    /// back. What it did, as `apply` says it, and a line for each change
    /// it left (its file gone or renamed since, a new collection with other
    /// decks in it by now).
    pub fn undo(&self, done: &[Done]) -> (Vec<Done>, Vec<String>) {
        let (mut undone, mut left) = (Vec::new(), Vec::new());
        for change in done.iter().rev() {
            match self.undo_one(change) {
                Ok(change) => undone.push(change),
                Err(err) => left.push(format!("{err:#}")),
            }
        }
        (undone, left)
    }

    fn undo_one(&self, done: &Done) -> Result<Done> {
        let there = |file: &str| -> Result<PathBuf> {
            let path = self.own_file(file)?;
            ensure!(path.is_file(), "{file} isn't there any more, so its change stays as it is");
            Ok(path)
        };
        match done {
            Done::Updated { file, before } => {
                let path = there(file)?;
                let now = std::fs::read_to_string(&path).unwrap_or_default();
                crate::project::atomic_write(&path, before).with_context(|| format!("Can't write {file}"))?;
                Ok(Done::Updated { file: file.clone(), before: now })
            }
            Done::Created { file } => {
                there(file)?;
                let Some(folder) = collection_of_rel(file) else { return self.archive_own(file) };
                let dir = self.collection_dir(folder);
                ensure!(files::stems(&dir).is_empty(), "The collection {folder} has other decks by now, so it stays");
                ensure!(!self.is_shared(folder), "The collection {folder} is shared on GitHub by now, so it stays");
                ensure!(
                    !super::busy(&dir),
                    "The collection {folder} is syncing, so it stays: try again once it's done"
                );
                let name = self.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name);
                let own = Library::own_rels(folder);
                for other in own.iter().filter(|other| *other != file && self.root.join(other).is_file()) {
                    self.archive_own(other)?;
                }
                let gone = self.archive_own(file)?;
                self.record(&format!("Delete collection {name}"), &own);
                self.put_aside(folder)?;
                Ok(gone)
            }
            Done::Renamed { from, to } => {
                // A deck's file; or a collection's folder, by the file in it.
                let own = |rel: &str| match key_of_rel(rel) {
                    Some(_) => self.own_file(rel),
                    None => {
                        let file = self.own_file(&format!("{rel}/{COLLECTION_FILE}"))?;
                        Ok(file.parent().map(PathBuf::from).unwrap_or_default())
                    }
                };
                let (back, now) = (own(from)?, own(to)?);
                ensure!(now.exists(), "{to} isn't there any more, so it isn't renamed back");
                let same = back.exists() && from.eq_ignore_ascii_case(to);
                ensure!(!back.exists() || same, "{from} is another one's by now, so {to} keeps its name");
                match (key_of_rel(to), key_of_rel(from)) {
                    (Some(now), Some(back)) => self
                        .move_deck_files(&now, &back)
                        .map(drop)
                        .with_context(|| format!("Can't rename {to} back"))?,
                    _ => self.rename_folder(folder_name(to), folder_name(from))?,
                }
                Ok(Done::Renamed { from: to.clone(), to: from.clone() })
            }
            Done::Archived { file, entry } => {
                self.own_file(file)?;
                let archive = Archive::new(&self.root);
                let entry =
                    Some(entry.as_str()).filter(|id| super::decks::plain_id(id)).and_then(|id| archive.entry(id));
                let entry = entry.with_context(|| format!("{file} isn't in the archive any more"))?;
                ensure!(entry.original == *file, "{file} isn't that archived file");
                let (target, _) = self.restore_entry(&archive, &entry)?;
                let deck = key_of_rel(&target);
                let folder = deck.as_deref().and_then(split_key).map(|(folder, _)| folder);
                if let Some(folder) = folder.or_else(|| collection_of_rel(&target)) {
                    self.ensure_collection(folder)?;
                }
                Ok(Done::Created { file: target })
            }
            Done::Commented { key, file, text } => {
                let path = self.comment_file(file)?;
                ensure!(path.is_file(), "The comment on {} isn't there any more", self.deck_name(key));
                std::fs::remove_file(&path).with_context(|| format!("Can't remove {file}"))?;
                Ok(Done::Uncommented { key: key.clone(), file: file.clone(), text: text.clone() })
            }
            Done::Uncommented { key, file, text } => {
                let path = self.comment_file(file)?;
                ensure!(!path.exists(), "{file} is there already");
                crate::links::create_dir_all(path.parent().context("a comment has a folder")?)?;
                crate::project::atomic_write(&path, text).with_context(|| format!("Can't write {file}"))?;
                Ok(Done::Commented { key: key.clone(), file: file.clone(), text: text.clone() })
            }
            Done::Transferred(_)
            | Done::FolderMade { .. }
            | Done::FolderRenamed { .. }
            | Done::FolderGone { .. }
            | Done::Restored { .. } => self.undo_step(done),
        }
    }
}

/// `SWE` of `collections/SWE`.
fn folder_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// The collection `folder` gets when it is given `codes`: renamed after its
/// sets while it is called after them ([`Library::set_format_sets`]).
pub fn sets_rename(collection: &Collection, codes: &[String]) -> bool {
    collection.named_after_sets() && super::auto_name(codes) != collection.name
}

#[cfg(test)]
#[path = "edits_tests.rs"]
mod tests;
