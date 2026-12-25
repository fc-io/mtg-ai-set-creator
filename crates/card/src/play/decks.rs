//! The library's decks: `decks/<stem>.toml` ([`crate::decks`]). A deck's
//! stem never changes once made, so the games played with it
//! ([`crate::game::SavedDeck`]) keep finding it: renaming changes its name
//! only. Deleting moves its file into the library's archive
//! (`.mtg/archive/`, [`crate::archive`]), from where it can be restored.

use std::collections::BTreeSet;

use anyhow::{Context as _, Result, bail, ensure};

use super::files::{self as disk, Fingerprint, TRIES};
use super::{Library, Pool, Sets, deck_file};
use crate::archive::{self, Archive};
use crate::decks::{self as files, DeckFile, MAX_NAME, Part};
use crate::mana::{self, ManaColor};

/// What [`files::read`] reads of a deck at most.
const MAX_BYTES: u64 = 1 << 20;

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
    /// WUBRG order: the colors of its main deck's mana costs and added
    /// basics.
    pub colors: Vec<ManaColor>,
    /// Its main deck's cards of the pool that aren't lands: with none (an
    /// empty deck, or lands alone) its colors say nothing of it.
    pub spells: usize,
    /// What it doesn't respect or can't find ([`files::check`]): first a
    /// line for each set it names whose cards aren't in the pool (unknown,
    /// missing, or not used for constructed), in place of a line per card.
    pub hints: Vec<String>,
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

    /// The summary of `deck` (saved as `stem`) against the pool: for the
    /// deck being edited, without reading its file again.
    pub fn of(stem: &str, deck: &DeckFile, sets: &Sets, pool: &Pool) -> DeckSummary {
        let (mut colors, mut spells) = (BTreeSet::new(), 0);
        for line in deck.lines(Part::Main).0 {
            if let Some(card) = pool.get(&line.key()) {
                colors.extend(mana::colors(&card.colour_costs()));
                if !crate::stats::is_land(card) {
                    spells += line.count as usize;
                }
            }
        }
        let wubrg = [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green];
        colors.extend(deck.basics.counts().iter().zip(wubrg).filter(|(n, _)| **n > 0).map(|(_, color)| color));
        let missing = set_hints(deck, sets);
        let mut hints: Vec<String> = missing.iter().map(|(_, hint)| hint.clone()).collect();
        let left_out = |hint: &String| missing.iter().any(|(code, _)| hint.starts_with(&format!("No card \"{code}:")));
        hints.extend(files::check(deck, &pool.cards).into_iter().filter(|hint| !left_out(hint)));
        DeckSummary {
            stem: stem.to_owned(),
            name: shown(deck, stem),
            main: deck.main_count(),
            sideboard: deck.sideboard_count(),
            colors: colors.into_iter().collect(),
            spells,
            hints,
            error: None,
        }
    }
}

/// The deck's name, or its stem.
pub(super) fn shown(deck: &DeckFile, stem: &str) -> String {
    match deck.name.trim() {
        "" => stem.to_owned(),
        name => name.to_owned(),
    }
}

/// A deck name as given: trimmed, not empty, not overlong.
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "A deck needs a name.");
    Ok(name[..name.floor_char_boundary(MAX_NAME)].to_owned())
}

/// The sets `deck` names whose cards aren't in the pool: each code, with
/// a hint saying why.
pub(super) fn set_hints(deck: &DeckFile, sets: &Sets) -> Vec<(String, String)> {
    let codes: BTreeSet<String> =
        [Part::Main, Part::Sideboard].into_iter().flat_map(|part| deck.lines(part).0).filter_map(|l| l.set).collect();
    codes
        .into_iter()
        .filter_map(|code| {
            let hint = match sets.get(&code) {
                None => format!("No set has the code {code}: its cards are left out."),
                Some(set) if set.is_missing() => {
                    format!("The folder of {} is missing: its cards are left out.", set.label())
                }
                Some(set) if !set.constructed => {
                    format!("{} isn't used for constructed: its cards are left out.", set.label())
                }
                Some(_) => return None,
            };
            Some((code, hint))
        })
        .collect()
}

/// An archive entry's id is one plain folder name.
pub(super) fn plain_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', ':', '\0'])
}

