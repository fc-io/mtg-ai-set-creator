//! The constructed deck builder, Play Mode's Decks page: the Play
//! library's decks (`card::play`), and one deck at a time built from the
//! cards of the sets used for constructed (the pool, `card::play::Pool`).
//! Two pages: the list of decks ([`list`]) and the builder: the pool
//! ([`pool`]), the deck area ([`area`]), the facts and the preview
//! ([`facts`]), each card's right-click menu ([`menu`]).
//!
//! Events, for the window around it ([`DeckEvent`]):
//!
//! - [`DeckEvent::Changed`]: a deck file of the library was written,
//!   made, renamed, duplicated, deleted or restored, so lists of decks
//!   elsewhere read them again. The view commits its own changes to the
//!   library's history once they settle (`card::history::commit_due`).
//! - [`DeckEvent::EditCard`]: Edit Card: the card's file in its set, to
//!   open in an editor of that set.
//! - [`DeckEvent::Play`]: Play This Deck: a new constructed game with the
//!   deck (its stem) in the first seat.
//!
//! Files save themselves: every edit writes the deck file 500 ms after
//! the last one (at once when leaving the builder, opening another deck
//! or when the view goes), through `Library::save_deck`. While the
//! builder shows, every few seconds and off the main thread, it looks
//! for changed cards or sets (`Pool::is_stale`, then the pool is read
//! again) and for a deck file changed by someone else, which is read
//! again unless edits wait to be saved: those are kept, and it says so.

use crate::{theme, ui, zoom::pt};
use anyhow::{Context as _, Result};
use card::decks::{Counts, DeckFile, Part, Slot};
use card::play::{DeckSummary, Library, Pool, Sets};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

mod area;
mod facts;
mod list;
mod menu;
mod mount;
mod pool;
#[cfg(feature = "screenshot")]
mod script;
#[cfg(test)]
mod tests;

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
    /// Play This Deck: a new constructed game with this deck (its stem).
    Play(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Decks,
    Builder,
}

/// A card the preview may show: one of the pool, or a stack of the deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Pool(String),
    Stack(Part, Slot),
}

impl Shown {
    pub(crate) fn slot(&self) -> Slot {
        match self {
            Shown::Pool(key) => Slot::Card(key.clone()),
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
}

/// One set's folder and settings, to draw its cards with.
#[derive(Clone, Default)]
pub(crate) struct Look {
    pub root: PathBuf,
    pub meta: card::SetMeta,
}

/// What the Decks page's name box is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    New,
    Rename(String),
}

/// The text boxes, made at the first frame (they need the window).
struct Inputs {
    name: Entity<InputState>,
    notes: Entity<TextareaState>,
    search: Entity<InputState>,
    naming: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub struct DeckView {
    library: Library,
    keys: FocusHandle,
    pub(crate) page: Page,
    pub(crate) sets: Sets,
    pub(crate) pool: Arc<Pool>,
    /// The pool has been read at least once.
    pool_loaded: bool,
    /// The pool sets' folders and settings, by code.
    looks: HashMap<String, Look>,
    pub(crate) decks: Vec<DeckSummary>,
    pub(crate) deleted: Vec<card::archive::Entry>,
    pub(crate) open: Option<Open>,
    pub(crate) filter: pool::PoolFilter,
    /// The pool's cards the filter lets through, by key, sorted.
    pub(crate) shown: Vec<String>,
    pool_scroll: UniformListScrollHandle,
    /// The pool grid's cards per row and card width, as last laid out.
    pool_columns: usize,
    pool_card: f32,
    /// Put this in the search box next frame.
    search_value: Option<String>,
    deck_scroll: ScrollHandle,
    /// The card the preview shows: the last one hovered.
    pub(crate) hover: Option<Shown>,
    /// The card under the pointer now, for a narrow window's preview.
    over: Option<Shown>,
    /// The sample hand: stacks of the main deck, a copy each.
    pub(crate) hand: Vec<Slot>,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) naming: Option<Naming>,
    inputs: Option<Inputs>,
    /// Put the open deck's name and notes in their boxes next frame.
    fill_inputs: bool,
    /// Put this in the name box next frame, and focus it.
    naming_text: Option<String>,
    focus_naming: bool,
    focus_search: bool,
    save_task: Option<Task<()>>,
    commit_task: Option<Task<()>>,
    commit_first: Option<Instant>,
    loading: Option<Task<()>>,
    polling: Option<Task<()>>,
    checking: bool,
    /// When the builder last drew: it polls only while it shows.
    drawn: Option<Instant>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DeckEvent> for DeckView {}

impl Focusable for DeckView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

/// When the file was last written, if it is there.
fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|meta| meta.modified()).ok()
}

