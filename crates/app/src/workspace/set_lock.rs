//! A set open in another app ([`crate::set_lock`]; `docs/development.md`,
//! "A set open in two apps"). The window holds its set's lock while the
//! set is open. Opening a set another app has open asks first: Switch to
//! It, Open Anyway or Cancel. A set opened anyway is marked in the status
//! bar until this window gets its lock, the next time the window is active
//! after the other app closed it. At launch (or in a new window) nothing
//! opens until that's answered: the window shows "No set open"
//! ([`Workspace::render_parked`]) behind the question, and Cancel opens the
//! recent sets there; a new window closes instead when the app has others.

use std::path::PathBuf;

use card::set_lock::Holder;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::render::{TITLE_BAR_HEIGHT, build_badge, window_controls};
use super::*;
use crate::set_lock::{Claim, Shared, can_activate, describe};
use crate::theme;

/// The status bar's warning color, as the sync status's.
const WARN: u32 = 0xdec184;

/// How a set opens: with its lock, or without (opened anyway, or a folder
/// that can't have one).
pub(super) struct Opened {
    held: Option<Shared>,
    also_open_in: Option<Holder>,
}

#[derive(Default)]
pub(super) struct LockState {
    /// The open set's lock, shared with this app's other windows on it.
    held: Option<Shared>,
    /// Who had the set open when it was opened anyway.
    also_open_in: Option<Holder>,
    /// The question, while it shows.
    prompt: Option<Prompt>,
    /// What the last question was about (its set's name and who has it),
    /// for the window with no set open.
    asked: Option<(String, String)>,
    /// Whether a set is open: not until the first one asked for opens.
    open: bool,
}

impl LockState {
    /// Constructed's library, which has no lock: it is open.
    pub(super) fn opened_library(&mut self) {
        self.open = true;
    }

    pub(super) fn opened(&mut self, lock: Opened) {
        self.held = lock.held;
        self.also_open_in = lock.also_open_in;
        self.prompt = None;
        self.open = true;
    }
}

/// A set another app has open, asked about.
struct Prompt {
    root: PathBuf,
    name: String,
    holder: Holder,
}

impl Workspace {
    /// Opens the set at `root` in this window ([`Self::open_claimed`]),
    /// unless another app has it open: then asks first. A checkout's
    /// `examples/sample-set` opens as the app's copy, which the status bar
    /// names ([`crate::repo_sample`]): every way a set opens comes here, so
    /// nothing in the app writes in, renames or deletes the repository's.
    pub fn open_project(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some((root, told)) = self.not_the_repo_sample(root, window, cx) else { return };
        let root = card::platform::canonical_or_same(&root);
        let opened = match crate::set_lock::claim(&root) {
            Claim::Held(lock) => Opened { held: Some(lock), also_open_in: None },
            Claim::Unlocked => Opened { held: None, also_open_in: None },
            Claim::Elsewhere(holder) => {
                self.ask_about_lock(root, holder, window, cx);
                return self.tell_copy_opened(told, cx);
            }
        };
        self.open_claimed(root, opened, window, cx);
        self.tell_copy_opened(told, cx);
    }

