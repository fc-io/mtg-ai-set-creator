//! The card filter every card view shares: the file tree's cards, the set
//! overview's grid (not Go to File, which finds every file). One [`FilterState`] per set,
//! made by the workspace and kept in `.mtg/session.toml` (`[filter]`), with
//! the search box's text beside it (never kept). The Filters tab
//! ([`FiltersView`], opened from the funnel in the search box) changes it;
//! [`view`] draws it, a section per [`criteria::Criterion`], which the
//! compact filter bar ([`crate::filter_bar`]) draws from too. Print runs and printing never filter: they draw
//! from the whole set.

pub(crate) mod cache;
pub mod criteria;
mod history;
mod kept;
mod semantic;
mod view;
pub(crate) use history::recent_filters;
pub(crate) use semantic::search_bar;

use std::path::{Path, PathBuf};

use card::filter::CardFilter;
use card::play::SetChoice;
use gpui_kit::*;

pub use kept::Kept;
pub use view::FiltersView;
pub(crate) use view::{chip, type_label};

/// The Filters tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/filters";

pub struct FilterState {
    pub(crate) ai: Option<std::sync::Arc<cache::Matches>>,
    pub(crate) agent: Option<WeakEntity<crate::agent::panel::AgentPanel>>,
    pub(crate) generation: u64,
    /// A later confirmed request wins even when neither message matched
    /// a shortcut and the AI replies arrive out of order.
    pub(crate) last_navigation: Option<std::time::Instant>,
    /// Explicitly showing the creature subset is distinct from merely
    /// visiting a comparison while an incompatible search is active.
    pub(crate) creature_subset: bool,
    /// Only a replacement could discard edits made while a search runs.
    replacing: bool,
    pub(crate) store: cache::Store,
    /// A collection's full format, even if it has no Set picker or open Cards tab.
    collection: Option<history::Scope>,
    notice: Option<String>,
    checking: Option<Task<()>>,
    root: PathBuf,
    filter: CardFilter,
    /// The search box's words, for the cards (`CardFilter::text`).
    search: String,
    /// The search box has `flag:`: only flagged cards, as `flagged`.
    search_flagged: bool,
    /// The type words to offer (`card::filter::type_words`).
    type_words: Vec<String>,
    /// The sets to offer, where the cards are of several: a deck
    /// collection's ([`Self::set_sets`]).
    sets: Vec<SetChoice>,
    /// How many cards the filter lets through, of how many.
    counts: (usize, usize),
    /// The compact filter bar's More filters is open: one for every bar,
    /// while the set is open (never kept).
    more_open: bool,
    /// The cards are of saved drafts, as they were dealt ([`Self::of_drafts`]).
    of_drafts: bool,
    /// Where such a filter is remembered, if it is.
    kept: Option<Kept>,
}

impl FilterState {
    /// Its folder is `root` now (a collection renamed), its filter with it.
    pub fn set_root(&mut self, root: &Path) {
        self.root = root.to_path_buf();
    }

    /// The filter `root` had last time.
    pub fn load(root: &Path) -> FilterState {
        FilterState {
            ai: None,
            agent: None,
            generation: 0,
            last_navigation: None,
            creature_subset: false,
            replacing: false,
            store: cache::Store::local(),
            collection: None,
            notice: None,
            checking: None,
            root: root.to_path_buf(),
            filter: crate::workspace::load_card_filter(root),
            search: String::new(),
            search_flagged: false,
            type_words: card::filter::MAIN_TYPES.map(str::to_owned).to_vec(),
            sets: Vec::new(),
            counts: (0, 0),
            more_open: false,
            of_drafts: false,
            kept: None,
        }
    }

