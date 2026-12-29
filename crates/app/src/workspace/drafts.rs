//! Play Mode is a native window of its own: one for the app, not a second
//! editor and not a set's. It stays open while editors open, switch or
//! close their sets, until it is closed or the app quits.
//!
//! It shows one of three things ([`PlayMode`]): its start screen ([`start`]),
//! Constructed's workspace on the Play library ([`constructed`]) or
//! Limited's on the sets added to it ([`limited`]). Who watches those sets
//! and whose history commits what is played in them depends on the editors
//! ([`routes`]): an editor with the set open commits Play Mode's writes and
//! syncs them to GitHub; with none, Play Mode commits its own `drafts/` and
//! `games/` writes. Play Mode never takes a set's lock.

use std::path::{Path, PathBuf};

use card::play::{Candidate, Library};
use card::print_run::{self, Folder};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CloseActiveTab, MinimizeWindow, ResetZoom, Workspace, ZoomIn, ZoomOut, ZoomWindow, switcher};
use crate::{theme, zoom};

mod constructed;
pub(crate) mod limited;
pub(crate) mod placement;
mod routes;
mod start;
#[cfg(test)]
pub(super) mod tests;

/// Play Mode's two modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The sets added to it: Booster draft, Sealed and Arena, and their
    /// games.
    Limited,
    /// Decks from several sets, and their games.
    Constructed,
}

/// The window and what is in it. Only the native window holds that alive:
/// closing it releases the workspaces, their tasks and the routes.
#[derive(Default)]
struct PlayModeWindow(Option<(AnyWindowHandle, WeakEntity<PlayMode>)>);
impl Global for PlayModeWindow {}

/// Play Mode's window and what is in it, if it is open.
pub(crate) fn play_mode(cx: &App) -> Option<(AnyWindowHandle, Entity<PlayMode>)> {
    let (handle, play) = cx.try_global::<PlayModeWindow>()?.0.as_ref()?;
    Some((*handle, play.upgrade()?))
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
pub(super) fn candidates(editors: &[PathBuf]) -> Vec<Candidate> {
    let mut all = crate::play_library::candidates(editors.first().map(PathBuf::as_path));
    for root in editors.iter().skip(1) {
        all.extend(crate::play_library::candidates_from(Some(root), &[], None));
    }
    all
}

/// Opens Play Mode, or brings it to the front. `editors` are the sets
/// editor windows have open. In `mode` it skips the start screen; without, a
/// new window starts there and an open one stays as it is.
fn open(
    editors: Vec<PathBuf>,
    display: Option<std::rc::Rc<dyn PlatformDisplay>>,
    mode: Option<Mode>,
    cx: &mut App,
) -> anyhow::Result<()> {
    if let Some((handle, play)) = play_mode(cx) {
        play.update(cx, |play, cx| play.refresh_sets(editors, cx));
        handle
            .update(cx, |_, window, cx| {
                window.activate_window();
                play.read(cx).focus_handle(cx).focus(window, cx);
            })
            .ok();
    } else {
        let options = placement::options(display, cx);
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| PlayMode::new(editors, window, cx)))?;
    }
    match mode {
        Some(Mode::Limited) => limited::show(Workspace::show_some_tab, cx),
        Some(Mode::Constructed) => {
            if let Some((_, play)) = play_mode(cx) {
                play.update(cx, |play, cx| play.show_constructed(cx));
            }
        }
        None => {}
    }
    Ok(())
}

/// Opens Play Mode from no editor (its own window's keys, the screenshot
/// script).
pub(crate) fn open_play_mode(cx: &mut App) {
    open_play_mode_in(None, cx);
}

/// As [`open_play_mode`], in `mode` (none: as Play Mode itself opens).
pub(crate) fn open_play_mode_in(mode: Option<Mode>, cx: &mut App) {
    let editors = switcher::open_sets(None, cx);
    if let Err(err) = open(editors, None, mode, cx) {
        eprintln!("mtg-ai-set-creator: can't open Play Mode: {err:#}");
    }
}

/// Shows the collection in `folder`, just put in the Play library from an
/// editor window, in Constructed.
pub(super) fn show_collection(folder: String, cx: &mut App) {
    cx.defer(move |cx| {
        open_play_mode_in(Some(Mode::Constructed), cx);
        let Some((handle, play)) = play_mode(cx) else { return };
        let Some(constructed) = play.read(cx).constructed_workspace().cloned() else { return };
        handle
            .update(cx, |_, window, cx| constructed.update(cx, |this, cx| this.collection_arrived(&folder, window, cx)))
            .ok();
    });
}

