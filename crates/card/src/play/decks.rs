//! The library's decks: `collections/<folder>/decks/<stem>.toml`, in any
//! subfolder of `decks/` ([`crate::decks`]), each named by its key, `<folder>/<stem>`
//! ([`super::collections::deck_key`]). Renaming a deck renames its file after
//! the new name; a game keeps the key it was started with
//! ([`crate::game::SavedDeck`]) and its cards, so it needs the file no
//! more. Deleting moves its file into the library's archive
//! (`.mtg/archive/`, [`crate::archive`]), from where it can be restored.

use std::collections::BTreeSet;

use anyhow::{Context as _, Result, bail, ensure};

use super::collections::{deck_key, deck_rel as deck_file, split_key};
use super::files::{self as disk, Fingerprint, TRIES};
use super::{Library, Pool, Sets};
use crate::archive::{self, Archive};
use crate::decks::{self as files, DeckFile, MAX_NAME, Part};
use crate::mana::ManaColor;

/// What [`files::read`] reads of a deck at most.
pub(super) const MAX_BYTES: u64 = 1 << 20;

/// What [`Library::save_deck_checked`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum DeckSave {
    Saved,
    /// The file isn't the deck that was loaded any more: another window or
    /// app saved it. Nothing was written; this is the deck it holds now.
    Changed(Box<DeckFile>),
    /// The file was deleted, or doesn't read any more (why). Nothing was
    /// written.
    Gone(String),
}

/// A deck as the library lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckSummary {
    pub stem: String,
    /// Its name, or its stem when it has none.
    pub name: String,
    /// Cards in the main deck, added basics included.
    pub main: usize,
    pub sideboard: usize,
    /// WUBRG order: the colors of its main deck's cards and added
    /// basics.
    pub colors: Vec<ManaColor>,
    /// Its main deck's cards of the pool that aren't lands: with none (an
    /// empty deck, or lands alone) its colors say nothing of it.
    pub spells: usize,
    /// What it doesn't respect or can't find ([`files::check`]): first a
    /// line for each set it names whose cards can't be read (unknown or
    /// missing), in place of a line per card.
    pub hints: Vec<String>,
    /// Flagged for review.
    pub flagged: bool,
    /// Why the file doesn't read; everything else is then empty.
    pub error: Option<String>,
}

impl DeckSummary {
    /// Whether to call the deck colorless: it reads, has spells, and none
    /// of them (nor its added basics) has a color. A deck with no spells
    /// (empty, or lands alone) is no color, not colorless. The one rule
    /// for every list of decks (the Decks page, Home).
    pub fn is_colorless(&self) -> bool {
        self.error.is_none() && self.colors.is_empty() && self.spells > 0
    }

    /// The summary of `deck` (saved as `stem`, a key) against the pool:
    /// for the deck being edited, without reading its file again.
    pub fn of(stem: &str, deck: &DeckFile, sets: &Sets, pool: &Pool) -> DeckSummary {
        Self::in_format(stem, deck, sets, pool, None)
    }

    /// [`Self::of`] for a deck of `collection`, which may say what its sets are
    /// called ([`super::Format::set_hints`]).
    pub fn in_format(
        stem: &str,
        deck: &DeckFile,
        sets: &Sets,
        pool: &Pool,
        format: Option<&super::Format>,
    ) -> DeckSummary {
        let (mut colors, mut spells) = (BTreeSet::new(), 0);
        for line in deck.lines(Part::Main).0 {
            if let Some(card) = pool.get(&line.key()) {
                colors.extend(card.colors());
                if !crate::stats::is_land(card) {
                    spells += line.count as usize;
                }
            }
        }
        let wubrg = [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green];
        colors.extend(deck.basics.counts().iter().zip(wubrg).filter(|(n, _)| **n > 0).map(|(_, color)| color));
        let missing = match format {
            Some(format) => format.set_hints(deck, sets),
            None => set_hints(deck, sets),
        };
        let mut hints: Vec<String> = missing.iter().map(|(_, hint)| hint.clone()).collect();
        let left_out = |hint: &String| missing.iter().any(|(code, _)| hint.starts_with(&format!("No card \"{code}:")));
        hints.extend(files::check(deck, &pool.cards).into_iter().filter(|hint| !left_out(hint)));
        DeckSummary {
            stem: stem.to_owned(),
            name: shown(deck, stem_part(stem)),
            main: deck.main_count(),
            sideboard: deck.sideboard_count(),
            colors: colors.into_iter().collect(),
            spells,
            hints,
            flagged: deck.is_flagged(),
            error: None,
        }
    }
}

