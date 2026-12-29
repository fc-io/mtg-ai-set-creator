//! Play Mode is a native window of its own: one for the app, not a second
//! editor and not a set's. It stays open while editors open, switch or
//! close their sets, until it is closed or the app quits, and it holds the
//! only [`DraftView`] (and its bot jobs).
//!
//! The view drafts and plays limited in one set at a time and keeps
//! constructed decks and games in the Play library (`draft_view/sets.rs`).
//! Whose watcher and history serve that set depends on the editors
//! ([`routes`]): an editor with the set open keeps today's route (its
//! watcher reports changes to the view, its history commits Play Mode's
//! writes and syncs them to GitHub); with none, Play Mode watches the set
//! and commits its own `drafts/` and `games/` writes. Play Mode never
//! takes a set's lock.

use std::path::{Path, PathBuf};

use card::print_run::{self, Folder};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CloseActiveTab, MinimizeWindow, ResetZoom, Workspace, ZoomIn, ZoomOut, ZoomWindow, switcher};
use crate::draft_view::{DraftEvent, DraftView, Mode, Play};
use crate::{theme, zoom};

pub(crate) mod limited;
pub(crate) mod placement;
mod routes;
#[cfg(test)]
pub(super) mod tests;

/// The window and its view. Only the native window holds them alive:
/// closing it releases the view, its tasks and its routes.
#[derive(Default)]
struct PlayModeWindow(Option<(AnyWindowHandle, WeakEntity<DraftView>, WeakEntity<Simulator>)>);
impl Global for PlayModeWindow {}

/// Play Mode's window and view, if it is open.
pub(crate) fn play_mode(cx: &App) -> Option<(AnyWindowHandle, Entity<DraftView>)> {
    let (handle, view, _) = cx.try_global::<PlayModeWindow>()?.0.as_ref()?;
    Some((*handle, view.upgrade()?))
}

/// Play Mode's window, if it is open.
#[cfg(test)]
pub(crate) fn play_mode_window(cx: &App) -> Option<AnyWindowHandle> {
    play_mode(cx).map(|(handle, _)| handle)
}

/// Whether Play Mode drafts in the set at `root` now.
fn uses(view: &Entity<DraftView>, root: &Path, cx: &App) -> bool {
    view.read(cx).limited().is_some_and(|limited| limited == card::platform::canonical_or_same(root))
}

/// Play Mode's window while it drafts in the set at `root`.
#[cfg(test)]
pub(crate) fn draft_window(root: &Path, cx: &App) -> Option<AnyWindowHandle> {
    play_mode(cx).filter(|(_, view)| uses(view, root, cx)).map(|(handle, _)| handle)
}

/// Play Mode's view while it drafts in the set at `root`: the editor with
/// that set open reports its changes to it.
pub(crate) fn draft_view(root: &Path, cx: &App) -> Option<Entity<DraftView>> {
    play_mode(cx).filter(|(_, view)| uses(view, root, cx)).map(|(_, view)| view)
}

/// The Play library's folder: the app's ([`crate::play_library::dir`]),
/// or a test's.
pub(super) fn library_dir() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(dir) = tests::LIBRARY.with(|dir| dir.borrow().clone()) {
        return Some(dir);
    }
    crate::play_library::dir()
}

/// The sets Play Mode may know: the editors' and those the app knows of
/// (`crate::play_library::candidates`).
pub(super) fn candidates(editors: &[PathBuf]) -> Vec<card::play::Candidate> {
    let mut all = crate::play_library::candidates(editors.first().map(PathBuf::as_path));
    for root in editors.iter().skip(1) {
        all.extend(crate::play_library::candidates_from(Some(root), &[], None));
    }
    all
}

/// Opens Play Mode, or brings it to the front. `set` (an editor's) is the
/// set to draft in when the window opens, or when Play Mode has none yet;
/// with `switch`, also when it drafts in another (Simulate Draft). The
/// Draft Lobby `mode` leads to is always that set's.
/// `editors` are the sets editor windows have open. With `mode`, Play Mode
/// goes to it, skipping the start screen ([`DraftView::open_mode`]);
/// without, a new window starts there and an open one stays as it is.
fn open(
    set: Option<PathBuf>,
    switch: bool,
    editors: Vec<PathBuf>,
    display: Option<std::rc::Rc<dyn PlatformDisplay>>,
    mode: Option<Mode>,
    cx: &mut App,
) -> anyhow::Result<Entity<DraftView>> {
    let view = open_window(set.clone(), switch, editors, display, cx)?;
    if mode == Some(Mode::Limited) && !switch && limited::is_on(cx) {
        limited::show(cx);
        return Ok(view);
    }
    if mode.is_some() {
        limited::hide(cx);
    }
    match mode {
        Some(Mode::Limited) => view.update(cx, |view, cx| view.open_limited_in(set, cx)),
        Some(_) => view.update(cx, |view, cx| view.open_mode(mode, cx)),
        None => {}
    }
    Ok(view)
}

