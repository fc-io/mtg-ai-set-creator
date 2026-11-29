//! "✦ Fill skeleton gaps" (the set page's button, the palette and the
//! menu): one agent request for up to five cards for the biggest gaps,
//! of the card type the set page's skeleton shows if one is picked
//! (`card::type_skeleton`). Its progress ([`FillGaps`]) belongs to the
//! workspace, so it survives switching tabs; the set page draws it, and
//! the agent panel shows the request's chat as any other.

use std::time::{Duration, Instant};

use gpui_kit::*;

use super::Workspace;
use crate::set_cards::SetCards;
use crate::set_overview::ProgressAction;
use crate::set_progress::FillGaps;

/// How often the elapsed time moves.
const TICK: Duration = Duration::from_secs(1);

/// The request on its way, or how it ended until dismissed.
#[derive(Default)]
pub struct FillState {
    pub fill: Option<FillGaps>,
    _watch: Option<Subscription>,
    _tick: Option<Task<()>>,
}

impl Workspace {
    /// Asks the agent for new cards for the set's biggest skeleton gaps.
    pub(super) fn fill_skeleton_gaps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fill.fill.as_ref().is_some_and(FillGaps::is_running) {
            self.open_fill_chat(window, cx);
            return;
        }
        self.write_all(cx);
        let root = self.root(cx);
        let cards = SetCards::read_cards(&root);
        let cards: Vec<&card::Card> = cards.iter().map(|(_, card)| card).collect();
        let set = self.project.read(cx).set.clone();
        let report = card::design::Report::of(&set, cards.iter().copied());
        let kind = crate::workspace::load_skeleton_type(&root);
        let gaps = match kind {
            Some(kind) => card::type_skeleton::gaps(&report, &cards, kind),
            None => report.gaps(),
        };
        let missing: i64 = gaps.iter().map(|gap| gap.missing().max(0)).sum();
        if missing == 0 {
            let what = kind.map(|kind| format!(" for {}s", kind.key())).unwrap_or_default();
            self.notice = Some(format!("The skeleton has no gaps{what}").into());
            cx.notify();
            return;
        }
        if self.agent.read(cx).is_busy() {
            self.notice = Some("The agent is busy; fill the gaps when it has answered".into());
            cx.notify();
            return;
        }
        let count = missing.clamp(1, 5);
        // AI prompt: fill-gaps
        let prompt = crate::agent::prompt::fill_gaps_request(
            count,
            kind.map(|kind| kind.key()),
            &card::design::goals_summary(&report.targets),
            &card::design::gap_summary(&gaps, 8),
        );
        self.right_open = true;
        if !self.agent.update(cx, |agent, cx| agent.ask_tracked(&prompt, window, cx)) {
            return;
        }
        self.fill.fill = Some(FillGaps::start(count, kind, Instant::now()));
        self.fill._watch = Some(cx.observe(&self.agent, |this, agent, cx| {
            let Some((streamed, outcome)) = agent.read(cx).tracked() else { return };
            let outcome = outcome.cloned();
            let Some(fill) = this.fill.fill.as_mut() else { return };
            fill.streamed(streamed);
            if let Some(outcome) = outcome {
                fill.finish(outcome);
                this.fill._watch = None;
                this.fill._tick = None;
            }
            cx.notify();
        }));
        self.fill._tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// Stops the request (the set page's Stop).
    pub(super) fn cancel_fill(&mut self, cx: &mut Context<Self>) {
        self.agent.update(cx, |agent, cx| agent.stop_tracked(cx));
        if let Some(fill) = self.fill.fill.as_mut() {
            fill.cancel();
        }
        self.fill._watch = None;
        self.fill._tick = None;
        cx.notify();
    }

    /// Opens the agent panel on the request's chat and its review list.
    pub(super) fn open_fill_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.show_tracked(window, cx));
        cx.notify();
    }

    /// Hides the set page's strip once the request has ended.
    pub(super) fn dismiss_fill(&mut self, cx: &mut Context<Self>) {
        if !self.fill.fill.as_ref().is_some_and(FillGaps::is_running) {
            self.fill = FillState::default();
            cx.notify();
        }
    }

    /// What the set page's progress controls ask for.
    pub(super) fn progress_action(&mut self, action: ProgressAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            ProgressAction::StopFill => self.cancel_fill(cx),
            ProgressAction::OpenFillChat => self.open_fill_chat(window, cx),
            ProgressAction::DismissFill => self.dismiss_fill(cx),
            ProgressAction::CancelArt => self.cancel_batch(cx),
            ProgressAction::RetryArt => self.retry_batch(window, cx),
            ProgressAction::OpenArtPanel => self.open_missing_art(cx),
            ProgressAction::DismissArt => self.dismiss_batch(cx),
        }
    }

    /// The request, for the set page.
    pub fn fill_progress(&self) -> Option<&FillGaps> {
        self.fill.fill.as_ref()
    }
}
