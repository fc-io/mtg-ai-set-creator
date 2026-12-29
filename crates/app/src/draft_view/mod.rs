//! Play Mode's window: drafts, games and decks. A draft stays in it from
//! opening the first pack to comparing decks. All mutations, including
//! asynchronous bot replies, go through `change`. The window is Play
//! Mode's own, not a set's: which set it drafts in, and the Play library,
//! are [`sets`]'.
use crate::game_view::{GameEvent, GameView};
use crate::{theme, ui, zoom::pt};
use anyhow::{Result, ensure};
use card::draft::{
    self, Build, Deal, Draft, Format, Id, SEATS, Source, deck,
    ranking::{self, Filter},
    store,
};
use gpui_kit::*;
use std::path::{Path, PathBuf};

mod analytics;
mod arena;
mod batch;
mod blocked;
mod bot_options;
pub(crate) mod bots;
mod commands;
mod constructed_mode;
mod event;
mod event_tab;
mod frozen;
mod home;
mod insights;
mod jobs;
mod lobby;
mod pages;
mod pane;
mod pick_order;
mod play;
mod review;
mod sets;
mod setup;
mod start;
mod table;

pub(crate) use blocked::{EditorTask, cant_start, save_problem, unavailable};
pub(crate) use commands::{EventCan, EventCommand, exclude_label, same_label};
pub(crate) use event::{EventSummary, change_event, close_event};
#[cfg(any(test, feature = "screenshot"))]
pub(crate) use event_tab::EventView;
pub(crate) use pane::Part;
pub(crate) use sets::Play;
pub(crate) use setup::model_menu;
pub(crate) use start::Mode;

