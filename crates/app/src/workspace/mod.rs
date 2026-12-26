//! The window's shell, after Zed's workspace: the file tree in the left
//! dock, one tab per open file in the center, the agent panel in the right
//! dock and the status bar ([`render`] draws them). It watches the project
//! folder, so files changed outside the app (or by the agent) show at once.

mod agent_apply;
mod agent_rename;
#[cfg(test)]
mod agent_rename_tests;
mod agent_restore;
mod ai_prompts;
mod archive;
mod archive_job;
#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod art_backend_tests;
mod art_batch;
#[cfg(test)]
mod art_batch_tests;
mod art_batch_view;
mod art_jobs;
mod art_styles;
mod card_commands;
mod closed_tabs;
#[cfg(test)]
mod closed_tabs_tests;
mod drafts;
mod duplicate_set;
mod export;
mod file_delete;
mod file_tree;
mod file_tree_row;
mod file_tree_view;
mod fill_gaps;
#[cfg(test)]
mod filter_bar_tests;
mod filters;
mod finder;
mod finder_rank;
mod flag_notes;
mod flags;
mod folders;
mod force_sync;
mod github;
mod goals;
mod history;
#[cfg(test)]
mod history_tabs_tests;
mod keyword_rename;
mod keywords;
mod licenses;
#[cfg(test)]
mod link_routes_tests;
mod links;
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
#[cfg(test)]
mod no_ai_tests;
mod numbering;
#[cfg(test)]
mod outside_art_tests;
mod overview_cards;
mod palette;
pub(crate) mod pane;
pub(crate) mod pane_group;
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
mod set_lock;
mod set_symbol;
mod set_views;
#[cfg(test)]
mod set_views_tests;
mod settings;
mod setup;
#[cfg(test)]
mod status_bar_tests;
#[cfg(test)]
mod style_cards_tests;
#[cfg(test)]
mod style_windows_tests;
mod switcher;
mod sync_access;
mod sync_copy;
mod sync_notice;
mod sync_run;
#[cfg(test)]
pub(crate) mod tests;
mod timeline;
#[cfg(test)]
mod tree_cache_tests;
pub(crate) mod tree_filter;
mod tree_moves;
mod tree_nav;
#[cfg(test)]
mod tree_nav_tests;
mod tree_rename;
#[cfg(test)]
mod tree_rows_tests;
#[cfg(test)]
mod tree_scroll_tests;
#[cfg(test)]
mod typing_tests;
#[cfg(test)]
mod view_cache_tests;
#[cfg(test)]
mod views_tests;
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
use crate::agent::{AgentBackend, AgentContext, Applied};
use crate::card_tab::{CardCommand, CardTab};
use crate::project::{self, Entry, Project};
use crate::set_overview::SetOverview;