impl DeckView {
    /// The deck builder of the Play library at `library`. It reads the
    /// pool (off the main thread) and the decks when it first shows
    /// ([`Self::ensure_pool`]).
    pub fn new(library: Library, cx: &mut Context<Self>) -> Self {
        let (sets, _) = library.sets();
        let subscriptions = vec![
            cx.on_release(|this, _| this.closing()),
            cx.on_app_quit(|this, _| {
                this.closing();
                async {}
            }),
        ];
        let mut view = Self {
            library,
            keys: cx.focus_handle(),
            page: Page::Decks,
            sets,
            pool: Arc::new(Pool::default()),
            pool_loaded: false,
            looks: HashMap::new(),
            decks: Vec::new(),
            deleted: Vec::new(),
            open: None,
            filter: Default::default(),
            shown: Vec::new(),
            pool_scroll: UniformListScrollHandle::new(),
            pool_columns: 1,
            pool_card: 120.,
            search_value: None,
            deck_scroll: ScrollHandle::new(),
            hover: None,
            over: None,
            hand: Vec::new(),
            error: None,
            notice: None,
            naming: None,
            inputs: None,
            fill_inputs: false,
            naming_text: None,
            focus_naming: false,
            focus_search: false,
            save_task: None,
            commit_task: None,
            commit_first: None,
            loading: None,
            polling: None,
            checking: false,
            drawn: None,
            _subscriptions: subscriptions,
        };
        view.deleted = view.library.deleted_decks();
        view
    }

    /// Reads the pool (and then the decks) unless it has been or is being
    /// read.
    pub(crate) fn ensure_pool(&mut self, cx: &mut Context<Self>) {
        if !self.pool_loaded && self.loading.is_none() {
            self.load_pool(cx);
        }
    }