pub const TAB_FILE: &str = ".mtg/drafts-view";
pub enum DraftEvent {
    /// A file of the limited set changed, relative to it:
    /// `drafts/<id>.json` or `games/<id>.json`.
    Changed(String),
    /// A card file to open in an editor.
    Open(PathBuf),
    /// Something to do in an editor window: in the set here (its folder),
    /// or in none.
    Editor(Option<PathBuf>, EditorTask),
    /// The Play library changed: decks, constructed games or `sets.toml`.
    Library,
    /// The limited set is now this one (`None`: none).
    Limited(Option<PathBuf>),
    /// From a pane: show the set's Game Lobby, with your latest build of
    /// this event in seat 1. Its games are tabs of the workspace's own, so
    /// that a game has one table however many panes the set is in.
    Games(Option<String>),
    /// From an event's tab: close this unfinished event, and its tabs.
    Close(String),
    /// From an event's tab: the set's Draft Lobby, with this event's deal.
    SamePacks(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Play Mode's start: Limited or Constructed ([`start`]).
    Start,
    /// Limited's Home: the set and its draft history.
    History,
    /// Limited's Draft Lobby: a new event, and those to go on with
    /// ([`lobby`]).
    Lobby,
    Table,
    Results,
    Replay,
    Rank,
    Analytics,
    /// Games: the limited set's or the library's ([`sets::Games`]).
    Game,
    /// Constructed: the Play library's formats and decks
    /// (`crate::constructed_view`).
    Decks,
}

pub struct DraftView {
    /// In a pane, showing one part of Limited, and whose event it shows
    /// ([`pane`]); `None` for Play Mode's own window, and an event's desk.
    pane: Option<pane::Pane>,
    /// The limited set ([`sets`]); empty when there is none.
    root: PathBuf,
    keys: FocusHandle,
    format: Format,
    sampling: Filter,
    arena_strength: u8,
    explain_offers: bool,
    batch: batch::Batch,
    /// Pick order's table or cards ([`pick_order`]).
    order: pick_order::PickOrder,
    /// Why there is no history to show or rank: the drafts that don't read
    /// ([`analytics`]).
    unread: Option<analytics::Unread>,
    /// The card the preview shows: the last one hovered.
    hover: Option<Id>,
    /// Cards edited since the open draft's deal, by stem.
    edited: play::Edits,
    collapsed: bool,
    set: card::SetMeta,
    legacy: std::rc::Rc<draft::supply::LegacyTranslations>,
    /// Where the open draft's cards are drawn from ([`frozen`]).
    frozen: frozen::Pinned,
    page: Page,
    /// The set's drafts but those closed: everything that lists, ranks
    /// or offers drafts reads these.
    history: Vec<Draft>,
    /// Drafts closed on Home ([`Draft::closed`]), under Closed.
    closed: Vec<Draft>,
    show_closed: bool,
    /// Where Home's history rows were last drawn ([`home::Seen`]).
    history_rows: home::Seen,
    closed_rows: home::Seen,
    lobby_rows: home::Seen,
    current: Option<Draft>,
    sources: Vec<(String, bool)>,
    selected: Option<(String, bool)>,
    preview: Option<Deal>,
    /// Why there is no preview to start, and what could be ([`blocked`]).
    blocked: blocked::Blocked,
    size: usize,
    filter: Filter,
    guided: bool,
    /// The model the LLM bots of a new event use ([`setup`]); `None`
    /// without a connected CLI.
    bots: Option<crate::agent::models::Choice>,
    /// The LLM bots' thinking level, `""` for Default, and speed
    /// ([`setup`]'s pickers).
    bot_effort: String,
    bot_speed: crate::agent::model_options::Speed,
    /// What the pickers know of the CLIs' models; `None`: as last asked
    /// ([`setup`]). Tests and screenshot runs set their own.
    models: Option<crate::agent::models::Available>,
    local: bool,
    /// In tests, what answers the LLM bots in place of their CLI.
    script: Option<bots::Script>,
    job: Option<Task<()>>,
    busy: bool,
    paused: bool,
    epoch: u64,
    error: Option<String>,
    notice: String,
    /// The selected offer, for Enter and Shift+Enter.
    focus: Option<Id>,
    seat: usize,
    compare: usize,
    pos: usize,
    version: Option<usize>,
    /// Your saved build an event's tab was asked to open, while the deck
    /// has changes no build has ([`event_tab`]).
    wants_build: Option<usize>,
    hand: Vec<play::Draw>,
    /// The deck area's card under the pointer.
    pointed: crate::deck_sections::Pointed<bool, card::draft::layout::Slot>,
    /// The deck area's cards selected.
    /// Each deck area section's pan and zoom.
    eyes: crate::deck_sections::Eyes<bool>,
    selecting: crate::deck_sections::Selecting<bool, card::draft::layout::Slot>,
    /// How large the deck area's sections were when last drawn.
    drawn: std::cell::Cell<Option<card::draft::layout::Drawn>>,
    /// The deck area's undo and redo, by draft ID: they are there when a
    /// draft is opened again.
    steps: std::collections::HashMap<String, card::steps::Steps<card::draft::layout::Arranged>>,
    scroll: ScrollHandle,
    /// The limited set's games; none without a set.
    game: Option<Entity<GameView>>,
    _game_events: Option<Subscription>,
    /// The Play library's constructed games; none without a library.
    constructed: Option<Entity<GameView>>,
    _constructed: Option<Subscription>,
    /// Which of the two the Games page shows.
    games_of: sets::Games,
    play: sets::Play,
    /// Constructed's view on the Decks page; none without a library.
    constructed_view: Option<Entity<crate::workspace::Workspace>>,
    /// Its window, once Constructed is mounted.
    window: Option<AnyWindowHandle>,
    /// What each page answers when the window is asked to close
    /// ([`Self::close_checks`]).
    close_checks: Vec<CloseCheck>,
}
impl EventEmitter<DraftEvent> for DraftView {}

impl DraftView {
    /// Adds a page's answer to whether the window may close: one with
    /// something it can't save yet (the deck builder today; a game waiting
    /// on a reply, a draft mid-pick next) says no until it may.
    pub(crate) fn on_close_check(&mut self, check: CloseCheck) {
        self.close_checks.push(check);
    }

    /// The pages' answers, for the window's owner to ask
    /// (`workspace::drafts`, the one handler of the window's close).
    pub(crate) fn close_checks(&self) -> Vec<CloseCheck> {
        self.close_checks.clone()
    }
}

/// A page's answer to whether Play Mode's window may close now: `false`
/// holds the close (the page says why). Asked in order, until one says no.
pub(crate) type CloseCheck = std::rc::Rc<dyn Fn(&mut Window, &mut App) -> bool>;

impl Focusable for DraftView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // Constructed's keys are its workspace's.
        if let Some(view) = self.shown_constructed() {
            return view.focus_handle(cx);
        }
        self.keys.clone()
    }
}

