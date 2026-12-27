//! Cases about decks (`[play]` in a case, `docs/agent-evals.md`, "Deck
//! cases"): the fixture set registered in a Play library made for the run,
//! one collection of it, the case's decks in that collection, and the request sent
//! as Constructed's agent panel sends one. The answer is written, checked
//! and repaired by the same code; [`DeckCheck`]s score the decks, and the
//! set must be as it was to the byte.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Context as _;
use card::decks::{Basics, DeckFile, Part};
use card::play::{Candidate, Library, Pool, Sets, deck_key, split_key};
use serde::Deserialize;

use super::case::{Case, copy_set};
use super::checks::CheckResult;
use super::report::CaseReport;
use super::{Exchange, Options};
use crate::agent::AgentContext;
use crate::agent::play::PlayContext;
use crate::deck_view::DeckFacts;

/// A case's Play library.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    /// The decks in the collection before the request.
    #[serde(default)]
    pub decks: Vec<DeckFile>,
    /// The deck in the active tab, by name; none: the format's cards.
    #[serde(default)]
    pub open: Option<String>,
    #[serde(default)]
    pub checks: Vec<DeckCheck>,
}

/// `[[play.checks]]`. `deck` is a deck's name; left out, the one deck the
/// answer made.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DeckCheck {
    /// The deck is like this, and the app's checks find nothing in it
    /// (legal, at least 60 cards, at most four copies and 15 in the
    /// sideboard).
    Deck {
        #[serde(default)]
        deck: Option<String>,
        /// Exactly this many cards in the main deck.
        #[serde(default)]
        main: Option<usize>,
        /// The colors of its main deck's spells, as letters in WUBRG order.
        #[serde(default)]
        colors: Option<String>,
        /// How many colors they are, whichever.
        #[serde(default)]
        color_count: Option<usize>,
        #[serde(default)]
        min_lands: Option<usize>,
        #[serde(default)]
        max_lands: Option<usize>,
        #[serde(default)]
        min_sideboard: Option<usize>,
        #[serde(default)]
        max_sideboard: Option<usize>,
    },
    /// The main deck's spells are as they were.
    SameSpells { deck: String },
    /// The basic lands of each color are within `off` of what the app's
    /// Suggest Lands gives the deck.
    LandsFit { deck: String, off: u32 },
    /// Between `min` and `max` cards went from the main deck to the
    /// sideboard, and none of the deck's cards were lost.
    MovedToSideboard { deck: String, min: usize, max: usize },
    /// This many new decks.
    NewDecks { count: usize },
}

/// The library's decks by key.
type Decks = BTreeMap<String, DeckFile>;

fn decks(library: &Library) -> Decks {
    let keys = library.all_deck_keys().into_iter().map(|(_, key)| key);
    keys.filter_map(|key| Some((key.clone(), library.deck(&key).ok()?))).collect()
}

/// What the checks look at: the decks before and after the answer.
struct Scored<'a> {
    before: &'a Decks,
    after: &'a Decks,
    sets: &'a Sets,
    library: &'a Library,
    pool: &'a Pool,
}

impl Scored<'_> {
    fn made(&self) -> Vec<&String> {
        self.after.keys().filter(|key| !self.before.contains_key(*key)).collect()
    }

    /// The deck called `name`, or the one the answer made.
    fn deck(&self, name: Option<&str>) -> Result<(&str, &DeckFile), String> {
        let found: Vec<&String> = match name {
            Some(name) => self.after.iter().filter(|(_, deck)| deck.name == name).map(|(key, _)| key).collect(),
            None => self.made(),
        };
        match found.as_slice() {
            [key] => Ok((key.as_str(), &self.after[*key])),
            found => Err(format!("{} decks {}", found.len(), name.unwrap_or("made"))),
        }
    }

    fn was(&self, name: &str) -> Result<&DeckFile, String> {
        self.before.values().find(|deck| deck.name == name).ok_or_else(|| format!("no deck {name} before"))
    }

    /// The colors of the main deck's spells, as letters in WUBRG order.
    fn colors(&self, deck: &DeckFile) -> String {
        let costs =
            deck.lines(Part::Main).0.into_iter().filter_map(|line| Some(self.pool.get(&line.key())?.colour_costs()));
        let have: Vec<char> = costs.flat_map(|cost| card::mana::colors(&cost)).map(|color| color.letter()).collect();
        "WUBRG".chars().filter(|letter| have.contains(letter)).collect()
    }

    fn facts(&self, key: &str, deck: &DeckFile) -> DeckFacts {
        let collection = split_key(key).and_then(|(folder, _)| self.library.collection(folder).ok());
        DeckFacts::of(key, deck, self.sets, self.pool, collection.as_ref())
    }
}

