//! Switching sets: the set switcher ([`crate::set_switcher`]) over the
//! window (⌃R, ⌥⌘O, or the set's name in the title bar), File ▸ Open
//! Recent, and the recent list kept up to date. Each set's open tabs come
//! back when it opens again ([`super::session`]), and its agent thread
//! too (the agent panel keeps one per set). A set already open in another
//! window is brought to the front rather than opened twice; one open in
//! another app asks first ([`super::set_lock`]).

use super::*;
use crate::set_switcher::{SetSwitcher, SwitcherEvent};

/// Opens a recent set in this window (File ▸ Open Recent).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenRecentSet {
    pub path: PathBuf,
}

actions!(workspace, [SwitchSet]);

/// Every window's workspace, to find a set that is already open.
#[derive(Default)]
struct OpenWindows(Vec<(AnyWindowHandle, WeakEntity<Workspace>)>);

impl Global for OpenWindows {}

/// Register editors, not utility windows. Remove the handle at native
/// close even if something still holds an entity for the workspace.
pub(super) fn register_window(window: &Window, cx: &mut Context<Workspace>) -> Subscription {
    let handle = window.window_handle();
    let workspace = cx.weak_entity();
    let windows = cx.default_global::<OpenWindows>();
    windows.0.retain(|(_, weak)| weak.upgrade().is_some());
    windows.0.push((handle, workspace.clone()));
    cx.on_window_closed(move |cx, id| {
        if id == handle.window_id() {
            cx.default_global::<OpenWindows>().0.retain(|(window, _)| *window != handle);
            workspace.update(cx, |this, cx| this.editor_closed(cx)).ok();
        }
    })
}

/// The sets editor windows have open, except `except`'s (the workspace
/// updating now, which can't be read).
pub(super) fn open_sets(except: Option<&Entity<Workspace>>, cx: &App) -> Vec<PathBuf> {
    let Some(windows) = cx.try_global::<OpenWindows>() else { return Vec::new() };
    windows
        .0
        .iter()
        .filter_map(|(_, weak)| {
            let workspace = weak.upgrade().filter(|workspace| Some(workspace) != except)?;
            let this = workspace.read(cx);
            this.has_set_open().then(|| this.root(cx))
        })
        .collect()
}

/// An editor window with no set open (the welcome window), to open one in.
pub(super) fn editor_without_set(cx: &App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.try_global::<OpenWindows>()?.0.iter().find_map(|(window, weak)| {
        let workspace = weak.upgrade()?;
        let this = workspace.read(cx);
        (!this.has_set_open()).then_some((*window, workspace))
    })
}

/// An editor window to do something in that needs no set of its own: one
/// with no set open, else any.
pub(super) fn any_editor(cx: &App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    editor_without_set(cx).or_else(|| {
        let windows = cx.try_global::<OpenWindows>()?;
        windows.0.iter().find_map(|(window, weak)| Some((*window, weak.upgrade()?)))
    })
}

/// Find the editor that still owns this set, excluding the workspace
/// that's currently updating (if any).
pub(super) fn editor_for(
    root: &Path,
    except: Option<&Entity<Workspace>>,
    cx: &App,
) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    let windows = cx.try_global::<OpenWindows>()?;
    windows.0.iter().find_map(|(window, weak)| {
        let workspace = weak.upgrade().filter(|workspace| Some(workspace) != except)?;
        let this = workspace.read(cx);
        (this.has_set_open() && this.root(cx) == root).then_some((*window, workspace))
    })
}

