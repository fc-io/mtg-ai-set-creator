//! Play Mode is a native window of its own: one for the app, not a second
//! editor and not a set's. It stays open while editors open, switch or
//! close their sets, until it is closed or the app quits.
//!
//! It shows one of two workspaces, whole ([`PlayMode`]): Limited's, on the
//! sets added to it ([`limited`]), or Constructed's, on the Play library
//! ([`constructed`]; without a library there is only Limited). Who watches those sets
//! and whose history commits what is played in them depends on the editors
//! ([`routes`]): an editor with the set open commits Play Mode's writes and
//! syncs them to GitHub; with none, Play Mode commits its own `drafts/` and
//! `games/` writes. Play Mode never takes a set's lock.

use std::path::{Path, PathBuf};

use card::play::{Candidate, Library};
use card::print_run::{self, Folder};
use gpui_kit::*;

use super::{Workspace, switcher};
use crate::theme;

mod constructed;
pub(crate) mod limited;
pub(crate) mod placement;
mod routes;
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

/// Opens Play Mode on `mode`, or brings it to the front as it is: what to
/// show then is the caller's to ask for. `editors` are the sets editor
/// windows have open.
fn open(
    editors: Vec<PathBuf>,
    display: Option<std::rc::Rc<dyn PlatformDisplay>>,
    mode: Mode,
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
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| PlayMode::new(editors, mode, window, cx)))?;
    }
    Ok(())
}

/// Shows `mode` in Play Mode's window, which is open, as it was left.
fn show(mode: Mode, cx: &mut App) {
    match mode {
        Mode::Limited => limited::show(Workspace::show_some_tab, cx),
        Mode::Constructed => {
            if let Some((_, play)) = play_mode(cx) {
                play.update(cx, |play, cx| play.show_constructed(cx));
            }
        }
    }
}

/// Opens Play Mode in `mode` from no editor (its own window's menus, the
/// screenshot script).
pub(crate) fn open_play_mode_in(mode: Mode, cx: &mut App) {
    let editors = switcher::open_sets(None, cx);
    match open(editors, None, mode, cx) {
        Ok(()) => show(mode, cx),
        Err(err) => eprintln!("mtg-ai-set-creator: can't open Play Mode: {err:#}"),
    }
}

/// Shows the collection in `folder`, just put in the Play library from an
/// editor window, in Constructed.
pub(super) fn show_collection(folder: String, cx: &mut App) {
    cx.defer(move |cx| {
        open_play_mode_in(Mode::Constructed, cx);
        let Some((handle, play)) = play_mode(cx) else { return };
        let Some(constructed) = play.read(cx).constructed_workspace().cloned() else { return };
        handle
            .update(cx, |_, window, cx| constructed.update(cx, |this, cx| this.collection_arrived(&folder, window, cx)))
            .ok();
    });
}