/// The deck's name, or its stem.
pub(super) fn shown(deck: &DeckFile, stem: &str) -> String {
    match deck.name.trim() {
        "" => stem_part(stem).to_owned(),
        name => name.to_owned(),
    }
}

/// A key's file name: `burn` of `Modern/burn` and of `Modern/Aggro/burn`.
fn stem_part(key: &str) -> &str {
    files::base_of(key)
}

/// A deck name as given: trimmed, without a file's ending
/// ([`files::without_ending`]), not empty, not overlong.
pub(super) fn clean_name(name: &str) -> Result<String> {
    let name = files::without_ending(name);
    ensure!(!name.is_empty(), "A deck needs a name.");
    Ok(name[..name.floor_char_boundary(MAX_NAME)].to_owned())
}

/// The sets `deck` names whose cards can't be read: each code, with a
/// hint saying why.
pub(super) fn set_hints(deck: &DeckFile, sets: &Sets) -> Vec<(String, String)> {
    let codes: BTreeSet<String> =
        Part::ALL.into_iter().flat_map(|part| deck.lines(part).0).filter_map(|l| l.set).collect();
    codes
        .into_iter()
        .filter_map(|code| {
            let what = match sets.get(&code) {
                None => format!("No set has the code {code}."),
                Some(set) if set.is_missing() => format!("The folder of {} is missing.", set.label()),
                Some(_) => return None,
            };
            let hint = format!("{what} {}", stay(deck, &code));
            Some((code, hint))
        })
        .collect()
}

/// What becomes of the cards of the set `code`, which isn't here, in
/// `deck`: they stay in it, and no game starts with a deck that plays them
/// ([`Library::new_constructed_game`]).
pub(super) fn stay(deck: &DeckFile, code: &str) -> &'static str {
    match codes_of(deck).iter().any(|played| played == code) {
        true => "Its cards stay in the deck, but the deck can't be played until you have the set.",
        false => "Its cards of interest stay in the deck.",
    }
}

/// An archive entry's id is one plain folder name.
pub(super) fn plain_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', ':', '\0'])
}

/// The codes of the sets `deck`'s main deck and sideboard name: the
/// pool a game of it needs.
pub(super) fn codes_of(deck: &DeckFile) -> Vec<String> {
    let codes: BTreeSet<String> =
        [Part::Main, Part::Sideboard].into_iter().flat_map(|part| deck.lines(part).0).filter_map(|l| l.set).collect();
    codes.into_iter().collect()
}

impl Library {
    pub fn deck(&self, key: &str) -> Result<DeckFile> {
        let (root, stem) = self.deck_place(key)?;
        files::read(&root, &stem).with_context(|| format!("Can't read {}", deck_file(key)))
    }

    /// The deck's name for messages: its name, else its stem.
    pub(super) fn deck_name(&self, key: &str) -> String {
        self.deck(key).map(|deck| shown(&deck, key)).unwrap_or_else(|_| stem_part(key).to_owned())
    }

    /// Writes the deck without committing: the deck preview's autosave.
    /// [`Self::commit`] records it once the edits settle.
    pub fn save_deck(&self, key: &str, deck: &DeckFile) -> Result<()> {
        let (root, stem) = self.deck_place(key)?;
        let mut deck = deck.clone();
        self.pin_sources(key, &mut deck);
        files::write(&root, &stem, &deck)
    }

    /// [`Self::save_deck`] if the file still holds `loaded`, the deck as
    /// the editor last read or wrote it: else nothing is written and the
    /// editor learns what is there now ([`DeckSave`]), to reload rather
    /// than overwrite another window's or app's save. `None` writes
    /// whatever is there, as [`Self::save_deck`].
    pub fn save_deck_checked(&self, key: &str, deck: &DeckFile, loaded: Option<&DeckFile>) -> Result<DeckSave> {
        let Some(loaded) = loaded else {
            self.save_deck(key, deck)?;
            return Ok(DeckSave::Saved);
        };
        let (root, stem) = self.deck_place(key)?;
        let mut deck = deck.clone();
        self.pin_sources(key, &mut deck);
        let file = files::path(&root, &stem);
        ensure!(files::stem_of(&root, &file).as_deref() == Some(stem.as_str()), "Invalid deck file name: {key}");
        for _ in 0..TRIES {
            let seen = Fingerprint::of(&file, MAX_BYTES);
            let now = match self.deck(key) {
                Ok(now) => now,
                Err(_) if !seen.exists() => return Ok(DeckSave::Gone("The deck was deleted.".into())),
                Err(err) => return Ok(DeckSave::Gone(format!("{err:#}"))),
            };
            if !now.same_file(loaded) {
                return Ok(DeckSave::Changed(Box::new(now)));
            }
            if disk::replace_if_unchanged(&file, seen, MAX_BYTES, &deck.to_toml())? {
                return Ok(DeckSave::Saved);
            }
        }
        bail!("{} kept changing while it was saved (another app?); try again", deck_file(key))
    }