impl Workspace {
    /// The set switcher, opened (or left open) from Play Mode.
    pub(super) fn show_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.is_none() {
            self.toggle_switcher(window, cx);
        }
    }

    pub(super) fn toggle_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.take().is_some() {
            self.focus_handle.focus(window, cx);
            cx.notify();
            return;
        }
        self.palette = None;
        // No set marked open in a window that has none ([`super::set_lock`]).
        let root = if self.has_set_open() { self.root(cx) } else { PathBuf::new() };
        let switcher = cx.new(|cx| SetSwitcher::new(root, window, cx));
        self._subscriptions.push(cx.subscribe_in(&switcher, window, |this, _, event: &SwitcherEvent, window, cx| {
            this.switcher = None;
            this.focus_handle.focus(window, cx);
            match event {
                SwitcherEvent::Open { path, new_window: false } => this.switch_to(path.clone(), window, cx),
                SwitcherEvent::Open { path, new_window: true } => this.open_in_new_window(path.clone(), cx),
                SwitcherEvent::OpenFolder => this.open_folder(window, cx),
                SwitcherEvent::NewSet => this.new_set(window, cx),
                SwitcherEvent::AddMagicSet => this.add_magic_set(window, cx),
                SwitcherEvent::OpenSample => this.open_sample_set(window, cx),
                SwitcherEvent::OpenFromGitHub => this.open_github_dialog(crate::github::dialog::Mode::Open, window, cx),
                SwitcherEvent::ShareOnGitHub => this.open_github_dialog(crate::github::dialog::Mode::Share, window, cx),
                SwitcherEvent::Dismiss => {}
            }
            cx.notify();
        }));
        self.switcher = Some(switcher);
        cx.notify();
    }

    pub(super) fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Opens the set at `root` in this window, unless another window has
    /// it, which then comes to the front (or another app does: [`Self::open_project`]).
    /// A checkout's sample is the app's copy ([`crate::repo_sample`]).
    pub(super) fn switch_to(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some((root, told)) = self.not_the_repo_sample(root, window, cx) else { return };
        let root = card::platform::canonical_or_same(&root);
        if self.refuse_collection(&root, cx) || (root == self.root(cx) && self.has_set_open()) {
            return self.tell_copy_opened(told, cx);
        }
        if let Some((other, _)) = editor_for(&root, Some(&cx.entity()), cx) {
            other.update(cx, |_, window, _| window.activate_window()).ok();
            return;
        }
        self.open_project(root, window, cx);
        self.tell_copy_opened(told, cx);
    }

    /// Whether the folder at `root` is a deck collection's, which isn't
    /// opened as a set; says where it goes.
    fn refuse_collection(&mut self, root: &Path, cx: &mut Context<Self>) -> bool {
        if sync::kind::Kind::of(root) != Some(sync::kind::Kind::Collection) {
            return false;
        }
        self.notice = Some(
            "That folder is a deck collection, not a set: collections are in Play Mode ▸ Constructed, and GitHub ▸ Open \
             from GitHub… puts a shared one there"
                .into(),
        );
        cx.notify();
        true
    }

    pub(super) fn open_in_new_window(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let root = card::platform::canonical_or_same(&root);
        // A checkout's sample is the app's copy, perhaps open already; the
        // new window opens it and says so ([`crate::repo_sample`]).
        let opens = crate::repo_sample::redirect(&root).map_or_else(|_| root.clone(), |(copy, _)| copy);
        let opens = card::platform::canonical_or_same(&opens);
        if self.refuse_collection(&opens, cx) {
            return;
        }
        let this = cx.entity();
        if let Some((window, _)) = editor_for(&opens, Some(&this), cx) {
            window.update(cx, |_, window, _| window.activate_window()).ok();
            return;
        }
        if opens == self.root(cx) && self.has_set_open() {
            self.notice = Some("That set is open in this window".into());
            return;
        }
        cx.defer(move |cx| {
            if let Err(err) = crate::open_set_window(root, cx) {
                eprintln!("mtg-ai-set-creator: can't open a window: {err:#}");
            }
        });
    }

    /// What closing the set will stop, for the status bar.
    pub(super) fn stop_jobs(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let agent = self.agent.read(cx).is_busy();
        let art = self.running_art_jobs() - self.batch_jobs();
        let batch = self.stop_batch();
        self.fill = Default::default();
        self.art_jobs.clear();
        let mut stopped = Vec::new();
        if agent {
            stopped.push("the agent's reply".to_string());
        }
        stopped.extend(batch);
        if art > 0 {
            stopped.push(format!("{art} art job{}", if art == 1 { "" } else { "s" }));
        }
        (!stopped.is_empty()).then(|| format!("Stopped {} in the last set", stopped.join(" and ")))
    }

    /// Puts the open set first in the recent list and the menus.
    pub(super) fn remember_recent(&self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        crate::recent::touch(&project.root, &project.display_name(), &project.set.code);
        crate::menus::refresh(cx);
    }

    pub(super) fn open_recent(&mut self, action: &OpenRecentSet, window: &mut Window, cx: &mut Context<Self>) {
        if !action.path.join(files::SET_FILE).is_file() {
            self.notice = Some(format!("{} is gone, or no longer a set", action.path.display()).into());
            cx.notify();
            return;
        }
        self.switch_to(action.path.clone(), window, cx);
    }

    pub(super) fn render_switcher(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let switcher = self.switcher.clone()?;
        Some(
            div()
                .id("switcher-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(48.))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.switcher = None;
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    }),
                )
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(switcher)),
        )
    }
}