fn open_window(
    set: Option<PathBuf>,
    switch: bool,
    editors: Vec<PathBuf>,
    display: Option<std::rc::Rc<dyn PlatformDisplay>>,
    cx: &mut App,
) -> anyhow::Result<Entity<DraftView>> {
    if let Some((handle, view)) = play_mode(cx) {
        view.update(cx, |view, cx| view.refresh_sets(editors, cx));
        if let Some(set) = set
            && (switch || view.read(cx).limited().is_none())
        {
            view.update(cx, |view, cx| view.use_set(Some(set), cx));
        }
        handle
            .update(cx, |_, window, cx| {
                window.activate_window();
                let limited = limited::shown(cx).map(|(_, workspace)| workspace.focus_handle(cx));
                limited.unwrap_or_else(|| view.read(cx).focus_handle(cx)).focus(window, cx);
            })
            .ok();
        return Ok(view);
    }
    let options = placement::options(display, cx);
    let (_, shell) =
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Simulator::new(set, editors, window, cx)))?;
    Ok(shell.read(cx).view.clone())
}

/// Opens Play Mode from no editor (its own window's keys, the screenshot
/// script): the set it drafted in last.
pub(crate) fn open_play_mode(cx: &mut App) {
    open_play_mode_in(None, cx);
}

/// As [`open_play_mode`], in `mode` (none: as Play Mode itself opens).
pub(crate) fn open_play_mode_in(mode: Option<Mode>, cx: &mut App) {
    let editors = switcher::open_sets(None, cx);
    if let Err(err) = open(None, false, editors, None, mode, cx) {
        eprintln!("mtg-ai-set-creator: can't open Play Mode: {err:#}");
    }
}

/// Shows the collection in `folder`, just put in the Play library from an
/// editor window, in Constructed.
pub(super) fn show_collection(folder: String, cx: &mut App) {
    cx.defer(move |cx| {
        open_play_mode_in(Some(Mode::Constructed), cx);
        let Some((handle, view)) = play_mode(cx) else { return };
        let Some(constructed) = view.read(cx).constructed_workspace() else { return };
        handle
            .update(cx, |_, window, cx| constructed.update(cx, |this, cx| this.collection_arrived(&folder, window, cx)))
            .ok();
    });
}

impl Workspace {
    /// Play Mode, drafting in this window's set if it opens now.
    pub(super) fn open_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_play_mode(false, None, window, cx);
    }

    /// Play Mode in `mode`, skipping its start screen (Play Mode ▸ Limited,
    /// Play Mode ▸ Constructed).
    pub(super) fn open_drafts_in(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.show_play_mode(false, Some(mode), window, cx);
    }

    /// Simulate Draft goes to setup in this set: the booster file's, else
    /// the set's own source. Plain opens never reset a draft in progress.
    pub(super) fn simulate_draft(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = print_run::folder_of(path) else { return };
        if !self.has_set_open() {
            return;
        }
        if let Some(view) = self.show_play_mode(true, Some(Mode::Limited), window, cx) {
            view.update(cx, |view, cx| view.setup(print_run::stem_of(path), folder == Folder::Boosters, cx));
        }
    }

    fn show_play_mode(
        &mut self,
        switch: bool,
        mode: Option<Mode>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<DraftView>> {
        let set = self.has_set_open().then(|| self.root(cx));
        if set.is_some() {
            // Setup reads runs, booster files and cards straight from disk.
            self.write_all(cx);
        }
        let mut editors = switcher::open_sets(Some(&cx.entity()), cx);
        editors.splice(0..0, set.clone());
        match open(set, switch, editors, window.display(cx), mode, cx) {
            Ok(view) => Some(view),
            Err(err) => {
                self.notice = Some(format!("Can't open Play Mode: {err}").into());
                cx.notify();
                None
            }
        }
    }

    /// An editor window closing doesn't close Play Mode, which may be
    /// drafting in its set: what waits for this set's history is committed
    /// now (a draft's last picks too, even when Play Mode closed first and
    /// handed them to this editor's timer), and synced as a set switch
    /// would. With nothing waiting, nothing is committed.
    pub(super) fn editor_closed(&mut self, cx: &mut Context<Self>) {
        if self.has_set_open() {
            self.write_all(cx);
            self.commit_history_now(None);
            self.github_project_closing(cx);
        }
    }
}

