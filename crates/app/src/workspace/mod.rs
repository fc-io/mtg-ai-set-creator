//! The window's shell, after Zed's workspace: the file tree in the left
//! dock, one tab per open file in the centre, the agent panel in the right
//! dock and the status bar ([`render`] draws them). It watches the project
//! folder, so files changed outside the app (or by the agent) show at once.

mod archive;
mod art_batch;
mod art_batch_view;
mod art_jobs;
mod card_commands;
mod export;
mod file_delete;
mod file_tree;
mod filters;
mod folders;
mod goals;
mod history;
mod new_set;
mod palette;
mod pick_order;
mod render;
mod session;
mod settings;
mod switcher;
mod timeline;
mod tree_filter;
mod tree_nav;
mod watch;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::{Card, project as files};
use gpui_kit::component::input::InputState;
use gpui_kit::*;

use crate::agent::panel::AgentPanel;
use crate::agent::{AgentAction, AgentBackend, AgentContext, Applied};
use crate::card_tab::{CardCommand, CardTab};
use crate::project::{self, Entry, Project};
use crate::set_overview::{OverviewEvent, SetOverview};

pub use archive::OpenArchive;
pub use art_batch::GenerateMissingArt;
pub use export::{ExportCardImages, ExportCockatrice};
pub use filters::{ClearFilters, FocusSearch, OpenFilters};
pub use folders::RenameLegacyFolders;
pub use new_set::{EjectTemplate, NewSet};
pub use palette::{
    AddArtVersion, AgentArtPromptAndArt, AgentBalanceCheck, AgentFixLints, AgentMakeVariant, AgentSuggestArtPrompt,
    AgentWriteFlavorText, ArchiveCard, DuplicateCard, ExportCardImage, FillSkeletonGaps, GenerateCardArt, GoToFile,
    RenameCard, RenumberCards, SuggestDefense, SuggestFlavorText, SuggestLoyalty, SuggestManaCost,
    SuggestMissingFields, SuggestName, SuggestPowerToughness, SuggestRarity, SuggestRulesText, SuggestTypeLine,
    ToggleCommandPalette,
};
pub use pick_order::{OpenPickOrder, Print};
pub use session::{load_card_filter, save_card_filter};
pub use settings::OpenSettings;
pub use switcher::{OpenRecentSet, SwitchSet, register_window};
pub use timeline::OpenHistory;
pub use tree_nav::FocusProjectPanel;

actions!(
    workspace,
    [
        ToggleLeftDock,
        ToggleRightDock,
        ToggleCardView,
        ToggleCardSidebar,
        FlipCard,
        RotateClockwise,
        RotateCounterclockwise,
        CloseActiveTab,
        ActivateNextTab,
        ActivatePreviousTab,
        OpenFolder,
        NewCard,
        FocusAgent,
        OpenSetOverview,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        ToggleLayoutOverlay,
        OverlayMoreOpaque,
        OverlayLessOpaque,
        Quit,
    ]
);

