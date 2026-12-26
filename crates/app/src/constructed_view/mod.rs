//! Play Mode's Constructed view: a workspace like a set's editor, for the
//! Play library's formats and decks (`card::play`). The sidebar ([`sidebar`])
//! mirrors the files: each format is a folder, holding its card overview,
//! its `format.toml` and its `decks/` folder (with a **+** for a new deck)
//! with a row per deck. The center is the editor's tabs and splits
//! ([`center`], on `workspace::pane` and `workspace::pane_group`): a
//! format's card overview ([`overview`]), a deck's preview or its TOML
//! (`crate::deck_view`), a format's page ([`format_page`]). A card dragged
//! from an overview lands in a deck: on its row in the sidebar (one copy
//! to the main deck) or in a section of its preview in another pane.
//!
//! Everything is a file of the library and saves as it goes: decks through
//! their preview ([`DeckView`]), formats and the deck actions (new, rename,
//! duplicate, move, delete, restore) through `card::play::Library`, each a
//! step of the library's history.

mod center;
mod format_page;
mod overview;
#[cfg(feature = "screenshot")]
mod script;
mod sidebar;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Result;
use card::decks::Part;
use card::play::{DeckSummary, Format, Library, Sets};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::deck_view::{DeckEvent, DeckText, DeckTextEvent, DeckView, Told};
use crate::workspace::pane::{Pane, PaneId};
use crate::workspace::pane_group::{PaneGroup, SplitDirection};
pub(crate) use format_page::FormatPage;
pub(crate) use overview::FormatCards;

/// What the view asks of Play Mode's window.
pub(crate) enum ConstructedEvent {
    /// A card file to open in an editor of its set.
    Open(PathBuf),
    /// Play This Deck: a new constructed game with this deck (its key) in
    /// seat 1, and what saving it did of the edits a moment ago.
    Play(String, Option<Told>),
    /// The library's files changed: other pages read them again.
    Library,
    /// Show the Constructed view: a tab of it has something to say.
    Show,
}

/// What a tab shows.
#[derive(Clone)]
pub(crate) enum Tab {
    /// A format's card overview, by its folder.
    Overview(Entity<FormatCards>),
    /// A deck's preview.
    Deck(Entity<DeckView>),
    /// A deck's TOML.
    Toml(Entity<DeckText>),
    /// A format's `format.toml`: its name and sets.
    Format(Entity<FormatPage>),
}

impl Tab {
    fn entity_id(&self) -> EntityId {
        match self {
            Tab::Overview(view) => view.entity_id(),
            Tab::Deck(view) => view.entity_id(),
            Tab::Toml(view) => view.entity_id(),
            Tab::Format(view) => view.entity_id(),
        }
    }

    /// The deck a deck's tab (preview or TOML) shows.
    fn deck(&self, cx: &App) -> Option<Entity<DeckView>> {
        match self {
            Tab::Deck(view) => Some(view.clone()),
            Tab::Toml(text) => Some(text.read(cx).deck().clone()),
            _ => None,
        }
    }

    pub(crate) fn title(&self, cx: &App) -> String {
        match self {
            Tab::Overview(view) => format!("{} · Cards", view.read(cx).format_name()),
            Tab::Deck(view) => view.read(cx).deck_name(),
            Tab::Toml(text) => format!("{}.toml", text.read(cx).deck().read(cx).deck_name()),
            Tab::Format(page) => format!("{} · format.toml", page.read(cx).format_name()),
        }
    }
}

/// A name being typed in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    /// A new deck in this format.
    NewDeck(String),
    /// A deck's new name (its key).
    Deck(String),
    /// A deck's copy's name (the deck's key).
    Duplicate(String),
    /// A format's new name (its folder).
    Format(String),
}

/// The sets picked for a new format, or a format's new sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SetsDialog {
    /// The format whose sets change; `None` for a new format.
    pub editing: Option<String>,
    pub codes: Vec<String>,
}