    /// `root`, or, for a checkout's sample, the app's copy and what to say
    /// once it is open ([`crate::repo_sample::redirect`]). None when no
    /// copy could be made: the status bar says why, nothing opens, and a
    /// window with no set shows the recent sets.
    pub(super) fn not_the_repo_sample(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(PathBuf, Option<String>)> {
        match crate::repo_sample::redirect(&root) {
            Ok(redirected) => Some(redirected),
            Err(err) => {
                if !self.has_set_open() && self.switcher.is_none() {
                    self.toggle_switcher(window, cx);
                }
                self.notice = Some(format!("{err:#}").into());
                cx.notify();
                None
            }
        }
    }

    /// Says `told` (a checkout's sample opened as the app's copy) in the
    /// status bar, before what opening the set said.
    pub(super) fn tell_copy_opened(&mut self, told: Option<String>, cx: &mut Context<Self>) {
        let Some(told) = told else { return };
        let notice = match self.notice.take() {
            Some(also) => format!("{told}. {also}"),
            None => told,
        };
        self.notice = Some(notice.into());
        cx.notify();
    }

    /// Whether a set is open in the window: not while the first one asked
    /// for waits on the question.
    pub(super) fn has_set_open(&self) -> bool {
        self.lock.open
    }

    fn ask_about_lock(&mut self, root: PathBuf, holder: Holder, window: &mut Window, cx: &mut Context<Self>) {
        let name = crate::project::Project::open(root.clone()).display_name();
        self.switcher = None;
        self.palette = None;
        self.lock.asked = Some((name.clone(), describe(&holder)));
        self.lock.prompt = Some(Prompt { root, name, holder });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn switch_to_holder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.lock.prompt.take() else { return };
        if !crate::set_lock::activate(prompt.holder.pid) {
            self.notice = Some(format!("Couldn't bring {} to the front", describe(&prompt.holder)).into());
        }
        self.after_prompt(false, window, cx);
    }

    pub(super) fn open_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.lock.prompt.take() else { return };
        self.open_claimed(prompt.root, Opened { held: None, also_open_in: Some(prompt.holder) }, window, cx);
    }