impl Workspace {
    /// Play Mode in `mode` (Play Mode ▸ Limited, Play Mode ▸ Constructed,
    /// Play Limited in the set's tree). Limited shows this window's set there: its
    /// Draft Lobby, the set added if it wasn't.
    pub(super) fn open_drafts_in(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if mode == Mode::Limited && self.has_set_open() {
            let root = self.root(cx);
            self.open_limited(move |limited, window, cx| limited.show_set(&root, window, cx), window, cx);
        } else if self.show_play_mode(mode, window, cx) {
            show(mode, cx);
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
        if self.show_play_mode(Mode::Limited, window, cx) {
            limited::show(then, cx);
        }
    }

    /// Whether Play Mode is open now; why it isn't is in the status bar.
    fn show_play_mode(&mut self, mode: Mode, window: &Window, cx: &mut Context<Self>) -> bool {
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
    /// None when its folder can't be opened.
    library: Option<Library>,
    /// The sets editor windows have open.
    editors: Vec<PathBuf>,
    /// Which of the two shows; its workspace is there.
    mode: Mode,
    /// Constructed's workspace ([`constructed`]); none without a library.
    constructed: Option<Entity<Workspace>>,
    /// Limited's workspace ([`limited`]), once opened.
    limited: Option<Entity<Workspace>>,
    /// Edits Constructed kept when it last closed, until it shows and says
    /// so: Limited's status bar leads there.
    kept_edits: Option<SharedString>,
    placement: Option<placement::Placement>,
    routes: routes::Routes,
    _subscriptions: Vec<Subscription>,
}

/// Opens the Play library with the sets the app knows of registered in it,
/// a checkout's sample there as the app's copy ([`crate::repo_sample`]).
fn open_library(editors: &[PathBuf]) -> Option<Library> {
    let opened = Library::open(&library_dir()?).and_then(|library| {
        crate::repo_sample::fold_play_sets(&library);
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
    fn new(editors: Vec<PathBuf>, mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = window.window_handle();
        window.set_window_title("Play Mode");
        cx.set_global(PlayModeWindow(Some((handle, cx.weak_entity()))));
        // The window's one close handler (a window has one): Constructed
        // holds the close while a deck can't be saved.
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| this.update(cx, |play, cx| play.may_close(cx)).unwrap_or(true));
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
            library: open_library(&editors),
            editors,
            mode: Mode::Limited,
            constructed: None,
            limited: None,
            kept_edits: None,
            placement: placement::Placement::capture(window, cx),
            routes: Default::default(),
            _subscriptions: subscriptions,
        };
        this.mount_constructed(window, cx);
        if mode == Mode::Constructed && this.constructed.is_some() {
            this.show_constructed(cx);
        } else {
            this.show_limited(window, cx);
        }
        this.focus_handle(cx).focus(window, cx);
        this.watch_library(cx);
        this
    }

    #[cfg(test)]
    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    #[cfg(test)]
    pub(crate) fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// The workspace that shows, whole.
    fn shown(&self) -> &Entity<Workspace> {
        let shown = match self.mode {
            Mode::Limited => &self.limited,
            Mode::Constructed => &self.constructed,
        };
        shown.as_ref().expect("a mode shows only once its workspace is made")
    }

    /// Goes to `mode`, whose workspace is made. The one left keeps its
    /// tabs, but its tables go out of sight, so that no bot moves unseen.
    fn go(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        for (of, workspace) in [(Mode::Limited, &self.limited), (Mode::Constructed, &self.constructed)] {
            if let Some(workspace) = workspace {
                workspace.update(cx, |workspace, cx| workspace.sync_game_visibility(mode == of, cx));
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

    /// The title bar and the keyboard both check the decks, even when
    /// Limited is in front. Removing a window directly skips the native check.
    fn may_close(&self, cx: &mut App) -> bool {
        self.constructed.as_ref().is_none_or(|view| view.update(cx, |view, cx| view.may_close(cx)))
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
        self.shown().focus_handle(cx)
    }
}

actions!(workspace, [ToggleDraftFullscreen, ClosePlayWindow]);

pub(super) fn bind_keys(cx: &mut App) {
    let key = if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" };
    cx.bind_keys([
        KeyBinding::new(key, ToggleDraftFullscreen, Some("DraftWindow")),
        KeyBinding::new("secondary-w", ClosePlayWindow, Some("DraftWindow")),
    ]);
    // Where no editor takes them: Play Mode's own window.
    cx.on_action(|_: &super::OpenPlayLimited, cx| open_play_mode_in(Mode::Limited, cx));
    cx.on_action(|_: &super::OpenPlayConstructed, cx| open_play_mode_in(Mode::Constructed, cx));
    crate::game_view::bind_keys(cx);
}

impl Render for PlayMode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Both are the editor's workspace, whole: the title bar, the menus,
        // the keys and the zoom are its own.
        let colors = theme::colors(cx);
        div()
            .id("draft-window")
            .key_context("DraftWindow")
            .size_full()
            .overflow_hidden()
            .bg(colors.editor_background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .on_action(|_: &ToggleDraftFullscreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|this, _: &ClosePlayWindow, window, cx| {
                if this.may_close(cx) {
                    window.remove_window();
                }
            }))
            .child(self.shown().clone())
    }
}
