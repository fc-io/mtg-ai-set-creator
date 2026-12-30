//! A constructed deck's preview: one deck of a collection of the Play library
//! (`card::play`), the Preview of its file's tab in Constructed
//! (`workspace/constructed/`, `card_tab/play.rs`). It shows the deck's three sections, main
//! deck, sideboard and cards of interest ([`area`]), each sorted by mana
//! value or color, in columns arranged by hand or placed freely; the facts
//! and the legality lints, the preview of the card last hovered over
//! (in the sidebar right of it, [`facts`]), each card's right-click menu
//! ([`menu`]), and a search field in each section's top row that adds cards
//! ([`quick_add`]). Its TOML is the tab's, on the same deck. Cards come from the
//! collection's card overview: dragged onto a section, or onto the deck in the
//! sidebar. The cards it draws are its format's sets', and every set its
//! cards name ([`deck_codes`]).
//!
//! Events, for the view around it ([`DeckEvent`]):
//!
//! - [`DeckEvent::Changed`]: the deck's file was written, so the sidebar
//!   reads the decks again. The view commits its own changes to the
//!   library's history once they settle (`card::history::commit_due`).
//! - [`DeckEvent::EditCard`]: Edit Card: the card's file in its set, to
//!   open in an editor of that set.
//! - [`DeckEvent::Play`]: Play This Deck: a new constructed game with the
//!   deck (its key) in the first seat.
//! - [`DeckEvent::Show`]: its tab should show: it has something to say
//!   that can't wait (a close held for edits it can't save).
//! - [`DeckEvent::Rekeyed`]: edits kept apart as a deck of their own: the
//!   tab now shows that deck.
//!
//! Files save themselves: every edit writes the deck file 500 ms after
//! the last one (at once when its tab closes, or when the view goes),
//! through `Library::save_deck_checked`: never over a file that isn't the
//! deck as this view last read or wrote it. When another window or app
//! saved the deck meanwhile, or its file no longer reads, the edits become
//! a deck of their own, open from then on, and the file is left as it is;
//! a deck deleted elsewhere is written again. Either way the preview says
//! so (`write_pending`); edits that can't be saved at all stay open here,
//! and it says that. While it shows, every few seconds and off the main
//! thread, it looks for changed cards or sets (`Pool::is_stale`, then the
//! cards are read again) and for a deck file changed by someone else,
//! which is read again, or, when edits wait, saved at once as above.

use crate::{deck_sections, theme, ui, zoom::pt};
use anyhow::{Context as _, Result};
use card::decks::{Counts, DeckCards, DeckFile, Part, Slot};
use card::play::{Collection, DeckSave, Library, Pool, Sets};
use deck_sections::select;
use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::*;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

pub(crate) mod area;
pub(crate) mod clipboard;
mod facts;
mod group;
pub(crate) use facts::DeckFacts;
pub(crate) use group::add_each;
mod menu;
mod missing_card;
pub(crate) mod quick_add;
mod saving;
mod steps;
pub(crate) use steps::DeckSteps;
#[cfg(feature = "screenshot")]
mod script;
#[cfg(test)]
pub(crate) mod tests;

/// How long after the last edit the deck file is written.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How often the builder looks for changed cards, sets and deck files
/// while it shows.
const POLL: Duration = Duration::from_secs(3);

pub enum DeckEvent {
    /// A deck file of the library changed: lists of decks read them again.
    Changed,
    /// Edit Card: this card file, in its set, to open in an editor.
    EditCard(PathBuf),
    /// Play This Deck: a new constructed game with this deck (its stem),
    /// and what saving it did of the person's edits a moment ago (kept as
    /// a deck of their own), for New Game to say ([`Told`]).
    Play(String, Option<Told>),
    /// Show its tab: it has something to say there that can't wait (its
    /// window was asked to close with edits it can't save).
    Show,
    /// The tab shows another deck now (the old key, the new): its edits
    /// became a deck of their own.
    Rekeyed(String, String),
    /// Find Sets With This Card…: the names of cards no set of the format
    /// has.
    FindSets(Vec<String>),
    /// Copy to Deck ▸: these cards, one copy each, to another deck (its
    /// key), each to its section.
    CopyTo(String, Vec<(Part, Slot)>),
    /// A Magic set the deck uses that isn't here, to add from Scryfall.
    AddMagicSet { scryfall: String, code: String },
}