impl Workspace {
    /// Play Mode, on its start screen if it opens now.
    pub(super) fn open_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_play_mode(None, window, cx);
    }

    /// Play Mode in `mode`, skipping its start screen (Play Mode ▸ Limited,
    /// Play Mode ▸ Constructed). Limited shows this window's set there: its
    /// Draft Lobby, the set added if it wasn't.
    pub(super) fn open_drafts_in(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if mode == Mode::Limited && self.has_set_open() {
            let root = self.root(cx);
            self.open_limited(move |limited, window, cx| limited.show_set(&root, window, cx), window, cx);
        } else {
            self.show_play_mode(Some(mode), window, cx);
        }
    }

    /// Simulate Draft goes to this set's Draft Lobby, on a Booster draft of
    /// the booster file, else of the set's own source. A draft in progress
    /// keeps its tab.
    pub(super) fn simulate_draft(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = print_run::folder_of(path).filter(|_| self.has_set_open()) else { return };
        let (root, source) = (self.root(cx), (print_run::stem_of(path), folder == Folder::Boosters));
        self.open_limited(move |limited, window, cx| limited.simulate_in(&root, source, window, cx), window, cx);
    }

    /// Play Mode on Limited, where `then` says what to show.
    fn open_limited(
        &mut self,
        then: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_play_mode(None, window, cx) {
            limited::show(then, cx);
        }
    }

    /// Whether Play Mode is open now; why it isn't is in the status bar.
    fn show_play_mode(&mut self, mode: Option<Mode>, window: &Window, cx: &mut Context<Self>) -> bool {
        let set = self.has_set_open().then(|| self.root(cx));
        if set.is_some() {
            // The lobby reads runs, booster files and cards from disk.
            self.write_all(cx);
        }
        let mut editors = switcher::open_sets(Some(&cx.entity()), cx);
        editors.splice(0..0, set);
        let opened = open(editors, window.display(cx), mode, cx);
        if let Err(err) = &opened {
            self.notice = Some(format!("Can't open Play Mode: {err}").into());
            cx.notify();
        }
        opened.is_ok()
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

/// What Play Mode's window shows, and the Play library it plays from.
pub(crate) struct PlayMode {
    window: AnyWindowHandle,
    /// The start screen's keys.
    keys: FocusHandle,
    /// None when its folder can't be opened.
    library: Option<Library>,
    /// The sets editor windows have open.
    editors: Vec<PathBuf>,
    /// None on the start screen.
    mode: Option<Mode>,
    /// Constructed's workspace ([`constructed`]); none without a library.
    constructed: Option<Entity<Workspace>>,
    /// Limited's workspace ([`limited`]), once opened.
    limited: Option<Entity<Workspace>>,
    /// A press on empty title bar, as the editor's
    /// (`Workspace::title_bar_should_move`).
    title_bar_should_move: bool,
    placement: Option<placement::Placement>,
    routes: routes::Routes,
    _subscriptions: Vec<Subscription>,
}

/// Opens the Play library with the sets the app knows of registered in it.
fn open_library(editors: &[PathBuf]) -> Option<Library> {
    let opened = Library::open(&library_dir()?).and_then(|library| {
        library.register(&candidates(editors))?;
        Ok(library)
    });
    opened.inspect_err(|err| eprintln!("mtg-ai-set-creator: can't open the Play library: {err:#}")).ok()
}

/// Whether two set folders are the same, canonically.
fn same(a: &Path, b: &Path) -> bool {
    card::platform::canonical_or_same(a) == card::platform::canonical_or_same(b)
}

impl PlayMode {
    fn new(editors: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = window.window_handle();
        window.set_window_title("Play Mode");
        cx.set_global(PlayModeWindow(Some((handle, cx.weak_entity()))));
        // The window's one close handler (a window has one): Constructed
        // holds the close while a deck can't be saved.
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let constructed = this.upgrade().and_then(|this| this.read(cx).constructed.clone());
            constructed.is_none_or(|view| view.update(cx, |view, cx| view.may_close(cx)))
        });
        let subscriptions = vec![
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
                    let ours = |global: &PlayModeWindow| global.0.as_ref().is_some_and(|(window, _)| *window == handle);
                    if cx.try_global::<PlayModeWindow>().is_some_and(ours) {
                        cx.set_global(PlayModeWindow(None));
                    }
                }
            }),
            cx.on_release(|this, cx| {
                this.closing(cx);
                // The collections shared, once more; on a quit, the workspace
                // does and waits for it.
                if let Some(constructed) = &this.constructed {
                    constructed.update(cx, |this, cx| this.github_project_closing(cx));
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.closing(cx);
                async {}
            }),
        ];
        let mut this = Self {
            window: handle,
            keys: cx.focus_handle(),
            library: open_library(&editors),
            editors,
            mode: None,
            constructed: None,
            limited: None,
            placement: placement::Placement::capture(window, cx),
            title_bar_should_move: false,
            routes: Default::default(),
            _subscriptions: subscriptions,
        };
        this.mount_constructed(window, cx);
        // The start screen's keys, not Constructed's, which made its tabs.
        this.keys.focus(window, cx);
        this.watch_library(cx);
        this
    }

    #[cfg(test)]
    pub(crate) fn mode(&self) -> Option<Mode> {
        self.mode
    }

    #[cfg(test)]
    pub(crate) fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// The workspace that shows, whole: none on the start screen, nor in
    /// Constructed without a library.
    fn shown(&self) -> Option<&Entity<Workspace>> {
        match self.mode? {
            Mode::Limited => self.limited.as_ref(),
            Mode::Constructed => self.constructed.as_ref(),
        }
    }

    /// Goes to `mode` (none: the start screen). The workspace left keeps its
    /// tabs, but its tables go out of sight, so that no bot moves unseen.
    fn go(&mut self, mode: Option<Mode>, cx: &mut Context<Self>) {
        self.mode = mode;
        for (of, workspace) in [(Mode::Limited, &self.limited), (Mode::Constructed, &self.constructed)] {
            if let Some(workspace) = workspace {
                workspace.update(cx, |workspace, cx| workspace.sync_game_visibility(mode == Some(of), cx));
            }
        }
        cx.notify();
    }

    /// The window came to the front: editors may have opened sets meanwhile,
    /// to list first and, when new to Play Mode, to register.
    fn activated(&mut self, cx: &mut Context<Self>) {
        let editors = switcher::open_sets(None, cx);
        self.refresh_sets(editors, cx);
    }

    /// The sets editor windows have open now. Only a set no editor had open
    /// before is registered: the Recent list and the Sample Set are
    /// registered once, as the window opens.
    fn refresh_sets(&mut self, editors: Vec<PathBuf>, cx: &mut Context<Self>) {
        let new: Vec<Candidate> = editors
            .iter()
            .filter(|root| !self.editors.iter().any(|known| same(known, root)))
            .flat_map(|root| crate::play_library::candidates_from(Some(root), &[], None))
            .collect();
        self.editors = editors;
        let Some(library) = self.library.as_ref().filter(|_| !new.is_empty()) else { return };
        match library.register(&new) {
            Ok(_) => self.limited_library_changed(cx),
            Err(err) => eprintln!("mtg-ai-set-creator: can't add to Play Mode's sets: {err:#}"),
        }
    }

    /// The window is going: remember where it was, and commit what waits.
    fn closing(&mut self, cx: &mut App) {
        if let Some(placement) = self.placement.take() {
            placement.save(cx);
        }
        self.commit_now(cx);
    }
}

