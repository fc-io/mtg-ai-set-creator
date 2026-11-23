//! The heading's two long-running actions while they run: "✦ Fill skeleton
//! gaps" and "✦ Art for cards without art" each turn into a spinner, their
//! state and Stop (or Cancel), and a strip under the heading says how far
//! each is. Both read the workspace's own state (its
//! [`crate::set_progress::FillGaps`] and its art batch, which the status
//! bar and the batch panel draw too), so they show however the action was
//! started (the menu, the palette) and survive switching tabs.

use std::time::{Duration, Instant};

use crate::zoom::pt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::{ON, UNDER, hex};
use super::{OverviewEvent, SetOverview};
use crate::art::batch::Status;
use crate::set_progress::FillPhase;
use crate::theme;

/// What the set page's progress controls ask the workspace for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressAction {
    StopFill,
    /// Show the request's chat and its review list.
    OpenFillChat,
    DismissFill,
    CancelArt,
    RetryArt,
    /// The batch's panel: every card with its result.
    OpenArtPanel,
    DismissArt,
}

/// "Fill skeleton gaps" as the page draws it.
struct FillView {
    line: String,
    running: bool,
    /// Cards came: offer the agent panel.
    cards: bool,
    failed: bool,
}

/// The art batch as the page draws it.
struct ArtView {
    line: String,
    fraction: f32,
    running: bool,
    /// Waiting for the agent's art prompts before drawing.
    waiting: bool,
    failed: usize,
    ticks: Vec<Tick>,
}

#[derive(Clone, Copy)]
enum Tick {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl SetOverview {
    fn fill_view(&self, cx: &App) -> Option<FillView> {
        let workspace = self.workspace.upgrade()?;
        let fill = workspace.read(cx).fill_progress()?;
        Some(FillView {
            line: fill.line(Instant::now()),
            running: fill.is_running(),
            cards: matches!(fill.phase, FillPhase::Ready { review, created } if review + created > 0),
            failed: matches!(fill.phase, FillPhase::Failed(_)),
        })
    }

    fn art_view(&self, cx: &App) -> Option<ArtView> {
        let workspace = self.workspace.upgrade()?;
        let (batch, waiting) = workspace.read(cx).batch_progress()?;
        let ticks = batch
            .items
            .iter()
            .map(|item| match item.status {
                Status::Pending => Tick::Pending,
                Status::Running => Tick::Running,
                Status::Done(_) => Tick::Done,
                Status::Failed(_) => Tick::Failed,
                Status::Cancelled => Tick::Cancelled,
            })
            .collect();
        Some(ArtView {
            line: if waiting { "Asking the agent for art prompts first…".into() } else { batch.progress_line() },
            fraction: batch.fraction(),
            running: waiting || !batch.is_finished(),
            waiting,
            failed: batch.counts().failed,
            ticks,
        })
    }

    /// Whether each action runs: (Fill skeleton gaps, the art batch).
    pub(super) fn running(&self, cx: &App) -> (bool, bool) {
        (self.fill_view(cx).is_some_and(|fill| fill.running), self.art_view(cx).is_some_and(|art| art.running))
    }