pub struct ConstructedView {
    library: Library,
    pub(crate) sets: Sets,
    pub(crate) formats: Vec<Format>,
    /// Each format's decks, by folder, summed up against its cards.
    pub(crate) decks: HashMap<String, Vec<DeckSummary>>,
    pub(crate) deleted: Vec<card::archive::Entry>,
    /// The sidebar's open folders: a format's folder, `<folder>/decks`.
    pub(crate) expanded: HashSet<String>,
    pub(crate) panes: Vec<Pane<Tab>>,
    pub(crate) center: PaneGroup,
    pub(crate) active_pane: PaneId,
    next_pane: usize,
    pub(crate) sidebar_width: f32,
    /// One card overview per format, made when first opened.
    overviews: HashMap<String, Entity<FormatCards>>,
    /// One preview per open deck, by key, shared by its tabs.
    decks_open: HashMap<String, Entity<DeckView>>,
    pub(crate) naming: Option<Naming>,
    naming_input: Option<Entity<InputState>>,
    /// Put this in the name box next frame, and focus it.
    naming_text: Option<String>,
    pub(crate) dialog: Option<SetsDialog>,
    pub(crate) show_deleted: bool,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    reading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ConstructedEvent> for ConstructedView {}

impl ConstructedView {
    /// The view of the Play library `library`: its formats are read now,
    /// their decks in the background.
    pub(crate) fn new(library: Library, _: &mut Context<Self>) -> Self {
        let notices = crate::deck_view::startup_notices(&library);
        let mut view = Self {
            sets: library.sets().0,
            library,
            formats: Vec::new(),
            decks: HashMap::new(),
            deleted: Vec::new(),
            expanded: HashSet::new(),
            panes: vec![Pane::new(PaneId(0))],
            center: PaneGroup::new(PaneId(0)),
            active_pane: PaneId(0),
            next_pane: 1,
            sidebar_width: 260.,
            overviews: HashMap::new(),
            decks_open: HashMap::new(),
            naming: None,
            naming_input: None,
            naming_text: None,
            dialog: None,
            show_deleted: false,
            error: None,
            notice: (!notices.is_empty()).then(|| notices.join(" ")),
            reading: None,
            _subscriptions: Vec::new(),
        };
        view.reload_now();
        // Every format folder open, as the editor opens `card/`.
        for format in &view.formats {
            view.expanded.insert(format.folder.clone());
            view.expanded.insert(decks_folder(&format.folder));
        }
        view
    }

    /// Reads the formats and their decks now (tests, and after an action
    /// of this view's).
    pub(crate) fn reload_now(&mut self) {
        let (read, sets) = read_library(&self.library);
        self.sets = sets;
        self.take_read(read);
    }

    fn take_read(&mut self, (formats, decks, deleted): LibraryRead) {
        self.formats = formats;
        self.decks = decks;
        self.deleted = deleted;
    }