    /// A filter for cards as saved drafts dealt them: `kept` in a place of
    /// its own or nowhere, so the set's isn't touched, and without the parts that ask what the
    /// set's files are like now (lints, art, review).
    pub fn of_drafts(kept: Option<Kept>) -> FilterState {
        FilterState {
            ai: None,
            agent: None,
            generation: 0,
            last_navigation: None,
            creature_subset: false,
            replacing: false,
            store: cache::Store(None),
            collection: None,
            notice: None,
            checking: None,
            root: PathBuf::new(),
            filter: kept.as_ref().map(Kept::load).unwrap_or_default(),
            search: String::new(),
            search_flagged: false,
            type_words: card::filter::MAIN_TYPES.map(str::to_owned).to_vec(),
            sets: Vec::new(),
            counts: (0, 0),
            more_open: false,
            of_drafts: true,
            kept,
        }
    }

    /// Whether the cards can be filtered by `criterion`.
    pub fn offers(&self, criterion: criteria::Criterion) -> bool {
        use criteria::Criterion::{Art, Lints, Review};
        !(self.of_drafts && matches!(criterion, Art | Lints | Review))
    }

    /// The parts the Filters tab sets (no text).
    pub fn filter(&self) -> &CardFilter {
        &self.filter
    }

    /// The filter with the search's words: what the overview shows.
    pub fn with_search(&self) -> CardFilter {
        CardFilter {
            text: self.search.clone(),
            flagged: self.filter.flagged || self.search_flagged,
            ..self.filter.clone()
        }
    }

    pub fn type_words(&self) -> &[String] {
        &self.type_words
    }

    /// The sets to choose from, in order; none where there is no choice.
    pub fn sets(&self) -> &[SetChoice] {
        &self.sets
    }

    /// Offers `sets`; one alone is no choice. A set that is gone from them
    /// must not stay chosen, unseen.
    pub fn set_sets(&mut self, mut sets: Vec<SetChoice>, cx: &mut Context<Self>) {
        if sets.len() < 2 {
            sets.clear();
        }
        if self.sets != sets {
            self.sets = sets;
            cx.notify();
        }
        let offered = |code: &String| self.sets.iter().any(|set| set.code == *code);
        if !self.filter.sets.iter().all(offered) {
            let kept = self.filter.sets.iter().filter(|code| offered(code)).cloned().collect();
            self.change(|filter| filter.sets = kept, cx);
        }
    }

    /// (cards shown, cards in the set), by the filter without the search.
    pub fn counts(&self) -> (usize, usize) {
        self.counts
    }

    /// Changes the filter and keeps it for the set.
    pub fn change(&mut self, change: impl FnOnce(&mut CardFilter), cx: &mut Context<Self>) {
        let before = self.filter.clone();
        change(&mut self.filter);
        self.filter.text.clear();
        if self.filter != before {
            self.cancel_replacement();
            match &self.kept {
                Some(kept) => kept.save(&self.filter),
                None if self.of_drafts => {}
                None => crate::workspace::save_card_filter(&self.root, &self.filter),
            }
            cx.notify();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.clear_ai(cx);
        self.change(CardFilter::clear, cx);
    }

    /// The search box's words, and whether it has `flag:`.
    pub fn set_search(&mut self, words: String, flagged: bool, cx: &mut Context<Self>) {
        // Even a change of prefix or capitalization can have the same parsed words.
        self.cancel_replacement();
        if self.search != words || self.search_flagged != flagged {
            self.search = words;
            self.search_flagged = flagged;
            cx.notify();
        }
    }

    /// Whether the compact filter bar shows More filters.
    pub fn more_open(&self) -> bool {
        self.more_open
    }

    pub fn set_more_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.more_open != open {
            self.more_open = open;
            cx.notify();
        }
    }

    /// How many cards a collection's overview shows, of how many.
    pub fn set_counts(&mut self, counts: (usize, usize), cx: &mut Context<Self>) {
        if self.counts != counts {
            self.counts = counts;
            cx.notify();
        }
    }

    /// Takes in what the workspace worked out from the set's cards.
    pub fn set_facts(&mut self, type_words: &[String], counts: (usize, usize), cx: &mut Context<Self>) {
        if self.type_words != type_words || self.counts != counts {
            if self.type_words != type_words {
                self.type_words = type_words.to_vec();
            }
            self.counts = counts;
            cx.notify();
        }
    }
}