    /// The heading's button while its action runs: a spinner, `state` and
    /// Stop.
    pub(super) fn running_button(
        &self,
        id: &'static str,
        state: &'static str,
        stop: &'static str,
        action: ProgressAction,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px_2()
            .py_0p5()
            .rounded(pt(4.))
            .border_1()
            .border_color(colors.border_focused)
            .bg(colors.ghost_element_selected)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(spinner(id, colors.border_focused))
            .child(state)
            .child(div().text_color(colors.text_muted).child("·"))
            .child(div().text_color(hex(UNDER)).child(stop))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Progress(action))))
    }

    /// The strip under the heading, while either action runs or has a
    /// result to show.
    pub(super) fn render_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let fill = self.fill_view(cx);
        let art = self.art_view(cx);
        if fill.is_none() && art.is_none() {
            return None;
        }
        let colors = theme::colors(cx);
        let link = |id: &'static str, label: &'static str, action: ProgressAction, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_none()
                .text_color(colors.border_focused)
                .cursor_pointer()
                .hover(|el| el.underline())
                .child(label)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Progress(action))))
        };
        let row = || div().flex().flex_row().items_center().gap_3().text_size(theme::TEXT_UI_SM_SIZE);
        let fill_row = fill.map(|fill| {
            let color = if fill.failed { colors.error } else { colors.text };
            row()
                .child(div().w(pt(150.)).flex_none().text_color(colors.text_muted).child("Fill skeleton gaps"))
                .child(if fill.running { indeterminate("fill-bar", &colors) } else { bar(1., &colors) })
                .child(div().flex_1().min_w_0().overflow_hidden().text_color(color).child(fill.line))
                .when(fill.running, |el| el.child(link("fill-stop", "Stop", ProgressAction::StopFill, cx)))
                .when(fill.cards, |el| {
                    el.child(link("fill-open", "Open agent panel →", ProgressAction::OpenFillChat, cx))
                })
                .when(!fill.running, |el| el.child(link("fill-dismiss", "✕", ProgressAction::DismissFill, cx)))
        });
        let art_row = art.map(|art| {
            let ticks = div().flex().flex_row().flex_wrap().gap(pt(2.)).max_w(pt(360.)).children(
                art.ticks.iter().enumerate().map(|(ix, tick)| {
                    let (color, opacity) = match tick {
                        Tick::Pending => (colors.text_placeholder, 0.35),
                        Tick::Running => (colors.border_focused, 1.),
                        Tick::Done => (hex(ON), 1.),
                        Tick::Failed => (colors.error, 1.),
                        Tick::Cancelled => (colors.text_placeholder, 0.15),
                    };
                    let square = div().size(pt(7.)).rounded(pt(1.5)).bg(color).opacity(opacity);
                    if matches!(tick, Tick::Running) {
                        square
                            .with_animation(
                                SharedString::from(format!("art-tick-{ix}")),
                                Animation::new(Duration::from_millis(900))
                                    .repeat()
                                    .with_easing(pulsating_between(0.3, 1.0)),
                                |square, delta| square.opacity(delta),
                            )
                            .into_any_element()
                    } else {
                        square.into_any_element()
                    }
                }),
            );
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    row()
                        .child(div().w(pt(150.)).flex_none().text_color(colors.text_muted).child("Art without art"))
                        .child(if art.waiting { indeterminate("art-bar", &colors) } else { bar(art.fraction, &colors) })
                        .child(div().flex_1().min_w_0().overflow_hidden().text_color(colors.text).child(art.line))
                        .when(art.failed > 0, |el| {
                            el.child(div().flex_none().text_color(colors.error).child(format!("{} failed", art.failed)))
                                .child(link("art-retry", "Retry failed", ProgressAction::RetryArt, cx))
                        })
                        .when(art.running, |el| {
                            el.child(link("art-cancel", "Cancel all", ProgressAction::CancelArt, cx))
                        })
                        .child(link("art-panel", "Details", ProgressAction::OpenArtPanel, cx))
                        .when(!art.running, |el| el.child(link("art-dismiss", "✕", ProgressAction::DismissArt, cx))),
                )
                .child(div().pl(pt(162.)).child(ticks))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(pt(6.))
                .bg(colors.panel_background)
                .border_1()
                .border_color(colors.border_variant)
                .children(fill_row)
                .children(art_row),
        )
    }
}

/// A pulsing dot: work on its way.
fn spinner(id: &'static str, color: Hsla) -> AnimationElement<Div> {
    div().flex_none().size(pt(8.)).rounded_full().bg(color).with_animation(
        SharedString::from(format!("{id}-spinner")),
        Animation::new(Duration::from_millis(900)).repeat().with_easing(pulsating_between(0.25, 1.0)),
        |dot, delta| dot.opacity(delta),
    )
}

const BAR_WIDTH: f32 = 160.;

fn track(colors: &theme::ThemeColors) -> Div {
    div().relative().flex_none().w(pt(BAR_WIDTH)).h(pt(6.)).rounded(pt(3.)).overflow_hidden().bg(colors.border)
}

/// A bar `fraction` full.
fn bar(fraction: f32, colors: &theme::ThemeColors) -> Div {
    track(colors).child(div().h_full().w(relative(fraction.clamp(0., 1.))).bg(colors.border_focused))
}

/// A bar with a segment sliding across: waiting, with no way to tell how
/// long.
fn indeterminate(id: &'static str, colors: &theme::ThemeColors) -> Div {
    track(colors).child(
        div().absolute().top_0().h_full().w(relative(0.3)).rounded(pt(3.)).bg(colors.border_focused).with_animation(
            id,
            Animation::new(Duration::from_millis(1400)).repeat().with_easing(bounce(ease_in_out)),
            |segment, delta| segment.left(relative(delta * 0.7)),
        ),
    )
}