/// A card the preview may show: a stack of the deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Stack(Part, Slot),
}

impl Shown {
    pub(crate) fn slot(&self) -> Slot {
        match self {
            Shown::Stack(_, slot) => slot.clone(),
        }
    }
}

/// The deck the builder has open.
pub(crate) struct Open {
    pub stem: String,
    pub deck: DeckFile,
    /// Every stack's and card's copies in `deck`, worked out when it
    /// changes, not for each card drawn.
    pub counts: Counts,
    /// The file as last read or written: what tells a change made
    /// elsewhere from this view's own.
    saved: Option<DeckFile>,
    stamp: Option<SystemTime>,
    /// Edits not written yet.
    dirty: bool,
    /// What became of the file elsewhere, while nothing was edited here:
    /// it is left so until an edit here is saved.
    pub(crate) gone: Option<Gone>,
}

/// The open deck's file, deleted or broken elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gone {
    Deleted,
    /// There, but it doesn't read (being edited by hand, say).
    Unreadable,
}

/// The builder's notice of what became of the person's edits, handed to
/// the page they go to (New Game, after Play This Deck): once that page
/// has drawn it ([`Told::mark_shown`]), the builder counts it as seen.
#[derive(Clone)]
pub(crate) struct Told {
    pub line: String,
    shown: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Told {
    pub(crate) fn mark_shown(&self) {
        self.shown.set(true);
    }
}

/// One set's folder and settings, to draw its cards with.
#[derive(Clone, Default)]
pub(crate) struct Look {
    pub root: PathBuf,
    pub meta: card::SetMeta,
}

pub struct DeckView {
    library: Library,
    keys: FocusHandle,
    pub(crate) sets: Sets,
    /// The deck's collection (its folder is the key's), for its legality and
    /// its cards; none for a deck of no collection.
    pub(crate) collection: Option<Collection>,
    pub(crate) pool: Arc<Pool>,
    /// The pool's cards by name, for Match Now.
    catalog: Arc<card::deck_list::Catalog>,
    /// The names Quick add finds, and its fields.
    names: Arc<card::deck_list::search::Names>,
    quick: quick_add::Fields,
    /// The pool has been read at least once.
    pool_loaded: bool,
    /// The pool sets' folders and settings, by code.
    looks: HashMap<String, Look>,
    /// The basic lands of the format's sets, for the land icons and Suggest
    /// Lands.
    basic_lands: Arc<card::decks::BasicLands>,
    /// What each land icon adds next: a printing at random, a new one after
    /// each time ([`Self::roll_land`]).
    rolled: [Slot; 5],
    chance: card::print_run::sheets::Rng,
    pub(crate) open: Option<Open>,
    /// Undo and redo ([`steps`]).
    steps: DeckSteps,
    deck_scroll: ScrollHandle,
    /// The room its tab gives it ([`Self::lay_out`]): what the sections
    /// and the preview are laid out for; zero before the first frame.
    width: f32,
    /// Its tab's sidebar shows, with the facts, the hovered card and the
    /// notes.
    side: bool,
    /// How large each section was when last drawn.
    across: HashMap<Part, card::decks::Drawn>,
    /// How wide the cards of the page were when last drawn, in points.
    card_width: Option<f32>,
    /// What the window's status bar would say, while a section fills the
    /// window and it is hidden; `true`: a problem.
    said: Option<(String, bool)>,
    /// The card under the pointer, which has − and + and its popup.
    pointed: deck_sections::Pointed<Part, Slot>,
    /// Each section's pan and zoom.
    pub(crate) eyes: deck_sections::Eyes<Part>,
    /// The cards selected ([`group`]).
    selecting: deck_sections::Selecting<Part, Slot>,
    /// The card the preview shows: the last one hovered.
    pub(crate) hover: Option<Shown>,
    /// The sample hand: stacks of the main deck, a copy each.
    pub(crate) hand: Vec<Slot>,
    pub(crate) error: Option<String>,
    /// Why the open deck's edits couldn't be saved, while they can't:
    /// `error` says so (or why a game didn't start, a close waits), and
    /// goes once they are saved.
    save_error: Option<String>,
    pub(crate) notice: Option<String>,
    /// `notice` tells what became of the person's edits (kept as a deck
    /// of their own, saved again) and no page has shown it yet: it stays
    /// until one has ([`Self::say`], [`Self::clear_notice`]).
    notice_unseen: bool,
    /// The unseen notice handed to another page ([`Told`]): seen once that
    /// page has drawn it.
    told: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    save_task: Option<Task<()>>,
    commit_task: Option<Task<()>>,
    commit_first: Option<Instant>,
    loading: Option<Task<()>>,
    polling: Option<Task<()>>,
    checking: bool,
    /// When the preview last drew: it polls only while it shows.
    drawn: Option<Instant>,
    /// A close was held once: the next closes, keeping the edits.
    close_refused: bool,
    /// The edits just became a deck of their own (old key, new): said to
    /// the view around once saved ([`DeckEvent::Rekeyed`]).
    rekeyed: Option<(String, String)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DeckEvent> for DeckView {}

impl Focusable for DeckView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

/// The file of the library's deck `key`.
pub(crate) fn deck_path(root: &Path, key: &str) -> PathBuf {
    root.join(card::play::deck_rel(key))
}

/// When the file was last written, if it is there.
fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|meta| meta.modified()).ok()
}

