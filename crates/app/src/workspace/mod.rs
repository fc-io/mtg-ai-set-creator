//! The window's shell, after Zed's workspace: the file tree in the left
//! dock, one tab per open file in the centre, the agent panel in the right
//! dock and the status bar ([`render`] draws them). It watches the project
//! folder, so files changed outside the app (or by the agent) show at once.

mod agent_rename;
#[cfg(test)]
mod agent_rename_tests;
mod agent_restore;
mod ai_prompts;
mod archive;
mod archive_job;
#[cfg(test)]
mod archive_tests;
mod art_batch;
#[cfg(test)]
mod art_batch_tests;
mod art_batch_view;
mod art_jobs;
mod art_styles;
mod card_commands;
mod duplicate_set;
mod export;
mod file_delete;
mod file_tree;
mod fill_gaps;
mod filters;
mod flag_notes;
mod flags;
mod folders;
mod force_sync;
mod github;
mod goals;
mod history;
mod keyword_rename;
mod keywords;
mod lore;
#[cfg(test)]
mod lore_tests;
mod menu_bar;
#[cfg(test)]
mod menu_bar_tests;
mod menu_state;
mod mse_io;
mod new_set;
mod news;
#[cfg(test)]
mod news_tests;
mod numbering;
mod overview_cards;
mod palette;
mod pane;
mod pane_group;
mod pane_render;
mod panes;
mod print_page;
mod print_runs;
mod quick_fix;
mod render;
pub(crate) mod resize;
pub(crate) mod reviews;
#[cfg(test)]
mod reviews_tests;
pub(crate) mod sample;
mod session;
mod set_symbol;
mod set_views;
#[cfg(test)]
mod set_views_tests;
mod settings;
mod setup;
#[cfg(test)]
mod style_cards_tests;
mod switcher;
mod sync_access;
mod sync_copy;
mod sync_notice;
mod sync_run;
#[cfg(test)]
pub(crate) mod tests;
mod timeline;
mod tree_filter;
mod tree_moves;
mod tree_nav;
#[cfg(test)]
mod typing_tests;
mod virtual_rows;
mod watch;
mod window_menu;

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
use crate::set_overview::SetOverview;

pub use ai_prompts::OpenAiPrompts;
pub use archive::OpenArchive;
pub use art_batch::{DrawAllArtInStyle, GenerateMissingArt};
pub use art_styles::{CopyDefaultArtStyles, OpenArtStyles, WriteArtStyleFromLore};
pub use duplicate_set::DuplicateSet;
pub use export::{ExportCardImages, ExportCockatrice};
pub use filters::{ClearFilters, FocusSearch, OpenFilters};
pub use flags::{ClearFlag, FlagForReview, ReviewFlaggedCards, ShowFlaggedCards};
pub use folders::RenameLegacyFolders;
pub use github::{
    CopySetFolderPath, ForceSync, InvitePeople, OpenFromGitHub, OpenOnGitHub, REVEAL_LABEL, ResolveChanges,
    RevealSetFolder, ShareOnGitHub, SignInToGitHub, SyncNow, TurnOnSyncing, UpdateReadme,
};
pub use goals::EditGoals;
pub use keyword_rename::RenameKeyword;
pub use keywords::{NewKeyword, OpenKeywords};
pub use lore::{
    AddCreatureTypesToLore, AgentCheckLoreConsistency, AgentExpandLorePage, AgentLinkToLore, AgentLoreFlavorText,
    AgentSuggestRelatedLore, DraftLore, NewCreatureType, NewLorePage, ToggleLoreAlwaysForAgent,
};
pub use mse_io::{ExportMse, ImportMse};
pub use new_set::{EjectTemplate, NewSet};
pub use news::OpenNews;
pub use palette::{
    AddArtVersion, AgentArtPromptAndArt, AgentBalanceCheck, AgentFixLints, AgentMakeVariant, AgentSuggestArtPrompt,
    AgentWriteFlavorText, ArchiveCard, DuplicateCard, ExportCardImage, FillSkeletonGaps, GenerateCardArt, GoToFile,
    RenameCard, SuggestDefense, SuggestFlavorText, SuggestLoyalty, SuggestManaCost, SuggestMissingFields, SuggestName,
    SuggestPowerToughness, SuggestRarity, SuggestRulesText, SuggestTypeLine, ToggleCommandPalette,
};
pub use panes::*;
pub use print_page::Print;
pub use print_runs::{NewBoosters, NewPrintRun, OpenPrintRun};
pub use sample::{NewSetFromSample, OpenSampleSet, ResetSampleSet};
pub use session::{load_card_filter, load_skeleton_type, save_card_filter, save_skeleton_type};
pub use set_views::{OpenCards, OpenCreatures, OpenIssues, OpenManaCosts};
pub use settings::{OpenSettings, ToggleCardNames};
pub use setup::{SetUpAi, SetUpGitHub};
pub use switcher::{OpenRecentSet, SwitchSet, register_window};
pub use timeline::OpenHistory;
pub use tree_filter::hidden_card_files;
pub use tree_nav::FocusProjectPanel;
pub use window_menu::{
    BringAllToFront, DOCS_URL, MinimizeWindow, OpenDocs, OpenShortcutsDoc, ShowAbout, SignOutOfGitHub, ZoomWindow,
    init as init_window_menu,
};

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