    pub(super) fn cancel_lock_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lock.prompt.take().is_some() {
            self.after_prompt(true, window, cx);
        }
    }

    /// The question answered without opening its set. A window with no
    /// set open closes when the app has others; else Cancel shows the
    /// recent sets.
    fn after_prompt(&mut self, cancelled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lock.open && cx.windows().len() > 1 {
            window.remove_window();
            return;
        }
        if !self.lock.open && cancelled {
            self.toggle_switcher(window, cx);
        }
        cx.notify();
    }

    /// Escape cancels the question; whether the key was its.
    pub(super) fn lock_prompt_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.lock.prompt.is_none() || event.keystroke.key != "escape" {
            return false;
        }
        self.cancel_lock_prompt(window, cx);
        true
    }

    /// Takes the lock of a set opened anyway, when the window becomes active
    /// and the other app has closed the set.
    pub(super) fn retake_lock_when_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let subscription = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.retake_lock(cx);
            }
        });
        self._subscriptions.push(subscription);
    }

    pub(super) fn retake_lock(&mut self, cx: &mut Context<Self>) {
        if self.lock.also_open_in.is_none() {
            return;
        }
        match crate::set_lock::claim(&self.root(cx)) {
            Claim::Held(lock) => {
                self.lock.held = Some(lock);
                self.lock.also_open_in = None;
                self.notice = Some("No other app has this set open now".into());
            }
            Claim::Elsewhere(holder) => self.lock.also_open_in = Some(holder),
            Claim::Unlocked => {}
        }
        cx.notify();
    }

    /// The question: who has the set open, and Switch to It (an app on
    /// this Mac), Open Anyway or Cancel.
    pub(super) fn render_lock_prompt(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let prompt = self.lock.prompt.as_ref()?;
        let colors = theme::colors(cx);
        let can_switch = can_activate(&prompt.holder);
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} is already open", prompt.name)),
            )
            .child(div().child(format!(
                "It's open in {}. If both have it open, both write the same files.",
                describe(&prompt.holder)
            )))
            .child(div().text_color(colors.text_muted).child(
                "Each app saves, records the set's history and syncs it to GitHub on its own, so changes made in \
                 both at once can overwrite each other.",
            ));
        let buttons = div()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(colors.border_variant)
            .child(
                button("lock-cancel", "Cancel", !can_switch)
                    .on_click(cx.listener(|this, _, window, cx| this.cancel_lock_prompt(window, cx))),
            )
            .child(
                button("lock-open-anyway", "Open Anyway", false)
                    .on_click(cx.listener(|this, _, window, cx| this.open_anyway(window, cx))),
            )
            .when(can_switch, |el| {
                el.child(
                    button("lock-switch", "Switch to It", true)
                        .on_click(cx.listener(|this, _, window, cx| this.switch_to_holder(window, cx))),
                )
            });
        Some(
            div()
                .id("lock-prompt-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(80.))
                .bg(hsla(0., 0., 0., 0.35))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.cancel_lock_prompt(window, cx)),
                )
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(520.))
                        .flex()
                        .flex_col()
                        .bg(colors.panel_background)
                        .border_1()
                        .border_color(colors.border)
                        .rounded(px(8.))
                        .shadow_lg()
                        .text_size(theme::TEXT_UI_SIZE)
                        .text_color(colors.text)
                        .child(body)
                        .child(buttons),
                ),
        )
    }

    /// The status bar's mark on a set opened anyway: who else has it open
    /// (a click brings that app to the front, where it can).
    pub(super) fn render_lock_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let holder = self.lock.also_open_in.as_ref()?;
        let colors = theme::colors(cx);
        let who = describe(holder);
        let can_switch = can_activate(holder);
        let pid = holder.pid;
        let tip = format!(
            "{who} has this set open too, and both write its files. Close it there: this window takes the set's \
             lock the next time it's active{}",
            if can_switch { ". Click to switch to it" } else { "" }
        );
        Some(
            div()
                .id("lock-status")
                .px_1p5()
                .rounded(px(4.))
                .whitespace_nowrap()
                .text_color(rgb(WARN))
                .hover(|el| el.bg(colors.ghost_element_hover))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .when(can_switch, |el| {
                    el.cursor_pointer().on_click(move |_, _, _| {
                        crate::set_lock::activate(pid);
                    })
                })
                .child(format!("⚠ Also open in {who}"))
                .into_any_element(),
        )
    }

    /// The window with no set open: the set asked for at launch (or in a
    /// new window) is open in another app. The recent sets, Open Folder…
    /// and New Set… open another, or the same one (asking again).
    pub(super) fn render_parked(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let why = self.lock.asked.as_ref().map(|(name, who)| format!("{name} is open in {who}."));
        let title_bar = div()
            .id("title-bar")
            .flex()
            .flex_row()
            .items_center()
            .h(TITLE_BAR_HEIGHT)
            .flex_none()
            .bg(colors.title_bar_background)
            .border_b_1()
            .border_color(colors.border)
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.title_bar_should_move = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.title_bar_should_move = false))
            .on_mouse_move(cx.listener(|this, _, window, _| {
                if this.title_bar_should_move {
                    this.title_bar_should_move = false;
                    window.start_window_move();
                }
            }))
            // Which build this is, as the set's title bar shows it.
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h_full()
                    .when(!cfg!(windows), |el| el.pr_3())
                    .children(build_badge(cx))
                    .when(cfg!(windows), |el| el.child(window_controls(window.is_maximized(), cx))),
            );
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.lock_prompt_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &SwitchSet, window, cx| this.toggle_switcher(window, cx)))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.open_folder(window, cx)))
            .on_action(cx.listener(|this, _: &NewSet, window, cx| this.new_set(window, cx)))
            .on_action(cx.listener(|this, _: &AddMagicSet, window, cx| this.add_magic_set(window, cx)))
            .on_action(cx.listener(Self::open_recent))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .text_size(theme::TEXT_UI_SIZE)
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("No set open"))
                    .children(why.map(|why| div().text_color(colors.text_muted).child(why)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .pt_2()
                            .child(
                                button("parked-recent", "Recent Sets…")
                                    .on_click(cx.listener(|this, _, window, cx| this.toggle_switcher(window, cx))),
                            )
                            .child(
                                button("parked-open-folder", "Open Folder…")
                                    .on_click(cx.listener(|this, _, window, cx| this.open_folder(window, cx))),
                            )
                            .child(
                                button("parked-new-set", "New Set…")
                                    .on_click(cx.listener(|this, _, window, cx| this.new_set(window, cx))),
                            ),
                    ),
            )
            .children(self.render_switcher(cx))
            .children(self.render_set_dialog(cx))
            .children(self.render_github_dialog(cx))
            .children(self.render_sample_dialog(cx))
            .children(self.render_lock_prompt(cx))
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "set_lock_tests.rs"]
mod tests;