    /// [`Self::save_deck`], committed as "Save deck Burn".
    pub fn save_deck_and_commit(&self, key: &str, deck: &DeckFile) -> Result<()> {
        self.save_deck(key, deck)?;
        self.record(&format!("Save deck {}", shown(deck, key)), &[deck_file(key)]);
        Ok(())
    }

    /// A free key in the folder `dir` of the collection `folder`'s decks (`""`
    /// for `decks/` itself) for a deck called `name`.
    pub(super) fn free_key(&self, folder: &str, dir: &str, name: &str) -> Result<String> {
        let (root, _) = self.deck_place(&deck_key(folder, "x"))?;
        Ok(deck_key(folder, &super::collections::deck_stem_for(&root, dir, name, None)))
    }

    /// A new, empty deck called `name` in the collection `folder`, committed;
    /// its key.
    pub fn new_deck(&self, folder: &str, name: &str) -> Result<String> {
        self.new_deck_in(folder, "", name)
    }

    /// [`Self::new_deck`] in the folder `dir` of the collection's decks.
    pub fn new_deck_in(&self, folder: &str, dir: &str, name: &str) -> Result<String> {
        self.new_deck_from_in(folder, dir, name, &DeckFile::default()).map(|(key, _)| key)
    }

    /// A new deck called `name` (cleaned: trimmed, at most [`MAX_NAME`]
    /// bytes) in the collection `folder`, holding `deck`'s cards, layout and
    /// notes, committed as "Create deck …"; its key and the deck as
    /// written ([`DeckFile::as_written`]). Its file is written in one go:
    /// it is there whole, or (when it can't be written) not at all.
    pub fn new_deck_from(&self, folder: &str, name: &str, deck: &DeckFile) -> Result<(String, DeckFile)> {
        self.new_deck_from_in(folder, "", name, deck)
    }

    /// [`Self::new_deck_from`] in the folder `dir` of the collection's decks.
    pub fn new_deck_from_in(&self, folder: &str, dir: &str, name: &str, deck: &DeckFile) -> Result<(String, DeckFile)> {
        let name = clean_name(name)?;
        let key = self.free_key(folder, dir, &name)?;
        let mut deck = deck.clone();
        deck.name = name.clone();
        self.pin_sources(&key, &mut deck);
        let touched = self.add_deck(folder, &key, &deck)?;
        self.record(&format!("Create deck {name}"), &touched);
        Ok((key, deck.as_written()))
    }

    /// Writes the new deck `key` of the collection `folder`, uncommitted; the
    /// files that changed: a thread may follow its deck's id
    /// ([`Self::follow_threads`]).
    pub(super) fn add_deck(&self, folder: &str, key: &str, deck: &DeckFile) -> Result<Vec<String>> {
        let threads = self.threads(&[folder]);
        self.save_deck(key, deck)?;
        let mut touched = vec![deck_file(key)];
        touched.extend(super::reviews::both(self.follow_threads(threads, &[], &[])));
        Ok(touched)
    }

    /// Gives the deck a new name, and its file a stem after it (so its key
    /// changes), its review thread following, committed. Its key now.
    pub fn rename_deck(&self, key: &str, name: &str) -> Result<String> {
        let name = clean_name(name)?;
        let mut deck = self.deck(key)?;
        let old = shown(&deck, key);
        if deck.name == name {
            return Ok(key.to_owned());
        }
        deck.name = name.clone();
        let (root, stem) = self.deck_place(key)?;
        let new_key = match split_key(key) {
            Some((folder, _)) => {
                deck_key(folder, &super::collections::deck_stem_for(&root, files::dir_of(&stem), &name, Some(&stem)))
            }
            // A deck from before collections keeps its file.
            None => key.to_owned(),
        };
        // As it was before, so that its History finds it under its old name.
        self.record(&format!("Save deck {old}"), &[deck_file(key)]);
        // Written in place, then renamed: a new name differing only in case
        // is the same file on a disk that ignores case.
        self.save_deck(key, &deck)?;
        let mut touched = vec![deck_file(key), deck_file(&new_key)];
        if new_key != key {
            let moves = self
                .move_deck_files(key, &new_key)
                .with_context(|| format!("Can't rename {} after the deck", deck_file(key)))?;
            touched.extend(super::reviews::both(moves));
        }
        self.record(&format!("Rename deck {old} to {name}"), &touched);
        Ok(new_key)
    }

