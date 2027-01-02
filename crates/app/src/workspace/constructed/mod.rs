//! Play Mode's Constructed view: the editor's own workspace on the Play
//! library (`card::play`) instead of a set. Everything around the content
//! is the editor's, by the same code: the title bar, the sidebar with its
//! search and tree, the tabs, panes and splits, the row of views under a
//! tab (Preview, TOML, History), the sidebar right of a preview, the agent
//! panel, the status bar, the zoom, the keys, the session and Go to File.
//! What only a set has is left out ([`crate::commands::Place`] for the
//! commands), and this folder adds what only Constructed has:
//!
//! - its tree: each deck collection a folder with its Cards and Collection overviews, its
//!   `collection.toml`, its `format.toml` and its decks ([`tree`]);
//! - its tabs: a deck, a `collection.toml` and a `format.toml` are file tabs ([`CardTab`]) with
//!   a Preview of their own ([`PlayTab`]), a collection's card overview is
//!   [`FormatCards`], and the table of its decks [`DecksOverview`];
//! - what its menus and right-click menus do ([`actions`]);
//! - what the agent is told of it ([`agent`]).
//!
//! The library's files are written by `card::play::Library` and by the
//! deck previews ([`DeckView`]), each step in the library's history.
//! Play Mode's window (`workspace/drafts.rs`) shows this workspace, watches
//! the library and commits what settles.

mod actions;
mod agent;
#[cfg(test)]
mod agent_move_tests;
#[cfg(test)]
mod agent_place_tests;
#[cfg(test)]
mod agent_read_tests;
#[cfg(test)]
mod agent_redo_tests;
mod agent_run;
#[cfg(test)]
mod agent_sort_tests;
#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod card_select_tests;
#[cfg(test)]
mod card_steps_tests;
#[cfg(test)]
mod cards_overview_tests;
#[cfg(test)]
mod compare_tests;
#[cfg(test)]
mod deck_names_tests;
mod dialog;
mod expand;
#[cfg(test)]
mod expand_tests;
#[cfg(test)]
mod folder_tests;
mod folders;
#[cfg(test)]
mod games_tests;
#[cfg(all(test, unix))]
mod git_tests;
mod import;
#[cfg(test)]
mod import_perf_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod magic_tests;
#[cfg(test)]
mod overview_tests;
#[cfg(test)]
mod pool_memory_tests;
pub(super) mod play_menu;
mod reads;
#[cfg(test)]
mod reads_tests;
#[cfg(test)]
mod reviews_tests;
#[cfg(feature = "screenshot")]
mod script;
#[cfg(test)]
mod set_filter_tests;
#[cfg(test)]
mod shared_pool_tests;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
pub(super) mod tests;
mod transfer;
#[cfg(test)]
mod transfer_tests;
mod tree;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::play::{Collection, DeckSummary, Library, SetChoice, Sets, deck_key, split_key};
use gpui_kit::*;

use super::*;
use crate::card_tab::PlayTab;
use crate::compare_view::{CompareView, Kind};
use crate::constructed_view::{
    CollectionCards, CollectionPage, DecksOverview, FormatCards, FormatPage, FormatPageEvent, OpenDeck, OverviewEvent,
    RenameTo, ShowOverview,
};
use crate::deck_view::{DeckEvent, DeckSteps, DeckView, Told};
use crate::filters::{FilterState, FiltersView};

pub(super) use actions::bind_constructed_keys;
pub use actions::*;
pub(crate) use agent_run::{Became, Unmade};
pub(super) use transfer::copy_held;
pub(super) use tree::library_entries;

/// What Constructed asks of Play Mode's window.
pub(crate) enum ConstructedEvent {
    /// A card file to open in an editor of its set.
    Open(PathBuf),
    /// Play This Deck: a new constructed game with this deck (its key) in
    /// seat 1, and what saving it did of the edits a moment ago.
    Play(String, Option<Told>),
    /// The library's files changed: other pages read them again.
    Library,
    /// Show Constructed: a tab of it has something to say.
    Show,
    /// Another page of Play Mode, from the title bar or the menus.
    Go(PlayPage),
    Editor(crate::draft_view::EditorTask),
}

/// Play Mode's pages Constructed leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayPage {
    Limited,
    /// The constructed games.
    Games,
}

impl EventEmitter<ConstructedEvent> for Workspace {}