impl Library {
    /// Every deck, sorted by stem, each summed up against the pool. A
    /// deck that doesn't read is listed with its error, so it can be
    /// opened and fixed.
    pub fn decks(&self, sets: &Sets, pool: &Pool) -> Vec<DeckSummary> {
        files::stems(&self.root)
            .into_iter()
            .map(|stem| match self.deck(&stem) {
                Ok(deck) => DeckSummary::of(&stem, &deck, sets, pool),
                Err(err) => {
                    DeckSummary { name: stem.clone(), stem, error: Some(format!("{err:#}")), ..Default::default() }
                }
            })
            .collect()
    }

    pub fn deck(&self, stem: &str) -> Result<DeckFile> {
        files::read(&self.root, stem)
    }

    /// The deck's name for messages: its name, else its stem.
    pub(super) fn deck_name(&self, stem: &str) -> String {
        self.deck(stem).map(|deck| shown(&deck, stem)).unwrap_or_else(|_| stem.to_owned())
    }

    /// Writes the deck without committing: the deck builder's autosave.
    /// [`Self::commit`] records it once the edits settle.
    pub fn save_deck(&self, stem: &str, deck: &DeckFile) -> Result<()> {
        files::write(&self.root, stem, deck)
    }

    /// [`Self::save_deck`] if the file still holds `loaded`, the deck as
    /// the editor last read or wrote it: else nothing is written and the
    /// editor learns what is there now ([`DeckSave`]), to reload rather
    /// than overwrite another window's or app's save. `None` writes
    /// whatever is there, as [`Self::save_deck`].
    pub fn save_deck_checked(&self, stem: &str, deck: &DeckFile, loaded: Option<&DeckFile>) -> Result<DeckSave> {
        let Some(loaded) = loaded else {
            self.save_deck(stem, deck)?;
            return Ok(DeckSave::Saved);
        };
        let file = files::path(&self.root, stem);
        ensure!(files::stem_of(&self.root, &file).as_deref() == Some(stem), "Invalid deck file name: {stem}");
        for _ in 0..TRIES {
            let seen = Fingerprint::of(&file, MAX_BYTES);
            let now = match self.deck(stem) {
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
        bail!("{} kept changing while it was saved (another app?); try again", deck_file(stem))
    }

    /// [`Self::save_deck`], committed as "Save deck Burn".
    pub fn save_deck_and_commit(&self, stem: &str, deck: &DeckFile) -> Result<()> {
        self.save_deck(stem, deck)?;
        self.record(&format!("Save deck {}", shown(deck, stem)), &[deck_file(stem)]);
        Ok(())
    }

    /// A new, empty deck called `name`, committed; its stem.
    pub fn new_deck(&self, name: &str) -> Result<String> {
        let name = clean_name(name)?;
        let stem = files::new_stem(&self.root, &name);
        files::write(&self.root, &stem, &DeckFile::named(name.clone()))?;
        self.record(&format!("Create deck {name}"), &[deck_file(&stem)]);
        Ok(stem)
    }

    /// A new deck called `name` (cleaned: trimmed, at most
    /// [`MAX_NAME`] bytes) holding `deck`'s cards, layout and notes,
    /// committed as "Create deck …"; its stem and the deck as written
    /// ([`DeckFile::as_written`]). Its file is written in one go: it is
    /// there whole, or (when it can't be written) not at all.
    pub fn new_deck_from(&self, name: &str, deck: &DeckFile) -> Result<(String, DeckFile)> {
        let name = clean_name(name)?;
        let stem = files::new_stem(&self.root, &name);
        let mut deck = deck.clone();
        deck.name = name.clone();
        files::write(&self.root, &stem, &deck)?;
        self.record(&format!("Create deck {name}"), &[deck_file(&stem)]);
        Ok((stem, deck.as_written()))
    }

    /// Gives the deck a new name, committed. Its file keeps its stem.
    pub fn rename_deck(&self, stem: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        let mut deck = self.deck(stem)?;
        let old = shown(&deck, stem);
        if deck.name == name {
            return Ok(());
        }
        deck.name = name.clone();
        files::write(&self.root, stem, &deck)?;
        self.record(&format!("Rename deck {old} to {name}"), &[deck_file(stem)]);
        Ok(())
    }

    /// A copy of the deck called `name`, in a file of its own, committed;
    /// the copy's stem.
    pub fn duplicate_deck(&self, stem: &str, name: &str) -> Result<String> {
        let name = clean_name(name)?;
        let mut deck = self.deck(stem)?;
        let old = shown(&deck, stem);
        deck.name = name.clone();
        let copy = files::new_stem(&self.root, &name);
        files::write(&self.root, &copy, &deck)?;
        self.record(&format!("Duplicate deck {old} as {name}"), &[deck_file(&copy)]);
        Ok(copy)
    }

    /// Moves the deck's file into the library's archive, committed as
    /// "Delete deck Burn"; the archive entry's id, for [`Self::restore_deck`].
    pub fn delete_deck(&self, stem: &str) -> Result<String> {
        let file = files::path(&self.root, stem);
        ensure!(files::stem_of(&self.root, &file).as_deref() == Some(stem), "Invalid deck file name: {stem}");
        let name = self.deck_name(stem);
        let rel = deck_file(stem);
        let entry = Archive::new(&self.root).archive(&rel, Some(name.clone()), Vec::new())?;
        self.record(&format!("Delete deck {name}"), &[rel]);
        Ok(entry.id)
    }

    /// Edits to the deck `stem` that couldn't be saved when the editor
    /// holding them went (its window closed, the app quit): kept in the
    /// library's archive as a deleted deck, [`DeckFile::unsaved_name`]
    /// ("Burn (unsaved edits)"), to restore; and noted, for the next
    /// editor to say so ([`Self::take_unsaved_decks`]). Written only into
    /// the archive, so it works when the deck's own folder can't be
    /// written. Its name.
    pub fn keep_unsaved_deck(&self, stem: &str, deck: &DeckFile) -> Result<String> {
        let mut deck = deck.clone();
        deck.name = DeckFile::unsaved_name(&shown(&deck, stem));
        let archive = Archive::new(&self.root);
        let entry = archive.keep_text(&deck_file(stem), &deck.to_toml(), Some(deck.name.clone()))?;
        let note = self.unsaved_note();
        let mut ids = std::fs::read_to_string(&note).unwrap_or_default();
        ids.push_str(&format!("{}\n", entry.id));
        if let Err(err) = crate::project::atomic_write(&note, &ids) {
            eprintln!("Play library: couldn't note the unsaved deck {} to say so later: {err}", deck.name);
        }
        Ok(deck.name)
    }

    /// The decks [`Self::keep_unsaved_deck`] kept since this was last
    /// asked, still in the archive, newest first: once.
    pub fn take_unsaved_decks(&self) -> Vec<archive::Entry> {
        let note = self.unsaved_note();
        let Ok(text) = std::fs::read_to_string(&note) else { return Vec::new() };
        std::fs::remove_file(&note).ok();
        let ids: BTreeSet<&str> = text.lines().map(str::trim).collect();
        self.deleted_decks().into_iter().filter(|entry| ids.contains(entry.id.as_str())).collect()
    }

    /// Where [`Self::keep_unsaved_deck`] notes its entries.
    fn unsaved_note(&self) -> std::path::PathBuf {
        self.root.join(crate::history::APP_DIR).join("unsaved-decks")
    }

    /// The deleted decks, newest first; [`archive::Entry::card`] holds a
    /// deck's name.
    pub fn deleted_decks(&self) -> Vec<archive::Entry> {
        let dir = format!("{}/", files::DIR);
        Archive::new(&self.root).list().into_iter().filter(|entry| entry.original.starts_with(&dir)).collect()
    }

    /// Puts a deleted deck back (under a free stem, `burn-2`, when another
    /// deck took its own), committed; its stem.
    pub fn restore_deck(&self, id: &str) -> Result<String> {
        let archive = Archive::new(&self.root);
        let entry = Some(id)
            .filter(|id| plain_id(id))
            .and_then(|id| archive.entry(id))
            .filter(|entry| entry.original.starts_with(&format!("{}/", files::DIR)))
            .context("That deck isn't among the deleted ones.")?;
        let plan = archive.plan_restore(&entry, |_| None);
        let stem = files::stem_of(&self.root, &self.root.join(&plan.target)).context("That isn't a deck file.")?;
        archive.finish_restore(&plan)?;
        let name = self.deck_name(&stem);
        self.record(&format!("Restore deck {name}"), &[deck_file(&stem)]);
        Ok(stem)
    }
}
