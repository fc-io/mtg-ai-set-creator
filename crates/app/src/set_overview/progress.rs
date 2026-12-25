//! The heading's two long-running actions while they run: "✦ Fill skeleton
//! gaps" and "✦ Art for cards without art" each turn into a spinner, their
//! state and Stop (or Cancel), and a strip under the heading says how far
//! each is. Both read the workspace's own state (its
//! [`crate::set_progress::FillGaps`] and its art batch, which the status
//! bar and the batch panel draw too), so they show however the action was
//! started (the menu, the palette) and survive switching tabs. The page
//! draws them as it took them ([`Progress`]) and is drawn again when the
//! workspace changes them, not for every workspace change. The art
//! batch's rows and the spinner are [`crate::art_progress`]'s, which the
//! style file's Preview draws too.

use std::time::Instant;

use crate::zoom::pt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{OverviewEvent, SetOverview};
use crate::art_progress::{self, ArtProgress, bar, indeterminate, link, row};
use crate::set_progress::FillPhase;
use crate::theme;

/// What the progress controls (the set page's, a style Preview's)
/// ask the workspace for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressAction {
    StopFill,
    /// Show the request's chat and its changes.
    OpenFillChat,
    DismissFill,
    CancelArt,
    RetryArt,
    /// The batch's panel: every card with its result.
    OpenArtPanel,
    DismissArt,
}

/// "Fill skeleton gaps" as the page draws it.
#[derive(Clone, Debug, PartialEq)]
struct FillView {
    line: String,
    running: bool,
    /// Cards came: offer the agent panel.
    cards: bool,
    failed: bool,
}

fn emit(action: ProgressAction, cx: &mut Context<SetOverview>) {
    cx.emit(OverviewEvent::Progress(action));
}

/// What the page shows of the workspace's running actions, as it last
/// drew them: a workspace notify redraws the page only when this changed
/// ([`SetOverview::progress_moved`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Progress {
    fill: Option<FillView>,
    art: Option<ArtProgress>,
}

impl SetOverview {
    /// The running actions as they are now.
    pub(super) fn progress_now(&self, cx: &App) -> Progress {
        let Some(workspace) = self.workspace.upgrade() else { return Progress::default() };
        let workspace = workspace.read(cx);
        let fill = workspace.fill_progress().map(|fill| FillView {
            line: fill.line(Instant::now()),
            running: fill.is_running(),
            cards: matches!(fill.phase, FillPhase::Ready { created } if created > 0),
            failed: matches!(fill.phase, FillPhase::Failed(_)),
        });
        Progress { fill, art: workspace.art_progress() }
    }

    /// Whether the running actions moved since the page drew them.
    pub(super) fn progress_moved(&self, cx: &App) -> bool {
        self.progress_now(cx) != self.progress
    }

    /// Whether each action runs: (Fill skeleton gaps, the art batch).
    pub(super) fn running(&self) -> (bool, bool) {
        let Progress { fill, art } = &self.progress;
        (fill.as_ref().is_some_and(|fill| fill.running), art.as_ref().is_some_and(|art| art.running))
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
        art_progress::running_button(id, state, stop, cx).on_click(cx.listener(move |_, _, _, cx| emit(action, cx)))
    }

    /// The strip under the heading, while either action runs or has a
    /// result to show.
    pub(super) fn render_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Progress { fill, art } = self.progress.clone();
        if fill.is_none() && art.is_none() {
            return None;
        }
        let colors = theme::colors(cx);
        let fill_row = fill.map(|fill| {
            let color = if fill.failed { colors.error } else { colors.text };
            row()
                .child(div().min_w(pt(150.)).flex_none().text_color(colors.text_muted).child("Fill skeleton gaps"))
                .child(if fill.running { indeterminate("fill-bar", &colors) } else { bar(1., &colors) })
                .child(div().flex_1().min_w_0().overflow_hidden().text_color(color).child(fill.line))
                .when(fill.running, |el| el.child(link("fill-stop", "Stop", ProgressAction::StopFill, emit, cx)))
                .when(fill.cards, |el| {
                    el.child(link("fill-open", "Open agent panel →", ProgressAction::OpenFillChat, emit, cx))
                })
                .when(!fill.running, |el| el.child(link("fill-dismiss", "✕", ProgressAction::DismissFill, emit, cx)))
        });
        let art_row = art.map(|art| {
            let title = art.title(None);
            art_progress::art_rows(&art, title, false, emit, cx)
        });
        Some(art_progress::strip(cx).children(fill_row).children(art_row))
    }
}