    /// A copy of the deck called `name`, in a file of its own beside it,
    /// committed; the copy's key. Its flag is copied, its review thread
    /// isn't: as a duplicated card's.
    pub fn duplicate_deck(&self, key: &str, name: &str) -> Result<String> {
        let name = clean_name(name)?;
        let mut deck = self.deck(key)?;
        let old = shown(&deck, key);
        deck.name = name.clone();
        let (folder, stem) = split_key(key).context("Only a collection's deck can be duplicated.")?;
        let copy = self.free_key(folder, files::dir_of(stem), &name)?;
        let touched = self.add_deck(folder, &copy, &deck)?;
        self.record(&format!("Duplicate deck {old} as {name}"), &touched);
        Ok(copy)
    }

    /// Moves the deck's file, with its review thread, into the library's
    /// archive, committed as
    /// "Delete deck Burn"; the archive entry's id, for [`Self::restore_deck`].
    pub fn delete_deck(&self, key: &str) -> Result<String> {
        let (root, stem) = self.deck_place(key)?;
        let file = files::path(&root, &stem);
        ensure!(files::stem_of(&root, &file).as_deref() == Some(stem.as_str()), "Invalid deck file name: {key}");
        let name = self.deck_name(key);
        let (entry, touched) = self.archive_deck(key, name.clone())?;
        self.record(&format!("Delete deck {name}"), &touched);
        Ok(entry.id)
    }

    /// Edits to the deck `key` that couldn't be saved when the editor
    /// holding them went (its window closed, the app quit): kept in the
    /// library's archive as a deleted deck, [`DeckFile::unsaved_name`]
    /// ("Burn (unsaved edits)"), to restore; and noted, for the next
    /// editor to say so ([`Self::take_unsaved_decks`]). Written only into
    /// the archive, so it works when the deck's own folder can't be
    /// written. Its name.
    pub fn keep_unsaved_deck(&self, key: &str, deck: &DeckFile) -> Result<String> {
        let mut deck = deck.clone();
        deck.name = DeckFile::unsaved_name(&shown(&deck, key));
        let archive = Archive::new(&self.root);
        let entry = archive.keep_text(&deck_file(key), &deck.to_toml(), Some(deck.name.clone()))?;
        let note = self.unsaved_note();
        let mut ids = std::fs::read_to_string(&note).unwrap_or_default();
        ids.push_str(&format!("{}\n", entry.id));
        if let Err(err) = crate::project::atomic_write(&note, &ids) {
            eprintln!("Play library: couldn't note the unsaved deck {} to say so later: {err}", deck.name);
        }
        Ok(deck.name)
    }

    /// The decks [`Self::keep_unsaved_deck`] kept since [`Self::forget_unsaved_decks`] was last
    /// asked, still in the archive, newest first: once.
    pub fn unsaved_decks(&self) -> Vec<archive::Entry> {
        let note = self.unsaved_note();
        let Ok(text) = std::fs::read_to_string(&note) else { return Vec::new() };
        let ids: BTreeSet<&str> = text.lines().map(str::trim).collect();
        self.deleted_decks().into_iter().filter(|entry| ids.contains(entry.id.as_str())).collect()
    }

    /// The person was told of [`Self::unsaved_decks`]; the archive keeps them.
    pub fn forget_unsaved_decks(&self) {
        std::fs::remove_file(self.unsaved_note()).ok();
    }

    /// Where [`Self::keep_unsaved_deck`] notes its entries.
    fn unsaved_note(&self) -> std::path::PathBuf {
        self.root.join(crate::history::APP_DIR).join("unsaved-decks")
    }

    /// The deleted decks, and the folders of them, newest first; [`archive::Entry::card`] holds a
    /// deck's name.
    pub fn deleted_decks(&self) -> Vec<archive::Entry> {
        Archive::new(&self.root).list().into_iter().filter(super::folders::is_deck_entry).collect()
    }

    /// Puts a deleted deck and its review thread back (under a free stem, `burn_2`, when another
    /// deck took its own), committed; its key. A deck of a collection deleted
    /// since comes back in a collection named after its folder; one from
    /// before collections, into the collection the old decks moved to.
    /// A folder's entry brings back every deck in it ([`Self::restore`]);
    /// the key is then the first's.
    pub fn restore_deck(&self, id: &str) -> Result<String> {
        self.restore(id)?.keys.into_iter().next().context("No deck was restored.")
    }
}
