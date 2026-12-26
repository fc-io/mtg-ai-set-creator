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
//! or when the view goes), through `Library::save_deck_checked`: never
//! over a file that isn't the deck as this view last read or wrote it.
//! When another window or app saved the deck meanwhile, or its file no
//! longer reads, the edits become a deck of their own, open from then on,
//! and the file is left as it is; a deck deleted elsewhere is written
//! again. Either way the builder says so (`write_pending`); edits that
//! can't be saved at all stay open here, and it says that. While the
//! builder shows, every few seconds and off the main thread, it looks
//! for changed cards or sets (`Pool::is_stale`, then the pool is read
//! again) and for a deck file changed by someone else, which is read
//! again, or, when edits wait, saved at once as above.

use crate::{theme, ui, zoom::pt};
use anyhow::{Context as _, Result};
use card::decks::{Counts, DeckFile, Part, Slot};
use card::play::{DeckSave, DeckSummary, Library, Pool, Sets};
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
    /// Play This Deck: a new constructed game with this deck (its stem),
    /// and what saving it did of the person's edits a moment ago (kept as
    /// a deck of their own), for New Game to say ([`Told`]).
    Play(String, Option<Told>),
    /// Show the Decks page: the builder has something to say there that
    /// can't wait (its window was asked to close with edits it can't
    /// save; edits were kept when Play Mode last closed).
    Show,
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
    /// A close was held once: the next closes, keeping the edits.
    close_refused: bool,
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

/// Every known set's code.
fn all_codes(sets: &Sets) -> Vec<String> {
    sets.list().iter().map(|set| set.code.clone()).collect()
}

/// The sets of every format, once each.
fn format_codes(library: &Library) -> Vec<String> {
    let mut codes: Vec<String> = library.formats().0.list.into_iter().flat_map(|format| format.sets).collect();
    codes.sort();
    codes.dedup();
    codes
}

