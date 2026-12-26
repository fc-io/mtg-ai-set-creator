//! Generation: a recipe to its generated print, the same on every
//! machine for the same recipe, cards, runs and seed.
//!
//! - A print run: one group, its copies in sheet order ([`super::runs`]).
//! - Boosters: collated from the runs they use ([`super::collate`]),
//!   each followed by its extras; `[generated] runs` keeps each run's
//!   content hash.
//!
//! Each run copy's art is written out (`v2`) when its card prints more
//! than one art version: copies of a card cycle through its printed art
//! in run order. Runs of one card's copies with the cycle starting
//! afresh are written as one compact line (`4 counterspell`).

use std::collections::HashMap;
use std::path::Path;

use crate::art_match::ArtFolders;
use crate::card::Card;

use super::content::RunContent;
use super::{CopyLine, Extra, Generated, Group, Recipe, Run};

/// One of the set's cards, as generation sees it.
#[derive(Clone, Debug)]
pub struct SetCard {
    /// Its id ([`crate::card_ids`]): its file name in `card/` without
    /// `.toml`, or its path there when several files share the name.
    pub name: String,
    pub card: Card,
    /// Each side's printed art versions by number ([`printed_numbers`]),
    /// the front's first.
    pub arts: Vec<Vec<u32>>,
}

impl SetCard {
    /// A card with no art versions to choose from.
    pub fn new(name: impl Into<String>, card: Card) -> Self {
        SetCard { name: name.into(), card, arts: Vec::new() }
    }
}

/// What generation made, and what it couldn't do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Generation {
    pub groups: Vec<Group>,
    pub notes: Vec<String>,
}

/// The set's cards that read, by file name, with their printed art.
pub fn set_cards(root: &Path) -> Vec<SetCard> {
    set_cards_in(&ArtFolders::new(root))
}

/// [`set_cards`] of the set at `art`'s root, its art folder read once for
/// all of them (not once per card and side).
pub fn set_cards_in(art: &ArtFolders) -> Vec<SetCard> {
    set_cards_of(art, &|_| true)
}

/// [`set_cards`] of only the card files `take` takes: for Play Mode, which
/// keeps its drafts and games in its library and sends their cards to its
/// AI opponents, never a card behind a link out of the set nobody allowed
/// ([`crate::links::may_take`]).
pub fn set_cards_taking(root: &Path, take: &dyn Fn(&Path) -> bool) -> Vec<SetCard> {
    set_cards_of(&ArtFolders::new(root), take)
}

fn set_cards_of(art: &ArtFolders, take: &dyn Fn(&Path) -> bool) -> Vec<SetCard> {
    let root = art.root();
    crate::card_ids::ids(root)
        .into_iter()
        .filter(|id| take(&id.path))
        .filter_map(|id| {
            let card = Card::from_toml(&crate::platform::read_text(&id.path).ok()?).ok()?;
            let arts = printed_numbers_in(art, &card);
            Some(SetCard { name: id.id, card, arts })
        })
        .collect()
}

/// The version numbers each side of `card` prints
/// ([`crate::art_versions::printed_art`]); art outside the numbered
/// versions counts as none.
pub fn printed_numbers(root: &Path, card: &Card) -> Vec<Vec<u32>> {
    printed_numbers_in(&ArtFolders::new(root), card)
}

/// [`printed_numbers`] with the art folders read once for many cards.
pub fn printed_numbers_in(art: &ArtFolders, card: &Card) -> Vec<Vec<u32>> {
    (0..card.sides())
        .map(|side| {
            let Some(face) = card.face(side) else { return Vec::new() };
            let versions = crate::art_versions::card_versions_in(art, &face);
            crate::art_versions::printed_art_of(art, &face, &versions)
                .iter()
                .filter_map(|path| versions.iter().find(|v| &v.path == path).map(|v| v.number))
                .collect()
        })
        .collect()
}

/// A copy before its art is chosen: the card, foil, extra.
type Pick = (usize, bool, Option<Extra>);