impl DraftView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut view = Self::bare(root, cx);
        view.set_games(cx);
        view.refresh();
        view
    }
    /// The set's view without its games and saved events read: an event's
    /// desk needs neither.
    fn bare(root: PathBuf, cx: &mut Context<Self>) -> Self {
        if !cfg!(test) && crate::agent::models::cached().is_none() {
            // The bots' model menu lists what the CLIs say they have.
            let task = cx.background_spawn(async { crate::agent::models::detect() });
            cx.spawn(async move |this, cx| {
                task.await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        Self {
            pane: None,
            keys: cx.focus_handle(),
            format: Format::Booster,
            sampling: Filter::Human,
            arena_strength: 100,
            explain_offers: false,
            batch: Default::default(),
            order: Default::default(),
            unread: None,
            hover: None,
            edited: Default::default(),
            collapsed: false,
            set: Some(&root)
                .filter(|root| !root.as_os_str().is_empty())
                .and_then(|root| card::project::load_set(root).ok())
                .unwrap_or_default(),
            legacy: Default::default(),
            frozen: Default::default(),
            root,
            page: Page::History,
            history: vec![],
            closed: vec![],
            show_closed: false,
            history_rows: Default::default(),
            closed_rows: Default::default(),
            lobby_rows: Default::default(),
            current: None,
            sources: vec![],
            selected: None,
            preview: None,
            blocked: Default::default(),
            size: 15,
            filter: Filter::Both,
            guided: true,
            local: true,
            bots: None,
            bot_effort: String::new(),
            bot_speed: Default::default(),
            models: None,
            script: None,
            job: None,
            busy: false,
            paused: false,
            epoch: 0,
            error: None,
            notice: String::new(),
            focus: None,
            seat: 0,
            compare: 1,
            pos: 0,
            version: None,
            wants_build: None,
            hand: vec![],
            pointed: Default::default(),
            eyes: Default::default(),
            selecting: Default::default(),
            drawn: Default::default(),
            steps: Default::default(),
            scroll: ScrollHandle::new(),
            game: None,
            _game_events: None,
            constructed: None,
            _constructed: None,
            games_of: Default::default(),
            play: Default::default(),
            constructed_view: None,
            window: None,
            close_checks: Vec::new(),
        }
    }
    fn refresh_translations(&mut self) {
        self.order.forget();
        self.legacy = std::rc::Rc::new(if self.set.locale.is_english() {
            Default::default()
        } else if let Some(d) = &self.current {
            draft::supply::LegacyTranslations::load(&self.root, std::iter::once(&d.deal))
        } else if matches!(self.page, Page::Rank | Page::Analytics) {
            draft::supply::LegacyTranslations::load(&self.root, self.history.iter().map(|d| &d.deal))
        } else {
            Default::default()
        });
    }
    fn shown<'a>(&'a self, d: &'a Draft, id: Id) -> &'a card::Card {
        self.legacy.card(&d.deal, &d.deal.copies[id])
    }
    /// The folder `d`'s cards are drawn from (art, template). Every place
    /// the draft draws or describes a card goes through this and
    /// [`Self::card_set`], never `self.root` or `self.set` directly.
    fn card_root(&self, d: &Draft) -> &Path {
        self.frozen_root(d)
    }
    /// The set settings `d`'s cards are drawn and described with.
    fn card_set(&self, d: &Draft) -> &card::SetMeta {
        self.frozen_set(d)
    }
    fn name(&self, d: &Draft, id: Id) -> String {
        crate::card_names::locale(self.card_set(d)).full_name(self.shown(d, id))
    }
    pub(crate) fn files_changed(
        &mut self,
        paths: &std::collections::HashSet<PathBuf>,
        set: Option<card::SetMeta>,
        cards_changed: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(game) = &self.game {
            game.update(cx, |game, cx| game.files_changed(paths, set.clone(), cx));
        }
        if self.desk_files_changed(paths, &set, cards_changed, cx) {
            return;
        }
        let refresh_text = set.is_some() || cards_changed;
        if let Some(set) = set {
            self.set = set;
        }
        self.refresh_frozen(paths, cx);
        let folder = self.root.join("drafts");
        let logs = paths.iter().any(|p| p.starts_with(&folder) || folder.starts_with(p));
        if let Some(d) = &self.current {
            if logs && !matches!(store::read(&self.root,&d.id),Ok(ref disk) if disk==d) {
                self.job = None;
                self.epoch += 1;
                self.busy = false;
                self.paused = true;
                self.error =
                    Some("Draft changed outside this window. Reopen it from History before continuing.".into());
            }
        } else if logs || self.page == Page::Lobby {
            self.refresh();
            // "Same packs" shows a deal of its own, from no source.
            let replay = self.selected.is_none() && self.preview.is_some();
            if self.page == Page::Lobby
                && self.limited().is_some()
                && !replay
                && (!logs || self.format == Format::Arena || self.preview.is_none())
            {
                self.reselect();
                self.prepare(self.preview.as_ref().map(|d| d.seed));
            }
        }
        if refresh_text || (logs && self.current.is_none()) {
            self.refresh_translations();
        }
        if cards_changed && let Some(d) = &self.current {
            self.edited = play::edits(&self.root, &d.deal);
        }
        cx.notify();
    }
    fn refresh(&mut self) {
        self.sources = setup::sources(&self.root);
        self.unread = None;
        self.order.forget_ranks();
        if self.limited().is_none() {
            self.history.clear();
            self.closed.clear();
            return;
        }
        match store::load(&self.root) {
            Ok(drafts) => (self.closed, self.history) = drafts.into_iter().partition(|d| d.closed),
            Err(e) => {
                eprintln!("mtg-ai-set-creator: the draft history: {e:#}");
                self.unread = Some(analytics::Unread::of(&self.root, &e));
                // The lobby says so where its events would be, the
                // rankings in place of theirs.
                if !matches!(self.page, Page::Lobby | Page::Rank | Page::Analytics) {
                    self.error = Some(
                        "One of the set's saved drafts can't be read, so its draft history isn't shown. You can \
                         still start a new event."
                            .into(),
                    );
                }
            }
        }
    }
    fn navigate(&mut self, page: Page) {
        self.batch = Default::default();
        self.selecting = Default::default();
        self.eyes.reset();
        self.page = page;
        self.scroll = ScrollHandle::new();
        self.focus = None;
        self.hover = None;
        self.pointed = Default::default();
        self.notice.clear();
        self.error = None;
        self.hand.clear();
        self.version = None;
        self.wants_build = None;
        if matches!(
            page,
            Page::Start | Page::History | Page::Lobby | Page::Rank | Page::Analytics | Page::Game | Page::Decks
        ) {
            self.job = None;
            self.epoch += 1;
            self.busy = false;
            self.current = None;
            self.leave_desk();
            self.refresh();
            self.refresh_translations();
        }
        if self.lists_sets() {
            // Read in the background as the page draws ([`Self::reload_home`]).
            self.play.stale = true;
        }
        if page == Page::Lobby {
            self.set_bots(bots::configured());
            self.guided = true;
            self.selected = self.sources.first().cloned();
            self.preview = None;
            if self.limited().is_some() {
                self.prepare(self.new_seed());
            }
        }
    }
    /// The Games page's table.
    #[cfg(test)]
    pub(crate) fn games(&self) -> &Entity<GameView> {
        self.game.as_ref().expect("a limited set")
    }
    /// The limited set's Games page: its saved games and a new game.
    pub(crate) fn open_games(&mut self, cx: &mut Context<Self>) {
        if self.in_pane() {
            return cx.emit(DraftEvent::Games(None));
        }
        let Some(game) = self.game.clone() else { return };
        self.show_games(sets::Games::Limited, cx);
        game.update(cx, |game, _| game.show_home());
    }
    /// A `game:<command>` screenshot step: `open` shows the Games page,
    /// anything else goes to the game table ([`GameView::script`]).
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_game(&mut self, command: &str, cx: &mut Context<Self>) {
        if command == "open" {
            self.open_games(cx);
        } else if let Some(game) = &self.game {
            game.update(cx, |game, cx| game.script(command, cx));
        }
        cx.notify();
    }
    /// A `cgame:<command>` screenshot step: `open` shows the constructed
    /// Games page, anything else goes to its table ([`GameView::script`]).
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_constructed(&mut self, command: &str, cx: &mut Context<Self>) {
        if command == "open" {
            self.open_constructed_games(cx);
        } else if let Some(games) = &self.constructed {
            games.update(cx, |games, cx| games.script(command, cx));
        }
        cx.notify();
    }
    /// A new game with your latest build of the open draft.
    pub(crate) fn play_deck(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let d = self.current.clone().ok_or_else(|| anyhow::anyhow!("Open a draft first."))?;
        ensure!(d.latest(0).is_some(), "Save a build first.");
        if self.in_pane() {
            cx.emit(DraftEvent::Games(Some(d.id)));
            return Ok(());
        }
        let game = self.game.clone().ok_or_else(|| anyhow::anyhow!("Pick a set first."))?;
        self.show_games(sets::Games::Limited, cx);
        game.update(cx, |game, _| game.setup_from_draft(&d));
        Ok(())
    }
    /// The lobby, from a booster file's or print run's Simulate Draft: a
    /// Booster draft of that
    /// booster file, else the set's default source ([`setup::sources`]),
    /// never one print run on its own.
    pub fn setup(&mut self, stem: String, recipe: bool, cx: &mut Context<Self>) {
        self.format = Format::Booster;
        self.navigate(Page::Lobby);
        let source = (stem, recipe);
        if recipe && self.sources.contains(&source) && self.selected.as_ref() != Some(&source) {
            self.selected = Some(source);
            self.prepare(self.new_seed());
        }
        cx.notify();
    }
    // A booster recipe has a deliberate seed. A new Arena should deal new
    // choices even if the set has no history yet. Same offers bypasses this.
    fn new_seed(&self) -> Option<u64> {
        (self.format != Format::Booster).then(|| chrono::Utc::now().timestamp_micros() as u64)
    }
    fn prepare(&mut self, seed: Option<u64>) {
        self.error = None;
        self.batch = Default::default();
        self.preview = None;
        self.blocked = Default::default();
        if self.selected.is_none() {
            self.find_blocked(seed);
        } else if let Some((name, recipe)) = &self.selected {
            let result = match self.format {
                Format::Booster => draft::supply::deal(&self.root, name, *recipe, seed, self.size),
                Format::Sealed => draft::supply::sealed(&self.root, name, *recipe, seed, self.size),
                Format::Arena => draft::supply::arena_with_strength(
                    &self.root,
                    name,
                    *recipe,
                    seed,
                    &self.history,
                    self.sampling,
                    self.arena_strength,
                ),
            };
            match result {
                Ok(d) => self.preview = Some(d),
                Err(_) => self.find_blocked(seed),
            }
        }
    }
    fn changed(&self, cx: &mut Context<Self>) {
        if let Some(d) = &self.current {
            cx.emit(DraftEvent::Changed(format!("drafts/{}.json", d.id)));
        }
    }
    /// The event setup describes, not yet saved: its deal, guide and bots
    /// (with the LLM bots' model, which it keeps to the end).
    fn new_draft(&self) -> Result<Draft> {
        let deal = self.preview.clone().ok_or_else(|| anyhow::anyhow!("There are no packs to start with yet."))?;
        let guide = if self.guided && deal.format == Format::Booster { self.guide(&deal) } else { vec![] };
        // A Sealed or Arena event has no opponents: no bots, no model.
        let local = self.local || deal.seats() == 1;
        let (model, model_key) = if local {
            ("Local".to_owned(), None)
        } else {
            let choice = self.bots.clone().ok_or_else(|| anyhow::anyhow!("Connect an AI before starting."))?;
            (choice.label(None), Some(choice.key()))
        };
        // Only what was picked: the defaults add nothing to the file.
        let effort = (!local && !self.bot_effort.is_empty()).then(|| self.bot_effort.clone());
        let speed = (!local && self.bot_speed != Default::default()).then(|| self.bot_speed.id().to_owned());
        Ok(Draft { id: store::new_id(), deal, local, model, model_key, effort, speed, guide, ..Draft::default() })
    }
    fn start(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let d = self.new_draft()?;
        if let Err(e) = draft::validate(&d) {
            eprintln!("mtg-ai-set-creator: the event isn't valid: {e:#}");
            self.find_blocked(Some(d.deal.seed));
            self.preview = None;
            return Ok(());
        }
        self.deal(d, cx)
    }
    fn activate(&mut self, d: Draft, resuming: bool) {
        self.job = None;
        self.epoch += 1;
        self.busy = false;
        self.paused = resuming && !d.local && (!d.complete() || (1..d.seats()).any(|s| d.latest(s).is_none()));
        self.format = d.deal.format;
        self.collapsed = false;
        self.seat = 0;
        self.compare = 1;
        self.pos = 0;
        self.frozen.want(&d);
        self.navigate(if d.revealed { Page::Results } else { Page::Table });
        self.edited = play::edits(&self.root, &d.deal);
        self.current = Some(d);
        self.refresh_translations();
    }
    /// Changes the open draft and saves it. A change to the deck area is a
    /// step to undo.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Draft) -> Result<()>) -> Result<()> {
        self.on_desk(cx, |v, cx| v.change_here(cx, edit))
    }
    fn change_here(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Draft) -> Result<()>) -> Result<()> {
        let before = self.current.as_ref().map(|d| (d.id.clone(), d.arranged()));
        self.change_unstepped(cx, edit)?;
        if let (Some((id, before)), Some(d)) = (before, &self.current) {
            let after = d.arranged();
            if before != after {
                self.selecting.clear();
            }
            self.steps.entry(id).or_default().did(before, after);
        }
        Ok(())
    }
    /// Undo, or (`redo`) Redo, in the deck area. The picks stay.
    fn step_back(&mut self, redo: bool, cx: &mut Context<Self>) {
        let Some(stepped) = self.on_desk(cx, |v, cx| v.step_here(redo, cx)) else { return };
        self.hand.clear();
        self.selecting.clear();
        match stepped {
            Ok(Some(shift)) => self.eyes.landed(shift.part == 0, shift.columns, shift.rows),
            Ok(None) => {}
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }
    /// The step itself: how far it moved the cards, or `None` with none to
    /// take.
    fn step_here(&mut self, redo: bool, cx: &mut Context<Self>) -> Option<Result<Option<card::steps::Shift>>> {
        let d = self.current.as_ref()?;
        let (id, now) = (d.id.clone(), d.arranged());
        let steps = self.steps.entry(id.clone()).or_default();
        let mut taken = steps.clone();
        let cards = (if redo { taken.redo(&now) } else { taken.undo(&now) })?;
        let arranged = self.change_unstepped(cx, |d| {
            d.arrange(cards);
            Ok(())
        });
        if let Err(e) = arranged {
            return Some(Err(e));
        }
        // Laid out again with the cards picked since.
        if let Some(d) = &self.current {
            taken.rebase(d.arranged(), |_| ());
        }
        let shift = taken.moved();
        self.steps.insert(id, taken);
        Some(Ok(shift))
    }
    fn change_unstepped(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Draft) -> Result<()>) -> Result<()> {
        let old = self.current.as_ref().ok_or_else(|| anyhow::anyhow!("Open a draft first."))?;
        let mut d = old.clone();
        edit(&mut d)?;
        d.repair_layout();
        draft::validate(&d)?;
        ensure!(
            store::read(&self.root, &d.id)? == *old,
            "Another editor changed this draft. Reopen it from History before continuing."
        );
        store::save(&self.root, &d)?;
        self.current = Some(d);
        self.changed(cx);
        Ok(())
    }
    fn choose(&mut self, id: Id, main: bool, cx: &mut Context<Self>) -> Result<()> {
        self.on_desk(cx, |v, cx| v.choose_here(id, main, cx))?;
        self.selecting.clear();
        self.focus = None;
        self.hand.clear();
        self.scroll.set_offset(point(px(0.), px(0.)));
        Ok(())
    }
    /// The pick itself; the bots go on.
    fn choose_here(&mut self, id: Id, main: bool, cx: &mut Context<Self>) -> Result<()> {
        self.change_unstepped(cx, |d| {
            let t = d.turn(0).ok_or_else(|| anyhow::anyhow!("Your pick is already locked."))?;
            d.lock(0, t, id, Source::Human, String::new(), String::new())?;
            if main {
                d.working.main.push(id);
            }
            Ok(())
        })?;
        // No undo takes a pick back: it is in the deck at every step.
        if let Some(d) = &self.current {
            let picked = |at: &mut card::draft::layout::Arranged| {
                if main {
                    at.picked(id);
                }
            };
            self.steps.entry(d.id.clone()).or_default().rebase(d.arranged(), picked);
        }
        self.drive(cx);
        Ok(())
    }
    fn edit_deck(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Build)) -> Result<()> {
        self.hand.clear();
        self.notice.clear();
        let drawn = self.drawn.get();
        self.change(cx, |d| {
            d.adding(drawn, |d| edit(&mut d.working));
            Ok(())
        })
    }
    fn finish(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            ensure!(d.complete(), "Finish drafting before saving a build.");
            let mut b = d.working.clone();
            deck::validate(d, &b)?;
            b.assessment = deck::assess(d, &b);
            d.builds.push(b);
            Ok(())
        })?;
        self.notice = match self.current.as_ref().is_some_and(Draft::has_opponents) {
            true => "Build saved. You can keep editing or reveal the table.",
            false => "Build saved. You can keep editing or play it.",
        }
        .into();
        Ok(())
    }
}

#[cfg(test)]
mod start_tests;
#[cfg(test)]
pub(crate) use tests::sample_copy;
#[cfg(test)]
mod tests;