    /// The library's files changed (the watcher, another window): read
    /// them again in the background; open decks look for themselves.
    pub(crate) fn library_changed(&mut self, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let task = cx.background_spawn(async move { read_library(&library) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let (read, sets) = task.await;
            this.update(cx, |this, cx| {
                let changed = this.formats != read.0;
                this.sets = sets;
                this.take_read(read);
                if changed {
                    this.formats_changed(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// After a format changed: its overview and its decks read its sets again.
    fn formats_changed(&mut self, cx: &mut Context<Self>) {
        for overview in self.overviews.values() {
            overview.update(cx, |overview, cx| overview.format_changed(cx));
        }
        for deck in self.decks_open.values() {
            deck.update(cx, |deck, cx| deck.format_changed(cx));
        }
    }

    /// Something this view did changed the library: read it again, and
    /// tell the window.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.reload_now();
        cx.emit(ConstructedEvent::Library);
        cx.notify();
    }

    pub(crate) fn format(&self, folder: &str) -> Option<&Format> {
        self.formats.iter().find(|format| format.folder == folder)
    }

    /// The deck summaries of a format.
    pub(crate) fn decks_of(&self, folder: &str) -> &[DeckSummary] {
        self.decks.get(folder).map(Vec::as_slice).unwrap_or_default()
    }

    // ---- Opening tabs ----

    /// Shows a tab like `pick` if any pane has one, else adds `make()` to
    /// the active pane.
    fn show_or_add(
        &mut self,
        pick: impl Fn(&Tab, &App) -> bool,
        make: impl FnOnce(&mut Self, &mut Context<Self>) -> Tab,
        cx: &mut Context<Self>,
    ) {
        let active = self.active_pane;
        let order: Vec<usize> = (0..self.panes.len())
            .filter(|&i| self.panes[i].id == active)
            .chain((0..self.panes.len()).filter(|&i| self.panes[i].id != active))
            .collect();
        for i in order {
            if let Some(ix) = self.panes[i].position(|tab| pick(tab, cx)) {
                self.panes[i].active = ix;
                self.active_pane = self.panes[i].id;
                cx.notify();
                return;
            }
        }
        let tab = make(self, cx);
        self.add_tab(tab, cx);
    }

    /// Adds `tab` to the active pane, after its active tab, and shows it.
    pub(crate) fn add_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let pane = self.pane_mut(self.active_pane);
        let at = if pane.is_empty() { pane.insert(tab) } else { pane.insert_after(pane.active, tab) };
        pane.active = at;
        cx.notify();
    }

    fn pane_mut(&mut self, id: PaneId) -> &mut Pane<Tab> {
        let ix = self.panes.iter().position(|pane| pane.id == id).unwrap_or(0);
        &mut self.panes[ix]
    }

    pub(crate) fn pane(&self, id: PaneId) -> Option<&Pane<Tab>> {
        self.panes.iter().find(|pane| pane.id == id)
    }

    /// The tab the active pane shows.
    pub(crate) fn active_tab(&self) -> Option<&Tab> {
        self.pane(self.active_pane).and_then(Pane::active_item)
    }

    /// The overview of the format in `folder`, made once.
    pub(crate) fn overview(&mut self, folder: &str, cx: &mut Context<Self>) -> Entity<FormatCards> {
        if let Some(view) = self.overviews.get(folder) {
            return view.clone();
        }
        let (library, folder_owned) = (self.library.clone(), folder.to_owned());
        let view = cx.new(|cx| FormatCards::new(library, &folder_owned, cx));
        self._subscriptions
            .push(cx.subscribe(&view, |this, _, event: &overview::OverviewEvent, cx| this.overview_event(event, cx)));
        self.overviews.insert(folder.to_owned(), view.clone());
        view
    }

    /// Opens a format's card overview.
    pub(crate) fn open_overview(&mut self, folder: &str, cx: &mut Context<Self>) {
        let view = self.overview(folder, cx);
        let id = view.entity_id();
        self.show_or_add(
            move |tab, _| matches!(tab, Tab::Overview(v) if v.entity_id() == id),
            move |_, _| Tab::Overview(view),
            cx,
        );
    }

    /// Opens a format's `format.toml` page.
    pub(crate) fn open_format_page(&mut self, folder: &str, cx: &mut Context<Self>) {
        let folder = folder.to_owned();
        let wanted = folder.clone();
        self.show_or_add(
            move |tab, cx| matches!(tab, Tab::Format(page) if page.read(cx).folder() == wanted),
            move |this, cx| {
                let library = this.library.clone();
                let page = cx.new(|cx| FormatPage::new(library, &folder, cx));
                this._subscriptions.push(
                    cx.subscribe(&page, |this, page, event: &format_page::FormatPageEvent, cx| {
                        this.format_page_event(&page, event, cx)
                    }),
                );
                Tab::Format(page)
            },
            cx,
        );
    }

    /// The preview of the deck `key`, shared by its tabs, made once.
    pub(crate) fn deck_view(&mut self, key: &str, cx: &mut Context<Self>) -> Entity<DeckView> {
        if let Some(view) = self.decks_open.get(key) {
            return view.clone();
        }
        let library = self.library.clone();
        let view = cx.new(|cx| DeckView::new(library, key, cx));
        self._subscriptions
            .push(cx.subscribe(&view, |this, view, event: &DeckEvent, cx| this.deck_event(&view, event, cx)));
        self.decks_open.insert(key.to_owned(), view.clone());
        view
    }

    /// Opens a deck's preview.
    pub(crate) fn open_deck(&mut self, key: &str, cx: &mut Context<Self>) {
        let view = self.deck_view(key, cx);
        let id = view.entity_id();
        self.show_or_add(
            move |tab, _| matches!(tab, Tab::Deck(v) if v.entity_id() == id),
            move |_, _| Tab::Deck(view),
            cx,
        );
    }

    /// Switches the tab showing `deck` (its preview or TOML) in the active
    /// pane between the two.
    fn flip_deck_tab(&mut self, deck: &Entity<DeckView>, toml: bool, cx: &mut Context<Self>) {
        let id = deck.entity_id();
        for i in 0..self.panes.len() {
            let ix = self.panes[i].active;
            let Some(tab) = self.panes[i].tabs.get(ix) else { continue };
            let shows = tab.item.deck(cx).is_some_and(|view| view.entity_id() == id);
            let is_toml = matches!(tab.item, Tab::Toml(_));
            if shows && is_toml != toml {
                let item = if toml {
                    let text = cx.new(|cx| DeckText::new(deck.clone(), cx));
                    self._subscriptions.push(cx.subscribe(
                        &text,
                        |this, text, event: &DeckTextEvent, cx| match event {
                            DeckTextEvent::ShowPreview => {
                                let deck = text.read(cx).deck().clone();
                                this.flip_deck_tab(&deck, false, cx);
                            }
                        },
                    ));
                    Tab::Toml(text)
                } else {
                    Tab::Deck(deck.clone())
                };
                self.panes[i].tabs[ix].item = item;
                cx.notify();
                return;
            }
        }
    }

    fn deck_event(&mut self, view: &Entity<DeckView>, event: &DeckEvent, cx: &mut Context<Self>) {
        match event {
            DeckEvent::Changed => {
                self.library_changed(cx);
                cx.emit(ConstructedEvent::Library);
            }
            DeckEvent::EditCard(path) => cx.emit(ConstructedEvent::Open(path.clone())),
            DeckEvent::Play(key, told) => cx.emit(ConstructedEvent::Play(key.clone(), told.clone())),
            DeckEvent::Show => {
                let id = view.entity_id();
                for pane in &mut self.panes {
                    if let Some(ix) = pane.position(|tab| matches!(tab, Tab::Deck(v) if v.entity_id() == id)) {
                        pane.active = ix;
                    }
                }
                cx.emit(ConstructedEvent::Show);
            }
            DeckEvent::ShowToml => self.flip_deck_tab(view, true, cx),
            DeckEvent::Rekeyed(old, new) => {
                if let Some(view) = self.decks_open.remove(old) {
                    self.decks_open.insert(new.clone(), view);
                }
                self.changed(cx);
            }
        }
    }

    fn overview_event(&mut self, event: &overview::OverviewEvent, cx: &mut Context<Self>) {
        match event {
            overview::OverviewEvent::AddTo { deck, key, part } => {
                if let Err(err) = self.add_to_deck(deck, key, *part, cx) {
                    self.error = Some(format!("{err:#}"));
                }
            }
            overview::OverviewEvent::Open(path) => cx.emit(ConstructedEvent::Open(path.clone())),
        }
        cx.notify();
    }

    fn format_page_event(
        &mut self,
        page: &Entity<FormatPage>,
        event: &format_page::FormatPageEvent,
        cx: &mut Context<Self>,
    ) {
        let folder = page.read(cx).folder().to_owned();
        let result = match event {
            format_page::FormatPageEvent::Rename(name) => self.rename_format(&folder, name, cx),
            format_page::FormatPageEvent::SetSets(codes) => self.set_format_sets(&folder, codes, cx),
        };
        if let Err(err) = result {
            self.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }

    // ---- What the sidebar and the menus do ----

    /// Adds a copy of the card `card` to the deck `deck`'s `part`: through
    /// its preview when it is open, else to its file, committed.
    pub(crate) fn add_to_deck(&mut self, deck: &str, card: &str, part: Part, cx: &mut Context<Self>) -> Result<()> {
        if let Some(view) = self.decks_open.get(deck).cloned() {
            view.update(cx, |view, cx| view.add_card(card, part, cx))?;
        } else {
            let mut file = self.library.deck(deck)?;
            let folder = card::play::split_key(deck).map(|(folder, _)| folder).unwrap_or_default();
            let cards = self.overviews.get(folder).map(|o| o.read(cx).cards()).unwrap_or_default();
            file.drop_copy(None, &card::decks::Slot::Card(card.to_owned()), part, None, &cards)?;
            self.library.save_deck_and_commit(deck, &file)?;
            self.changed(cx);
        }
        let name = self.decks.values().flatten().find(|d| d.stem == deck).map_or(deck.to_owned(), |d| d.name.clone());
        self.notice = Some(format!("Added {card} to {name} ({}).", part.title()));
        Ok(())
    }

    /// Starts typing a name in the sidebar.
    pub(crate) fn start_naming(&mut self, naming: Naming, cx: &mut Context<Self>) {
        let text = match &naming {
            Naming::NewDeck(_) => String::new(),
            Naming::Deck(key) => self.summary(key).map(|d| d.name.clone()).unwrap_or_default(),
            Naming::Duplicate(key) => self.summary(key).map(|d| format!("{} copy", d.name)).unwrap_or_default(),
            Naming::Format(folder) => self.format(folder).map(|f| f.name.clone()).unwrap_or_default(),
        };
        if let Naming::NewDeck(folder) = &naming {
            self.expanded.insert(folder.clone());
            self.expanded.insert(decks_folder(folder));
        }
        self.naming = Some(naming);
        self.naming_text = Some(text);
        cx.notify();
    }

    fn summary(&self, key: &str) -> Option<&DeckSummary> {
        self.decks.values().flatten().find(|d| d.stem == key)
    }

    /// Enter in the name box: does what it was for.
    pub(crate) fn finish_naming(&mut self, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let Some(naming) = self.naming.clone() else { return Ok(()) };
        match naming {
            Naming::NewDeck(folder) => {
                let key = self.library.new_deck(&folder, name)?;
                self.naming = None;
                self.changed(cx);
                self.open_deck(&key, cx);
            }
            Naming::Deck(key) => {
                self.naming = None;
                self.rename_deck(&key, name, cx)?;
            }
            Naming::Duplicate(key) => {
                self.save_deck(&key, cx);
                let copy = self.library.duplicate_deck(&key, name)?;
                self.naming = None;
                self.changed(cx);
                self.open_deck(&copy, cx);
            }
            Naming::Format(folder) => {
                self.naming = None;
                self.rename_format(&folder, name, cx)?;
            }
        }
        Ok(())
    }

    /// Saves what an open deck's preview waits to write.
    fn save_deck(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(view) = self.decks_open.get(key).cloned() {
            view.update(cx, |view, cx| view.save_now(cx));
        }
    }

    /// Renames a deck (its file follows its name); its tabs follow.
    pub(crate) fn rename_deck(&mut self, key: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        self.save_deck(key, cx);
        let new = self.library.rename_deck(key, name)?;
        self.rekey_deck(key, &new, cx);
        self.changed(cx);
        Ok(())
    }

    /// An open deck's file is now `new`.
    fn rekey_deck(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if let Some(view) = self.decks_open.remove(old) {
            view.update(cx, |view, cx| view.rekey(new, cx));
            self.decks_open.insert(new.to_owned(), view);
        }
    }

    /// Moves a deck to another format.
    pub(crate) fn move_deck(&mut self, key: &str, to: &str, cx: &mut Context<Self>) -> Result<()> {
        self.save_deck(key, cx);
        let new = self.library.move_deck(key, to)?;
        self.rekey_deck(key, &new, cx);
        self.expanded.insert(to.to_owned());
        self.expanded.insert(decks_folder(to));
        self.changed(cx);
        Ok(())
    }

    /// Deletes a deck into the library's archive; its tabs close.
    pub(crate) fn delete_deck(&mut self, key: &str, cx: &mut Context<Self>) -> Result<()> {
        self.save_deck(key, cx);
        let name = self.summary(key).map_or(key.to_owned(), |d| d.name.clone());
        self.library.delete_deck(key)?;
        if let Some(view) = self.decks_open.remove(key) {
            self.close_tabs_of(|tab, cx| tab.deck(cx).is_some_and(|v| v == view), cx);
        }
        self.notice = Some(format!("Deleted {name}: Recently Deleted, at the bottom of the sidebar, restores it."));
        self.changed(cx);
        Ok(())
    }

    /// Restores a deleted deck and opens it.
    pub(crate) fn restore_deck(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let key = self.library.restore_deck(id)?;
        self.changed(cx);
        self.open_deck(&key, cx);
        Ok(())
    }

    /// Play This Deck from the sidebar.
    pub(crate) fn play_deck(&mut self, key: &str, cx: &mut Context<Self>) {
        self.save_deck(key, cx);
        cx.emit(ConstructedEvent::Play(key.to_owned(), None));
    }

    /// A new format of `codes`, called `name` or after its sets.
    pub(crate) fn new_format(
        &mut self,
        codes: &[String],
        name: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let format = self.library.new_format(codes, name)?;
        self.expanded.insert(format.folder.clone());
        self.expanded.insert(decks_folder(&format.folder));
        self.dialog = None;
        self.changed(cx);
        self.open_overview(&format.folder, cx);
        Ok(format.folder)
    }

    /// Renames a format, and its folder; its decks' tabs follow.
    pub(crate) fn rename_format(&mut self, folder: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let keys: Vec<String> = self.decks_open.keys().filter(|k| in_format(k, folder)).cloned().collect();
        for key in &keys {
            self.save_deck(key, cx);
        }
        let format = self.library.rename_format(folder, name)?;
        self.refolder(folder, &format.folder, &keys, cx);
        Ok(())
    }

    /// Gives a format other sets (its folder may follow its name).
    pub(crate) fn set_format_sets(&mut self, folder: &str, codes: &[String], cx: &mut Context<Self>) -> Result<()> {
        let keys: Vec<String> = self.decks_open.keys().filter(|k| in_format(k, folder)).cloned().collect();
        for key in &keys {
            self.save_deck(key, cx);
        }
        let format = self.library.set_format_sets(folder, codes)?;
        self.dialog = None;
        self.refolder(folder, &format.folder, &keys, cx);
        Ok(())
    }

    /// A format's folder is `new` now (it may be `old` still).
    fn refolder(&mut self, old: &str, new: &str, keys: &[String], cx: &mut Context<Self>) {
        for key in keys {
            let stem = card::play::split_key(key).map(|(_, stem)| stem).unwrap_or(key);
            self.rekey_deck(key, &card::play::deck_key(new, stem), cx);
        }
        if let Some(view) = self.overviews.remove(old) {
            view.update(cx, |view, cx| view.refolder(new, cx));
            self.overviews.insert(new.to_owned(), view);
        }
        for pane in &self.panes {
            for tab in pane.items() {
                if let Tab::Format(page) = tab {
                    page.update(cx, |page, cx| page.refolder(old, new, cx));
                }
            }
        }
        for name in [old.to_owned(), decks_folder(old)] {
            if self.expanded.remove(&name) {
                self.expanded.insert(name.replacen(old, new, 1));
            }
        }
        self.changed(cx);
        self.formats_changed(cx);
    }

    /// Deletes a format: its decks go to the archive, its tabs close.
    pub(crate) fn delete_format(&mut self, folder: &str, cx: &mut Context<Self>) -> Result<()> {
        let keys: Vec<String> = self.decks_open.keys().filter(|k| in_format(k, folder)).cloned().collect();
        for key in &keys {
            self.save_deck(key, cx);
        }
        let name = self.format(folder).map_or(folder.to_owned(), |f| f.name.clone());
        self.library.delete_format(folder)?;
        let views: Vec<Entity<DeckView>> = keys.iter().filter_map(|key| self.decks_open.remove(key)).collect();
        let overview = self.overviews.remove(folder);
        let folder_owned = folder.to_owned();
        self.close_tabs_of(
            move |tab, cx| match tab {
                Tab::Overview(view) => overview.as_ref().is_some_and(|o| o == view),
                Tab::Format(page) => page.read(cx).folder() == folder_owned,
                tab => tab.deck(cx).is_some_and(|deck| views.contains(&deck)),
            },
            cx,
        );
        self.notice = Some(format!("Deleted the format {name}: its decks are in Recently Deleted."));
        self.changed(cx);
        Ok(())
    }

    /// Closes every tab `pick` says, in every pane; an emptied pane goes,
    /// unless it is the only one.
    fn close_tabs_of(&mut self, pick: impl Fn(&Tab, &App) -> bool, cx: &mut Context<Self>) {
        for pane in &mut self.panes {
            let closing: Vec<usize> = (0..pane.len()).filter(|&ix| pick(&pane.tabs[ix].item, cx)).collect();
            let prefer = pane.active;
            pane.remove_many(&closing, prefer);
        }
        self.remove_empty_panes();
        cx.notify();
    }

    pub(crate) fn remove_empty_panes(&mut self) {
        while self.panes.len() > 1 {
            let Some(ix) = self.panes.iter().position(Pane::is_empty) else { break };
            let id = self.panes.remove(ix).id;
            self.center.remove(id);
            if self.active_pane == id {
                self.active_pane = self.center.first_pane();
            }
        }
    }

    /// Splits the active pane, showing its tab in the new one too.
    pub(crate) fn split(&mut self, direction: SplitDirection, cx: &mut Context<Self>) {
        let tab = self.active_tab().cloned();
        let id = PaneId(self.next_pane);
        self.next_pane += 1;
        let mut pane = Pane::new(id);
        if let Some(tab) = tab {
            // A deck's TOML splits as its preview: one text box per deck.
            let tab = match tab {
                Tab::Toml(text) => Tab::Deck(text.read(cx).deck().clone()),
                tab => tab,
            };
            pane.insert(tab);
        }
        self.panes.push(pane);
        self.center.split(self.active_pane, id, direction);
        self.active_pane = id;
        cx.notify();
    }

    /// Whether the window may close: every open deck saved (or its close
    /// held once, [`DeckView::may_close`]).
    pub(crate) fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        let views: Vec<Entity<DeckView>> = self.decks_open.values().cloned().collect();
        views.into_iter().all(|view| view.update(cx, |view, cx| view.may_close(cx)))
    }

    fn ensure_naming_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
            self._subscriptions.push(cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let name = input.read(cx).value().to_string();
                    if let Err(err) = this.finish_naming(&name, cx) {
                        this.error = Some(format!("{err:#}"));
                    }
                    cx.notify();
                }
            }));
            self.naming_input = Some(input);
        }
        if let (Some(text), Some(input)) = (self.naming_text.take(), self.naming_input.clone()) {
            input.update(cx, |input, cx| {
                input.set_value(text, window, cx);
                input.focus(window, cx);
            });
        }
    }