/// What a workspace on the Play library keeps beside the editor's state.
pub(super) struct Constructed {
    pub(super) library: Library,
    pub(super) sets: Sets,
    pub(super) collections: Vec<Collection>,
    /// Each collection's decks, by folder, summed up against its cards.
    pub(super) decks: HashMap<String, Vec<DeckSummary>>,
    /// One preview per open deck, by key, shared by its tabs, which keep
    /// it: closing the last one lets it go (saving what waits).
    pub(super) views: HashMap<String, WeakEntity<DeckView>>,
    /// Each deck's undo and redo, by key, whether it is open or not.
    pub(super) steps: HashMap<String, DeckSteps>,
    /// Each collection's card filter, shared by its overviews and Filters
    /// tabs.
    filters: HashMap<String, Entity<FilterState>>,
    /// One shared pool until the collection's last card or chart tab closes.
    pools: HashMap<String, WeakEntity<CollectionCards>>,
    /// The sets each collection's filter offers, by its folder.
    set_choices: HashMap<String, Vec<SetChoice>>,
    /// Where each collection stands with GitHub, by its folder.
    pub(super) syncs: super::sync_roots::CollectionSyncs,
    /// Paste Deck List…'s or Import Deck…'s dialog.
    import: Option<Entity<crate::deck_import::DeckImport>>,
    /// The deck imported last, for Undo Import.
    imported: Option<import::Imported>,
    /// The last move or copy of decks, for its Undo.
    transferred: Option<transfer::LastTransfer>,
    /// The question before a shared collection loses decks.
    leaving: Option<transfer::Leaving>,
    /// The answers that wait for that question's, the first one asking.
    agent_runs: std::collections::VecDeque<agent_run::AgentRun>,
    /// What the agent's last changes did beside what they wrote.
    agent_told: Option<Became>,
    /// The tree row a card dragged from an overview is over.
    card_over: Option<PathBuf>,
    /// Reading the library again in the background.
    reads: reads::Reads,
}

/// What the sidebar lists: the sets, the collections and their decks; and
/// the sets each collection's card filter offers.
type LibraryRead = (Sets, Vec<Collection>, HashMap<String, Vec<DeckSummary>>, HashMap<String, Vec<SetChoice>>);

fn read_library(library: &Library) -> LibraryRead {
    let (sets, _) = library.sets();
    library.recognize_sets(&sets);
    let mut decks: HashMap<String, Vec<DeckSummary>> = HashMap::new();
    for (collection, deck) in library.all_decks(&sets) {
        decks.entry(collection.folder).or_default().push(deck);
    }
    let collections = library.collections().0.list;
    let choices = collections.iter().map(|c| (c.folder.clone(), c.format.set_choices(&sets))).collect();
    (sets, collections, decks, choices)
}

impl Workspace {
    /// A workspace on the Play library `library`: Constructed.
    pub(crate) fn constructed(
        library: Library,
        backend: Arc<dyn AgentBackend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = card::platform::canonical_or_same(library.root());
        let library = Library::open(&root).unwrap_or(library);
        let (sets, collections, decks, set_choices) = read_library(&library);
        let games = super::games::GamePlace::library(library.clone());
        let constructed = Constructed {
            library,
            sets,
            collections,
            decks,
            views: HashMap::new(),
            steps: HashMap::new(),
            filters: HashMap::new(),
            pools: HashMap::new(),
            set_choices,
            syncs: Default::default(),
            import: None,
            imported: None,
            transferred: None,
            leaving: None,
            agent_runs: Default::default(),
            agent_told: None,
            card_over: None,
            reads: Default::default(),
        };
        let mut workspace =
            Self::build(root, backend, WorkspaceKind::Constructed, Some(Box::new(constructed)), window, cx);
        workspace.game_tabs.places.push(games);
        workspace.open_library(window, cx);
        workspace
    }

    /// The Play library, in Constructed.
    pub(super) fn library(&self) -> Option<&Library> {
        self.constructed.as_ref().map(|c| &c.library)
    }

