//! The card filter every card view shares: the file tree's cards, the set
//! overview's grid (not Go to File, which finds every file). One [`FilterState`] per set,
//! made by the workspace and kept in `.mtg/session.toml` (`[filter]`), with
//! the search box's text beside it (never kept). The Filters tab
//! ([`FiltersView`], opened from the funnel in the search box) changes it;
//! [`view`] draws it, a section per [`criteria::Criterion`], which the
//! compact filter bar ([`crate::filter_bar`]) draws from too. Print runs and printing never filter: they draw
//! from the whole set.

pub mod criteria;
mod view;

use std::path::{Path, PathBuf};

use card::filter::CardFilter;
use gpui_kit::*;

pub use view::FiltersView;
pub(crate) use view::{chip, type_label};

/// The Filters tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/filters";

pub struct FilterState {
    root: PathBuf,
    filter: CardFilter,
    /// The search box's words, for the cards (`CardFilter::text`).
    search: String,
    /// The search box has `flag:`: only flagged cards, as `flagged`.
    search_flagged: bool,
    /// The type words to offer (`card::filter::type_words`).
    type_words: Vec<String>,
    /// How many cards the filter lets through, of how many.
    counts: (usize, usize),
    /// The compact filter bar's More filters is open: one for every bar,
    /// while the set is open (never kept).
    more_open: bool,
}

impl FilterState {
    /// Its folder is `root` now (a collection renamed), its filter with it.
    pub fn set_root(&mut self, root: &Path) {
        self.root = root.to_path_buf();
    }

    /// The filter `root` had last time.
    pub fn load(root: &Path) -> FilterState {
        FilterState {
            root: root.to_path_buf(),
            filter: crate::workspace::load_card_filter(root),
            search: String::new(),
            search_flagged: false,
            type_words: card::filter::MAIN_TYPES.map(str::to_owned).to_vec(),
            counts: (0, 0),
            more_open: false,
        }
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
            crate::workspace::save_card_filter(&self.root, &self.filter);
            cx.notify();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.change(CardFilter::clear, cx);
    }

    /// The search box's words, and whether it has `flag:`.
    pub fn set_search(&mut self, words: String, flagged: bool, cx: &mut Context<Self>) {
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