    /// The deck previews open now, by key.
    #[cfg(test)]
    pub(crate) fn open_decks(&self) -> &HashMap<String, Entity<DeckView>> {
        &self.decks_open
    }
}

/// `<folder>/decks`: the sidebar's name for a format's decks folder.
pub(crate) fn decks_folder(folder: &str) -> String {
    format!("{folder}/{}", card::decks::DIR)
}

/// Whether the deck `key` is the format `folder`'s.
fn in_format(key: &str, folder: &str) -> bool {
    card::play::split_key(key).is_some_and(|(f, _)| f == folder)
}

/// What the sidebar lists: the formats, their decks and the deleted decks.
type LibraryRead = (Vec<Format>, HashMap<String, Vec<DeckSummary>>, Vec<card::archive::Entry>);

/// Reads the library's formats and decks (each format's against its sets'
/// cards), and its sets.
fn read_library(library: &Library) -> (LibraryRead, Sets) {
    let (sets, _) = library.sets();
    let (formats, _) = library.formats();
    let mut decks: HashMap<String, Vec<DeckSummary>> = HashMap::new();
    for (format, deck) in library.all_decks(&sets) {
        decks.entry(format.folder).or_default().push(deck);
    }
    ((formats.list, decks, library.deleted_decks()), sets)
}

impl Render for ConstructedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.naming.is_some() {
            self.ensure_naming_input(window, cx);
        }
        let colors = crate::theme::colors(cx);
        let mut root = div()
            .id("constructed")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .text_size(crate::theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(self.toolbar(cx));
        let body = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(self.render_sidebar(window, cx))
            .child(self.sidebar_handle(cx))
            .child(self.render_center(window, cx));
        root = root.child(body);
        if self.dialog.is_some() {
            root = root.child(self.render_dialog(cx));
        }
        root
    }
}