/// Whether two decks, either not there, are the same file
/// ([`DeckFile::same_file`]).
fn same_file(a: &Option<DeckFile>, b: &Option<DeckFile>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same_file(b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Where edits go that couldn't be kept even in the Play library at `root`
/// (`Library::keep_unsaved_deck` failed: nothing of it can be written): a
/// folder of the system's temporary folder for that library, with a note
/// of the files the next Play Mode hasn't named yet ([`take_kept_outside`]).
fn outside_dir(root: &Path) -> PathBuf {
    let id = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
    std::env::temp_dir().join("mtg-ai-set-creator-unsaved-decks").join(&id.as_str()[..16])
}

/// The note of [`outside_dir`]'s files not yet named.
const OUTSIDE_NOTE: &str = "not-yet-said";

/// Writes `deck`'s edits, as "Burn (unsaved edits)", into [`outside_dir`]
/// and notes the file there; where it is.
fn keep_outside(root: &Path, stem: &str, deck: &DeckFile) -> Result<PathBuf> {
    let dir = outside_dir(root);
    std::fs::create_dir_all(&dir)?;
    let mut deck = deck.clone();
    deck.name = DeckFile::unsaved_name(&shown_name(&deck, stem));
    let outside = stem.replace('/', "-");
    let outside = &outside[..outside.floor_char_boundary(150)];
    let at = (1..)
        .map(|n| dir.join(format!("{}-{}-{n}.toml", outside, card::archive::now())))
        .find(|at| !at.exists())
        .context("no free file name")?;
    std::fs::write(&at, deck.to_toml())?;
    let note = dir.join(OUTSIDE_NOTE);
    let mut names = std::fs::read_to_string(&note).unwrap_or_default();
    names.push_str(&format!("{}\n", at.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&note, names)?;
    Ok(at)
}

/// The files [`keep_outside`] wrote for the library at `root` that no Play
/// Mode has told of yet ([`notices_told`]), still there.
fn kept_outside(root: &Path) -> Vec<PathBuf> {
    let dir = outside_dir(root);
    let Ok(names) = std::fs::read_to_string(dir.join(OUTSIDE_NOTE)) else { return Vec::new() };
    names.lines().map(|name| dir.join(name.trim())).filter(|file| file.is_file()).collect()
}

/// A deck's name for messages: its name, else its stem.
fn shown_name(deck: &DeckFile, stem: &str) -> String {
    match deck.name.trim() {
        "" => card::decks::base_of(stem).to_owned(),
        name => name.to_owned(),
    }
}

/// The name for edits kept apart from the deck called `name`: "Burn (your
/// version)", or, when `taken` says a deck has that, "Burn (your version
/// 2)" and on. A copy of a copy is numbered from the same "Burn", never
/// named twice. At most [`card::decks::MAX_NAME`] bytes, as a deck is
/// named: a long name is cut (at a character) to keep the number whole.
fn version_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" (your version"))
        .filter(|(_, number)| number.is_empty() || number.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok()))
        .map_or(name, |(base, _)| base);
    let named = |suffix: String| {
        let room = card::decks::MAX_NAME.saturating_sub(suffix.len());
        format!("{}{suffix}", base[..base.floor_char_boundary(room)].trim_end())
    };
    let first = named(" (your version)".to_owned());
    std::iter::once(first.clone())
        .chain((2..).map(|n| named(format!(" (your version {n})"))))
        .find(|candidate| !taken(candidate))
        .unwrap_or(first)
}