    /// What Play Mode's Home asked for: a new deck (its name to type) or
    /// a deck to build.
    pub(crate) fn want(&mut self, new: bool, open: Option<&str>, cx: &mut Context<Self>) {
        if new {
            self.show_decks(cx);
            self.start_naming(Naming::New);
        } else if let Some(stem) = open
            && let Err(err) = self.open_deck(stem, cx)
        {
            self.show_decks(cx);
            self.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }

    /// Reads the decks and the deleted ones again, against the pool.
    pub(crate) fn refresh_decks(&mut self) {
        self.decks = self.library.decks(&self.sets, &self.pool);
        self.deleted = self.library.deleted_decks();
    }

    /// Reads the pool again, off the main thread; the decks are summed up
    /// against it once it is read.
    pub(crate) fn load_pool(&mut self, cx: &mut Context<Self>) {
        let sets = self.sets.clone();
        let task = cx.background_spawn(async move {
            let pool = Pool::load(&sets);
            let looks: HashMap<String, Look> = sets
                .pool_sets()
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, Look { root, meta })
                })
                .collect();
            (pool, looks)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, looks) = task.await;
            this.update(cx, |this, cx| {
                this.pool = Arc::new(pool);
                this.looks = looks;
                this.pool_loaded = true;
                this.loading = None;
                this.refresh_decks();
                this.refilter();
                cx.notify();
            })
            .ok();
        }));
    }

    /// The set a card of the pool is drawn with.
    pub(crate) fn look(&self, code: &str) -> Look {
        self.looks.get(code).cloned().unwrap_or_else(|| self.basic_look())
    }

    /// What added basics are drawn with: the first pool set's look, else
    /// a plain one.
    pub(crate) fn basic_look(&self) -> Look {
        let first = self.sets.pool_sets().into_iter().find_map(|(code, _)| self.looks.get(&code).cloned());
        first.unwrap_or_else(|| Look { root: self.library.root().to_path_buf(), meta: Default::default() })
    }

    /// Opens the builder on a deck of the library.
    pub(crate) fn open_deck(&mut self, stem: &str, cx: &mut Context<Self>) -> Result<()> {
        self.leave_deck(cx);
        self.ensure_pool(cx);
        let deck = self.library.deck(stem)?;
        let stamp = modified(&card::decks::path(self.library.root(), stem));
        let counts = Counts::of(&deck);
        self.open = Some(Open { stem: stem.to_owned(), saved: Some(deck.clone()), deck, counts, stamp, dirty: false });
        self.page = Page::Builder;
        self.hover = None;
        self.over = None;
        self.hand.clear();
        self.error = None;
        self.notice = None;
        self.naming = None;
        self.fill_inputs = true;
        self.deck_scroll = ScrollHandle::new();
        self.start_polling(cx);
        cx.notify();
        Ok(())
    }

    /// Saves what waits and closes the deck.
    fn leave_deck(&mut self, cx: &mut Context<Self>) {
        self.save_now(cx);
        self.open = None;
        self.hand.clear();
    }

    /// Back to the list of decks.
    pub(crate) fn show_decks(&mut self, cx: &mut Context<Self>) {
        self.leave_deck(cx);
        self.page = Page::Decks;
        self.hover = None;
        self.over = None;
        self.error = None;
        self.notice = None;
        self.refresh_decks();
        cx.notify();
    }

    /// A new deck called `name`, opened in the builder.
    pub(crate) fn new_deck(&mut self, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let stem = self.library.new_deck(name)?;
        self.naming = None;
        cx.emit(DeckEvent::Changed);
        self.open_deck(&stem, cx)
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
            if deck.main != open.deck.main || deck.basics != open.deck.basics {
                self.hand.clear();
            }
            open.counts = Counts::of(&deck);
            open.deck = deck;
            open.dirty = true;
            self.schedule_save(cx);
        }
        cx.notify();
        Ok(())
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
    }

    /// Writes the open deck if it has edits; whether it wrote.
    fn write_pending(&mut self) -> Result<bool> {
        self.save_task = None;
        let Some(open) = self.open.as_mut().filter(|open| open.dirty) else { return Ok(false) };
        self.library.save_deck(&open.stem, &open.deck)?;
        open.dirty = false;
        open.saved = Some(open.deck.clone());
        open.stamp = modified(&card::decks::path(self.library.root(), &open.stem));
        Ok(true)
    }

    /// Writes the open deck now if it has edits, and commits once the
    /// edits settle.
    pub(crate) fn save_now(&mut self, cx: &mut Context<Self>) {
        match self.write_pending() {
            Ok(true) => {
                self.schedule_commit(cx);
                if let Some(open) = &self.open {
                    let summary = DeckSummary::of(&open.stem, &open.deck, &self.sets, &self.pool);
                    match self.decks.iter_mut().find(|deck| deck.stem == open.stem) {
                        Some(deck) => *deck = summary,
                        None => self.decks.push(summary),
                    }
                }
                cx.emit(DeckEvent::Changed);
            }
            Ok(false) => {}
            Err(err) => self.error = Some(format!("{err:#}")),
        }
    }

    /// Commits the library's changes once edits settle, as the editor's
    /// history does ([`card::history::commit_due`]): a few seconds of
    /// quiet, at most a minute after the first.
    fn schedule_commit(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let first = *self.commit_first.get_or_insert(now);
        let wait = card::history::commit_due(first, now).saturating_duration_since(now);
        self.commit_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok(library) = this.update(cx, |this, _| {
                this.commit_first = None;
                this.library.clone()
            }) else {
                return;
            };
            let result = cx.background_spawn(async move { library.commit(None) }).await;
            this.update(cx, |this, cx| {
                this.commit_task = None;
                if let Err(err) = result {
                    this.error = Some(format!("Can't record the deck in the Play library's history: {err:#}"));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The view goes (its window closes, the app quits): write and commit
    /// what waits.
    fn closing(&mut self) {
        if let Err(err) = self.write_pending() {
            eprintln!("deck builder: {err:#}");
        }
        if self.commit_task.take().is_some() {
            self.commit_first = None;
            if let Err(err) = self.library.commit(None) {
                eprintln!("deck builder: {err:#}");
            }
        }
    }

    /// Polls while the builder shows ([`POLL`]).
    fn start_polling(&mut self, cx: &mut Context<Self>) {
        if self.polling.is_some() {
            return;
        }
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let showing = this.drawn.is_some_and(|drawn| now.saturating_duration_since(drawn) < POLL * 2);
                    if showing {
                        this.poll_now(cx);
                    }
                }) else {
                    break;
                };
            }
        }));
    }

    /// Looks, off the main thread, for changed sets or cards (the pool is
    /// read again) and for the open deck's file changed on disk.
    pub(crate) fn poll_now(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        let (library, pool) = (self.library.clone(), self.pool.clone());
        let file = self.open.as_ref().map(|open| (open.stem.clone(), open.stamp));
        let task = cx.background_spawn(async move {
            let (sets, _) = library.sets();
            let stale = pool.is_stale(&sets);
            let disk = file.and_then(|(stem, stamp)| {
                let now = modified(&card::decks::path(library.root(), &stem));
                (now != stamp).then(|| (stem.clone(), now, library.deck(&stem).ok()))
            });
            (sets, stale, disk)
        });
        cx.spawn(async move |this, cx| {
            let (sets, stale, disk) = task.await;
            this.update(cx, |this, cx| {
                this.checking = false;
                let sets_changed = sets != this.sets;
                this.sets = sets;
                if stale || (sets_changed && !this.pool_loaded) {
                    this.load_pool(cx);
                } else if sets_changed || this.page == Page::Decks {
                    this.refresh_decks();
                }
                if let Some((stem, stamp, deck)) = disk {
                    this.deck_on_disk(&stem, stamp, deck);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The open deck's file as it is on disk now (`None`: gone or not
    /// readable): taken in unless edits wait to be saved.
    fn deck_on_disk(&mut self, stem: &str, stamp: Option<SystemTime>, disk: Option<DeckFile>) {
        let Some(open) = self.open.as_mut().filter(|open| open.stem == stem) else { return };
        open.stamp = stamp;
        if disk == open.saved {
            return;
        }
        match disk {
            Some(deck) if !open.dirty => {
                open.counts = Counts::of(&deck);
                open.deck = deck.clone();
                open.saved = Some(deck);
                self.fill_inputs = true;
                self.hand.clear();
                self.notice = Some("This deck changed on disk and was read again.".into());
            }
            Some(deck) => {
                open.saved = Some(deck);
                self.notice = Some(
                    "This deck changed on disk while you edited it: your edits are kept and saved over it.".into(),
                );
            }
            None => {
                open.saved = None;
                open.dirty = true;
                self.notice = Some("This deck's file is gone or doesn't read: saving writes it again.".into());
            }
        }
        self.refresh_decks();
    }

    /// The file of a pool card in its set, for Edit Card.
    pub(crate) fn card_file(&self, key: &str) -> Result<PathBuf> {
        let (code, id) = key.split_once(':').context("That card belongs to no set.")?;
        let set = self.sets.get(code).with_context(|| format!("No set has the code {code}."))?;
        card::card_ids::card_path(&set.path, id).with_context(|| format!("{key} is no longer in its set."))
    }

    pub(crate) fn edit_card(&mut self, key: &str, cx: &mut Context<Self>) -> Result<()> {
        let path = self.card_file(key)?;
        cx.emit(DeckEvent::EditCard(path));
        Ok(())
    }

    /// Play This Deck: saves it, then asks for a new game with it.
    pub(crate) fn play(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let stem = self.open.as_ref().map(|open| open.stem.clone()).context("Open a deck first.")?;
        self.save_now(cx);
        cx.emit(DeckEvent::Play(stem));
        Ok(())
    }

    /// The pointer entered or left a card: the preview shows the last one
    /// entered until another is.
    pub(crate) fn hovered(&mut self, card: Shown, over: bool, cx: &mut Context<Self>) {
        let before = (self.hover.clone(), self.over.clone());
        if over {
            self.hover = Some(card.clone());
            self.over = Some(card);
        } else if self.over.as_ref() == Some(&card) {
            self.over = None;
        }
        if before != (self.hover.clone(), self.over.clone()) {
            cx.notify();
        }
    }

    /// A card of the pool, or a deck's card or added basic, as drawn.
    pub(crate) fn slot_card(&self, slot: &Slot) -> Option<(std::borrow::Cow<'_, card::Card>, Look)> {
        match slot {
            Slot::Card(key) => {
                let card = self.pool.get(key)?;
                let code = key.split_once(':').map_or("", |(code, _)| code);
                Some((std::borrow::Cow::Borrowed(card), self.look(code)))
            }
            Slot::Basic(index) => Some((std::borrow::Cow::Owned(self.basic_card(*index)), self.basic_look())),
        }
    }

    /// An added basic as a card: the pool's own basic of that name if it
    /// has one, else a plain one.
    pub(crate) fn basic_card(&self, index: usize) -> card::Card {
        let name = card::decks::basic_name(index);
        let own = self.pool.iter().find(|c| c.card.name == name && card::stats::is_basic_land(c.card));
        own.map(|c| c.card.clone()).unwrap_or_else(|| card::game::setup::basic(index).1)
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Deck name"));
        let notes =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("What this deck is trying to do").auto_grow(2, 6));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Name, type or rules text"));
        let naming = cx.new(|cx| InputState::new(window, cx).placeholder("Deck name"));
        let subscriptions = vec![
            cx.subscribe(&name, |this, input, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    let name = input.read(cx).value().trim().to_owned();
                    if !name.is_empty() {
                        this.edit(cx, |deck, _| {
                            deck.name = name;
                            Ok(())
                        })
                        .ok();
                    }
                }
            }),
            cx.subscribe(&notes, |this, input, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    let notes = input.read(cx).value().to_string();
                    this.edit(cx, |deck, _| {
                        deck.notes = notes;
                        Ok(())
                    })
                    .ok();
                }
            }),
            cx.subscribe(&search, |this, input, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    this.filter.text = input.read(cx).value().to_string();
                    this.refilter();
                    cx.notify();
                }
            }),
            cx.subscribe(&naming, |this, input, event: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let name = input.read(cx).value().to_string();
                    if let Err(err) = this.finish_naming(&name, cx) {
                        this.error = Some(format!("{err:#}"));
                    }
                    cx.notify();
                }
            }),
        ];
        self.inputs = Some(Inputs { name, notes, search, naming, _subscriptions: subscriptions });
    }

    /// Puts the open deck's name and notes in their boxes, and focuses
    /// what asked for it.
    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else { return };
        if std::mem::take(&mut self.fill_inputs)
            && let Some(open) = &self.open
        {
            let (name, notes) = (open.deck.name.clone(), open.deck.notes.clone());
            inputs.name.update(cx, |input, cx| input.set_value(name, window, cx));
            inputs.notes.update(cx, |input, cx| input.set_value(notes, window, cx));
        }
        if let Some(text) = self.search_value.take() {
            inputs.search.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if let Some(text) = self.naming_text.take() {
            inputs.naming.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if std::mem::take(&mut self.focus_naming) {
            let naming = inputs.naming.clone();
            cx.defer_in(window, move |_, window, cx| naming.update(cx, |input, cx| input.focus(window, cx)));
        }
        if std::mem::take(&mut self.focus_search) {
            let search = inputs.search.clone();
            cx.defer_in(window, move |_, window, cx| search.update(cx, |input, cx| input.focus(window, cx)));
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let m = keys.modifiers;
        let typing = self.inputs.as_ref().is_some_and(|inputs| {
            inputs.name.focus_handle(cx).is_focused(window)
                || inputs.notes.focus_handle(cx).is_focused(window)
                || inputs.search.focus_handle(cx).is_focused(window)
                || inputs.naming.focus_handle(cx).is_focused(window)
        });
        match keys.key.as_str() {
            "escape" if self.naming.is_some() => self.naming = None,
            "escape" if !self.hand.is_empty() => self.hand.clear(),
            "f" if m.secondary() && !m.shift && !m.alt && self.page == Page::Builder => self.focus_search = true,
            "h" if !typing && !m.modified() && self.page == Page::Builder => self.draw_seven(),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// A sample hand: seven copies at random from the main deck.
    pub(crate) fn draw_seven(&mut self) {
        let Some(open) = &self.open else { return };
        let mut copies: Vec<Slot> = Vec::new();
        for line in open.deck.lines(Part::Main).0 {
            copies.extend(std::iter::repeat_n(Slot::Card(line.key()), line.count as usize));
        }
        for (index, count) in open.deck.basics.counts().into_iter().enumerate() {
            copies.extend(std::iter::repeat_n(Slot::Basic(index), count as usize));
        }
        // A partial Fisher–Yates shuffle, new on every press.
        let rng = std::hash::RandomState::new();
        for i in 0..7.min(copies.len()) {
            let j = i + std::hash::BuildHasher::hash_one(&rng, i) as usize % (copies.len() - i);
            copies.swap(i, j);
        }
        copies.truncate(7);
        self.hand = copies;
    }
}

impl Render for DeckView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        self.sync_inputs(window, cx);
        self.ensure_pool(cx);
        // Shown again after a while away (another page of Play Mode, where
        // sets may have been picked): look for changes now.
        let now = cx.background_executor().now();
        let away = self.drawn.is_none_or(|drawn| now.saturating_duration_since(drawn) > POLL);
        self.drawn = Some(now);
        if away && self.pool_loaded {
            self.poll_now(cx);
        }
        self.start_polling(cx);
        let colors = theme::colors(cx);
        let body = match (self.page, self.open.is_some()) {
            (Page::Builder, true) => self.builder(window, cx).into_any_element(),
            _ => self.decks_page(cx).into_any_element(),
        };
        div()
            .id("deck-view")
            .key_context("DeckView")
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(body)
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

pub(crate) fn row() -> Div {
    div().flex().flex_row().flex_wrap().gap_2().items_center()
}

pub(crate) fn stack() -> Div {
    div().flex().flex_col().gap_2().min_w_0()
}

pub(crate) fn panel(cx: &App) -> Div {
    let c = theme::colors(cx);
    stack().rounded(pt(7.)).border_1().border_color(c.border).bg(c.panel_background).p_3()
}

pub(crate) fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(text.into())
}

pub(crate) fn heading(text: impl Into<SharedString>) -> Div {
    div().text_size(pt(15.)).font_weight(FontWeight::SEMIBOLD).child(text.into())
}