    /// As [`Self::open_claimed`], for the library: its tree, history,
    /// chats and last session, and none of a set's migrations.
    fn open_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        self.lock.opened_library();
        let sets = self.constructed.iter().flat_map(|c| c.sets.list().iter().map(|set| set.path.clone())).collect();
        self.mend_magic_art(sets, cx);
        self.expanded = match session::saved_expanded(&root) {
            Some(folders) => folders,
            // Every collection open, as the editor opens `card/`.
            None => self.collections().iter().flat_map(|f| self.collection_folders(&f.folder)).collect(),
        };
        self.refresh_entries_from(cx);
        // The library's own (sets.toml, games); each collection's is
        // [`Self::histories`]'.
        match card::history::History::open(&root) {
            Ok(history) => self.history = Some(Arc::new(std::sync::Mutex::new(history))),
            Err(err) => self.history_error = Some(format!("{err:#}")),
        }
        self.github_project_opened(cx);
        self.agent.update(cx, |agent, cx| {
            agent.open_play_chats(root.clone(), crate::agent::play::GREETING, cx);
        });
        self.reload_archive_view(cx);
        self.restore_session(window, cx);
        // With no tab to take them, the keys go to the workspace.
        if self.all_items().next().is_none() {
            self.focus_handle.focus(window, cx);
        }
        let notices = self.library().map(crate::deck_view::startup_notices).unwrap_or_default();
        self.notice = (!notices.is_empty()).then(|| notices.join(" ").into());
        cx.notify();
    }

    /// What Constructed has to say as Play Mode opens: of edits it couldn't
    /// save when it last closed, and kept.
    pub(crate) fn kept_edits(&self) -> Option<SharedString> {
        self.notice.clone()
    }

    // ---- What the library holds ----

    pub(super) fn collections(&self) -> &[Collection] {
        self.constructed.as_ref().map(|c| c.collections.as_slice()).unwrap_or_default()
    }

    pub(super) fn collection(&self, folder: &str) -> Option<&Collection> {
        self.collections().iter().find(|collection| collection.folder == folder)
    }

    pub(super) fn decks_of(&self, folder: &str) -> &[DeckSummary] {
        self.constructed.as_ref().and_then(|c| c.decks.get(folder)).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn deck_summary(&self, key: &str) -> Option<&DeckSummary> {
        split_key(key).and_then(|(folder, _)| self.decks_of(folder).iter().find(|deck| deck.stem == key))
    }

    pub(super) fn deck_name(&self, key: &str) -> String {
        self.deck_summary(key).map_or_else(|| card::decks::base_of(key).to_owned(), |deck| deck.name.clone())
    }

    /// The status bar's count, as the editor's "281 cards".
    pub(super) fn library_counts(&self) -> String {
        let decks: usize = self.constructed.iter().flat_map(|c| c.decks.values()).map(Vec::len).sum();
        format!(
            "{} · {}",
            crate::ui::count(self.collections().len(), "collection", "collections"),
            crate::ui::count(decks, "deck", "decks")
        )
    }

    /// The decks, to make or change one: the first collection's, or a new
    /// collection.
    pub(super) fn open_some_decks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.collections().first().map(|c| c.folder.clone()) {
            Some(folder) => self.open_decks_overview(&folder, window, cx),
            None => self.ask_new_collection(window, cx),
        }
    }

    // ---- Paths and keys ----

    /// The key of the deck whose file is `path`.
    pub(super) fn deck_key_of(&self, path: &Path) -> Option<String> {
        let rel = card::paths::try_rel(self.library()?.root(), path)?;
        card::play::key_of_rel(&rel).filter(|key| split_key(key).is_some())
    }

    pub(super) fn deck_file(&self, key: &str) -> Option<PathBuf> {
        Some(crate::deck_view::deck_path(self.library()?.root(), key))
    }

    /// The folder of the collection `path` is in (or is).
    pub(super) fn collection_of(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(self.library()?.collections_dir()).ok()?;
        rel.components().next().map(|part| part.as_os_str().to_string_lossy().into_owned())
    }

    fn collection_path(&self, folder: &str) -> PathBuf {
        self.library().map(|library| library.collection_dir(folder)).unwrap_or_default()
    }

    /// A collection's folders in the tree: its own and its `decks/`.
    pub(super) fn collection_folders(&self, folder: &str) -> [PathBuf; 2] {
        let dir = self.collection_path(folder);
        [dir.join(card::decks::DIR), dir]
    }

    /// The collection of the active tab, else the only one there is: what the
    /// Collection menu acts on.
    pub(super) fn active_collection(&self, cx: &App) -> Option<String> {
        let of_tab = self.active_item().and_then(|item| self.collection_of(item.path(cx)));
        of_tab.filter(|folder| self.collection(folder).is_some()).or_else(|| match self.collections() {
            [only] => Some(only.folder.clone()),
            _ => None,
        })
    }

    /// The deck in the active tab.
    pub(super) fn active_deck(&self, cx: &App) -> Option<Entity<DeckView>> {
        self.active_card_tab().and_then(|tab| tab.read(cx).deck().cloned())
    }

    // ---- Opening tabs ----

    /// Opens a collection's card overview.
    pub(crate) fn open_format_cards(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(self.collection_path(folder).join(crate::cards_view::TAB_FILE), window, cx);
    }

    /// Opens one of this collection's comparison tabs. Accept the active
    /// collection's folder name or its absolute directory, never a set path.
    pub(super) fn open_collection_compare(
        &mut self,
        folder: &Path,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(collection) = self
            .collections()
            .iter()
            .find(|c| Path::new(&c.folder) == folder || self.collection_path(&c.folder) == folder)
        else {
            return;
        };
        self.open_path(self.collection_path(&collection.folder).join(kind.tab_file()), window, cx);
    }

    /// Opens a collection's Collection overview.
    pub(crate) fn open_decks_overview(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(self.collection_path(folder).join(crate::constructed_view::DECKS_TAB_FILE), window, cx);
    }

    /// Opens a collection's `collection.toml`.
    #[cfg(feature = "screenshot")]
    pub(crate) fn open_collection_file(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(self.collection_path(folder).join(card::play::COLLECTION_FILE), window, cx);
    }

    /// Opens a collection's `format.toml`.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn open_format_file(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(self.collection_path(folder).join(card::play::FORMAT_FILE), window, cx);
    }

    /// Opens a deck.
    pub(crate) fn open_deck(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.deck_file(key) {
            self.open_path(path, window, cx);
        }
    }

    /// The preview of the deck `key`, shared by its tabs.
    fn deck_view(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<DeckView>> {
        let constructed = self.constructed.as_mut()?;
        if let Some(view) = constructed.views.get(key).and_then(WeakEntity::upgrade) {
            return Some(view);
        }
        let library = constructed.library.clone();
        let steps = constructed.steps.entry(key.to_owned()).or_default().clone();
        let view = cx.new(|cx| {
            let mut view = DeckView::new(library, key, cx);
            view.share_steps(steps);
            view
        });
        constructed.views.insert(key.to_owned(), view.downgrade());
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, view, event: &DeckEvent, window, cx| {
            this.deck_event(view, event, window, cx)
        }));
        Some(view)
    }

    /// The previews of the decks open in tabs, with their keys.
    pub(super) fn open_deck_views(&self) -> Vec<(String, Entity<DeckView>)> {
        let views = self.constructed.iter().flat_map(|c| c.views.iter());
        views.filter_map(|(key, view)| Some((key.clone(), view.upgrade()?))).collect()
    }

    pub(crate) fn open_deck_view(&self, key: &str) -> Option<Entity<DeckView>> {
        self.constructed.as_ref()?.views.get(key)?.upgrade()
    }

    /// What a file of the library opens as: a deck or a `format.toml` with
    /// its preview; `None` for any other file (and in an editor).
    pub(super) fn play_tab(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> Option<PlayTab> {
        if let Some(key) = self.deck_key_of(path) {
            return self.deck_view(&key, window, cx).map(PlayTab::Deck);
        }
        let folder = self.collection_of(path)?;
        let (library, dir) = (self.library()?.clone(), self.collection_path(&folder));
        if *path == dir.join(card::play::COLLECTION_FILE) {
            let page = cx.new(|cx| CollectionPage::new(library, &folder, cx));
            self._subscriptions.push(cx.subscribe_in(&page, window, |this, page, RenameTo(name), window, cx| {
                let folder = page.read(cx).folder().to_owned();
                let result = this.rename_collection(&folder, name, window, cx);
                this.say_error(result, cx);
            }));
            self._subscriptions.push(cx.subscribe_in(&page, window, |this, page, _: &ShowOverview, window, cx| {
                let folder = page.read(cx).folder().to_owned();
                this.open_decks_overview(&folder, window, cx);
            }));
            return Some(PlayTab::Collection(page));
        }
        if *path != dir.join(card::play::FORMAT_FILE) {
            return None;
        }
        let page = cx.new(|cx| FormatPage::new(library, &folder, cx));
        self._subscriptions.push(cx.subscribe_in(&page, window, |this, page, event: &FormatPageEvent, window, cx| {
            let folder = page.read(cx).folder().to_owned();
            match event {
                FormatPageEvent::EditSets => this.ask_format_sets(&folder, window, cx),
                FormatPageEvent::Download(sets) => this.download_magic_sets(sets.clone(), window, cx),
            }
        }));
        Some(PlayTab::Format(page))
    }

    /// The card filter of the collection in `folder`, read from its
    /// `session.toml` the first time, with the sets it offers.
    pub(super) fn collection_filters(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<Entity<FilterState>> {
        let constructed = self.constructed.as_mut()?;
        if let Some(filters) = constructed.filters.get(folder) {
            return Some(filters.clone());
        }
        let dir = constructed.library.collection_dir(folder);
        let codes = &constructed.collections.iter().find(|c| c.folder == folder)?.format.sets;
        let sets = constructed.set_choices.get(folder).cloned();
        let agent = self.agent.downgrade();
        let filters = cx.new(|cx| {
            let mut filters = FilterState::load(&dir);
            filters.agent = Some(agent);
            filters.follow_history(cx);
            filters.history_scope(codes, &constructed.sets, cx);
            if let Some(sets) = sets {
                filters.set_sets(sets, cx);
            }
            filters
        });
        constructed.filters.insert(folder.to_owned(), filters.clone());
        Some(filters)
    }

    /// The collection whose Filters tab `path` is
    /// (`collections/<folder>/.mtg/filters`).
    pub(super) fn collection_of_filters(&self, path: &Path) -> Option<String> {
        let folder = self.collection_of(path)?;
        let is = *path == self.collection_path(&folder).join(crate::filters::TAB_FILE);
        (is && self.collection(&folder).is_some()).then_some(folder)
    }

    pub(super) fn collection_name(&self, folder: &str) -> String {
        self.collection(folder).map_or_else(|| folder.to_owned(), |collection| collection.name.clone())
    }

    /// Shows the Filters tab of the active tab's collection.
    pub(super) fn open_collection_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.active_collection(cx) else { return };
        let path = self.collection_path(&folder).join(crate::filters::TAB_FILE);
        if self.show_existing(|tab, cx| tab.path(cx) == path, window, cx) {
            return;
        }
        if let Some(item) = self.new_collection_filters(&folder, cx) {
            self.add_tab(item, window, cx);
        }
    }

    /// A tab on the card filter of the collection in `folder`.
    pub(super) fn new_collection_filters(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<TabItem> {
        let dir = self.collection_path(folder);
        let name = self.collection_name(folder);
        let filters = self.collection_filters(folder, cx)?;
        Some(TabItem::Filters(cx.new(|cx| FiltersView::new(&dir, Some(name), filters, cx))))
    }

    fn collection_cards(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<Entity<CollectionCards>> {
        if let Some(cards) = self.constructed.as_ref()?.pools.get(folder).and_then(WeakEntity::upgrade) {
            return Some(cards);
        }
        let library = self.library()?.clone();
        let filters = self.collection_filters(folder, cx)?;
        let cards = cx.new(|cx| CollectionCards::new(library, folder, filters, cx));
        self.constructed.as_mut()?.pools.insert(folder.to_owned(), cards.downgrade());
        Some(cards)
    }

    pub(super) fn new_collection_compare(
        &mut self,
        folder: &str,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        self.collection(folder)?;
        let cards = self.collection_cards(folder, cx)?;
        let view = cx.new(|cx| CompareView::collection(kind, cards, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |_, _, event, _, cx| {
            if let crate::set_overview::OverviewEvent::Open(path) = event {
                cx.emit(ConstructedEvent::Open(path.clone()));
            }
        }));
        Some(TabItem::Compare(view))
    }

    /// A tab on the card overview of the collection in `folder`.
    pub(super) fn new_format_cards(
        &mut self,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let library = self.library()?.clone();
        let cards = self.collection_cards(folder, cx)?;
        let view = cx.new(|cx| FormatCards::new(library, cards, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, view, event: &OverviewEvent, window, cx| {
            match event {
                OverviewEvent::Compare(kind) => {
                    let folder = view.read(cx).folder().to_owned();
                    this.open_collection_compare(Path::new(&folder), *kind, window, cx);
                }
                OverviewEvent::AddTo { deck, keys, part } => {
                    let cards: Vec<_> = keys.iter().map(|key| (*part, card::decks::Slot::Card(key.clone()))).collect();
                    let result = this.add_to_deck(deck, &cards, cx);
                    this.say_error(result, cx);
                }
                OverviewEvent::Open(path) => cx.emit(ConstructedEvent::Open(path.clone())),
            }
        }));
        Some(TabItem::FormatCards(view))
    }

    /// A tab on the Collection overview of the collection in `folder`.
    pub(super) fn new_decks_overview(
        &mut self,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let library = self.library()?.clone();
        let view = cx.new(|cx| DecksOverview::new(library, folder, cx));
        self._subscriptions
            .push(cx.subscribe_in(&view, window, |this, _, OpenDeck(key), window, cx| this.open_deck(key, window, cx)));
        Some(TabItem::Decks(view))
    }

    // ---- Following the library ----

    fn deck_event(&mut self, view: &Entity<DeckView>, event: &DeckEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            DeckEvent::Changed => {
                self.read_library_soon(false, cx);
                cx.emit(ConstructedEvent::Library);
            }
            DeckEvent::EditCard(path) => cx.emit(ConstructedEvent::Open(path.clone())),
            DeckEvent::Play(key, told) => cx.emit(ConstructedEvent::Play(key.clone(), told.clone())),
            DeckEvent::Show => {
                self.show_existing(
                    |tab, cx| matches!(tab, TabItem::Card(tab) if tab.read(cx).deck() == Some(view)),
                    window,
                    cx,
                );
                if let Some(tab) = self.active_card_tab().cloned() {
                    tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Preview, window, cx));
                }
                cx.emit(ConstructedEvent::Show);
            }
            DeckEvent::CopyTo(deck, cards) => {
                let result = self.add_to_deck(deck, cards, cx);
                self.say_error(result, cx);
            }
            DeckEvent::AddMagicSet { scryfall, code } => self.add_named_magic_set(scryfall, code, window, cx),
            DeckEvent::FindSets(names) => self.find_sets_with(view, names.clone(), window, cx),
            DeckEvent::Rekeyed(old, new) => {
                self.deck_moved(old, new, cx);
                self.library_edited(cx);
            }
        }
    }

    /// The library changed by what was done here: read again now, and
    /// Play Mode told.
    pub(crate) fn library_edited(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library().cloned() else { return };
        let read = read_library(&library);
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.reads.read_now();
        }
        self.take_library(read, false, cx);
        cx.emit(ConstructedEvent::Library);
    }

    /// What was read of the library, taken in. `sets_only` when no file but
    /// `sets.toml` changed since the last read: a Decks tab reads its decks
    /// again only if their summaries or its collection changed.
    fn take_library(
        &mut self,
        (sets, collections, decks, choices): LibraryRead,
        sets_only: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let changed = constructed.collections != collections;
        let old_collections = std::mem::replace(&mut constructed.collections, collections);
        let old_decks = std::mem::replace(&mut constructed.decks, decks);
        constructed.sets = sets;
        // The collections whose Decks tabs have nothing new to show.
        let now: &Constructed = constructed;
        let same = |folder: &String| {
            let collection = |list: &[Collection]| list.iter().find(|c| &c.folder == folder).cloned();
            collection(&old_collections) == collection(&now.collections)
                && old_decks.get(folder) == now.decks.get(folder)
        };
        let unchanged: HashSet<String> = match sets_only {
            true => now.collections.iter().map(|c| c.folder.clone()).filter(same).collect(),
            false => HashSet::new(),
        };
        for (folder, filters) in &constructed.filters {
            // One renamed or deleted is on its way to its new name, or out.
            if let Some(sets) = choices.get(folder)
                && let Some(collection) = constructed.collections.iter().find(|c| &c.folder == folder)
            {
                filters.update(cx, |filters, cx| {
                    filters.collection_sources(&collection.format.sets, &constructed.sets, cx);
                    filters.set_sets(sets.clone(), cx);
                });
            }
        }
        constructed.set_choices = choices;
        let roots = self.sync_roots(cx);
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.syncs.retain(|root, _| roots.contains(root));
        }
        // A collection new here: made, or put here from GitHub, by this window
        // or another.
        for root in roots {
            if self.constructed.as_ref().is_some_and(|c| !c.syncs.contains_key(&root)) {
                self.sync_opened(&root, cx);
            }
        }
        if changed {
            self.collections_changed(cx);
        }
        let sets = self.constructed.as_ref().map(|c| c.sets.clone()).unwrap_or_default();
        // The collections' shared pools: a set that came, went or moved.
        if let Some(library) = self.library().cloned() {
            for pool in crate::shared_pool::all(&library, cx) {
                pool.update(cx, |pool, cx| pool.library_read(&sets, cx));
            }
        }
        for item in self.all_items() {
            match item {
                TabItem::Decks(view) if !unchanged.contains(view.read(cx).folder()) => {
                    view.update(cx, |view, cx| view.reload(cx))
                }
                // A `format.toml`'s page shows what was read, not its own reads.
                TabItem::Card(tab) => {
                    if let Some(PlayTab::Format(page)) = tab.read(cx).play_tab().cloned() {
                        let collection = self.collection(page.read(cx).folder()).cloned();
                        page.update(cx, |page, cx| page.take(collection, &sets, cx));
                    }
                }
                _ => {}
            }
        }
        self.refresh_entries_soon(cx);
        self.reload_archive_view(cx);
        cx.notify();
    }

    /// Files of the library changed (Play Mode's watcher, another window,
    /// a hand edit): the tree and the tabs follow; open decks look for
    /// themselves; a shared collection syncs once edits stop.
    pub(crate) fn library_changed(&mut self, paths: &HashSet<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.games_changed(paths, None, cx);
        for root in self.sync_roots(cx) {
            if paths.iter().any(|path| path.starts_with(&root)) {
                self.github_edited(&root, cx);
            }
        }
        let sets_only = self.library().is_some_and(|library| reads::sets_only(library.root(), paths));
        self.read_library_soon(sets_only, cx);
        let tabs: Vec<_> = self.all_items().filter_map(TabItem::as_card).cloned().collect();
        for tab in tabs {
            tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
        }
        self.reviews_changed(cx);
        self.sync_history(cx);
    }

    /// After a collection changed: its overviews and its decks read its sets
    /// again.
    fn collections_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(library) = self.library().cloned() {
            for pool in crate::shared_pool::all(&library, cx) {
                pool.update(cx, |pool, cx| pool.collection_changed(cx));
            }
        }
        for (folder, cards) in self.constructed.iter().flat_map(|c| &c.pools) {
            if let Some(cards) = cards.upgrade() {
                cards.update(cx, |cards, cx| cards.collection_changed(folder, cx));
            }
        }
        for item in self.all_items() {
            // Its name, in the tab's title.
            if let TabItem::Filters(view) = item
                && let Some(folder) = self.collection_of_filters(view.read(cx).path())
            {
                let (dir, name) = (self.collection_path(&folder), self.collection_name(&folder));
                view.update(cx, |view, cx| view.set_collection(&dir, name, cx));
            }
        }
        for (_, deck) in self.open_deck_views() {
            deck.update(cx, |deck, cx| deck.collection_changed(cx));
        }
    }

    /// The deck `old` is `new` now: its preview and tabs follow.
    fn deck_moved(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        let (Some(from), Some(to)) = (self.deck_file(old), self.deck_file(new)) else { return };
        if let Some(constructed) = self.constructed.as_mut()
            && let Some(steps) = constructed.steps.remove(old)
        {
            constructed.steps.insert(new.to_owned(), steps);
        }
        if let Some(constructed) = self.constructed.as_mut()
            && let Some(view) = constructed.views.remove(old)
        {
            if let Some(view) = view.upgrade()
                && view.read(cx).key() != Some(new)
            {
                view.update(cx, |view, cx| view.rekey(new, cx));
            }
            constructed.views.insert(new.to_owned(), view);
        }
        self.tabs_moved(&from, &to, cx);
    }

    /// The file or folder `from` is `to` now: the tabs on it, and the
    /// tree's open folders and selection, follow.
    fn tabs_moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let moved = |path: &Path| match path.strip_prefix(from) {
            Ok(rest) if rest.as_os_str().is_empty() => Some(to.to_path_buf()),
            Ok(rest) => Some(to.join(rest)),
            Err(_) => None,
        };
        let tabs: Vec<_> = self.all_items().filter_map(TabItem::as_card).cloned().collect();
        for tab in tabs {
            if let Some(path) = moved(tab.read(cx).path()) {
                tab.update(cx, |tab, _| tab.set_path(path));
            }
        }
        self.expanded = self.expanded.iter().map(|path| moved(path).unwrap_or_else(|| path.clone())).collect();
        self.tree_selected = self.tree_selected.take().map(|path| moved(&path).unwrap_or(path));
        self.revealed = None;
        // Their decks' threads moved with them.
        self.reviews_changed(cx);
        self.save_session(cx);
    }

    /// The collection `old`'s folder is `new` now (it may be `old` still): its
    /// decks, overviews and page follow.
    pub(super) fn collection_moved(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if old != new {
            let (from, to) = (self.collection_path(old), self.collection_path(new));
            self.sync_moved(&from, &to);
            if let Some(last) = self.constructed.as_mut().and_then(|c| c.transferred.as_mut()) {
                last.collection_moved(old, new);
            }
            for (key, _) in self.open_deck_views() {
                if let Some((folder, stem)) = split_key(&key)
                    && folder == old
                {
                    self.deck_moved(&key, &deck_key(new, stem), cx);
                }
            }
            if let Some(constructed) = self.constructed.as_mut()
                && let Some(cards) = constructed.pools.remove(old)
            {
                constructed.pools.insert(new.to_owned(), cards);
            }
            if let Some(library) = self.library().cloned() {
                crate::shared_pool::moved(&library, old, new, cx);
            }
            for item in self.panes.iter().flat_map(|pane| pane.items()) {
                match item {
                    TabItem::Decks(view) if view.read(cx).folder() == old => {
                        view.update(cx, |view, cx| view.refolder(new, cx))
                    }
                    TabItem::Filters(view)
                        if view.read(cx).path() == self.collection_path(old).join(crate::filters::TAB_FILE) =>
                    {
                        let dir = self.collection_path(new);
                        view.update(cx, |view, cx| view.set_collection(&dir, new.to_owned(), cx))
                    }
                    TabItem::Card(tab) => match tab.read(cx).play_tab().cloned() {
                        Some(PlayTab::Collection(page)) => page.update(cx, |page, cx| page.refolder(old, new, cx)),
                        Some(PlayTab::Format(page)) => page.update(cx, |page, cx| page.refolder(old, new, cx)),
                        _ => {}
                    },
                    _ => {}
                }
            }
            if let Some(constructed) = self.constructed.as_mut()
                && let Some(filters) = constructed.filters.remove(old)
            {
                let dir = constructed.library.collection_dir(new);
                filters.update(cx, |filters, _| filters.set_root(&dir));
                constructed.filters.insert(new.to_owned(), filters);
            }
            let (from, to) = (self.collection_path(old), self.collection_path(new));
            self.tabs_moved(&from, &to, cx);
        }
        self.library_edited(cx);
        self.collections_changed(cx);
        // Card and chart tabs take their new paths from the shared pool's
        // notification, after tabs_moved saved the file tabs' new paths.
        if old != new {
            let workspace = cx.entity();
            cx.defer(move |cx| workspace.read(cx).save_session(cx));
        }
    }

    // ---- Closing ----

    /// Of the tabs at `indices` of `pane`, those that may close: a deck
    /// whose edits can't be saved keeps its last tab, once
    /// ([`DeckView::may_close`]). All of them in an editor.
    pub(super) fn closable(&mut self, pane: pane::PaneId, indices: Vec<usize>, cx: &mut Context<Self>) -> Vec<usize> {
        if self.constructed.is_none() {
            return indices;
        }
        let deck_at = |this: &Self, pane: pane::PaneId, ix: usize, cx: &App| {
            let item = this.pane_by_id(pane)?.tabs.get(ix)?.item.as_card()?.clone();
            item.read(cx).deck().cloned()
        };
        let mut keep = Vec::new();
        for &ix in &indices {
            let Some(deck) = deck_at(self, pane, ix, cx) else { continue };
            let elsewhere = self.panes.iter().any(|p| {
                p.tabs.iter().enumerate().any(|(at, tab)| {
                    !(p.id == pane && indices.contains(&at))
                        && tab.item.as_card().is_some_and(|tab| tab.read(cx).deck() == Some(&deck))
                })
            });
            if !elsewhere && !deck.update(cx, |deck, cx| deck.may_close(cx)) {
                keep.push(ix);
            }
        }
        indices.into_iter().filter(|ix| !keep.contains(ix)).collect()
    }

    /// Whether Play Mode's window may close: every open deck saved (or its
    /// close held once, [`DeckView::may_close`]).
    pub(crate) fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.write_all(cx);
        self.save_session(cx);
        self.commit_sets_now();
        self.open_deck_views().into_iter().all(|(_, deck)| deck.update(cx, |deck, cx| deck.may_close(cx)))
    }

    /// Shows `result`'s error in the status bar.
    pub(super) fn say_error(&mut self, result: anyhow::Result<()>, cx: &mut Context<Self>) {
        if let Err(err) = result {
            self.notice = Some(format!("{err:#}").into());
        }
        cx.notify();
    }
}