/// The [`startup_notices`] were shown: they aren't said again.
pub(crate) fn notices_told(library: &Library) {
    library.forget_unsaved_decks();
    std::fs::remove_file(outside_dir(library.root()).join(OUTSIDE_NOTE)).ok();
}

/// What to say, until it was ([`notices_told`]), of edits that couldn't be saved
/// when it last closed: kept in the library's archive, or (when
/// not even the library could be written) in a file outside it.
pub(crate) fn startup_notices(library: &Library) -> Vec<String> {
    let mut out = Vec::new();
    let unsaved = library.unsaved_decks();
    if !unsaved.is_empty() {
        let names: Vec<String> = unsaved.iter().filter_map(|e| e.card.as_ref()).map(|n| format!("\"{n}\"")).collect();
        out.push(format!(
            "Edits that couldn't be saved when Play Mode last closed are in Constructed's Archive as {}: Restore \
             brings them back as a deck of their own.",
            names.join(", ")
        ));
    }
    let outside = kept_outside(library.root());
    if !outside.is_empty() {
        // slash-ok: real files, to open
        let files: Vec<String> = outside.iter().map(|file| format!("\"{}\"", file.display())).collect();
        out.push(format!(
            "Edits that couldn't be saved when Play Mode last closed couldn't be kept in the Play library either \
             (it couldn't be written): they are in {}. Copy the file into a collection's decks folder in the Play \
             library to make it a deck again; the system may clear that folder after a few days.",
            files.join(", ")
        ));
    }
    out
}

/// The codes of the sets a deck's cards name, in any section.
pub(crate) fn deck_codes(deck: &DeckFile) -> Vec<String> {
    let mut codes: Vec<String> =
        Part::ALL.into_iter().flat_map(|part| deck.lines(part).0).filter_map(|line| line.set).collect();
    codes.sort();
    codes.dedup();
    codes
}

impl DeckView {
    /// The preview of the library's deck `key`, read now; its cards are
    /// read off the main thread ([`Self::ensure_pool`]). A deck that
    /// doesn't read shows why.
    pub fn new(library: Library, key: &str, cx: &mut Context<Self>) -> Self {
        let (sets, _) = library.sets();
        let subscriptions = vec![
            cx.on_release(|this, _| this.closing()),
            cx.on_app_quit(|this, _| {
                this.closing();
                async {}
            }),
        ];
        let collection = card::play::split_key(key).and_then(|(folder, _)| library.collection(folder).ok());
        let mut view = Self {
            library,
            keys: cx.focus_handle(),
            sets,
            collection,
            pool: Arc::new(Pool::default()),
            catalog: Arc::default(),
            names: Arc::default(),
            quick: Default::default(),
            pool_loaded: false,
            looks: HashMap::new(),
            basic_lands: Default::default(),
            rolled: std::array::from_fn(Slot::Basic),
            chance: card::print_run::sheets::Rng::new(card::print_run::sheets::fresh_seed()),
            open: None,
            steps: Default::default(),
            deck_scroll: ScrollHandle::new(),
            width: 0.,
            side: false,
            across: HashMap::new(),
            card_width: None,
            said: None,
            pointed: Default::default(),
            eyes: Default::default(),
            selecting: Default::default(),
            hover: None,
            hand: Vec::new(),
            error: None,
            save_error: None,
            notice: None,
            notice_unseen: false,
            told: None,
            save_task: None,
            commit_task: None,
            commit_first: None,
            loading: None,
            polling: None,
            checking: false,
            drawn: None,
            close_refused: false,
            rekeyed: None,
            _subscriptions: subscriptions,
        };
        if let Err(err) = view.open_deck(key, cx) {
            view.error = Some(format!("{err:#}"));
        }
        view
    }

    /// The deck's key, as the view has it open.
    pub(crate) fn key(&self) -> Option<&str> {
        self.open.as_ref().map(|open| open.stem.as_str())
    }

    /// The deck's file as it would be written now, for its tab's TOML.
    pub(crate) fn text(&self) -> Option<String> {
        self.open.as_ref().map(|open| open.deck.to_toml())
    }