/// The shell, for tests to call what its watcher and window would.
#[cfg(test)]
struct Shell(WeakEntity<Simulator>);
#[cfg(test)]
impl Global for Shell {}

struct Simulator {
    view: Entity<DraftView>,
    /// A press on empty title bar, as the editor's
    /// (`Workspace::title_bar_should_move`).
    title_bar_should_move: bool,
    placement: Option<placement::Placement>,
    routes: routes::Routes,
    /// Limited's workspace ([`limited`]), once opened, and whether it shows.
    limited: Option<Entity<Workspace>>,
    limited_shown: bool,
    _subscriptions: Vec<Subscription>,
}

impl Simulator {
    fn new(set: Option<PathBuf>, editors: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = window.window_handle();
        window.set_window_title("Play Mode");
        let play = Play::open(library_dir(), &candidates(&editors), editors);
        let set = set.or_else(|| play.last_limited());
        let view = cx.new(|cx| {
            let mut view = DraftView::play_mode(None, play, cx);
            // The start screen, which a new set leaves as it is.
            view.open_start(cx);
            view.use_set(set, cx);
            view
        });
        view.update(cx, |view, cx| view.mount_constructed(window, cx));
        // The start screen's keys, not Constructed's, which made its tabs.
        view.read(cx).focus_handle(cx).focus(window, cx);
        // The window's one close handler (a window has one): it asks each
        // page of Play Mode, in order, until one holds the close
        // ([`DraftView::on_close_check`]).
        let pages = view.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(pages) = pages.upgrade() else { return true };
            let checks = pages.read(cx).close_checks();
            checks.iter().all(|check| check(window, cx))
        });
        cx.set_global(PlayModeWindow(Some((handle, view.downgrade(), cx.weak_entity()))));
        #[cfg(test)]
        cx.set_global(Shell(cx.weak_entity()));
        let subscriptions = vec![
            cx.subscribe(&view, |this, _, event, cx| this.draft_event(event, cx)),
            cx.observe_window_bounds(window, |this, window, cx| {
                if let Some(placement) = placement::Placement::capture(window, cx) {
                    this.placement = Some(placement);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.activated(cx);
                    this.limited_activated(window, cx);
                }
            }),
            cx.on_window_closed(move |cx, id| {
                if id == handle.window_id() {
                    let ours =
                        |global: &PlayModeWindow| global.0.as_ref().is_some_and(|(window, ..)| *window == handle);
                    if cx.try_global::<PlayModeWindow>().is_some_and(ours) {
                        cx.set_global(PlayModeWindow(None));
                    }
                }
            }),
            cx.on_release(|this, cx| {
                this.closing(cx);
                // The collections shared, once more; on a quit, the workspace
                // does and waits for it.
                if let Some(constructed) = this.view.read(cx).constructed_workspace() {
                    constructed.update(cx, |this, cx| this.github_project_closing(cx));
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.closing(cx);
                async {}
            }),
        ];
        let mut this = Self {
            placement: placement::Placement::capture(window, cx),
            title_bar_should_move: false,
            routes: Default::default(),
            limited: None,
            limited_shown: false,
            view,
            _subscriptions: subscriptions,
        };
        let limited = this.view.read(cx).limited().map(Path::to_path_buf);
        this.watch_limited(limited, cx);
        this.watch_library(cx);
        this
    }

    /// The window came to the front: editors may have opened sets meanwhile,
    /// to list first and, when new to Play Mode, to register.
    fn activated(&mut self, cx: &mut Context<Self>) {
        let editors = switcher::open_sets(None, cx);
        self.view.update(cx, |view, cx| view.refresh_sets(editors, cx));
    }

    /// The window is going: remember where it was, and commit what waits.
    fn closing(&mut self, cx: &mut App) {
        if let Some(placement) = self.placement.take() {
            placement.save(cx);
        }
        self.commit_now(cx);
    }

    fn draft_event(&mut self, event: &DraftEvent, cx: &mut Context<Self>) {
        match event {
            DraftEvent::Changed(file) => {
                let Some(root) = self.view.read(cx).limited().map(Path::to_path_buf) else { return };
                self.set_file_changed(root, file.clone(), cx);
            }
            DraftEvent::Library => self.library_changed(cx),
            DraftEvent::Limited(root) => self.watch_limited(root.clone(), cx),
            DraftEvent::Open(path) => self.open_card(path.clone(), cx),
            DraftEvent::Editor(root, task) => self.editor_task(root.clone(), task.clone(), cx),
            // Only from a pane, which Limited's workspace has.
            DraftEvent::Games(_) | DraftEvent::Close(_) | DraftEvent::SamePacks(_) => {}
        }
    }
}