pub use ai_prompts::OpenAiPrompts;
pub use archive::OpenArchive;
pub use art_batch::{DrawAllArtInStyle, GenerateMissingArt};
pub use art_styles::{CopyDefaultArtStyles, OpenArtStyles, WriteArtStyleFromLore};
pub(crate) use drafts::draft_menus;
#[cfg(feature = "screenshot")]
pub(crate) use drafts::{open_play_mode, play_mode};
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
pub use keywords::{NewCardType, NewKeyword, OpenKeywords};
pub use licenses::OpenLicenses;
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
    RenameCard, SuggestCounter, SuggestDefense, SuggestFlavorText, SuggestLoyalty, SuggestManaCost,
    SuggestMissingFields, SuggestName, SuggestPowerToughness, SuggestRarity, SuggestRulesText, SuggestTypeLine,
    ToggleCommandPalette,
};
pub use panes::*;
pub use print_page::Print;
pub use print_runs::{NewBoosters, NewPrintRun, OpenPrintRun};
pub use sample::{NewSetFromSample, OpenSampleSet, ResetSampleSet};
pub use session::{load_card_filter, load_skeleton_type, save_card_filter, save_skeleton_type};
pub use set_views::{
    OpenCards, OpenCreatures, OpenDrafts, OpenIssues, OpenManaCosts, OpenPlayConstructed, OpenPlayLimited,
};
pub use settings::{OpenSettings, ToggleCardNames};
pub use setup::{SetUpAi, SetUpGitHub};
pub use switcher::{OpenRecentSet, SwitchSet};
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
    drafts::bind_keys(cx);
    // The file tree, as Zed's project panel (⌃0 on macOS, below).
    tree_nav::bind_keys(cx);
    crate::selectable::bind_keys(cx);
    crate::textarea_keys::bind_keys(cx);
    cx.bind_keys([KeyBinding::new("ctrl-space", gpui_kit::component::input::ShowCompletions, Some("TomlEditor"))]);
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
        KeyBinding::new("alt-secondary-shift-p", Print, None),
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
        // The pickers: Zed's command palette, Go to File (finder.rs; ⌘T too).
        KeyBinding::new("secondary-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("secondary-t", GoToFile, None),
        KeyBinding::new("secondary-p", GoToFile, None),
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
    /// The app's license and its open-source credits ([`licenses`]).
    Licenses(Entity<crate::licenses_view::LicensesView>),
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
            TabItem::Licenses(view) => view.read(cx).path(),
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
    /// The tabs closed last, for Reopen Closed Tab ([`closed_tabs`]).
    closed_tabs: closed_tabs::ClosedTabs,
    /// The docks' and the card sidebar's widths ([`resize`]).
    widths: resize::Widths,
    left_open: bool,
    right_open: bool,
    /// The folders open in the file tree.
    expanded: HashSet<PathBuf>,
    /// The file tree's rows, read again when files change.
    entries: Vec<Entry>,
    /// The set's card files ([`Self::card_count`]).
    card_count: usize,
    /// The file tree's selected row ([`tree_nav`]), which the keys move;
    /// not the active tab's.
    tree_selected: Option<PathBuf>,
    /// The active tab's row the tree last showed ([`Self::reveal_active_tab`]).
    revealed: Option<PathBuf>,
    /// The file tree's rows' focus (they take the keys) and scroll.
    tree_focus: FocusHandle,
    /// The tree's rows as a `list`, which lays out only those in view
    /// (kept as long as the rows by [`Self::sync_tree_list`]).
    tree_list: ListState,
    /// The file tree's filter box.
    filter: Entity<InputState>,
    /// The tree as a view of its own, drawn from GPUI's view cache
    /// ([`file_tree_view`]).
    tree_view: Entity<file_tree_view::FileTreeView>,
    /// What the filter matches in every file ([`tree_filter`]).
    search: tree_filter::Index,
    /// The card files the card filter hides in the tree, by `search`:
    /// worked out when either changes ([`Self::sync_filter_facts`]), not
    /// on every draw.
    hidden_cards: HashSet<PathBuf>,
    /// The index being read in the background ([`Self::refresh_entries_soon`]).
    search_build: Option<Task<()>>,
    /// The card filter every card view shares ([`filters`]).
    filters: Entity<crate::filters::FilterState>,
    tree_filters_open: bool,
    filters_subscription: Option<Subscription>,
    /// The row being renamed in the tree ([`tree_rename`]), and the
    /// preview tab the tree's arrows opened ([`tree_nav`]).
    renaming: Option<tree_rename::TreeRename>,
    tree_preview: Option<PathBuf>,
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
    /// The card tabs' versions as last listed, kept while the history
    /// can't have changed them ([`card::history::FileLogs`]).
    history_logs: Arc<std::sync::Mutex<card::history::FileLogs>>,
    history_idle: Option<Task<()>>,
    /// When the first change not yet committed came.
    history_first_change: Option<std::time::Instant>,
    /// An agent's change the history couldn't record (its message and
    /// mark): the next commit records it as the agent's.
    history_agent: Option<(Option<String>, card::attribution::AgentMark)>,
    /// How many items the set's archive holds, for the tree's footer.
    archive_count: usize,
    /// Archiving and restoring in the background, one at a time ([`archive_job`]).
    archive_jobs: archive_job::ArchiveJobs,
    /// The open set's cards, for the set page, Cards, Issues and the tree's
    /// Issues count ([`set_views`]); read when first asked for.
    set_cards: Option<(Entity<crate::set_cards::SetCards>, Subscription)>,
    /// Its cards the card filter lets through, made with it
    /// ([`Self::shown_cards`]).
    shown_cards: Option<Entity<crate::shown_cards::ShownCards>>,
    /// What the menus know of the set's folder.
    menu_facts: menu_state::MenuFacts,
    focus_handle: FocusHandle,
    /// A passing message for the status bar.
    notice: Option<SharedString>,
    /// The set's lock, and the question when another app has a set open
    /// ([`set_lock`]).
    lock: set_lock::LockState,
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
    /// `None` until the first pick has read the keys (a Keychain read
    /// can hang, so never on the window's thread).
    art_fingerprint: Option<String>,
    overlay_default: bool,
    /// Card names as last listed: in English ([`crate::card_names`]).
    names_in_english: bool,
    /// How many of the tree's rows were drawn, for the view cache's guard
    /// ([`tree_cache_tests`]).
    #[cfg(test)]
    tree_rows_drawn: std::cell::Cell<usize>,
    _subscriptions: Vec<Subscription>,
}