/// Generates `recipe` from `cards` (sorted by file name, as [`set_cards`]):
/// a print run from its sheet, boosters collated from `runs` (the runs
/// [`Recipe::runs_used`] names, in that order, each read or why not).
pub fn generate(recipe: &Recipe, cards: &[SetCard], runs: &[Result<RunContent, String>]) -> Generation {
    let mut notes = Vec::new();
    if recipe.kind.boosters() {
        let collation = super::collate::collate(recipe, cards, runs);
        return Generation { groups: collation.groups, notes: collation.notes };
    }
    let (sequence, compact) = super::runs::sequence(recipe, cards, &mut notes);
    let picks: Vec<Pick> = sequence.into_iter().map(|card| (card, false, None)).collect();
    let label = if recipe.name.is_empty() { recipe.template.name().to_string() } else { recipe.name.clone() };
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let cards = lines(&picks, cards, &mut seen, compact);
    Generation { groups: vec![Group { label, cards }], notes }
}

fn version(card: &SetCard, side: usize, copy: usize) -> Option<u32> {
    let arts = card.arts.get(side)?;
    (arts.len() > 1).then(|| arts[copy % arts.len()])
}

fn multi_art(card: &SetCard) -> bool {
    card.arts.iter().any(|arts| arts.len() > 1)
}

/// The picks as copy lines, the art chosen by each card's copies so far.
fn lines(picks: &[Pick], cards: &[SetCard], seen: &mut HashMap<usize, usize>, compact: bool) -> Vec<CopyLine> {
    let mut out = Vec::new();
    let mut ix = 0;
    while ix < picks.len() {
        let (card, foil, extra) = picks[ix];
        let run = if compact { picks[ix..].iter().take_while(|p| **p == picks[ix]).count() } else { 1 };
        let first = *seen.get(&card).unwrap_or(&0);
        let set_card = &cards[card];
        let plain = CopyLine { foil, extra, ..CopyLine::new(set_card.name.clone()) };
        if run > 1 && (first == 0 || !multi_art(set_card)) {
            out.push(plain.times(run as u32));
        } else {
            for copy in first..first + run {
                out.push(CopyLine {
                    art: version(set_card, 0, copy),
                    back_art: version(set_card, 1, copy),
                    ..plain.clone()
                });
            }
        }
        seen.insert(card, first + run);
        ix += run;
    }
    out
}

/// Generates the print run or booster file in `text` from the set at
/// `root` (boosters from the runs on disk) and returns the file with its
/// `[generated]` section replaced, and generation's notes.
pub fn generate_text(root: &Path, text: &str) -> Result<(String, Vec<String>), String> {
    generate_text_with(text, &set_cards(root), &|stem, cards| super::content::read_run(root, stem, cards))
}

/// Reads a run by its file stem, given the set's cards.
pub type ReadRun<'a> = dyn Fn(&str, &[SetCard]) -> Result<RunContent, String> + 'a;

/// [`generate_text`] with the set's cards and a way to read a run.
pub fn generate_text_with(text: &str, cards: &[SetCard], read: &ReadRun<'_>) -> Result<(String, Vec<String>), String> {
    let (run, _) = Run::parse(text)?;
    let stems = run.recipe.runs_used();
    let runs: Vec<Result<RunContent, String>> =
        if run.recipe.kind.boosters() { stems.iter().map(|stem| read(stem, cards)).collect() } else { Vec::new() };
    let generation = generate(&run.recipe, cards, &runs);
    let hashes =
        stems.iter().zip(&runs).filter_map(|(stem, run)| Some((stem.clone(), run.as_ref().ok()?.hash.clone())));
    let generated =
        Generated { recipe: run.hash.clone(), edited: false, runs: hashes.collect(), groups: generation.groups };
    Ok((super::edit::set_generated(text, &generated)?, generation.notes))
}

/// [`generate_text`] on the run file at `path`, written back.
pub fn generate_file(root: &Path, path: &Path) -> anyhow::Result<Vec<String>> {
    let text = std::fs::read_to_string(path)?;
    let (text, notes) = generate_text(root, &text).map_err(anyhow::Error::msg)?;
    crate::project::atomic_write(path, &text)?;
    Ok(notes)
}