impl DeckCheck {
    /// What is wrong, a line each; nothing when it passes.
    fn failures(&self, scored: &Scored) -> Result<Vec<String>, String> {
        let mut wrong = Vec::new();
        let mut within = |what: &str, n: usize, min: Option<usize>, max: Option<usize>| {
            if min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max) {
                wrong.push(format!("{n} {what}"));
            }
        };
        match self {
            DeckCheck::Deck { deck, main, colors, color_count, min_lands, max_lands, min_sideboard, max_sideboard } => {
                let (key, deck) = scored.deck(deck.as_deref())?;
                let facts = scored.facts(key, deck);
                let have = scored.colors(deck);
                within("cards in the main deck", facts.main, *main, *main);
                within("lands", facts.lands, *min_lands, *max_lands);
                within("cards in the sideboard", facts.sideboard, *min_sideboard, *max_sideboard);
                within(&format!("colors ({have})"), have.len(), *color_count, *color_count);
                if colors.as_ref().is_some_and(|want| *want != have) {
                    wrong.push(format!("the colors {have}"));
                }
                wrong.extend(facts.illegal.into_iter().map(|illegal| illegal.message));
                wrong.extend(facts.hints);
            }
            DeckCheck::SameSpells { deck } => {
                let spells = |deck: &DeckFile| -> BTreeMap<String, u32> {
                    let mut spells: BTreeMap<_, _> = deck.counts(Part::Main).into_iter().collect();
                    spells.retain(|key, _| !scored.pool.get(key).is_some_and(card::stats::is_land));
                    spells
                };
                if spells(scored.was(deck)?) != spells(scored.deck(Some(deck))?.1) {
                    wrong.push("the spells changed".into());
                }
            }
            DeckCheck::LandsFit { deck, off } => {
                let deck = scored.deck(Some(deck))?.1;
                let size = deck.main_count();
                let spells = DeckFile { basics: Basics::default(), ..deck.clone() };
                let want = card::decks::suggest_basics(&spells, &scored.pool.cards, size).counts();
                let have = deck.basics.counts();
                if want.iter().zip(have).any(|(want, have)| want.abs_diff(have) > *off) {
                    wrong.push(format!("basics {have:?} in WUBRG order, Suggest Lands gives {want:?}"));
                }
            }
            DeckCheck::MovedToSideboard { deck, min, max } => {
                let (was, now) = (scored.was(deck)?, scored.deck(Some(deck))?.1);
                let both = |deck: &DeckFile| -> BTreeMap<String, u32> {
                    let mut all = BTreeMap::new();
                    for part in [Part::Main, Part::Sideboard] {
                        for (key, n) in deck.counts(part) {
                            *all.entry(key).or_default() += n;
                        }
                    }
                    all
                };
                let (had, have) = (both(was), both(now));
                let lost: Vec<&String> =
                    had.iter().filter(|(key, n)| have.get(*key).unwrap_or(&0) < n).map(|(key, _)| key).collect();
                if !lost.is_empty() {
                    wrong.push(format!("lost copies of {lost:?}"));
                }
                let side = now.counts(Part::Sideboard);
                let moved =
                    side.iter().map(|(key, n)| n.saturating_sub(was.count_of(Part::Sideboard, key)) as usize).sum();
                if !(*min..=*max).contains(&moved) {
                    wrong.push(format!("{moved} cards moved"));
                }
            }
            DeckCheck::NewDecks { count } => {
                let made = scored.made().len();
                if made != *count {
                    wrong.push(format!("{made} made"));
                }
            }
        }
        Ok(wrong)
    }

    fn describe(&self) -> String {
        match self {
            DeckCheck::Deck { deck, main, colors, color_count, .. } => {
                let mut parts = vec![deck.clone().unwrap_or_else(|| "the new deck".into())];
                parts.extend(main.map(|n| format!("{n} cards")));
                parts.extend(colors.clone());
                parts.extend(color_count.map(|n| format!("{n} colors")));
                format!("{}, nothing for the app's checks", parts.join(", "))
            }
            DeckCheck::SameSpells { deck } => format!("{deck}: the same spells"),
            DeckCheck::LandsFit { deck, off } => format!("{deck}: basics within {off} of Suggest Lands"),
            DeckCheck::MovedToSideboard { deck, min, max } => format!("{deck}: {min} to {max} cards to the sideboard"),
            DeckCheck::NewDecks { count } => format!("{count} new decks"),
        }
    }
}