impl Focusable for PlayMode {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.shown().map_or_else(|| self.keys.clone(), |workspace| workspace.focus_handle(cx))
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

impl PlayMode {
    /// The title bar of Play Mode's start screen: the window's is the app's
    /// own ([`placement::options`]), since Constructed has the editor's.
    fn render_title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        super::render::title_bar_frame(window, cx, |this: &mut Self| &mut this.title_bar_should_move)
            .child(div().px_1p5().font_weight(FontWeight::SEMIBOLD).child("Play Mode"))
            .children(super::render::title_bar_end(window, cx))
    }
}

impl Render for PlayMode {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Constructed and Limited are the editor's workspace, whole: its title
        // bar, its menus and its zoom are its own.
        let workspace = self.shown().cloned();
        if workspace.is_none() && window.is_window_active() {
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
            .on_action(|_: &super::OpenShortcuts, _, cx| crate::shortcuts::open(crate::shortcuts::Part::Common, cx))
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &ZoomIn, _, cx| zoom::step(zoom::Step::In, cx))
            .on_action(|_: &ZoomOut, _, cx| zoom::step(zoom::Step::Out, cx))
            .on_action(|_: &ResetZoom, _, cx| zoom::step(zoom::Step::Reset, cx))
            .flex()
            .flex_col()
            .map(|el| match workspace {
                Some(workspace) => el.child(workspace),
                None => el
                    .child(self.render_title_bar(window, cx))
                    .child(div().flex_1().min_h_0().child(zoom::zoomed(self.start_screen(cx), zoom::get(cx)))),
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