actions!(workspace, [ToggleDraftFullscreen]);

pub(super) fn bind_keys(cx: &mut App) {
    let key = if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" };
    cx.bind_keys([
        KeyBinding::new(key, ToggleDraftFullscreen, Some("DraftWindow")),
        KeyBinding::new("secondary-shift-d", super::OpenDrafts, None),
    ]);
    // Where no editor takes it: Play Mode's own window.
    cx.on_action(|_: &super::OpenDrafts, cx| open_play_mode(cx));
    cx.on_action(|_: &super::OpenPlayLimited, cx| open_play_mode_in(Some(Mode::Limited), cx));
    cx.on_action(|_: &super::OpenPlayConstructed, cx| open_play_mode_in(Some(Mode::Constructed), cx));
    crate::game_view::bind_keys(cx);
}

impl Simulator {
    /// The title bar of Play Mode's other pages: the window's is the app's
    /// own ([`placement::options`]), since Constructed has the editor's.
    fn render_title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        super::render::title_bar_frame(window, cx, |this: &mut Self| &mut this.title_bar_should_move)
            .child(div().px_1p5().font_weight(FontWeight::SEMIBOLD).child("Play Mode"))
            .children(super::render::title_bar_end(window, cx))
    }
}

impl Render for Simulator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Constructed and Limited are the editor's workspace, whole: its title bar, its
        // menus and its zoom are its own.
        let constructed = self.shown_limited().or_else(|| self.view.read(cx).shown_constructed());
        if constructed.is_none() && window.is_window_active() {
            crate::menus::update(
                crate::commands::MenuState { draft_fullscreen: Some(window.is_fullscreen()), ..Default::default() },
                cx,
            );
        }
        let colors = theme::colors(cx);
        div()
            .id("draft-window")
            .key_context("DraftWindow")
            .size_full()
            .overflow_hidden()
            .bg(colors.editor_background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .on_action(|_: &CloseActiveTab, window, _| window.remove_window())
            .on_action(|_: &ToggleDraftFullscreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|this, _: &super::OpenShortcuts, _, cx| {
                crate::shortcuts::open(this.view.read(cx).shortcuts_part(), cx);
            }))
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &ZoomIn, _, cx| zoom::step(zoom::Step::In, cx))
            .on_action(|_: &ZoomOut, _, cx| zoom::step(zoom::Step::Out, cx))
            .on_action(|_: &ResetZoom, _, cx| zoom::step(zoom::Step::Reset, cx))
            .flex()
            .flex_col()
            .map(|el| match constructed {
                Some(workspace) => el.child(workspace),
                None => el
                    .child(self.render_title_bar(window, cx))
                    .child(div().flex_1().min_h_0().child(zoom::zoomed(self.view.clone(), zoom::get(cx)))),
            })
    }
}

/// The native menu bar while Play Mode has focus. Don't offer
/// workspace actions that would operate on a different window's tabs.
/// Its Play Mode menu switches to Limited or Constructed, as the editor's
/// does (plain Play Mode would only bring this window forward).
pub(crate) fn draft_menus(fullscreen: bool) -> Vec<Menu> {
    use super::{BringAllToFront, OpenDocs, OpenPlayConstructed, OpenPlayLimited, OpenShortcuts, Quit};
    let menu = |name: &'static str, items| Menu { name: name.into(), items, disabled: false };
    let full = if fullscreen { "Exit Full Screen" } else { "Enter Full Screen" };
    vec![
        menu(crate::SHORT_APP_NAME, vec![MenuItem::action(format!("Quit {}", crate::APP_NAME), Quit)]),
        menu("File", vec![MenuItem::action("Close Window", CloseActiveTab)]),
        menu(
            "View",
            vec![
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Actual Size", ResetZoom),
                MenuItem::separator(),
                MenuItem::action("Expand Deck Area", crate::deck_sections::expand::ExpandDeckArea),
                MenuItem::action(full, ToggleDraftFullscreen),
            ],
        ),
        menu(
            "Play Mode",
            vec![MenuItem::action("Limited", OpenPlayLimited), MenuItem::action("Constructed", OpenPlayConstructed)],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", MinimizeWindow),
                MenuItem::action("Zoom", ZoomWindow),
                MenuItem::separator(),
                MenuItem::action("Bring All to Front", BringAllToFront),
            ],
        ),
        menu(
            "Help",
            vec![MenuItem::action("Documentation", OpenDocs), MenuItem::action("Keyboard Shortcuts", OpenShortcuts)],
        ),
    ]
}
