//! Draft Simulator is a native window, not a second editor. It owns the
//! only DraftView (and bot job) for a set. The editor keeps owning the
//! set lock, watcher, history and GitHub sync.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::print_run::{self, Folder};
use gpui_kit::*;

use super::{CloseActiveTab, MinimizeWindow, ResetZoom, Workspace, ZoomIn, ZoomOut, ZoomWindow, switcher};
use crate::draft_view::{DraftEvent, DraftView};
use crate::{theme, zoom};

mod placement;
#[cfg(test)]
mod tests;

/// Only the native window holds its contents alive. Closing it releases
/// the draft, its tasks, and the subscription routing edits to the set.
#[derive(Default)]
struct Simulators(HashMap<PathBuf, (AnyWindowHandle, WeakEntity<DraftView>)>);
impl Global for Simulators {}

pub(crate) fn draft_window(root: &Path, cx: &App) -> Option<AnyWindowHandle> {
    let windows = &cx.try_global::<Simulators>()?.0;
    windows.get(root).or_else(|| windows.get(&card::platform::canonical_or_same(root))).map(|(handle, _)| *handle)
}

pub(super) fn draft_view(root: &Path, cx: &App) -> Option<Entity<DraftView>> {
    cx.try_global::<Simulators>()?.0.get(root)?.1.upgrade()
}

impl Workspace {
    pub(super) fn open_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_simulator(window, cx);
    }

    /// Simulate Draft explicitly goes to setup; plain opens never reset
    /// an in-progress draft or start a second job.
    pub(super) fn simulate_draft(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = print_run::folder_of(path) else { return };
        if let Some(view) = self.show_simulator(window, cx) {
            view.update(cx, |view, cx| view.setup(print_run::stem_of(path), folder == Folder::Boosters, cx));
        }
    }

    fn show_simulator(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Entity<DraftView>> {
        if !self.has_set_open() {
            return None;
        }
        // Setup reads runs, booster recipes and cards straight from disk.
        self.write_all(cx);
        let root = self.root(cx);
        if let Some(handle) = draft_window(&root, cx) {
            let view = draft_view(&root, cx)?;
            handle
                .update(cx, |_, window, cx| {
                    window.activate_window();
                    view.read(cx).focus_handle(cx).focus(window, cx);
                })
                .ok();
            return Some(view);
        }
        let name = self.project.read(cx).display_name();
        let options = placement::options(&root, &name, window, cx);
        match gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Simulator::new(root, window, cx))) {
            Ok((_, simulator)) => Some(simulator.read(cx).view.clone()),
            Err(err) => {
                self.notice = Some(format!("Can't open Draft Simulator: {err}").into());
                cx.notify();
                None
            }
        }
    }

    /// Switches already flush pending edits in `open_claimed`. A native
    /// editor close can precede the history timer and application quit.
    pub(super) fn editor_closed(&mut self, cx: &mut Context<Self>) {
        if self.has_set_open() && draft_window(&self.root(cx), cx).is_some() {
            self.write_all(cx);
            self.commit_history_now(None);
            // If only the simulator remains, removing it will quit the
            // app. Use the same bounded final sync as application quit.
            if cx.windows().len() == 1 {
                self.github_quit(cx);
            } else {
                self.github_project_closing(cx);
            }
            self.detach_drafts(cx);
        }
    }

    /// A set without an editor would no longer have a lock or watcher.
    /// Wait until native close observers have finished, then check again:
    /// another editor may be carrying on with this set.
    pub(super) fn detach_drafts(&self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let Some(handle) = draft_window(&root, cx) else { return };
        cx.defer(move |cx| {
            if switcher::editor_for(&root, None, cx).is_none() {
                handle.update(cx, |_, window, _| window.remove_window()).ok();
            }
        });
    }
}

struct Simulator {
    root: PathBuf,
    view: Entity<DraftView>,
    placement: Option<placement::Placement>,
    _subscriptions: Vec<Subscription>,
}

impl Simulator {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = window.window_handle();
        let view = cx.new(|cx| DraftView::new(root.clone(), cx));
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.default_global::<Simulators>().0.insert(root.clone(), (handle, view.downgrade()));
        let weak = cx.weak_entity();
        let subscriptions = vec![
            cx.subscribe(&view, |this, _, event, cx| this.draft_event(event, cx)),
            cx.observe_window_bounds(window, |this, window, cx| {
                if let Some(placement) = placement::Placement::capture(window, cx) {
                    this.placement = Some(placement);
                }
            }),
            cx.on_window_closed(move |cx, id| {
                if id == handle.window_id() {
                    cx.default_global::<Simulators>().0.retain(|_, (window, _)| *window != handle);
                    if let Some(shell) = weak.upgrade() {
                        shell.read(cx).save_placement();
                    }
                }
            }),
            cx.on_app_quit(|this, _| {
                this.save_placement();
                async {}
            }),
        ];
        Self { root, view, placement: placement::Placement::capture(window, cx), _subscriptions: subscriptions }
    }

    fn save_placement(&self) {
        if let Some(placement) = &self.placement {
            placement.save(&self.root);
        }
    }

    fn draft_event(&self, event: &DraftEvent, cx: &mut App) {
        // Neither the frontmost window nor the original editor is
        // necessarily showing this set anymore.
        let Some((handle, editor)) = switcher::editor_for(&self.root, None, cx) else { return };
        match event {
            DraftEvent::Open(path) => {
                if !path.starts_with(&self.root) || !card::project::is_card_file(path) {
                    return;
                }
                handle
                    .update(cx, |_, window, cx| {
                        window.activate_window();
                        editor.update(cx, |this, cx| this.open_path(path.clone(), window, cx));
                    })
                    .ok();
            }
            DraftEvent::Changed(file) => {
                // Coalesce picks like other autosaves; this also schedules GitHub sync.
                editor.update(cx, |this, cx| this.schedule_history_commit(&[self.root.join(file)], &self.root, cx));
            }
        }
    }
}

actions!(workspace, [ToggleDraftFullscreen]);

pub(super) fn bind_keys(cx: &mut App) {
    let key = if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" };
    cx.bind_keys([KeyBinding::new(key, ToggleDraftFullscreen, Some("DraftWindow"))]);
}

impl Render for Simulator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.is_window_active() {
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
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &ZoomIn, _, cx| zoom::step(zoom::Step::In, cx))
            .on_action(|_: &ZoomOut, _, cx| zoom::step(zoom::Step::Out, cx))
            .on_action(|_: &ResetZoom, _, cx| zoom::step(zoom::Step::Reset, cx))
            .child(zoom::zoomed(self.view.clone(), zoom::get(cx)))
    }
}

/// The native menu bar while the simulator has focus. Don't offer
/// workspace actions that would operate on a different window's tabs.
pub(crate) fn draft_menus(fullscreen: bool) -> Vec<Menu> {
    use super::{BringAllToFront, OpenDocs, OpenShortcutsDoc, Quit};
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
                MenuItem::action("Reset Zoom", ResetZoom),
                MenuItem::separator(),
                MenuItem::action(full, ToggleDraftFullscreen),
            ],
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
            vec![MenuItem::action("Documentation", OpenDocs), MenuItem::action("Keyboard Shortcuts", OpenShortcutsDoc)],
        ),
    ]
}