/// What opening a set says of the files its template names outside it:
/// each written out safely (the names are the set author's text,
/// [`card::links::shown`]), at most five, then how many more.
fn outside_template_notice(outside: &[String]) -> Option<String> {
    const NAMED: usize = 5;
    if outside.is_empty() {
        return None;
    }
    let mut names: Vec<String> =
        outside.iter().take(NAMED).map(|name| format!("“{}”", card::links::shown(name))).collect();
    if outside.len() > NAMED {
        names.push(format!("and {} more", outside.len() - NAMED));
    }
    Some(format!("The template names files outside this set, so the default's are drawn instead: {}", names.join(", ")))
}

impl Workspace {
    pub fn new(root: PathBuf, backend: Arc<dyn AgentBackend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        let agent = cx.new(|cx| AgentPanel::new(backend, weak, window, cx));
        let tree_view = {
            let this = cx.entity();
            cx.new(|cx| file_tree_view::FileTreeView::new(&this, cx))
        };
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
            switcher::register_window(window, cx),
            cx.on_app_quit(|this, cx| {
                // The agent's answers are stopped (each chat says so) and
                // every CLI it or the art started is killed: quitting
                // doesn't drop their tasks.
                this.agent.update(cx, |agent, cx| agent.stop_all(cx));
                crate::agent::claude_cli::kill_all();
                // What was typed in a tab whose file was deleted outside
                // the app is kept in the archive, not dropped.
                let tabs: Vec<_> = this
                    .all_items()
                    .filter_map(|tab| match tab {
                        TabItem::Card(tab) => Some(tab.clone()),
                        _ => None,
                    })
                    .collect();
                for tab in &tabs {
                    this.keep_unsaved_of_deleted(tab, cx);
                }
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
        // Picked in the background ([`Self::pick_art_backend`], below).
        let art_backend: Arc<dyn crate::art::ArtBackend> = Arc::new(crate::art::placeholder::PlaceholderBackend);
        cx.set_global(crate::agent::AgentBackendName(agent.read(cx).backend_name().into()));
        let mut workspace = Self {
            project: cx.new(|_| Project::open(root.clone())),
            panes: vec![pane::Pane::new(pane::PaneId(0))],
            center: pane_group::PaneGroup::new(pane::PaneId(0)),
            active_pane: pane::PaneId(0),
            next_pane_id: 1,
            background_run: None,
            closed_tabs: Default::default(),
            widths: resize::Widths::default(),
            left_open: true,
            right_open: true,
            expanded: HashSet::new(),
            entries: Vec::new(),
            card_count: 0,
            tree_selected: None,
            revealed: None,
            tree_focus: cx.focus_handle(),
            tree_list: ListState::new(0, ListAlignment::Top, px(240.)),
            filter,
            tree_view,
            search: tree_filter::Index::default(),
            hidden_cards: HashSet::new(),
            search_build: None,
            filters: cx.new(|_| crate::filters::FilterState::load(&root)),
            tree_filters_open: false,
            filters_subscription: None,
            renaming: None,
            tree_preview: None,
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
            history_logs: Default::default(),
            history_idle: None,
            history_first_change: None,
            history_agent: None,
            archive_count: 0,
            archive_jobs: Default::default(),
            set_cards: None,
            shown_cards: None,
            menu_facts: Default::default(),
            focus_handle: cx.focus_handle(),
            notice: None,
            lock: Default::default(),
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
            // With the keys: read in the background ([`Self::pick_art_backend`]).
            art_fingerprint: None,
            overlay_default: crate::settings::get_bool(crate::settings::Key::LayoutOverlay),
            names_in_english: crate::card_names::in_english(),
            #[cfg(test)]
            tree_rows_drawn: Default::default(),
            _subscriptions: subscriptions,
        };
        workspace.pick_art_backend(cx);
        workspace._subscriptions.push(tree_moves::esc_cancels_drag(cx));
        workspace.watch_tree_focus(window, cx);
        workspace.retake_lock_when_active(window, cx);
        workspace.open_project(root, window, cx);
        workspace
    }

    /// Shows the project at `root`, whose lock is `lock` ([`set_lock`]):
    /// its tree with the folders open last
    /// time (at first only `card/`), and the tabs it had open last time ([`session`]); closes the
    /// one before cleanly ([`switcher`]): its edits written, its tabs
    /// remembered, its history committed, its watcher, agent reply and art
    /// jobs stopped.
    fn open_claimed(&mut self, root: PathBuf, lock: set_lock::Opened, window: &mut Window, cx: &mut Context<Self>) {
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
        // The folder is the set from here on, whatever its set.toml is:
        // before the migrations below write in it ([`card::links`]).
        card::links::opened(&root);
        // The last project's agent reply and art jobs are canceled.
        let stopped = self.stop_jobs(cx);
        self._watcher = None;
        self._watch_task = None;
        self.renumber_idle = None;
        self.renumber_still = Default::default();
        self.switcher = None;
        self.palette = None;
        self.renaming = None;
        self.tree_preview = None;
        self.closed_tabs.clear();
        self.reset_panes();
        // The last set's lock goes (unless another window has it).
        self.lock.opened(lock);
        self.project = cx.new(|_| Project::open(root.clone()));
        self.set_cards = None;
        self.shown_cards = None;
        self.expanded = session::expanded_folders(&root);
        self.tree_selected = None;
        self.revealed = None;
        self.load_filters(&root, cx);
        self.refresh_entries_from(cx);
        self.open_history(&root, cx);
        self.github_project_opened(cx);
        let migrated = self.migrate_pick_order(&root, cx);
        let keywords = self.migrate_keywords(&root, cx);
        let goals = self.migrate_goals(&root, cx);
        let symbol = self.migrate_set_symbol(&root, cx);
        let types = self.migrate_creature_types(&root, cx);
        let template = outside_template_notice(&card_render::template::outside_files(&root));
        let told: Vec<String> = [migrated, keywords, goals, symbol, types, template].into_iter().flatten().collect();
        let migrated = (!told.is_empty()).then(|| told.join(". "));
        self.archive_jobs.clear_queue();
        self.reload_archive_view(cx);
        self.refresh_menu_facts(cx);
        self.watch(window, cx);
        self.links_opened(cx);
        // A set whose numbers are out of order, shared or missing.
        self.schedule_renumber(window, cx);
        self.agent.update(cx, |agent, cx| agent.set_project(root.clone(), cx));
        let title = format!("{} — {}", self.project.read(cx).display_name(), crate::build_info::current().full_name());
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

    /// Keeps in the archive the text of `tab` not written after its file
    /// was deleted outside the app ([`CardTab::unsaved_of_deleted`]), as the
    /// file it would have been: closing the tab, its pane or quitting
    /// dropped it without a word. Restore in the Archive puts it back; the
    /// notice says so, and whether the person typed it.
    pub(super) fn keep_unsaved_of_deleted(&mut self, tab: &Entity<crate::card_tab::CardTab>, cx: &mut Context<Self>) {
        let Some((text, typed)) = tab.read(cx).unsaved_of_deleted(cx) else { return };
        let what = match typed {
            true => "what you typed in it",
            false => "the changes made to it since (not saved)",
        };
        let root = self.root(cx);
        let Some(rel) = card::paths::try_rel(&root, tab.read(cx).path()) else { return };
        let name = card::Card::from_toml(&text).ok().map(|card| card.name).filter(|name| !name.is_empty());
        self.notice = Some(
            match card::archive::Archive::new(&root).keep_text(&rel, &text, name) {
                Ok(_) => {
                    tab.update(cx, |tab, _| tab.kept_elsewhere());
                    self.reload_archive_view(cx);
                    format!(
                        "{rel} was deleted outside the app: {what} is kept in the Archive, where Restore puts it back"
                    )
                }
                Err(err) => format!("{rel} was deleted outside the app, and {what} couldn't be kept: {err:#}"),
            }
            .into(),
        );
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
        if path == self.root(cx).join(crate::draft_view::TAB_FILE) {
            return self.open_drafts(window, cx);
        }
        self.project.update(cx, |project, _| project.touch_file(&path));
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

    fn refresh_entries_from(&mut self, cx: &mut Context<Self>) {
        self.refresh_tree_rows(cx);
        // One still being read would be older than this.
        self.search_build = None;
        self.search = tree_filter::Index::build(&self.root(cx));
        self.sync_filter_facts(cx);
    }

    /// The tree's rows read again now, and its search index (which reads
    /// every file, tens of milliseconds in a big set) in the background,
    /// taken in with the filter's facts when it's read; for changes that
    /// come in bursts: the watcher's, an Accept's.
    fn refresh_entries_soon(&mut self, cx: &mut Context<Self>) {
        self.refresh_tree_rows(cx);
        let root = self.root(cx);
        let filter = self.filters.read(cx).filter().clone();
        let index = cx.background_spawn(async move {
            let index = tree_filter::Index::build(&root);
            index.prepare(&filter);
            index
        });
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
        self.card_count = files::card_files(&root).len();
    }

    /// How many card files the set has, as the status bar says: counted
    /// as the tree's rows are read (on every change to the files), not
    /// each frame.
    pub(super) fn card_count(&self) -> usize {
        self.card_count
    }

    /// What the agent knows: the set, its cards and the active card.
    #[cfg(test)]
    pub fn agent_context(&self, cx: &App) -> AgentContext {
        let mut context = self.agent_context_without_cards(cx);
        context.cards = Self::agent_cards(&context.root, &context.set);
        context
    }

    /// Every card file of the set at `root` that parses, read now: the
    /// cards of [`Self::agent_context`]. Reading and parsing a big set's
    /// takes tens of milliseconds, so a message reads them off the main
    /// thread, as it is sent.
    pub fn agent_cards(root: &Path, set: &card::SetMeta) -> Vec<(PathBuf, card::Card)> {
        files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = card::platform::read_text(&path).ok()?;
                Some((path, set.parse_card(&text).ok()?))
            })
            .collect()
    }

    /// [`Self::agent_context`] without its cards ([`Self::agent_cards`]).
    pub fn agent_context_without_cards(&self, cx: &App) -> AgentContext {
        let project = self.project.read(cx);
        // A tab whose file couldn't be read gives nothing of it
        // ([`CardTab::file_text`]): not the file's text, which the agent
        // would rewrite from nothing.
        let active_text = |is: &dyn Fn(&Path) -> bool| {
            self.active_card_tab().and_then(|tab| {
                let tab = tab.read(cx);
                is(tab.path()).then(|| Some((tab.path().to_path_buf(), tab.file_text(cx)?))).flatten()
            })
        };
        let active = active_text(&|_| self.active_card_tab().is_some_and(|tab| tab.read(cx).is_card()));
        let open_lore = active_text(&|path| card::lore::is_page(&project.root, path));
        let open_style = active_text(&|path| card::art_styles::is_style_file(path));
        let mut open_tabs: Vec<PathBuf> = Vec::new();
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                let tab = tab.read(cx);
                let path = tab.path().to_path_buf();
                let active = active.as_ref().is_some_and(|(open, _)| *open == path);
                if tab.is_card() && !active && !open_tabs.contains(&path) {
                    open_tabs.push(path);
                }
            }
        }
        AgentContext {
            root: project.root.clone(),
            set: project.set.clone(),
            cards: Vec::new(),
            active: active.clone(),
            open_tabs,
            fresh: None,
            open_lore,
            open_style,
            references: Vec::new(),
            versions: Vec::new(),
            memory: Default::default(),
            other_sets: crate::agent::other_sets::discover(&project.root),
            recent: project
                .recent_files
                .iter()
                .filter(|path| card::project::is_card_file(path))
                .filter(|path| active.as_ref().is_none_or(|(open, _)| open != *path))
                .cloned()
                .collect(),
            selection: self.active_card_tab().and_then(|tab| tab.read(cx).selected_text(cx)),
            ..Default::default()
        }
    }

    /// The card file's text now: its tab's, else the file's.
    pub fn card_text_now(&self, path: &Path, cx: &App) -> String {
        match self.card_tab_for(path, cx).and_then(|tab| tab.read(cx).file_text(cx)) {
            Some(text) => text,
            None => card::platform::read_text(path).unwrap_or_default(),
        }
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