/// The folder new decks go in: the first format's, made from every known
/// set when there is none.
fn first_format(library: &Library) -> Result<String> {
    if let Some(format) = library.formats().0.list.first() {
        return Ok(format.folder.clone());
    }
    let (sets, _) = library.sets();
    Ok(library.new_format(&all_codes(&sets), None)?.folder)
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
    let at = (1..)
        .map(|n| dir.join(format!("{}-{}-{n}.toml", stem.replace('/', "-"), card::archive::now())))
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
/// Mode has named yet, still there: once.
fn take_kept_outside(root: &Path) -> Vec<PathBuf> {
    let dir = outside_dir(root);
    let Ok(names) = std::fs::read_to_string(dir.join(OUTSIDE_NOTE)) else { return Vec::new() };
    std::fs::remove_file(dir.join(OUTSIDE_NOTE)).ok();
    names.lines().map(|name| dir.join(name.trim())).filter(|file| file.is_file()).collect()
}

/// A deck's name for messages: its name, else its stem.
fn shown_name(deck: &DeckFile, stem: &str) -> String {
    match deck.name.trim() {
        "" => stem.to_owned(),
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
            save_error: None,
            notice: None,
            notice_unseen: false,
            told: None,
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
            close_refused: false,
            _subscriptions: subscriptions,
        };
        // Edits kept when Play Mode last closed: said once, here.
        let unsaved = view.library.take_unsaved_decks();
        if !unsaved.is_empty() {
            let names: Vec<String> =
                unsaved.iter().filter_map(|e| e.card.as_ref()).map(|n| format!("\"{n}\"")).collect();
            view.say_until_seen(format!(
                "Edits that couldn't be saved when Play Mode last closed are in Recently Deleted as {}: Restore \
                 brings them back as a deck of their own.",
                names.join(", ")
            ));
        }
        // And those not even the library could keep, outside it.
        let outside = take_kept_outside(view.library.root());
        if !outside.is_empty() {
            // slash-ok: real files, to open
            let files: Vec<String> = outside.iter().map(|file| format!("\"{}\"", file.display())).collect();
            view.say_until_seen(format!(
                "Edits that couldn't be saved when Play Mode last closed couldn't be kept in the Play library either \
                 (it couldn't be written): they are in {}. Copy the file into the Play library's decks folder to \
                 make it a deck again; the system may clear that folder after a few days.",
                files.join(", ")
            ));
        }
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
        self.decks = self.library.all_decks(&self.sets).into_iter().map(|(_, deck)| deck).collect();
        self.deleted = self.library.deleted_decks();
    }

    /// The sets the pool holds: every format's.
    pub(crate) fn pool_sets(&self) -> Vec<(String, PathBuf)> {
        self.sets.roots_of(self.pool.codes())
    }

    /// Reads the pool again, off the main thread; the decks are summed up
    /// against it once it is read.
    pub(crate) fn load_pool(&mut self, cx: &mut Context<Self>) {
        let sets = self.sets.clone();
        let codes = format_codes(&self.library);
        let task = cx.background_spawn(async move {
            let pool = Pool::load(&sets, &codes);
            let looks: HashMap<String, Look> = sets
                .roots_of(&codes)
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
        let first = self.pool_sets().into_iter().find_map(|(code, _)| self.looks.get(&code).cloned());
        first.unwrap_or_else(|| Look { root: self.library.root().to_path_buf(), meta: Default::default() })
    }

    /// Opens the builder on a deck of the library.
    pub(crate) fn open_deck(&mut self, stem: &str, cx: &mut Context<Self>) -> Result<()> {
        if !self.leave_deck(cx) {
            anyhow::bail!("{}", self.error.clone().unwrap_or_default());
        }
        self.ensure_pool(cx);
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
        self.page = Page::Builder;
        self.hover = None;
        self.over = None;
        self.hand.clear();
        self.error = None;
        self.clear_notice();
        self.naming = None;
        self.fill_inputs = true;
        self.deck_scroll = ScrollHandle::new();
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
        self.hand.clear();
        true
    }

    /// Back to the list of decks, saying there what saving the deck did
    /// (its edits kept as a deck of their own, say); unless its edits
    /// can't be saved, and the builder stays.
    pub(crate) fn show_decks(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.clear_notice();
        if !self.leave_deck(cx) {
            return;
        }
        self.page = Page::Decks;
        self.hover = None;
        self.over = None;
        self.refresh_decks();
        cx.notify();
    }

    /// A new deck called `name`, opened in the builder.
    pub(crate) fn new_deck(&mut self, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let stem = self.library.new_deck(&first_format(&self.library)?, name)?;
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

    /// Writes the open deck if it has edits; whether it wrote. Never over
    /// a file that isn't the deck as this view last read or wrote it, so
    /// that neither this view's edits nor another window's or app's save
    /// is lost unsaid: when the other one saved the deck meanwhile, or the
    /// file doesn't read any more, it is left as it is and the edits are
    /// written as a new deck, open here from then on; when the deck was
    /// deleted, it is written again. No merge: two decks are kept, and
    /// the person picks.
    fn write_pending(&mut self) -> Result<bool> {
        self.save_task = None;
        let Some(open) = self.open.as_mut().filter(|open| open.dirty) else { return Ok(false) };
        let file = deck_path(self.library.root(), &open.stem);
        let name = shown_name(&open.deck, &open.stem);
        match self.library.save_deck_checked(&open.stem, &open.deck, open.saved.as_ref())? {
            DeckSave::Saved => {}
            DeckSave::Gone(_) if !file.exists() => {
                self.library.save_deck(&open.stem, &open.deck)?;
                self.say_until_seen(format!("{name} was deleted elsewhere while you edited it: it is saved again."));
            }
            DeckSave::Changed(_) => {
                let why = || format!("{name} was saved elsewhere meanwhile, and a deck of their own couldn't be made");
                let copy = self.keep_apart(&name).with_context(why)?;
                self.say_until_seen(format!(
                    "Another window or app saved {name} while you edited it. It is left as saved there, \
                     and your edits are now the deck \"{copy}\"."
                ));
            }
            // Its error shows on the Decks page.
            DeckSave::Gone(_) => {
                let why = || format!("{name}'s file no longer reads, and a deck of their own couldn't be made");
                let copy = self.keep_apart(&name).with_context(why)?;
                self.say_until_seen(format!(
                    "{name}'s file no longer reads, so it is left as it is, \
                     and your edits are now the deck \"{copy}\"."
                ));
            }
        }
        let open = self.open.as_mut().context("Open a deck first.")?;
        open.dirty = false;
        open.gone = None;
        // What the file holds now, as it reads back: the next save checks
        // the file against this, so its own write is never another's.
        open.saved = Some(open.deck.as_written());
        open.stamp = modified(&deck_path(self.library.root(), &open.stem));
        Ok(true)
    }

    /// The open deck's edits, which can't go to their file, as a new deck
    /// ([`version_name`]: "Burn (your version)", or numbered), committed
    /// and open here in place of the old one; its name. Made whole or not
    /// at all: when it can't be written, nothing changes here.
    fn keep_apart(&mut self, name: &str) -> Result<String> {
        let names: Vec<String> = self
            .library
            .all_deck_keys()
            .into_iter()
            .filter_map(|(_, key)| self.library.deck(&key).ok().map(|deck| shown_name(&deck, &key).to_lowercase()))
            .collect();
        let copy = version_name(name, |candidate| names.contains(&candidate.to_lowercase()));
        let open = self.open.as_ref().context("Open a deck first.")?;
        let folder = card::play::split_key(&open.stem).map(|(folder, _)| folder.to_owned());
        let folder = match folder {
            Some(folder) => folder,
            None => first_format(&self.library)?,
        };
        let (stem, written) = self.library.new_deck_from(&folder, &copy, &open.deck)?;
        let open = self.open.as_mut().context("Open a deck first.")?;
        // Named as the file names it (cleaned as a deck's name is).
        open.deck.name = written.name.clone();
        open.stem = stem;
        self.fill_inputs = true;
        self.refresh_decks();
        Ok(written.name)
    }

    /// Shows `text` as the notice, after one no page has shown yet.
    pub(crate) fn say(&mut self, text: String) {
        self.settle_told();
        self.notice = Some(match self.notice.take().filter(|_| self.notice_unseen) {
            Some(unseen) => format!("{unseen} {text}"),
            None => text,
        });
    }

    /// [`Self::say`] what became of the person's edits: it stays, through
    /// whatever clears notices, until a page has shown it. Saving may run
    /// while another page of Play Mode shows, or as the builder goes to
    /// another deck.
    fn say_until_seen(&mut self, text: String) {
        self.say(text);
        self.notice_unseen = true;
    }

    /// No notice, but for one no page has shown yet.
    pub(crate) fn clear_notice(&mut self) {
        self.settle_told();
        if !self.notice_unseen {
            self.notice = None;
        }
    }

    /// An unseen notice another page has drawn since ([`Told`]) is seen.
    fn settle_told(&mut self) {
        if self.told.take_if(|shown| shown.get()).is_some() {
            self.notice_unseen = false;
        }
    }

    /// Writes the open deck now if it has edits, and commits once the
    /// edits settle.
    pub(crate) fn save_now(&mut self, cx: &mut Context<Self>) {
        match self.write_pending() {
            Ok(true) => {
                if self.save_error.take().is_some() {
                    self.error = None;
                }
                self.close_refused = false;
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
            // Said once: a later try that fails too (the poll's, say) leaves
            // what is shown, which may say more (no game was started).
            Err(err) => {
                let first = self.save_error.is_none() || self.error.is_none();
                self.save_error = Some(format!("{err:#}"));
                if first {
                    // What saving did before is not what it does now.
                    self.clear_notice();
                    self.error = Some(format!(
                        "Your edits couldn't be saved: {err:#}. They are still in this window: saving is tried \
                         again with your next edit and when you go back to the decks."
                    ));
                }
            }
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

    /// Whether the window may close now: when nothing is left unsaved,
    /// after saving what waits. Edits that can't be saved hold the close
    /// once, saying why and what closing again does, on the Decks page
    /// ([`DeckEvent::Show`]); the next close (or Close Anyway) keeps them
    /// in Recently Deleted ([`Self::keep_unsaved`]) and closes.
    pub(crate) fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.save_now(cx);
        let Some(open) = self.open.as_ref().filter(|open| open.dirty) else { return true };
        if self.close_refused {
            self.keep_unsaved();
            return true;
        }
        self.close_refused = true;
        let kept = DeckFile::unsaved_name(&shown_name(&open.deck, &open.stem));
        let why = self.save_error.clone().unwrap_or_default();
        self.error = Some(format!(
            "Your edits couldn't be saved: {why}. The window stays open with them. Close the window again, or Close Anyway, to close it: they \
             are then kept in Recently Deleted as \"{kept}\", to restore."
        ));
        cx.emit(DeckEvent::Show);
        cx.notify();
        false
    }

    /// Close Anyway: keeps the edits that can't be saved in Recently
    /// Deleted and closes the window.
    pub(crate) fn close_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(cx);
        self.keep_unsaved();
        window.remove_window();
    }

    /// The open deck's edits that couldn't be saved, as the window or the
    /// app goes: kept in the Play library's archive, to restore, and said
    /// when Play Mode next opens (`Library::keep_unsaved_deck`). If even
    /// that can't be written, in a folder of the system's temporary folder
    /// ([`keep_outside`]), also said when Play Mode next opens.
    fn keep_unsaved(&mut self) {
        let Some(open) = self.open.as_mut().filter(|open| open.dirty) else { return };
        match self.library.keep_unsaved_deck(&open.stem, &open.deck) {
            Ok(name) => {
                eprintln!("deck builder: edits that couldn't be saved are in Recently Deleted as \"{name}\"");
                open.dirty = false;
            }
            Err(err) => match keep_outside(self.library.root(), &open.stem, &open.deck) {
                Ok(at) => {
                    // slash-ok: a real file, said on stderr
                    eprintln!("deck builder: edits that couldn't be saved ({err:#}) are in {}", at.display());
                    open.dirty = false;
                }
                Err(also) => eprintln!(
                    "deck builder: edits that couldn't be saved ({err:#}; {also:#}):\n{}",
                    open.deck.to_toml()
                ),
            },
        }
    }

    /// The view goes (its window closes, the app quits): write and commit
    /// what waits. Edits that can't be written now are kept to restore
    /// ([`Self::keep_unsaved`]): a quit can't be held, and a window that
    /// closes past the builder (⌘W on another page) isn't asked.
    fn closing(&mut self) {
        if let Err(err) = self.write_pending() {
            eprintln!("deck builder: {err:#}");
            self.keep_unsaved();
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
            let stale = pool.is_stale(&sets) || pool.codes() != format_codes(&library);
            let disk = file.and_then(|(stem, stamp)| {
                let now = modified(&deck_path(library.root(), &stem));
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
                    this.deck_on_disk(&stem, stamp, deck, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The open deck's file as it is on disk now (`None`: gone or not
    /// readable): taken in, or, when edits wait, they are saved at once,
    /// which keeps both (`write_pending`). A file deleted or broken
    /// elsewhere is left so, and nothing is written, until an edit here.
    fn deck_on_disk(&mut self, stem: &str, stamp: Option<SystemTime>, disk: Option<DeckFile>, cx: &mut Context<Self>) {
        let file = deck_path(self.library.root(), stem);
        let Some(open) = self.open.as_mut().filter(|open| open.stem == stem) else { return };
        open.stamp = stamp;
        let name = shown_name(&open.deck, stem);
        if same_file(&disk, &open.saved) {
            if open.gone.take().is_some() {
                self.say(format!("{name} is back on disk, as you have it here."));
                self.refresh_decks();
            }
            return;
        }
        if open.dirty {
            self.save_now(cx);
            return;
        }
        match disk {
            Some(deck) => {
                open.counts = Counts::of(&deck);
                open.deck = deck.clone();
                open.saved = Some(deck);
                open.gone = None;
                self.fill_inputs = true;
                self.hand.clear();
                self.say("This deck changed on disk and was read again.".into());
            }
            None if !file.exists() => {
                open.gone = Some(Gone::Deleted);
                self.say(format!(
                    "{name} was deleted in another window or app. It stays deleted: Restore brings it back, \
                     and an edit here saves it again."
                ));
            }
            None => {
                open.gone = Some(Gone::Unreadable);
                self.say(format!(
                    "{name}'s file no longer reads (being edited by hand?), so this window leaves it alone \
                     until it does; an edit here is saved as a deck of its own."
                ));
            }
        }
        self.refresh_decks();
    }

    /// Restore, for the open deck deleted elsewhere: puts back its latest
    /// deleted file, as Recently Deleted on the Decks page does, and opens
    /// it in its place.
    pub(crate) fn restore_open(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let open = self.open.as_ref().context("Open a deck first.")?;
        if open.dirty {
            // An edit here saves it again anyway.
            self.save_now(cx);
            return Ok(());
        }
        let file = card::play::deck_rel(&open.stem);
        let entry = self.library.deleted_decks().into_iter().find(|entry| entry.original == file);
        let entry = entry.context("This deck isn't among the deleted ones any more.")?;
        let stem = self.library.restore_deck(&entry.id)?;
        cx.emit(DeckEvent::Changed);
        self.open_deck(&stem, cx)?;
        let name = self.open.as_ref().map(|open| shown_name(&open.deck, &open.stem)).unwrap_or(stem);
        self.say(format!("Restored {name}."));
        Ok(())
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

    /// A card of the pool, or a deck's card or added basic, as drawn: with
    /// its own set's folder and settings (its art, template, language and
    /// keywords), whichever sets the deck's other cards are from. Every
    /// pool card, deck stack, sample-hand card and preview is drawn
    /// through this.
    pub(crate) fn slot_card(&self, slot: &Slot) -> Option<(std::borrow::Cow<'_, card::Card>, Look)> {
        match slot {
            Slot::Card(key) => {
                let code = key.split_once(':').map_or("", |(code, _)| code);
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
        (self.looks.len() > 1).then(|| key.split_once(':').map(|(code, _)| code)).flatten()
    }

    /// The pool's own basic land an added basic is drawn as, if a set of
    /// the pool has one of that name (the first by key).
    fn pool_basic(&self, index: usize) -> Option<card::play::PoolCard<'_>> {
        let name = card::decks::basic_name(index);
        self.pool.iter().find(|c| c.card.name == name && card::stats::is_basic_land(c.card))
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
        // Both pages show the notice: drawn, it has been seen.
        self.notice_unseen = false;
        self.told = None;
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
            // ⌘W in the builder: as the window's close button.
            .on_action(cx.listener(|v, _: &crate::workspace::CloseActiveTab, _, cx| {
                if v.may_close(cx) {
                    cx.propagate();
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