/// The app's keys; see the README's "Shortcuts".
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-b", ToggleLeftDock, None),
        KeyBinding::new("cmd-r", ToggleRightDock, None),
        KeyBinding::new("cmd-e", ToggleCardView, None),
        KeyBinding::new("cmd-shift-k", ToggleCardSidebar, None),
        KeyBinding::new("cmd-shift-f", FlipCard, None),
        KeyBinding::new("alt-cmd-right", RotateClockwise, None),
        KeyBinding::new("alt-cmd-left", RotateCounterclockwise, None),
        KeyBinding::new("cmd-w", CloseActiveTab, None),
        KeyBinding::new("cmd-shift-]", ActivateNextTab, None),
        KeyBinding::new("cmd-shift-[", ActivatePreviousTab, None),
        KeyBinding::new("ctrl-tab", ActivateNextTab, None),
        KeyBinding::new("ctrl-shift-tab", ActivatePreviousTab, None),
        KeyBinding::new("cmd-o", OpenFolder, None),
        // The set switcher, as Zed's recent projects.
        KeyBinding::new("ctrl-r", SwitchSet, None),
        KeyBinding::new("alt-cmd-o", SwitchSet, None),
        KeyBinding::new("cmd-n", NewCard, None),
        KeyBinding::new("cmd-shift-n", NewSet, None),
        KeyBinding::new("cmd-shift-a", FocusAgent, None),
        KeyBinding::new("cmd-shift-e", ExportCockatrice, None),
        KeyBinding::new("cmd-p", Print, None),
        KeyBinding::new("cmd-shift-r", OpenPickOrder, None),
        KeyBinding::new("cmd-shift-o", OpenSetOverview, None),
        // Set history, as Safari's History.
        KeyBinding::new("cmd-y", OpenHistory, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ResetZoom, None),
        // The layout overlay (card_tab/overlay.rs): hidden, for tuning.
        KeyBinding::new("alt-cmd-shift-l", ToggleLayoutOverlay, None),
        KeyBinding::new("alt-]", OverlayMoreOpaque, None),
        KeyBinding::new("alt-[", OverlayLessOpaque, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
        // The pickers (palette.rs): Zed's command palette, and go to a
        // file or card (⌘P is Print…).
        KeyBinding::new("cmd-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("cmd-t", GoToFile, None),
        // The file tree (tree_nav.rs), as Zed's project panel.
        KeyBinding::new("ctrl-0", FocusProjectPanel, None),
        KeyBinding::new("down", tree_nav::SelectNextRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("up", tree_nav::SelectPreviousRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("home", tree_nav::SelectFirstRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("end", tree_nav::SelectLastRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("right", tree_nav::ExpandRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("left", tree_nav::CollapseRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("enter", tree_nav::OpenRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("space", tree_nav::PreviewRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("cmd-backspace", tree_nav::ArchiveRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("escape", tree_nav::FocusEditor, Some(tree_nav::CONTEXT)),
    ]);
}

/// What a tab shows.
pub enum TabItem {
    /// A TOML file: a card, or `set.toml`.
    Card(Entity<CardTab>),
    /// An image, such as a card's art.
    Image(PathBuf),
    /// The set overview: its numbers and every card.
    Overview(Entity<SetOverview>),
    /// What the app deleted, to restore ([`archive`]).
    Archive(Entity<crate::archive_view::ArchiveView>),
    /// The whole set's history ([`timeline`]).
    Timeline(Entity<crate::history_timeline::HistoryTimeline>),
    /// The app's settings ([`settings`]).
    Settings(Entity<crate::settings_view::SettingsView>),
    /// The card filter ([`filters`]).
    Filters(Entity<crate::filters::FiltersView>),
}

impl TabItem {
    fn path<'a>(&'a self, cx: &'a App) -> &'a Path {
        match self {
            TabItem::Card(tab) => tab.read(cx).path(),
            TabItem::Image(path) => path,
            TabItem::Overview(overview) => overview.read(cx).path(),
            TabItem::Archive(view) => view.read(cx).path(),
            TabItem::Timeline(view) => view.read(cx).path(),
            TabItem::Settings(view) => view.read(cx).path(),
            TabItem::Filters(view) => view.read(cx).path(),
        }
    }
}

pub struct Workspace {
    project: Entity<Project>,
    tabs: Vec<TabItem>,
    active: usize,
    left_open: bool,
    right_open: bool,
    /// The folders open in the file tree.
    expanded: HashSet<PathBuf>,
    /// The file tree's rows, read again when files change.
    entries: Vec<Entry>,
    /// The file tree's selected row ([`tree_nav`]), which the keys move;
    /// not the active tab's.
    tree_selected: Option<PathBuf>,
    /// The file tree's rows' focus (they take the keys) and scroll.
    tree_focus: FocusHandle,
    tree_scroll: ScrollHandle,
    /// The file tree's filter box.
    filter: Entity<InputState>,
    /// What the filter matches in every file ([`tree_filter`]).
    search: tree_filter::Index,
    /// The card filter every card view shares ([`filters`]).
    filters: Entity<crate::filters::FilterState>,
    filters_subscription: Option<Subscription>,
    /// The card file being renamed in the tree, and its name input.
    renaming: Option<(PathBuf, Entity<InputState>, Subscription)>,
    agent: Entity<AgentPanel>,
    /// Draws new versions of cards' art ([`art_jobs`]).
    art_backend: Arc<dyn crate::art::ArtBackend>,
    art_jobs: Vec<art_jobs::ArtJob>,
    next_art_job: usize,
    /// "Generate Art for Cards Without Art…" ([`art_batch`]).
    batch: art_batch::BatchState,
    /// The set's history ([`history`]) and the pending idle commit.
    history: Option<history::SharedHistory>,
    history_idle: Option<Task<()>>,
    /// When the first change not yet committed came.
    history_first_change: Option<std::time::Instant>,
    /// How many items the set's archive holds, for the tree's footer.
    archive_count: usize,
    focus_handle: FocusHandle,
    /// A passing message for the status bar.
    notice: Option<SharedString>,
    _watcher: Option<notify::RecommendedWatcher>,
    _watch_task: Option<Task<()>>,
    /// The card files (names without `.toml`) seen so far, so new ones
    /// can be added to the pick order ([`pick_order`]).
    known_cards: HashSet<String>,
    /// Set while [`session`] opens the last session's tabs.
    restoring_session: bool,
    /// A press on empty title bar that moves the window once the mouse
    /// moves (as Zed and forska do).
    title_bar_should_move: bool,
    /// The set switcher, while it's open ([`switcher`]).
    switcher: Option<Entity<crate::set_switcher::SetSwitcher>>,
    /// The command palette or the go-to picker, while one is open.
    palette: Option<palette::OpenPalette>,
    /// What picked the backends and the overlay's default, to see when a
    /// settings change needs them picked again ([`settings`]).
    agent_fingerprint: String,
    art_fingerprint: String,
    overlay_default: bool,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(root: PathBuf, backend: Arc<dyn AgentBackend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        let agent = cx.new(|cx| AgentPanel::new(backend, weak, window, cx));
        let (filter, filter_subscription) = file_tree::new_filter(window, cx);
        let subscriptions = vec![
            cx.on_app_quit(|this, cx| {
                this.write_all(cx);
                this.save_session(cx);
                this.commit_history_now(None);
                async {}
            }),
            filter_subscription,
            cx.observe_global_in::<crate::settings::watch::SettingsChanged>(window, |this, window, cx| {
                this.settings_changed(window, cx)
            }),
        ];
        let art_backend = crate::art::choose_backend();
        cx.set_global(crate::card_tab::ArtBackendName(art_backend.name().to_string().into()));
        cx.set_global(crate::agent::AgentBackendName(agent.read(cx).backend_name().into()));
        let mut workspace = Self {
            project: cx.new(|_| Project::open(root.clone())),
            tabs: Vec::new(),
            active: 0,
            left_open: true,
            right_open: true,
            expanded: HashSet::new(),
            entries: Vec::new(),
            tree_selected: None,
            tree_focus: cx.focus_handle(),
            tree_scroll: ScrollHandle::new(),
            filter,
            search: tree_filter::Index::default(),
            filters: cx.new(|_| crate::filters::FilterState::load(&root)),
            filters_subscription: None,
            renaming: None,
            agent,
            art_backend,
            art_jobs: Vec::new(),
            next_art_job: 0,
            batch: Default::default(),
            history: None,
            history_idle: None,
            history_first_change: None,
            archive_count: 0,
            focus_handle: cx.focus_handle(),
            notice: None,
            _watcher: None,
            _watch_task: None,
            known_cards: HashSet::new(),
            restoring_session: false,
            title_bar_should_move: false,
            switcher: None,
            palette: None,
            agent_fingerprint: settings::fingerprint(crate::settings::Key::affects_agent, false),
            art_fingerprint: settings::fingerprint(crate::settings::Key::affects_art, true),
            overlay_default: crate::settings::get_bool(crate::settings::Key::LayoutOverlay),
            _subscriptions: subscriptions,
        };
        workspace.open_project(root, window, cx);
        workspace
    }

    /// Shows the project at `root`: its tree with the folders open last
    /// time (at first only `card/`), and the tabs it had open last time ([`session`]); closes the
    /// one before cleanly ([`switcher`]): its edits written, its tabs
    /// remembered, its history committed, its watcher, agent reply and art
    /// jobs stopped.
    pub fn open_project(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        if !self.tabs.is_empty() {
            self.save_session(cx);
        }
        // The last project's edits go in its history before it closes.
        self.commit_history_now(None);
        self.history_idle = None;
        // Watcher events name files by their real path (`/private/tmp/…`).
        let root = root.canonicalize().unwrap_or(root);
        // The last project's agent reply and art jobs are cancelled.
        let stopped = self.stop_jobs(cx);
        self._watcher = None;
        self._watch_task = None;
        self.switcher = None;
        self.palette = None;
        self.renaming = None;
        self.tabs.clear();
        self.active = 0;
        self.project = cx.new(|_| Project::open(root.clone()));
        self.expanded = session::expanded_folders(&root);
        self.tree_selected = None;
        self.refresh_entries_from(cx);
        self.load_filters(&root, cx);
        self.open_history(&root, cx);
        self.archive_count = card::archive::Archive::new(&root).list().len();
        self.watch(window, cx);
        self.remember_cards(cx);
        self.agent.update(cx, |agent, cx| agent.set_project(root.clone(), cx));
        let title = format!("{} — MTG AI Set Creator", self.project.read(cx).display_name());
        window.set_window_title(&title);
        self.remember_recent(cx);
        self.restore_session(window, cx);
        // With no tab to take them, the keys go to the workspace (`⌃0`, …).
        if self.tabs.is_empty() {
            self.focus_handle.focus(window, cx);
        }
        self.warm_card_images(window, cx);
        self.notice = stopped.map(Into::into);
        cx.notify();
    }

    /// Draws and loads the set's card images in the background at the
    /// preview's size, so cards show at once when opened
    /// ([`crate::card_image::warm`]).
    pub(super) fn warm_card_images(&self, window: &Window, cx: &mut Context<Self>) {
        let (root, set) = {
            let project = self.project.read(cx);
            (project.root.clone(), project.set.clone())
        };
        crate::card_image::warm(root, set, Self::preview_width(cx), window.scale_factor(), cx);
    }

    /// The width a card tab shows its card at.
    fn preview_width(cx: &App) -> Pixels {
        crate::card_tab::zoom::BASE_WIDTH * crate::card_tab::zoom::get(cx)
    }

    /// Starts making the image of the card at `path` at the preview's size,
    /// so it shows in the tab's first frame if it's opened.
    pub(super) fn prefetch_card(&self, path: &Path, window: &Window, cx: &mut Context<Self>) {
        let (root, set) = {
            let project = self.project.read(cx);
            (project.root.clone(), project.set.clone())
        };
        crate::card_image::prefetch_file(path, &set, &root, Self::preview_width(cx), window.scale_factor(), cx);
    }

    /// The project folder.
    #[cfg_attr(not(feature = "screenshot"), allow(dead_code))]
    pub fn root_path(&self, cx: &App) -> PathBuf {
        self.root(cx)
    }

    fn root(&self, cx: &App) -> PathBuf {
        self.project.read(cx).root.clone()
    }

    /// Writes every tab's edits not yet written.
    fn write_all(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let TabItem::Card(tab) = tab {
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
        }
    }

    /// Shows `path`'s tab, opening one if there is none: an editor for a
    /// TOML file, a viewer for an image.
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path(cx) == path) {
            self.activate(ix, window, cx);
            return;
        }
        let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
        let item = match ext.as_str() {
            "toml" | "md" | "txt" | "markdown" => {
                let project = self.project.clone();
                TabItem::Card(cx.new(|cx| CardTab::open(path, project, window, cx)))
            }
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => TabItem::Image(path),
            _ => {
                self.notice = Some(format!("Can't open {} here", path.display()).into());
                cx.notify();
                return;
            }
        };
        if let TabItem::Card(tab) = &item {
            self._subscriptions.push(cx.observe(tab, |_, _, cx| cx.notify()));
            self._subscriptions.push(cx.subscribe_in(tab, window, |this, tab, command: &CardCommand, window, cx| {
                this.run_card_command(tab.clone(), command, window, cx)
            }));
        }
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        let is_card = matches!(item, TabItem::Card(_));
        self.tabs.insert(at, item);
        if is_card {
            self.sync_art_jobs(cx);
            self.sync_history(cx);
        }
        self.activate(at, window, cx);
    }

    /// Shows the set overview, opening its tab if it isn't open.
    pub fn open_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| matches!(tab, TabItem::Overview(_))) {
            self.activate(ix, window, cx);
            return;
        }
        let overview = cx.new(|cx| SetOverview::new(self.project.clone(), self.filters.clone(), window, cx));
        self._subscriptions.push(cx.subscribe_in(&overview, window, |this, _, event: &OverviewEvent, window, cx| {
            match event {
                OverviewEvent::Open(path) => this.open_path(path.clone(), window, cx),
                OverviewEvent::EditSet => {
                    let path = this.root(cx).join(files::SET_FILE);
                    this.open_path(path, window, cx)
                }
                OverviewEvent::Renumber => this.renumber_cards(window, cx),
                OverviewEvent::FillGaps => this.fill_skeleton_gaps(window, cx),
                OverviewEvent::MissingArt => this.open_missing_art(cx),
                OverviewEvent::PickOrder => this.open_pick_order(window, cx),
                OverviewEvent::Print => this.print(&Print, window, cx),
                OverviewEvent::Goals(edit, resolved) => this.edit_goals(edit, resolved, window, cx),
            }
        }));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, TabItem::Overview(overview));
        self.activate(at, window, cx);
    }

    /// Gives every card a collector number by colour (white, blue, black,
    /// red, green, multicolor, colourless, artifacts, lands), then name,
    /// changing only the `collector_number` line of each file.
    fn renumber_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let cards = SetOverview::read_cards(&self.root(cx));
        let numbers =
            card::stats::assign_collector_numbers(&cards.iter().map(|(_, card)| card.clone()).collect::<Vec<_>>());
        let mut changed = 0;
        for ((path, card), number) in cards.iter().zip(numbers) {
            if card.collector_number.as_deref() == Some(number.as_str()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(path) else { continue };
            let text = files::set_string_field(&text, "collector_number", &number);
            let open = self.tabs.iter().find_map(|tab| match tab {
                TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
                _ => None,
            });
            match open {
                Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                None => {
                    if let Err(err) = files::atomic_write(path, &text) {
                        self.notice = Some(format!("Couldn't renumber {}: {err}", path.display()).into());
                        continue;
                    }
                }
            }
            changed += 1;
        }
        self.notice = Some(format!("Renumbered {changed} of {} cards", cards.len()).into());
        cx.notify();
    }

    /// Asks the agent for new cards for the set's biggest skeleton gaps.
    fn fill_skeleton_gaps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let cards = SetOverview::read_cards(&self.root(cx));
        let set = self.project.read(cx).set.clone();
        let report = card::design::Report::of(&set, cards.iter().map(|(_, card)| card));
        let gaps = report.gaps();
        let missing: i64 = gaps.iter().map(|gap| gap.missing().max(0)).sum();
        if missing == 0 {
            self.notice = Some("The skeleton has no gaps".into());
            cx.notify();
            return;
        }
        let count = missing.clamp(1, 5);
        let prompt = format!(
            "Fill skeleton gaps: propose {count} new cards for the biggest gaps between the set and its goals, \
             as create_card actions. Fit the set's archetypes (tag each card's `archetype`), the colour pie and \
             New World Order at common. The goals:\n{}\nThe biggest gaps:\n{}",
            card::design::goals_summary(&report.targets),
            card::design::gap_summary(&gaps, 8)
        );
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.ask(&prompt, window, cx));
        cx.notify();
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(TabItem::Card(previous)) = self.tabs.get(self.active)
            && self.active != ix
        {
            previous.update(cx, |tab, cx| tab.write_now(cx));
        }
        self.active = ix.min(self.tabs.len().saturating_sub(1));
        self.focus_active_tab(window, cx);
        self.save_session(cx);
        cx.notify();
    }

    /// Gives the keys to the active tab: its editor in the TOML view, else
    /// the workspace's.
    fn focus_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tabs.get(self.active) {
            Some(TabItem::Card(tab)) if tab.read(cx).view() == crate::card_tab::CardView::Toml => {
                tab.read(cx).focus_handle(cx).focus(window, cx);
            }
            _ => self.focus_handle.focus(window, cx),
        }
        cx.notify();
    }

    fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        if let TabItem::Card(tab) = &self.tabs[ix] {
            tab.update(cx, |tab, cx| tab.write_now(cx));
        }
        self.tabs.remove(ix);
        let active = if ix < self.active || self.active >= self.tabs.len() {
            self.active.saturating_sub(1)
        } else {
            self.active
        };
        self.active = active;
        self.activate(active, window, cx);
    }

    fn active_card_tab(&self) -> Option<&Entity<CardTab>> {
        match self.tabs.get(self.active)? {
            TabItem::Card(tab) => Some(tab),
            TabItem::Image(_)
            | TabItem::Overview(_)
            | TabItem::Archive(_)
            | TabItem::Timeline(_)
            | TabItem::Settings(_)
            | TabItem::Filters(_) => None,
        }
    }

    /// Zooms the active tab's card preview (every card tab's) or the
    /// pick order's print preview.
    fn zoom_preview(&mut self, zoom: fn(f32) -> f32, cx: &mut Context<Self>) {
        let Some(tab) = self.active_card_tab().cloned() else { return };
        if !tab.read(cx).zooms() {
            return;
        }
        let factor = zoom(tab.read(cx).zoom(cx));
        tab.update(cx, |tab, cx| tab.set_zoom(factor, cx));
    }

    fn toggle_expanded(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
        self.save_session(cx);
        self.refresh_entries_from(cx);
        cx.notify();
    }

    fn refresh_entries_from(&mut self, cx: &App) {
        let root = self.root(cx);
        let expanded = &self.expanded;
        self.entries = project::entries(&root, &|path| expanded.contains(path));
        self.search = tree_filter::Index::build(&root);
    }

    /// What the agent knows: the set, its cards and the active card.
    pub fn agent_context(&self, cx: &App) -> AgentContext {
        let project = self.project.read(cx);
        let cards = files::card_files(&project.root)
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                Some((path, Card::from_toml(&text).ok()?))
            })
            .collect();
        let active = self.active_card_tab().and_then(|tab| {
            let tab = tab.read(cx);
            tab.is_card().then(|| (tab.path().to_path_buf(), tab.text(cx)))
        });
        AgentContext { root: project.root.clone(), set: project.set.clone(), cards, active, fresh: None }
    }

    /// Carries out what the agent's reply asks for, and says what it did.
    pub fn apply_agent_actions(
        &mut self,
        actions: Vec<AgentAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        let mut applied = Vec::new();
        for action in actions {
            match action {
                AgentAction::CreateCard(card) => {
                    let path = files::create_card(&root, &card)?;
                    self.refresh_entries_from(cx);
                    self.open_path(path.clone(), window, cx);
                    applied.push(Applied::new("Created", path));
                }
                AgentAction::UpdateCard { path, text } => {
                    let open = self.tabs.iter().find_map(|tab| match tab {
                        TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
                        _ => None,
                    });
                    let old = match &open {
                        Some(tab) => tab.read(cx).text(cx),
                        None => std::fs::read_to_string(&path).unwrap_or_default(),
                    };
                    match open {
                        Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                        None => files::atomic_write(&path, &text)?,
                    }
                    self.open_path(path.clone(), window, cx);
                    let mut chip = Applied::new("Updated", path);
                    chip.changes = crate::agent::actions::field_changes(&old, &text);
                    chip.before = Some(old);
                    applied.push(chip);
                }
                AgentAction::Open(path) => {
                    self.open_path(path.clone(), window, cx);
                    applied.push(Applied::new("Opened", path));
                }
                AgentAction::GenerateArt { path, n } => {
                    self.generate_art(&path, n, window, cx)?;
                    self.open_path(path.clone(), window, cx);
                    let mut chip = Applied::new("Generating art for", path);
                    chip.changes =
                        vec![format!("{n} image{} with {}", if n == 1 { "" } else { "s" }, self.art_backend.name())];
                    applied.push(chip);
                }
            }
        }
        // The reply is one step in the history.
        if let Some(message) = history::describe_reply(&applied, &root) {
            self.write_all(cx);
            self.commit_history(Some(message), cx);
        }
        cx.notify();
        Ok(applied)
    }

    fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Set".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(root) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.switch_to(root, window, cx)).ok();
        })
        .detach();
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
