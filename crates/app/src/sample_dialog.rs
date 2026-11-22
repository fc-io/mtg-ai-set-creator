//! The Sample Set dialog over the window (`docs/sample-set.md`): asking
//! before Reset Sample Set…, the download's progress, what went wrong
//! (with Sign In with GitHub… when that would help), and the offer of a
//! newer sample. The workspace does the work ([`crate::workspace`]'s
//! `sample.rs`) and carries out what it emits ([`SampleEvent`]).

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

use crate::theme;

pub enum SampleEvent {
    /// Reset Sample Set… confirmed.
    Reset,
    /// "A newer sample set is available": take it.
    GetNewer,
    /// Not now: don't offer this version again.
    Decline,
    Retry,
    SignIn,
    Dismiss,
}

/// What the dialog shows.
#[derive(Clone)]
pub enum Stage {
    /// `kept`: the name the old copy is kept under, beside the fresh one.
    ConfirmReset {
        version: Option<u32>,
        kept: SharedString,
    },
    Working {
        what: SharedString,
        done: u64,
        total: u64,
    },
    Failed {
        message: SharedString,
        sign_in: bool,
    },
    Newer {
        have: u32,
        latest: u32,
        kept: SharedString,
    },
}

pub struct SampleDialog {
    pub stage: Stage,
    focus: FocusHandle,
}

impl EventEmitter<SampleEvent> for SampleDialog {}

impl Focusable for SampleDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

impl SampleDialog {
    pub fn new(stage: Stage, cx: &mut Context<Self>) -> Self {
        Self { stage, focus: cx.focus_handle() }
    }

    pub fn set_stage(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.stage = stage;
        cx.notify();
    }

    /// Updates a download's progress.
    pub fn progress(&mut self, done: u64, total: u64, cx: &mut Context<Self>) {
        if let Stage::Working { done: d, total: t, .. } = &mut self.stage
            && (*d, *t) != (done, total)
        {
            (*d, *t) = (done, total);
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Enter is the stage's main button.
        let event = match (event.keystroke.key.as_str(), &self.stage) {
            ("escape", _) => SampleEvent::Dismiss,
            ("enter", Stage::ConfirmReset { .. }) => SampleEvent::Reset,
            ("enter", Stage::Newer { .. }) => SampleEvent::GetNewer,
            ("enter", Stage::Failed { sign_in: true, .. }) => SampleEvent::SignIn,
            ("enter", Stage::Failed { .. }) => SampleEvent::Retry,
            _ => return,
        };
        cx.stop_propagation();
        cx.emit(event);
    }

    fn button(
        &self,
        id: &'static str,
        label: &'static str,
        event: fn() -> SampleEvent,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id).label(label).on_click(cx.listener(move |_, _, _, cx| cx.emit(event())))
    }

    fn body(&self, cx: &mut Context<Self>) -> (Vec<AnyElement>, Vec<Button>) {
        let colors = theme::colors(cx);
        let text = |text: String| div().text_color(colors.text).child(text).into_any_element();
        let note = |text: String| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text).into_any_element()
        };
        match self.stage.clone() {
            Stage::ConfirmReset { version, kept } => (
                vec![
                    text("Reset the sample set to the original?".into()),
                    note(format!(
                        "Your copy, with any changes you made, is kept beside it as “{kept}” (in Open Recent too), \
                         and a fresh copy of the newest sample set{} takes its place.",
                        version.map(|v| format!(" (you have v{v})")).unwrap_or_default()
                    )),
                ],
                vec![
                    self.button("sample-cancel", "Cancel", || SampleEvent::Dismiss, cx).ghost(),
                    self.button("sample-reset", "Reset Sample Set", || SampleEvent::Reset, cx).primary(),
                ],
            ),
            Stage::Working { what, done, total } => {
                let fraction = if total > 0 { (done as f32 / total as f32).clamp(0., 1.) } else { 0. };
                let detail = if total > 0 {
                    format!("{} of {}", megabytes(done), megabytes(total))
                } else {
                    "Asking GitHub…".to_string()
                };
                let bar = div()
                    .h(px(6.))
                    .w_full()
                    .rounded(px(3.))
                    .bg(colors.border_variant)
                    .child(div().h_full().rounded(px(3.)).bg(colors.text_accent).w(relative(fraction)));
                (
                    vec![text(what.to_string()), bar.into_any_element(), note(detail)],
                    vec![self.button("sample-hide", "Hide", || SampleEvent::Dismiss, cx).ghost()],
                )
            }
            Stage::Failed { message, sign_in } => {
                let mut buttons = vec![
                    self.button("sample-close", "Close", || SampleEvent::Dismiss, cx).ghost(),
                    self.button("sample-retry", "Try Again", || SampleEvent::Retry, cx),
                ];
                if sign_in {
                    buttons.push(
                        self.button("sample-sign-in", "Sign In with GitHub…", || SampleEvent::SignIn, cx).primary(),
                    );
                }
                let mut lines = vec![div().text_color(colors.error).child(message).into_any_element()];
                if sign_in {
                    lines.push(note(
                        "The sample set is published on GitHub in a private repository: signing in as someone \
                         with access lets the app download it."
                            .into(),
                    ));
                }
                (lines, buttons)
            }
            Stage::Newer { have, latest, kept } => (
                vec![
                    text(format!("A newer sample set is available (v{latest}; you have v{have})")),
                    note(format!("Getting it resets your copy: your copy, with any changes, is kept as “{kept}”.")),
                ],
                vec![
                    self.button("sample-not-now", "Not Now", || SampleEvent::Decline, cx).ghost(),
                    self.button("sample-get", "Get the New Sample Set", || SampleEvent::GetNewer, cx).primary(),
                ],
            ),
        }
    }
}

impl Render for SampleDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let (lines, buttons) = self.body(cx);
        div()
            .id("sample-dialog")
            .key_context("SampleDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(480.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().flex_1().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child("Sample Set"))
                    .child(
                        Button::new("sample-dialog-close")
                            .label("×")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SampleEvent::Dismiss))),
                    ),
            )
            .child(div().flex().flex_col().gap_2().px_4().py_3().children(lines))
            .child(div().flex().flex_row().justify_end().gap_2().px_4().pb_3().children(buttons))
    }
}