fn result(check: String, failures: Vec<String>) -> CheckResult {
    CheckResult { check, passed: failures.is_empty(), detail: failures.join("; ") }
}

/// Every file of the set at `root` and its bytes, the app's own folder
/// left out.
fn files(root: &Path) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            match path.is_dir() {
                true if path.file_name().is_some_and(|name| name == card::history::APP_DIR) => {}
                true => dirs.push(path),
                false => drop(out.insert(card::paths::rel(root, &path), std::fs::read(&path)?)),
            }
        }
    }
    Ok(out)
}

/// Runs a deck case ([`super::run_case`] for a set's).
pub(super) fn run(
    case: &Case,
    play: &Play,
    options: &Options,
    ask: &Exchange,
    work: &Path,
    report: &mut CaseReport,
) -> anyhow::Result<()> {
    let root = work.join(&case.id);
    copy_set(&case.fixture_dir(&options.evals), &root)?;
    super::case::write_files(&root, &case.files)?;
    let root = card::platform::canonical_or_same(&root);
    let set = card::project::load_set(&root)?;
    let library = Library::open(&work.join(format!("{}-play", case.id)))?;
    let library = Library::at(&card::platform::canonical_or_same(library.root()));
    let (sets, _, problems) =
        library.register(&[Candidate { path: root.clone(), name: set.name.clone(), code: set.code.clone() }])?;
    anyhow::ensure!(problems.is_empty(), "{}", problems.join("; "));
    let codes: Vec<String> = sets.list().iter().map(|set| set.code.clone()).collect();
    let folder = library.new_collection(&codes, None)?.folder;
    for deck in &play.decks {
        library.new_deck_from(&folder, &deck.name, deck)?;
    }
    let open = match &play.open {
        Some(name) => {
            let key = decks(&library).into_iter().find(|(_, deck)| deck.name == *name).map(|(key, _)| key);
            key.with_context(|| format!("no deck {name} to open"))?
        }
        None => deck_key(&folder, "").trim_end_matches('/').to_owned(),
    };
    let context = || -> anyhow::Result<AgentContext> {
        let play = PlayContext::of_library(&library, Some(&open))?;
        Ok(AgentContext { root: library.root().to_path_buf(), play: Some(Box::new(play)), ..Default::default() })
    };
    let (set_before, before) = (files(&root)?, decks(&library));
    let (applied, _) = ask.run(library.root(), &context, &case.request, report)?;
    // What the app's checks still find in what it wrote.
    for file in crate::agent::check::check(library.root(), &applied) {
        for problem in file.problems {
            let list = if problem.error { &mut report.new_errors } else { &mut report.new_warnings };
            list.push(format!("{} ×1", problem.id));
        }
    }
    let after = decks(&library);
    let pool = Pool::load_unstamped(&sets, &codes);
    let scored = Scored { before: &before, after: &after, sets: &sets, library: &library, pool: &pool };
    for check in &play.checks {
        report.checks.push(result(check.describe(), check.failures(&scored).unwrap_or_else(|why| vec![why])));
    }
    let touched = files(&root)? != set_before;
    report
        .checks
        .push(result("the set is untouched".into(), touched.then(|| "its files changed".into()).into_iter().collect()));
    Ok(())
}