    /// Whether its file has what is shown here, for its tab.
    pub(crate) fn save_state(&self) -> crate::card_tab::SaveState {
        use crate::card_tab::SaveState;
        match (&self.save_error, self.open.as_ref().is_some_and(|open| open.dirty)) {
            (Some(err), true) => SaveState::Failed(err.clone()),
            (None, true) => SaveState::Pending,
            (_, false) => SaveState::Saved,
        }
    }

    /// The room its tab draws it in now, and whether the tab's sidebar
    /// shows beside it.
    pub(crate) fn lay_out(&mut self, width: f32, side: bool) {
        (self.width, self.side) = (width, side);
    }

    /// Laid out for the whole window, `width` wide, one section filling it;
    /// `said` is what the hidden status bar says.
    pub(crate) fn lay_out_expanded(&mut self, width: f32, said: (String, bool)) {
        self.lay_out(width, false);
        self.said = Some(said);
    }

    /// Whether a section fills the window.
    pub(crate) fn is_expanded(&self) -> bool {
        self.eyes.expanded().is_some()
    }

    /// Back to the page.
    pub(crate) fn collapse(&mut self, cx: &mut Context<Self>) {
        if self.eyes.collapse() {
            cx.notify();
        }
    }

    /// Whether the open deck is flagged for review.
    pub(crate) fn is_flagged(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.deck.is_flagged())
    }

    /// The deck's name, else its stem.
    pub(crate) fn deck_name(&self) -> String {
        self.open.as_ref().map(|open| shown_name(&open.deck, &open.stem)).unwrap_or_default()
    }

    /// The deck was renamed or moved: its file is the key `key` now. What
    /// waits is saved first, by the caller.
    pub(crate) fn rekey(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else { return };
        open.stem = key.to_owned();
        open.stamp = modified(&deck_path(self.library.root(), key));
        if let Ok(deck) = self.library.deck(key) {
            open.saved = Some(deck.clone());
            if !open.dirty {
                open.counts = Counts::of(&deck);
                open.deck = deck;
            }
        }
        self.collection = card::play::split_key(key).and_then(|(folder, _)| self.library.collection(folder).ok());
        self.load_pool(cx);
        cx.notify();
    }

    /// The deck's collection changed (its sets, its name): its cards are read
    /// again.
    pub(crate) fn collection_changed(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.key().map(str::to_owned) else { return };
        self.collection = card::play::split_key(&key).and_then(|(folder, _)| self.library.collection(folder).ok());
        self.load_pool(cx);
        cx.notify();
    }

    /// The codes of the sets the deck draws on: its collection's, and every
    /// set its cards name.
    pub(crate) fn wanted_codes(&self) -> Vec<String> {
        let mut codes: Vec<String> =
            self.collection.iter().flat_map(|collection| collection.format.sets.clone()).collect();
        if let Some(open) = &self.open {
            codes.extend(deck_codes(&open.deck));
        }
        codes.sort();
        codes.dedup();
        codes
    }

    /// Reads the pool (and then the decks) unless it has been or is being
    /// read.
    pub(crate) fn ensure_pool(&mut self, cx: &mut Context<Self>) {
        if !self.pool_loaded && self.loading.is_none() {
            self.load_pool(cx);
        }
    }

    /// Reads the pool again, off the main thread.
    pub(crate) fn load_pool(&mut self, cx: &mut Context<Self>) {
        let present = self.library.sets().0;
        let source_format = self.collection.as_ref().map(|collection| collection.format.clone());
        let codes = self.wanted_codes();
        let format = self.collection.as_ref().map(|collection| collection.format.sets.clone());
        let task = cx.background_spawn(async move {
            let sets = present.for_format(source_format.as_ref());
            let pool = Pool::load(&sets, &codes);
            let looks: HashMap<String, Look> = sets
                .roots_of(&codes)
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, Look { root, meta })
                })
                .collect();
            let metas = looks.iter().map(|(code, look)| (code.clone(), look.meta.clone())).collect();
            let catalog = card::deck_list::Catalog::new(&pool.cards, &metas);
            let names = card::deck_list::search::Names::new(&pool.cards, &metas, format.as_deref());
            let basics = card::decks::BasicLands::new(&pool.cards, &metas, &format.unwrap_or_default());
            (pool, looks, catalog, names, basics, sets)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, looks, catalog, names, basics, sets) = task.await;
            this.update(cx, |this, cx| {
                this.sets = sets;
                this.pool = Arc::new(pool);
                this.catalog = Arc::new(catalog);
                this.names = Arc::new(names);
                this.looks = looks;
                this.basic_lands = Arc::new(basics);
                (0..5).for_each(|index| this.roll_land(index));
                this.pool_loaded = true;
                this.loading = None;
                this.find_again(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Picks what the land icon `index` adds next.
    fn roll_land(&mut self, index: usize) {
        self.rolled[index] = self.basic_lands.random(index, &mut self.chance);
    }

    /// What a basic land asked for by its name alone is in the open deck,
    /// always the same: Quick add's and a pasted list's.
    fn picked_lands(&self) -> [Slot; 5] {
        let picks = |open: &Open| self.basic_lands.picks(&open.deck, &self.pool.cards);
        self.open.as_ref().map_or_else(|| std::array::from_fn(Slot::Basic), picks)
    }

    /// The set a card of the pool is drawn with.
    pub(crate) fn look(&self, code: &str) -> Look {
        self.looks.get(code).cloned().unwrap_or_else(|| self.basic_look())
    }

    /// What added basics are drawn with: the first pool set's look, else
    /// a plain one.
    pub(crate) fn basic_look(&self) -> Look {
        let first = self.pool.codes().iter().find_map(|code| self.looks.get(code).cloned());
        first.unwrap_or_else(|| self.plain_look())
    }

    /// No set's: what a card with only a name is drawn with, so that no
    /// set's code is on it.
    fn plain_look(&self) -> Look {
        Look { root: self.library.root().to_path_buf(), meta: Default::default() }
    }

    /// Opens a deck of the library here.
    pub(crate) fn open_deck(&mut self, stem: &str, cx: &mut Context<Self>) -> Result<()> {
        if !self.leave_deck(cx) {
            anyhow::bail!("{}", self.error.clone().unwrap_or_default());
        }
        let deck = self.library.deck(stem)?;
        let stamp = modified(&deck_path(self.library.root(), stem));
        let counts = Counts::of(&deck);
        self.open = Some(Open {
            stem: stem.to_owned(),
            saved: Some(deck.clone()),
            deck,
            counts,
            stamp,
            dirty: false,
            gone: None,
        });
        self.hover = None;
        self.pointed = Default::default();
        self.selecting = Default::default();
        self.eyes.reset();
        self.hand.clear();
        self.error = None;
        self.clear_notice();
        self.deck_scroll = ScrollHandle::new();
        self.collection = card::play::split_key(stem).and_then(|(folder, _)| self.library.collection(folder).ok());
        // Its cards: the collection's, and every set it names.
        if !self.pool_loaded || self.wanted_codes() != self.pool.codes() {
            self.load_pool(cx);
        }
        self.start_polling(cx);
        cx.notify();
        Ok(())
    }

    /// Saves what waits and closes the deck; whether it closed. A deck
    /// whose edits couldn't be saved stays open, its edits with it.
    fn leave_deck(&mut self, cx: &mut Context<Self>) -> bool {
        self.save_now(cx);
        if self.open.as_ref().is_some_and(|open| open.dirty) {
            cx.notify();
            return false;
        }
        self.open = None;
        self.eyes.collapse();
        self.hand.clear();
        true
    }

    /// Adds a copy of a card to a part of the open deck.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn add_card(&mut self, key: &str, part: Part, cx: &mut Context<Self>) -> Result<()> {
        let slot = Slot::Card(key.to_owned());
        self.edit(cx, |deck, cards| deck.drop_copy(None, (&slot, 0), part, None, cards))
    }

    /// Edits the open deck: `change` gets the deck and the pool's cards;
    /// the layout is then repaired and the lists follow it. A change
    /// that changes nothing isn't saved.
    pub(crate) fn edit(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut DeckFile, &BTreeMap<String, card::Card>) -> Result<()>,
    ) -> Result<()> {
        let cards = &self.pool.cards;
        let open = self.open.as_mut().context("Open a deck first.")?;
        let mut deck = open.deck.clone();
        change(&mut deck, cards)?;
        deck.repair_layout(cards);
        if deck != open.deck {
            self.steps.borrow_mut().did(open.deck.cards(), deck.cards());
            if deck.main != open.deck.main || deck.basics != open.deck.basics {
                self.hand.clear();
            }
            open.counts = Counts::of(&deck);
            open.deck = deck;
            open.dirty = true;
            self.selecting.clear();
            self.schedule_save(cx);
        }
        cx.notify();
        Ok(())
    }

    /// The file of a pool card in its set, for Edit Card.
    pub(crate) fn card_file(&self, key: &str) -> Result<PathBuf> {
        let (code, id) = card::decks::split_key(key).context("That card belongs to no set.")?;
        let set = self.sets.get(code).with_context(|| format!("No set has the code {code}."))?;
        card::card_ids::card_path(&set.path, id).with_context(|| format!("{key} is no longer in its set."))
    }

    pub(crate) fn edit_card(&mut self, key: &str, cx: &mut Context<Self>) -> Result<()> {
        let path = self.card_file(key)?;
        cx.emit(DeckEvent::EditCard(path));
        Ok(())
    }

    /// Play This Deck: saves it, then asks for a new game with it.
    /// The deck played is the one saved: after a conflict its edits are a
    /// deck of their own, and that one is played. When they can't be saved
    /// no game starts, and the error says so.
    pub(crate) fn play(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.open.as_ref().context("Open a deck first.")?;
        self.save_now(cx);
        let open = self.open.as_ref().context("Open a deck first.")?;
        if open.dirty {
            let why = self.save_error.clone().unwrap_or_default();
            anyhow::bail!(
                "No game was started: your edits couldn't be saved: {why}. They are still in this window: saving \
                 is tried again with your next edit and when you go back to the decks."
            );
        }
        let stem = open.stem.clone();
        // What saving just did of the edits: New Game says it too.
        let told = self.notice_unseen.then(|| {
            let shown = std::rc::Rc::new(std::cell::Cell::new(false));
            self.told = Some(shown.clone());
            Told { line: self.notice.clone().unwrap_or_default(), shown }
        });
        cx.emit(DeckEvent::Play(stem, told));
        Ok(())
    }

    /// The card the sidebar shows: the last one the pointer was on, while
    /// the deck or the sample hand has it.
    pub(crate) fn last_hovered(&self) -> Option<&Shown> {
        self.hover.as_ref().filter(|shown| {
            let slot = shown.slot();
            let held = |open: &Open| Part::ALL.iter().any(|&part| open.counts.stack(part, &slot) > 0);
            self.open.as_ref().is_some_and(held) || self.hand.contains(&slot)
        })
    }

    /// A card of the pool, or a deck's card or added basic, as drawn: with
    /// its own set's folder and settings (its art, template, language and
    /// keywords), whichever sets the deck's other cards are from. Every
    /// pool card, deck stack, sample-hand card and preview is drawn
    /// through this.
    pub(crate) fn slot_card(&self, slot: &Slot) -> Option<(std::borrow::Cow<'_, card::Card>, Look)> {
        match slot {
            Slot::Card(key) => {
                // One with only a name: an empty card, in the built-in frame.
                if let Some(card) = card::decks::name_card(key) {
                    return Some((std::borrow::Cow::Owned(card), self.plain_look()));
                }
                let code = card::decks::split_key(key).map_or("", |(code, _)| code);
                Some((std::borrow::Cow::Borrowed(self.pool.get(key)?), self.look(code)))
            }
            Slot::Basic(index) => Some(match self.pool_basic(*index) {
                Some(own) => (std::borrow::Cow::Borrowed(own.card), self.look(own.set)),
                None => (std::borrow::Cow::Owned(card::game::setup::basic(*index).1), self.basic_look()),
            }),
        }
    }

    /// The code of the set a card is from, to tell two cards of one name
    /// apart: only while the pool holds more than one set, and never for
    /// an added basic (it is no set's).
    pub(crate) fn set_tag<'a>(&self, slot: &'a Slot) -> Option<&'a str> {
        let Slot::Card(key) = slot else { return None };
        (self.looks.len() > 1).then(|| card::decks::split_key(key).map(|(code, _)| code)).flatten()
    }

    /// The pool's own basic land an added basic is drawn as, if a set of
    /// the pool has one of that name (the first by key).
    fn pool_basic(&self, index: usize) -> Option<card::play::PoolCard<'_>> {
        let name = card::decks::basic_name(index);
        self.pool.iter().find(|c| c.card.name == name && card::stats::is_basic_land(c.card))
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // They are letters there.
        if self.quick_part(window, cx).is_some() {
            return;
        }
        let keys = &event.keystroke;
        let m = keys.modifiers;
        match keys.key.as_str() {
            "escape" if deck_sections::expand::escape(self, window, cx) => {}
            "escape" if !self.selecting.is_empty() => self.selecting.clear(),
            "escape" if !self.hand.is_empty() => self.hand.clear(),
            "delete" | "backspace" if !m.modified() && !self.selecting.is_empty() => {
                if let Err(err) = self.remove_group(cx) {
                    self.error = Some(format!("{err:#}"));
                }
            }
            // None selected: the copy under the pointer goes.
            "delete" | "backspace" if !m.modified() && self.pointed.copy().is_some() => {
                if let Some((part, slot, nth)) = self.pointed.copy()
                    && let Err(err) = deck_sections::Sections::step(self, part, &slot, nth, false, cx)
                {
                    self.error = Some(format!("{err:#}"));
                }
            }
            "h" if !m.modified() && self.open.is_some() => {
                // The hand shows in the page.
                self.eyes.collapse();
                self.draw_seven()
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// A sample hand: seven copies at random from the main deck.
    pub(crate) fn draw_seven(&mut self) {
        let Some(open) = &self.open else { return };
        self.hand = card::odds::draw(&open.deck, card::odds::HAND);
    }
}

impl Render for DeckView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_pool(cx);
        // Shown again after a while away (another tab, another page of
        // Play Mode): look for changes now.
        let now = cx.background_executor().now();
        let away = self.drawn.is_none_or(|drawn| now.saturating_duration_since(drawn) > POLL);
        self.drawn = Some(now);
        if away && self.pool_loaded {
            self.poll_now(cx);
        }
        self.start_polling(cx);
        // Drawn, the notice has been seen.
        self.notice_unseen = false;
        self.told = None;
        let colors = theme::colors(cx);
        let body = if self.open.is_some() {
            self.builder(window, cx).into_any_element()
        } else {
            let why = self.error.clone().unwrap_or_else(|| "This deck isn't open.".into());
            div().p_4().text_color(colors.error).child(why).into_any_element()
        };
        let view = deck_sections::eye::holding(self, div().id("deck-view"), window, cx);
        view.key_context(deck_sections::DECK_CONTEXT)
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(|v, _: &Undo, _, cx| v.step_back(false, cx)))
            .on_action(cx.listener(|v, _: &Redo, _, cx| v.step_back(true, cx)))
            .on_action(cx.listener(|v, _: &SelectAll, _, cx| select::select_all(v, cx)))
            .on_action(cx.listener(|v, _: &Copy, _, cx| v.copy_group(false, cx)))
            .on_action(cx.listener(|v, _: &Cut, _, cx| v.copy_group(true, cx)))
            .on_action(cx.listener(|v, _: &Paste, _, cx| v.paste(cx)))
            .on_action(cx.listener(|v, _: &deck_sections::DuplicateCards, window, cx| {
                // Not while typing in Quick add.
                if v.quick_part(window, cx).is_none() && deck_sections::expand::free_to(window) {
                    select::duplicate(v, cx);
                }
            }))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(body)
            .children(select::count_line(self, cx).filter(|_| !(self.is_expanded() && cx.has_active_drag())))
    }
}

/// A small button that does `action`, its error shown in the view;
/// `active` marks the current choice.
pub(crate) fn button(
    cx: &Context<DeckView>,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    action: impl Fn(&mut DeckView, &mut Context<DeckView>) -> Result<()> + 'static,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let el = ui::small_button(id, label, cx).py_1().px_2();
    let el = if active {
        el.text_color(colors.text_accent).border_color(colors.border_focused).bg(colors.ghost_element_selected)
    } else {
        el
    };
    el.on_click(cx.listener(move |v, _, _, cx| {
        v.error = None;
        if let Err(err) = action(v, cx) {
            v.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }))
}

pub(crate) use crate::ui::{note, panel, row, stack};

pub(crate) fn heading(text: impl Into<SharedString>) -> Div {
    div().text_size(pt(15.)).font_weight(FontWeight::SEMIBOLD).child(text.into())
}