/// The app's keys; see the README's "Shortcuts". `secondary` is ⌘ on
/// macOS and Ctrl on Windows and Linux (where `cmd` would be the Windows
/// key, whose shortcuts the system takes).
pub fn bind_keys(cx: &mut App) {
    bind_pane_keys(cx);
    crate::selectable::bind_keys(cx);
    // Ctrl shortcuts as Zed's on macOS; elsewhere Ctrl is `secondary`,
    // where ⌃R and ⌃0 would clash with Ctrl+R and Ctrl+0.
    if cfg!(target_os = "macos") {
        cx.bind_keys([KeyBinding::new("ctrl-r", SwitchSet, None), KeyBinding::new("ctrl-0", FocusProjectPanel, None)]);
    }
    cx.bind_keys([
        KeyBinding::new("secondary-b", ToggleLeftDock, None),
        KeyBinding::new("secondary-r", ToggleRightDock, None),
        KeyBinding::new("secondary-e", ToggleCardView, None),
        KeyBinding::new("secondary-shift-k", ToggleCardSidebar, None),
        KeyBinding::new("secondary-shift-f", FlipCard, None),
        // Flag the card for later review (flags.rs).
        KeyBinding::new("secondary-shift-l", FlagForReview, None),
        KeyBinding::new("alt-secondary-right", RotateClockwise, None),
        KeyBinding::new("alt-secondary-left", RotateCounterclockwise, None),
        KeyBinding::new("secondary-w", CloseActiveTab, None),
        KeyBinding::new("secondary-shift-]", ActivateNextTab, None),
        KeyBinding::new("secondary-shift-[", ActivatePreviousTab, None),
        KeyBinding::new("ctrl-tab", ActivateNextTab, None),
        KeyBinding::new("ctrl-shift-tab", ActivatePreviousTab, None),
        KeyBinding::new("secondary-o", OpenFolder, None),
        // The set switcher, as Zed's recent projects (and ⌃R on macOS, below).
        KeyBinding::new("alt-secondary-o", SwitchSet, None),
        KeyBinding::new("secondary-n", NewCard, None),
        KeyBinding::new("secondary-shift-n", NewSet, None),
        KeyBinding::new("secondary-shift-a", FocusAgent, None),
        KeyBinding::new("secondary-shift-e", ExportCockatrice, None),
        KeyBinding::new("secondary-p", Print, None),
        KeyBinding::new("secondary-shift-r", OpenPrintRun, None),
        KeyBinding::new("secondary-shift-o", OpenSetOverview, None),
        // Cards and Issues, beside set.toml in the tree (set_views.rs).
        KeyBinding::new("secondary-shift-c", OpenCards, None),
        KeyBinding::new("secondary-shift-i", OpenIssues, None),
        KeyBinding::new("alt-secondary-c", OpenCreatures, None),
        KeyBinding::new("alt-secondary-m", OpenManaCosts, None),
        KeyBinding::new("alt-secondary-n", OpenNews, None),
        // Set history, as Safari's History.
        KeyBinding::new("secondary-y", OpenHistory, None),
        KeyBinding::new("secondary-=", ZoomIn, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary--", ZoomOut, None),
        KeyBinding::new("secondary-0", ResetZoom, None),
        // The layout overlay (card_tab/overlay.rs): hidden, for tuning.
        // Never Option alone with a printable key: on macOS Option types
        // characters (Option+[ is å on Swedish layouts), which a global
        // binding would take from the text field.
        KeyBinding::new("alt-secondary-shift-l", ToggleLayoutOverlay, None),
        KeyBinding::new("alt-secondary-]", OverlayMoreOpaque, None),
        KeyBinding::new("alt-secondary-[", OverlayLessOpaque, None),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("secondary-m", MinimizeWindow, None),
        // The pickers (palette.rs): Zed's command palette, and go to a
        // file or card (⌘P is Print…).
        KeyBinding::new("secondary-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("secondary-t", GoToFile, None),
        // The file tree (tree_nav.rs), as Zed's project panel (⌃0 on macOS, below).
        KeyBinding::new("down", tree_nav::SelectNextRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("up", tree_nav::SelectPreviousRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("home", tree_nav::SelectFirstRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("end", tree_nav::SelectLastRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("right", tree_nav::ExpandRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("left", tree_nav::CollapseRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("enter", tree_nav::OpenRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("space", tree_nav::PreviewRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("secondary-backspace", tree_nav::ArchiveRow, Some(tree_nav::CONTEXT)),
        KeyBinding::new("escape", tree_nav::FocusEditor, Some(tree_nav::CONTEXT)),
    ]);
}

/// What a tab shows.
#[derive(Clone)]
pub enum TabItem {
    /// A TOML file: a card, or `set.toml`.
    Card(Entity<CardTab>),
    /// An image, such as a card's art.
    Image(PathBuf),
    /// The set page (`set.toml` in the tree): its numbers against its goals.
    Overview(Entity<SetOverview>),
    /// Every card ([`set_views`]).
    Cards(Entity<crate::cards_view::CardsView>),
    /// Every lint and flagged card ([`set_views`]).
    Issues(Entity<crate::issues_view::IssuesView>),
    /// The Creature or Mana cost overview ([`set_views`]).
    Compare(Entity<crate::compare_view::CompareView>),
    /// What the app deleted, to restore ([`archive`]).
    Archive(Entity<crate::archive_view::ArchiveView>),
    /// The cards added, changed and archived, day by day ([`news`]).
    News(Entity<crate::news_view::NewsView>),
    /// The whole set's history ([`timeline`]).
    Timeline(Entity<crate::history_timeline::HistoryTimeline>),
    /// The app's settings ([`settings`]).
    Settings(Entity<crate::settings_view::SettingsView>),
    /// The card filter ([`filters`]).
    Filters(Entity<crate::filters::FiltersView>),
    /// Files changed on both sides of a sync ([`github`]).
    Resolve(Entity<crate::github::resolve::ResolveView>),
    /// Every prompt the app sends to an AI, read-only ([`ai_prompts`]).
    AiPrompts(Entity<crate::ai_prompts::view::AiPromptsView>),
    /// The set's art styles ([`art_styles`]).
    ArtStyles(Entity<crate::art_style_creator::ArtStyleCreator>),
    /// The set's keywords ([`keywords`]).
    Keywords(Entity<crate::keywords_view::KeywordsView>),
    /// What to print, its setup, and Print ([`print_page`]).
    Print(Entity<crate::print_page::PrintPage>),
    /// Connecting an AI or GitHub ([`setup`]).
    Setup(Entity<crate::setup::SetupView>),
}

impl TabItem {
    fn path<'a>(&'a self, cx: &'a App) -> &'a Path {
        match self {
            TabItem::Card(tab) => tab.read(cx).path(),
            TabItem::Image(path) => path,
            TabItem::Overview(overview) => overview.read(cx).path(),
            TabItem::Cards(view) => view.read(cx).path(),
            TabItem::Issues(view) => view.read(cx).path(),
            TabItem::Compare(view) => view.read(cx).path(),
            TabItem::Archive(view) => view.read(cx).path(),
            TabItem::News(view) => view.read(cx).path(),
            TabItem::Timeline(view) => view.read(cx).path(),
            TabItem::Settings(view) => view.read(cx).path(),
            TabItem::Filters(view) => view.read(cx).path(),
            TabItem::Resolve(view) => view.read(cx).path(),
            TabItem::AiPrompts(view) => view.read(cx).path(),
            TabItem::ArtStyles(view) => view.read(cx).path(),
            TabItem::Keywords(view) => view.read(cx).path(),
            TabItem::Print(view) => view.read(cx).path(),
            TabItem::Setup(view) => view.read(cx).path(),
        }
    }
}

pub struct Workspace {
    project: Entity<Project>,
    /// The panes, each a row of tabs ([`pane`]), laid out by `center`
    /// ([`pane_group`]); one until a split.
    panes: Vec<pane::Pane<TabItem>>,
    center: pane_group::PaneGroup,
    active_pane: pane::PaneId,
    next_pane_id: usize,
    /// The pane and file of the tab Open in New Tab added last, in the
    /// background: the next goes after it ([`Self::add_background_tab`]).
    /// Showing a tab ends the run.
    background_run: Option<(pane::PaneId, PathBuf)>,
    /// The docks' and the card sidebar's widths ([`resize`]).
    widths: resize::Widths,
    left_open: bool,
    right_open: bool,
    /// The folders open in the file tree.
    expanded: HashSet<PathBuf>,
    /// The file tree's rows, read again when files change.
    entries: Vec<Entry>,
    /// The file tree's selected row ([`tree_nav`]), which the keys move;
    /// not the active tab's.
    tree_selected: Option<PathBuf>,
    /// The active tab's row the tree last showed ([`Self::reveal_active_tab`]).
    revealed: Option<PathBuf>,
    /// The file tree's rows' focus (they take the keys) and scroll.
    tree_focus: FocusHandle,
    tree_scroll: ScrollHandle,
    /// The file tree's filter box.
    filter: Entity<InputState>,
    /// What the filter matches in every file ([`tree_filter`]).
    search: tree_filter::Index,
    /// The index being read in the background ([`Self::refresh_entries_soon`]).
    search_build: Option<Task<()>>,
    /// The card filter every card view shares ([`filters`]).
    filters: Entity<crate::filters::FilterState>,
    filters_subscription: Option<Subscription>,
    /// The card file being renamed in the tree, and its name input.
    renaming: Option<(PathBuf, Entity<InputState>, Subscription)>,
    /// The folder a row dragged in the tree would drop into
    /// ([`tree_moves`]), and the wait before it opens.
    drop_target: Option<PathBuf>,
    open_on_hover: Option<Task<()>>,
    agent: Entity<AgentPanel>,
    /// Draws new versions of cards' art ([`art_jobs`]).
    art_backend: Arc<dyn crate::art::ArtBackend>,
    art_jobs: Vec<art_jobs::ArtJob>,
    next_art_job: usize,
    /// Moves a stalled run's wait each second while art jobs run.
    art_tick: art_jobs::WaitTick,
    /// "Generate Art for Cards Without Art…" ([`art_batch`]).
    batch: art_batch::BatchState,
    /// "Fill skeleton gaps" and its progress ([`fill_gaps`]).
    fill: fill_gaps::FillState,
    /// Syncing with GitHub and its dialog ([`sync_run`], [`github`]).
    sync: sync_run::SyncState,
    /// The downloadable sample set and its dialog ([`sample`]).
    sample: sample::SampleState,
    /// New Set…, New Set from Sample… or Duplicate Set…'s dialog while it
    /// shows ([`new_set`]).
    set_dialog: Option<Entity<crate::set_dialog::SetDialog>>,
    /// Magic Set Editor import and export, and their dialog ([`mse_io`]).
    mse: mse_io::MseState,
    /// App ▸ About's dialog while it shows ([`window_menu`]).
    about: Option<Entity<crate::about_dialog::AboutDialog>>,
    /// The set's history ([`history`]) and the pending idle commit.
    history: Option<history::SharedHistory>,
    history_idle: Option<Task<()>>,
    /// When the first change not yet committed came.
    history_first_change: Option<std::time::Instant>,
    /// How many items the set's archive holds, for the tree's footer.
    archive_count: usize,
    /// Archiving and restoring in the background, one at a time ([`archive_job`]).
    archive_jobs: archive_job::ArchiveJobs,
    /// The open set's cards, for the set page, Cards, Issues and the tree's
    /// Issues count ([`set_views`]); read when first asked for.
    set_cards: Option<(Entity<crate::set_cards::SetCards>, Subscription)>,
    /// What the menus know of the set's folder.
    menu_facts: menu_state::MenuFacts,
    focus_handle: FocusHandle,
    /// A passing message for the status bar.
    notice: Option<SharedString>,
    _watcher: Option<notify::RecommendedWatcher>,
    _watch_task: Option<Task<()>>,
    /// The pending renumbering of the set's cards ([`numbering`]).
    renumber_idle: Option<Task<()>>,
    renumber_still: card::numbering::Stillness,
    /// The print run Print… and `⌘⇧R` last used ([`print_runs`]).
    last_run: Option<PathBuf>,
    /// The PDF being written, if any ([`print_page::PrintJob`]).
    print_job: Option<print_page::PrintJob>,
    /// Set while [`session`] opens the last session's tabs.
    restoring_session: bool,
    /// A press on empty title bar that moves the window once the mouse
    /// moves (as Zed and forska do).
    title_bar_should_move: bool,
    /// The in-window menu bar on Windows and Linux ([`menu_bar`]).
    menu_bar: menu_bar::MenuBarState,
    /// The set switcher, while it's open ([`switcher`]).
    switcher: Option<Entity<crate::set_switcher::SetSwitcher>>,
    /// The command palette or the go-to picker, while one is open.
    palette: Option<palette::OpenPalette>,
    /// What picked the backends and the overlay's default, to see when a
    /// settings change needs them picked again ([`settings`]).
    agent_fingerprint: String,
    art_fingerprint: String,
    overlay_default: bool,
    /// Card names as last listed: in English ([`crate::card_names`]).
    names_in_english: bool,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(root: PathBuf, backend: Arc<dyn AgentBackend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        let agent = cx.new(|cx| AgentPanel::new(backend, weak, window, cx));
        // The header's model menu: what the default is, and every CLI's
        // models (asked in the background; tests keep off the CLIs).
        if !cfg!(test) {
            let choice = crate::agent::models::default_choice();
            agent.update(cx, |agent, cx| {
                let backend = agent.backend();
                agent.set_backend(backend, Some(choice), cx);
                agent.refresh_models(cx);
            });
        }
        let (filter, filter_subscription) = file_tree::new_filter(window, cx);
        let subscriptions = vec![
            cx.on_app_quit(|this, cx| {
                // The agent's answers are stopped (each chat says so) and
                // every CLI it or the art started is killed: quitting
                // doesn't drop their tasks.
                this.agent.update(cx, |agent, cx| agent.stop_all(cx));
                crate::agent::claude_cli::kill_all();
                this.write_all(cx);
                this.save_session(cx);
                this.archive_jobs.wait_for_running();
                this.commit_history_now(None);
                this.github_quit(cx);
                async {}
            }),
            filter_subscription,
            cx.observe_global_in::<crate::settings::watch::SettingsChanged>(window, |this, window, cx| {
                this.settings_changed(window, cx)
            }),
        ];
        let art_backend = crate::art::choose_backend();
        cx.set_global(crate::card_tab::ArtBackendName(art_backend.name().to_string().into()));
        cx.set_global(crate::card_tab::ArtBackendInfo::of(art_backend.as_ref()));
        cx.set_global(crate::card_tab::ArtStyleChoices::read(&root));
        cx.set_global(crate::agent::AgentBackendName(agent.read(cx).backend_name().into()));
        let mut workspace = Self {
            project: cx.new(|_| Project::open(root.clone())),
            panes: vec![pane::Pane::new(pane::PaneId(0))],
            center: pane_group::PaneGroup::new(pane::PaneId(0)),
            active_pane: pane::PaneId(0),
            next_pane_id: 1,
            background_run: None,
            widths: resize::Widths::default(),
            left_open: true,
            right_open: true,
            expanded: HashSet::new(),
            entries: Vec::new(),
            tree_selected: None,
            revealed: None,
            tree_focus: cx.focus_handle(),
            tree_scroll: ScrollHandle::new(),
            filter,
            search: tree_filter::Index::default(),
            search_build: None,
            filters: cx.new(|_| crate::filters::FilterState::load(&root)),
            filters_subscription: None,
            renaming: None,
            drop_target: None,
            open_on_hover: None,
            agent,
            art_backend,
            art_jobs: Vec::new(),
            next_art_job: 0,
            art_tick: Default::default(),
            batch: Default::default(),
            fill: Default::default(),
            sync: Default::default(),
            sample: Default::default(),
            set_dialog: None,
            mse: Default::default(),
            about: None,
            history: None,
            history_idle: None,
            history_first_change: None,
            archive_count: 0,
            archive_jobs: Default::default(),
            set_cards: None,
            menu_facts: Default::default(),
            focus_handle: cx.focus_handle(),
            notice: None,
            _watcher: None,
            _watch_task: None,
            renumber_idle: None,
            renumber_still: Default::default(),
            last_run: None,
            print_job: None,
            restoring_session: false,
            title_bar_should_move: false,
            menu_bar: menu_bar::MenuBarState::new(cx),
            switcher: None,
            palette: None,
            agent_fingerprint: settings::fingerprint(crate::settings::Key::affects_agent, false),
            art_fingerprint: settings::fingerprint(crate::settings::Key::affects_art, true),
            overlay_default: crate::settings::get_bool(crate::settings::Key::LayoutOverlay),
            names_in_english: crate::card_names::in_english(),
            _subscriptions: subscriptions,
        };
        workspace._subscriptions.push(tree_moves::esc_cancels_drag(cx));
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
        if self.all_items().next().is_some() {
            self.save_session(cx);
        }
        // The last project's edits go in its history before it closes,
        // and to GitHub if it's shared.
        self.archive_jobs.wait_for_running();
        self.commit_history_now(None);
        self.github_project_closing(cx);
        self.history_idle = None;
        // Watcher events name files by their real path (`/private/tmp/…`).
        let root = card::platform::canonical_or_same(&root);
        // The last project's agent reply and art jobs are cancelled.
        let stopped = self.stop_jobs(cx);
        self._watcher = None;
        self._watch_task = None;
        self.renumber_idle = None;
        self.renumber_still = Default::default();
        self.switcher = None;
        self.palette = None;
        self.renaming = None;
        self.reset_panes();
        self.project = cx.new(|_| Project::open(root.clone()));
        self.set_cards = None;
        self.refresh_art_style_choices(cx);
        self.expanded = session::expanded_folders(&root);
        self.tree_selected = None;
        self.revealed = None;
        self.refresh_entries_from(cx);
        self.load_filters(&root, cx);
        self.open_history(&root, cx);
        self.github_project_opened(cx);
        let migrated = self.migrate_pick_order(&root, cx);
        let keywords = self.migrate_keywords(&root, cx);
        let goals = self.migrate_goals(&root, cx);
        let symbol = self.migrate_set_symbol(&root, cx);
        let types = self.migrate_creature_types(&root, cx);
        let told: Vec<String> = [migrated, keywords, goals, symbol, types].into_iter().flatten().collect();
        let migrated = (!told.is_empty()).then(|| told.join(". "));
        self.archive_jobs.clear_queue();
        self.reload_archive_view(cx);
        self.refresh_menu_facts(cx);
        self.watch(window, cx);
        // A set whose numbers are out of order, shared or missing.
        self.schedule_renumber(window, cx);
        self.agent.update(cx, |agent, cx| agent.set_project(root.clone(), cx));
        let title = format!("{} — MTG AI Set Creator", self.project.read(cx).display_name());
        window.set_window_title(&title);
        self.remember_recent(cx);
        self.restore_session(window, cx);
        // With no tab to take them, the keys go to the workspace (`⌃0`, …).
        if self.all_items().next().is_none() {
            self.focus_handle.focus(window, cx);
        }
        self.warm_card_images(window, cx);
        self.notice = migrated.or(stopped).map(Into::into);
        cx.notify();
    }

    /// A set from before print runs: its `pickorder.toml` becomes a print
    /// run (or boosters with their runs); a set from before boosters were
    /// collated from print runs: its `print/*.toml` become print runs and
    /// booster files (`card::print_run::layout_migrate`). The old files go
    /// to the archive, in a history commit of their own (the history is
    /// held meanwhile, so the opening snapshot can't take half of it).
    /// What to tell the user, if anything happened.
    fn migrate_pick_order(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        use card::print_run::{layout_migrate, migrate};
        if !migrate::needed(root) && !layout_migrate::needed(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let mut told = Vec::new();
        match migrate::migrate(root) {
            Ok(Some(migrated)) => told.push(format!(
                "Moved the pick order to {} (pickorder.toml is in the archive)",
                card::paths::rel(root, &migrated.run)
            )),
            Ok(None) => {}
            Err(err) => told.push(format!("Couldn't move the pick order: {err:#}")),
        }
        match layout_migrate::migrate(root) {
            Ok(Some(migrated)) => {
                let mut line = format!(
                    "Moved {} old print run{} to print runs/ and boosters/ (the old files are in the archive)",
                    migrated.archived.len(),
                    if migrated.archived.len() == 1 { "" } else { "s" }
                );
                if let Some(note) = migrated.notes.first() {
                    line.push_str(&format!("; {note}"));
                }
                told.push(line);
            }
            Ok(None) => {}
            Err(err) => told.push(format!("Couldn't move the old print runs: {err:#}")),
        }
        snapshot("Move print runs to print runs/ and boosters/");
        drop(guard);
        self.refresh_entries_from(cx);
        (!told.is_empty()).then(|| told.join(". "))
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

    /// The width a card tab shows its card at (in a pane with room for it).
    fn preview_width(cx: &App) -> Pixels {
        crate::zoom::scaled(crate::card_tab::zoom::BASE_WIDTH, cx)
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
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
        }
    }

    /// Shows `path`'s tab, opening one if there is none: an editor for a
    /// TOML file, a viewer for an image.
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_existing(|tab, cx| tab.path(cx) == path, window, cx) {
            return;
        }
        let Some(item) = self.new_file_item(path.clone(), window, cx) else {
            self.notice = Some(format!("Can't open {} here", path.display()).into());
            cx.notify();
            return;
        };
        self.add_tab(item, window, cx);
    }

    /// Opens a tab on the file at `path` as [`Self::open_path`] would, not
    /// yet in a pane; None for a file it can't show.
    fn new_file_item(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Option<TabItem> {
        if let Some(item) = self.new_virtual_item(&path, window, cx) {
            return Some(item);
        }
        let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
        let item = match ext.as_str() {
            "toml" | "md" | "txt" | "markdown" => {
                let project = self.project.clone();
                TabItem::Card(cx.new(|cx| CardTab::open(path, project, window, cx)))
            }
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => TabItem::Image(path),
            _ => return None,
        };
        if let TabItem::Card(tab) = &item {
            self.watch_card_tab(tab, window, cx);
            let takes = self.art_backend.takes_references();
            let workspace = cx.entity().downgrade();
            tab.update(cx, |tab, cx| {
                tab.set_takes_references(takes, cx);
                tab.set_workspace(workspace);
            });
        }
        Some(item)
    }

    /// Follows a card tab: redraws when it changes and runs its commands.
    fn watch_card_tab(&mut self, tab: &Entity<CardTab>, window: &mut Window, cx: &mut Context<Self>) {
        self._subscriptions.push(cx.observe(tab, |_, _, cx| cx.notify()));
        self._subscriptions.push(cx.subscribe_in(tab, window, |this, tab, command: &CardCommand, window, cx| {
            this.run_card_command(tab.clone(), command, window, cx)
        }));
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
        self.refresh_tree_rows(cx);
        // One still being read would be older than this.
        self.search_build = None;
        self.search = tree_filter::Index::build(&self.root(cx));
    }

    /// The tree's rows read again now, and its search index (which reads
    /// every file, tens of milliseconds in a big set) in the background,
    /// taken in with the filter's facts when it's read; for changes that
    /// come in bursts: the watcher's, an Accept's.
    fn refresh_entries_soon(&mut self, cx: &mut Context<Self>) {
        self.refresh_tree_rows(cx);
        let root = self.root(cx);
        let index = cx.background_spawn(async move { tree_filter::Index::build(&root) });
        // Taking the place of one still being read, whose index is older.
        self.search_build = Some(cx.spawn(async move |this, cx| {
            let index = index.await;
            this.update(cx, |this, cx| {
                this.search_build = None;
                this.search = index;
                this.sync_filter_facts(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The tree's rows read again, but not its search index (which reads
    /// every card): for each step of a batch that ends with
    /// [`Self::refresh_entries_from`].
    fn refresh_tree_rows(&mut self, cx: &App) {
        let root = self.root(cx);
        let expanded = &self.expanded;
        self.entries = set_views::with_virtual_rows(&root, project::entries(&root, &|path| expanded.contains(path)));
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
        let open_lore = self.active_card_tab().and_then(|tab| {
            let tab = tab.read(cx);
            card::lore::is_page(&project.root, tab.path()).then(|| (tab.path().to_path_buf(), tab.text(cx)))
        });
        let open_style = self.active_card_tab().and_then(|tab| {
            let tab = tab.read(cx);
            card::art_styles::is_style_file(tab.path()).then(|| (tab.path().to_path_buf(), tab.text(cx)))
        });
        AgentContext {
            root: project.root.clone(),
            set: project.set.clone(),
            cards,
            active,
            fresh: None,
            open_lore,
            open_style,
            references: Vec::new(),
            versions: Vec::new(),
        }
    }

    /// The card file's text now: its tab's, else the file's.
    pub fn card_text_now(&self, path: &Path, cx: &App) -> String {
        match self.card_tab_for(path, cx) {
            Some(tab) => tab.read(cx).text(cx),
            None => std::fs::read_to_string(path).unwrap_or_default(),
        }
    }

    /// Carries out what the agent's reply asks for, and says what it did.
    pub fn apply_agent_actions(
        &mut self,
        actions: Vec<AgentAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        self.apply_agent_batch(actions, true, window, cx)
    }

    /// [`Self::apply_agent_actions`], opening the first card and lore page
    /// only when `open` (a big answer's later batches open none).
    pub fn apply_agent_batch(
        &mut self,
        actions: Vec<AgentAction>,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        let mut applied = Vec::new();
        let mut lore_opened = !open;
        // Whether a file came: the tree's search index is read again once, after the last.
        let mut created = false;
        // The new cards whose placeholder art is drawn, after the loop.
        let mut placeholders = Vec::new();
        // The first card made, changed or given art opens; the rest are
        // chips, as lore pages are (a tab for each of a dozen new cards
        // would crowd the tabs and slow every change after).
        let mut card_opened = !open;
        // With renames: the changes to files first, by their old paths,
        // then the renames together, then new cards, art and tabs.
        let mut unmade = std::collections::HashMap::new();
        for step in crate::agent::rename::order(actions) {
            let mut action = match step {
                crate::agent::rename::Step::Renames(renames) => {
                    unmade = self.apply_agent_renames(renames, &mut applied, window, cx);
                    continue;
                }
                crate::agent::rename::Step::Action(action) => action,
            };
            crate::agent::rename::repath(&mut action, &|path| unmade.get(path).cloned());
            match action {
                AgentAction::CreateCard { card, art, folder } => {
                    let path = files::create_card_in(&root, &folder, &card)?;
                    self.agent_flag_note_on_disk(&root, &path, cx);
                    placeholders.push(card);
                    self.refresh_tree_rows(cx);
                    created = true;
                    if !std::mem::replace(&mut card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    applied.push(Applied::new("Created", path.clone()));
                    // Its art, on the file it was written to.
                    for n in art {
                        applied.push(self.generate_agent_art(&path, n, false, window, cx)?);
                    }
                }
                AgentAction::UpdateCard { path, text } => {
                    let open = self.card_tab_for(&path, cx);
                    let old = match &open {
                        Some(tab) => tab.read(cx).text(cx),
                        None => std::fs::read_to_string(&path).unwrap_or_default(),
                    };
                    // Worked out before a rename moved its art: keeps it.
                    let text = self.agent_flag_note(&root, &path, card::rename::keep_art(&root, &old, &text), cx);
                    match open {
                        Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                        None => files::atomic_write(&path, &text)?,
                    }
                    if !std::mem::replace(&mut card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    let mut chip = Applied::new("Updated", path);
                    chip.changes = crate::agent::actions::field_changes(&old, &text);
                    chip.before = Some(old);
                    applied.push(chip);
                }
                AgentAction::WriteLore { path, text } => {
                    // The first page written opens; the rest are chips.
                    applied.push(self.write_agent_lore(path, text, !lore_opened, window, cx)?);
                    lore_opened = true;
                    created = true;
                }
                AgentAction::PrintFiles(change) => applied.extend(self.write_agent_print(change, window, cx)?),
                AgentAction::Open(path) => {
                    self.open_path(path.clone(), window, cx);
                    applied.push(Applied::new("Opened", path));
                }
                AgentAction::GenerateArt { path, n } => {
                    let open = !std::mem::replace(&mut card_opened, true);
                    applied.push(self.generate_agent_art(&path, n, open, window, cx)?);
                }
                AgentAction::Rename { .. } => {}
                AgentAction::RestoreArchived { id, .. } => {
                    applied.extend(self.restore_agent_archived(&id, window, cx)?)
                }
            }
        }
        if created {
            self.refresh_entries_soon(cx);
        }
        // The new cards' placeholders, drawn in the background (a few
        // milliseconds each): the cards show them when they come, as any
        // new art.
        let drawn = cx.background_spawn(async move {
            for card in &placeholders {
                crate::agent::actions::draw_placeholder_art(&root, card);
            }
        });
        // The reply is one step in the history, placeholders included.
        let root = self.root(cx);
        match history::describe_reply(&applied, &root) {
            Some(message) => {
                self.write_all(cx);
                self.commit_history_after(drawn, Some(message), cx);
            }
            None => drawn.detach(),
        }
        cx.notify();
        Ok(applied)
    }

    /// Starts the agent's request for `n` versions of the art of the card
    /// at `path`, opens the card if `open`, and returns its chip.
    fn generate_agent_art(
        &mut self,
        path: &Path,
        n: u32,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Applied> {
        self.generate_art(path, n, window, cx)?;
        if open {
            self.open_path(path.to_path_buf(), window, cx);
        }
        let mut chip = Applied::new("Generating art for", path.to_path_buf());
        chip.changes = vec![format!("{n} image{} with {}", if n == 1 { "" } else { "s" }, self.art_backend.name())];
        Ok(chip)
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
