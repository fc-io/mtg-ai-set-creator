//! "Generate Art for Cards Without Art…": one image for every card with no
//! real art (`card::art_missing`), after a confirmation ([`Confirm`]: how
//! many, the backend, the time it takes, and what to do about cards with no
//! `art_prompt`). The queue ([`crate::art::batch::Batch`]) runs as ordinary
//! art jobs ([`super::art_jobs`]), `parallel` at a time, so each card's tab
//! shows its pending tile and each finished image is written, made the
//! card's art and committed to the history on its own, as a single
//! "Generate art" is. The status bar shows the progress ("Art 3/12 ·
//! Counterspell…"), and a click on it opens the batch's panel: every card
//! with its result, Cancel all and Retry failed. The batch belongs to the
//! workspace, so it keeps running across tabs; switching sets cancels it
//! with a notice, as it does the other jobs.
//!
//! "Draw All Art in a Style…" is the same batch over every card (the ones
//! the card filter shows, when it hides some: the confirmation names the
//! filter and offers every card instead, [`FilterChoice`]), with a style:
//! each image is drawn
//! in it and written as a new version only, never shown or printed, so the
//! sidebar's art versions offer it card by card; or, with "Use the new art
//! right away" (kept in the set's `session.toml`), made the card's art as
//! the cards without art's images are.
//!
//! The confirmation's cards follow the filter while it is open; Generate
//! takes them as they are then into the [`Batch`], which never looks at the
//! filter again: changing it while the batch draws changes nothing.

use std::collections::HashMap;
use std::time::Instant;

use card::art_missing::{self, MissingArt};
use gpui_kit::*;

use super::Workspace;
use crate::art::batch::{self, Batch};

actions!(workspace, [GenerateMissingArt, DrawAllArtInStyle]);

/// The cards the confirmation names before "…and N more".
pub const LISTED: usize = 4;

/// What to do about cards without an `art_prompt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptChoice {
    /// Ask the agent to write them all in one request first.
    Agent,
    /// Draw from the card's name, type line and flavor text.
    FromCard,
    /// Leave those cards out.
    Skip,
}

/// The confirmation before a batch starts.
pub struct Confirm {
    pub missing: Vec<MissingArt>,
    pub parallel: usize,
    pub prompts: PromptChoice,
    /// A style batch's style: every card, new versions only.
    pub style: Option<String>,
    /// A style batch while the card filter hides cards: the filter's
    /// cards or all of them.
    pub filter: Option<FilterChoice>,
    /// A style batch: each image becomes its card's art (shown and
    /// printed), not only a version.
    pub use_now: bool,
}

/// A style batch's cards while the card filter hides some: the ones it
/// shows (the default) or every card.
#[derive(Clone, Debug)]
pub struct FilterChoice {
    /// The filter's parts, "Colour: G; Card type: creature".
    pub label: String,
    pub shown: Vec<MissingArt>,
    pub all: Vec<MissingArt>,
    /// "All N cards instead" is chosen.
    pub all_cards: bool,
}

impl FilterChoice {
    /// "12 cards (the current filter: Colour: G)".
    pub fn filtered_label(&self) -> String {
        format!("{} (the current filter: {})", cards(self.shown.len()), self.label)
    }

    /// "All 120 cards instead".
    pub fn all_label(&self) -> String {
        format!("All {} instead", cards(self.all.len()))
    }
}

fn cards(n: usize) -> String {
    format!("{n} card{}", if n == 1 { "" } else { "s" })
}

impl Confirm {
    /// Draws the filter's cards, or with `all` every card.
    pub fn set_all_cards(&mut self, all: bool) {
        if let Some(choice) = &mut self.filter {
            choice.all_cards = all;
            self.missing = if all { choice.all.clone() } else { choice.shown.clone() };
        }
    }

    /// The cards the list shows: the first [`LISTED`], then "…and N more".
    pub fn listed(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .missing
            .iter()
            .take(LISTED)
            .map(|item| if item.has_prompt { item.name.clone() } else { format!("{} (no art_prompt)", item.name) })
            .collect();
        if self.missing.len() > LISTED {
            names.push(format!("…and {} more", self.missing.len() - LISTED));
        }
        names
    }

    pub fn without_prompt(&self) -> usize {
        self.missing.iter().filter(|item| !item.has_prompt).count()
    }

    /// How many images the batch will draw.
    pub fn images(&self) -> usize {
        match self.prompts {
            PromptChoice::Skip => self.missing.len() - self.without_prompt(),
            _ => self.missing.len(),
        }
    }
}

/// A batch on its way, or finished and not yet dismissed.
pub struct Running {
    pub batch: Batch,
    /// Art job id → the batch item it draws.
    jobs: HashMap<usize, usize>,
    /// Waiting for the agent's art prompts before drawing.
    pub waiting_for_agent: bool,
    /// The cards left out for having no `art_prompt`.
    pub skipped: Vec<String>,
    pub panel_open: bool,
    /// A style batch's style ([`Confirm::style`]) and its name.
    pub style: Option<String>,
    style_name: String,
    /// [`Confirm::use_now`].
    use_now: bool,
    /// When its first image started, and whether its pace was recorded
    /// for the next estimate ([`crate::art::timing`]).
    drawing_since: Option<std::time::Instant>,
    recorded: bool,
    _agent_watch: Option<Subscription>,
}

#[derive(Default)]
pub struct BatchState {
    pub confirm: Option<Confirm>,
    pub run: Option<Running>,
}

impl Workspace {
    /// Opens the confirmation (or, while a batch runs, its panel).
    pub(super) fn open_missing_art(&mut self, cx: &mut Context<Self>) {
        self.write_all(cx);
        if let Some(run) = self.batch.run.as_mut().filter(|run| !run.batch.is_finished() || run.waiting_for_agent) {
            run.panel_open = true;
            cx.notify();
            return;
        }
        let missing = art_missing::cards_without_art(&self.root(cx));
        let parallel = self.batch_parallel();
        // Without the text AI, drawn from the card ([`crate::ai_gate`]).
        let agent = !crate::ai_gate::off(cx).text;
        let prompts = if agent && missing.iter().any(|item| !item.has_prompt) {
            PromptChoice::Agent
        } else {
            PromptChoice::FromCard
        };
        self.batch.confirm = Some(Confirm { missing, parallel, prompts, style: None, filter: None, use_now: false });
        cx.notify();
    }

    /// Opens the confirmation of a style batch in `style` (the set's
    /// default when `None`): every card face that wants art, those the
    /// card filter shows unless "All N cards instead" is chosen.
    pub(super) fn open_style_batch(&mut self, style: Option<String>, cx: &mut Context<Self>) {
        self.write_all(cx);
        if let Some(run) = self.batch.run.as_mut().filter(|run| !run.batch.is_finished() || run.waiting_for_agent) {
            run.panel_open = true;
            cx.notify();
            return;
        }
        let root = self.root(cx);
        let style = style.unwrap_or_else(|| {
            let set = self.project.read(cx).set.art_style.clone();
            card::art_styles::resolve(&root, &set, &[]).id().unwrap_or(card::art_styles::DEFAULT_ID).to_string()
        });
        let (missing, filter) = self.style_batch_cards(cx);
        let parallel = self.batch_parallel();
        // Most cards drawn again have a scene already; the rest from the card.
        let prompts = PromptChoice::FromCard;
        let use_now = super::session::load_use_new_art(&root);
        self.batch.confirm = Some(Confirm { missing, parallel, prompts, style: Some(style), filter, use_now });
        cx.notify();
    }

    /// A style batch's cards: every card face that wants art and the card
    /// filter shows ([`batch::style_batch_faces`], as `generate-art --all
    /// --filtered` picks them), and the choice of every card while the
    /// filter hides some.
    fn style_batch_cards(&self, cx: &App) -> (Vec<MissingArt>, Option<FilterChoice>) {
        let filter = self.filters.read(cx).filter();
        let all = art_missing::all_art_faces(&self.root(cx));
        let (shown, hidden) = batch::style_batch_faces(all.clone(), &self.search.hidden_cards(filter));
        if hidden == 0 {
            return (all, None);
        }
        let label = filter.active_groups().join("; ");
        (shown.clone(), Some(FilterChoice { label, shown, all, all_cards: false }))
    }

    /// While a style batch's confirmation is open, its cards follow the
    /// card filter (keeping "All N cards instead" if chosen), so Generate
    /// draws what the filter shows when it is pressed.
    pub(super) fn refresh_style_confirm(&mut self, cx: &mut Context<Self>) {
        if !self.batch.confirm.as_ref().is_some_and(|confirm| confirm.style.is_some()) {
            return;
        }
        let (missing, filter) = self.style_batch_cards(cx);
        let Some(confirm) = self.batch.confirm.as_mut() else { return };
        let all_cards = confirm.filter.as_ref().is_some_and(|choice| choice.all_cards);
        confirm.missing = missing;
        confirm.filter = filter;
        confirm.set_all_cards(all_cards);
    }

    /// The confirmation's "All N cards instead" (`all`) or the filter's.
    pub(super) fn set_batch_all_cards(&mut self, all: bool, cx: &mut Context<Self>) {
        if let Some(confirm) = self.batch.confirm.as_mut() {
            confirm.set_all_cards(all);
        }
        cx.notify();
    }

    /// The confirmation's "Use the new art right away", kept for next time.
    pub(super) fn set_batch_use_now(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(confirm) = self.batch.confirm.as_mut() else { return };
        confirm.use_now = on;
        super::session::save_use_new_art(&self.root(cx), on);
        cx.notify();
    }

    /// Starts the batch the confirmation describes: its cards now are the
    /// batch's, whatever the filter does after.
    pub(super) fn start_missing_art(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.batch.confirm.take() else { return };
        let ask_agent = confirm.prompts == PromptChoice::Agent && confirm.without_prompt() > 0;
        if ask_agent && self.agent.read(cx).is_busy() {
            self.notice = Some("The agent is busy; generate the art when it has answered".into());
            self.batch.confirm = Some(confirm);
            cx.notify();
            return;
        }
        let (items, skipped): (Vec<MissingArt>, Vec<MissingArt>) =
            confirm.missing.iter().cloned().partition(|item| item.has_prompt || confirm.prompts != PromptChoice::Skip);
        if items.is_empty() {
            self.notice = Some("No cards to draw".into());
            cx.notify();
            return;
        }
        let style_name = confirm.style.as_deref().map_or_else(String::new, |id| {
            card::art_styles::find(&self.root(cx), id).map_or_else(|| id.to_string(), |entry| entry.label().to_string())
        });
        let mut run = Running {
            batch: Batch::new(items, confirm.parallel).timed(self.art_backend.seconds_per_image()),
            jobs: HashMap::new(),
            waiting_for_agent: ask_agent,
            skipped: skipped.into_iter().map(|item| item.name).collect(),
            panel_open: false,
            style: confirm.style.clone(),
            style_name,
            use_now: confirm.use_now,
            drawing_since: None,
            recorded: false,
            _agent_watch: None,
        };
        if ask_agent {
            let root = self.root(cx);
            let set = self.project.read(cx).set.clone();
            let (cards, styles) =
                crate::art::batch::prompt_cards(&root, &set, &confirm.missing, confirm.style.as_deref());
            // AI prompt: art-batch
            let prompt = crate::art::batch::prompts_request(&cards, &styles);
            run._agent_watch = Some(cx.observe_in(&self.agent, window, |this, agent, window, cx| {
                if !agent.read(cx).is_busy() {
                    this.agent_prompts_written(window, cx);
                }
            }));
            self.right_open = true;
            self.agent.update(cx, |agent, cx| agent.ask(&prompt, window, cx));
            // After the agent has sent it: if it didn't, draw anyway.
            cx.defer_in(window, |this, window, cx| {
                if !this.agent.read(cx).is_busy() {
                    this.agent_prompts_written(window, cx);
                }
            });
        }
        self.batch.run = Some(run);
        self.pump_batch(window, cx);
    }

    fn agent_prompts_written(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.batch.run.as_mut().filter(|run| run.waiting_for_agent) else { return };
        run.waiting_for_agent = false;
        run._agent_watch = None;
        self.pump_batch(window, cx);
    }

    /// Starts items while fewer than `parallel` draw and none is stalled
    /// ([`Batch::start_next`]). Called when the batch starts and after each
    /// job ends ([`Self::batch_job_ended`]), which is when a stall ends.
    fn pump_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(run) = self.batch.run.as_mut().filter(|run| !run.waiting_for_agent) {
            let Some(ix) = run.batch.start_next() else { break };
            let (path, face) = (run.batch.items[ix].card.clone(), run.batch.items[ix].face);
            let adopt = batch::Adopt::for_batch(run.style.is_some(), run.use_now);
            // A batch draws each face's first art prompt, its default.
            let options = super::art_jobs::ArtOptions { adopt, style: run.style.clone(), prompt: 0 };
            let started = self.generate_face_art_with(&path, face, 1, options, window, cx);
            let Some(run) = self.batch.run.as_mut() else { break };
            match started {
                Ok(job) => {
                    run.jobs.insert(job, ix);
                    run.drawing_since.get_or_insert_with(std::time::Instant::now);
                }
                Err(err) => run.batch.finish(ix, Err(format!("{err:#}"))),
            }
        }
        let backend = self.art_backend.name().to_string();
        if let Some(run) = self.batch.run.as_mut()
            && run.batch.is_finished()
            && !run.waiting_for_agent
        {
            // Its pace, once, for the next estimate.
            if let Some(since) = run.drawing_since.filter(|_| !run.recorded) {
                run.recorded = true;
                crate::art::timing::record(&backend, run.batch.counts().done, run.batch.parallel, since.elapsed());
            }
            let mut notice = run.batch.status_line();
            if !run.skipped.is_empty() {
                notice.push_str(&format!(", {} skipped (no art_prompt)", run.skipped.len()));
            }
            self.notice = Some(notice.into());
        }
        cx.notify();
    }

    /// Told by [`super::art_jobs`] when a job ends: its first image, its
    /// error, or `None` when it was cancelled. Returns whether the job
    /// was the batch's.
    pub(super) fn batch_job_ended(
        &mut self,
        job: usize,
        result: Option<Result<String, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(run) = self.batch.run.as_mut() else { return false };
        let Some(ix) = run.jobs.remove(&job) else { return false };
        match result {
            Some(result) => run.batch.finish(ix, result),
            None => run.batch.cancel(ix),
        }
        // Defer, so the job that ended is gone before the next starts.
        cx.defer_in(window, |this, window, cx| this.pump_batch(window, cx));
        true
    }

    pub(super) fn cancel_batch(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.batch.run.as_mut() else { return };
        let running = run.batch.cancel_all();
        run.waiting_for_agent = false;
        run._agent_watch = None;
        let jobs: Vec<usize> = run.jobs.iter().filter(|(_, ix)| running.contains(ix)).map(|(job, _)| *job).collect();
        run.jobs.clear();
        self.art_jobs.retain(|job| !jobs.contains(&job.id));
        self.notice = Some(run.batch.status_line().into());
        self.sync_art_jobs(cx);
        cx.notify();
    }

    pub(super) fn retry_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = self.batch.run.as_mut() {
            run.batch.retry_failed();
        }
        self.pump_batch(window, cx);
    }

    /// Hides the panel; a finished batch is dismissed.
    pub(super) fn close_batch_panel(&mut self, cx: &mut Context<Self>) {
        match &mut self.batch.run {
            Some(run) if run.batch.is_finished() && !run.waiting_for_agent => self.batch.run = None,
            Some(run) => run.panel_open = false,
            None => {}
        }
        cx.notify();
    }

    /// Stops the batch for a set switch; says how many cards weren't drawn.
    pub(super) fn stop_batch(&mut self) -> Option<String> {
        self.batch.confirm = None;
        let run = self.batch.run.take()?;
        let counts = run.batch.counts();
        let left = counts.pending + counts.running;
        (left > 0 || run.waiting_for_agent).then(|| {
            let left = left.max(1);
            format!("the art batch ({left} card{} not drawn)", if left == 1 { "" } else { "s" })
        })
    }

    /// Forgets a finished batch (the set page's ✕); a running one stays.
    pub(super) fn dismiss_batch(&mut self, cx: &mut Context<Self>) {
        if self.batch.run.as_ref().is_some_and(|run| run.batch.is_finished() && !run.waiting_for_agent) {
            self.batch.run = None;
            cx.notify();
        }
    }

    /// The batch as the progress strips draw it (the set page's, the Art
    /// Styles page's), however it was started.
    pub fn art_progress(&self) -> Option<crate::art_progress::ArtProgress> {
        let run = self.batch.run.as_ref()?;
        let style = run.style.clone().map(|id| (id, run.style_name.clone()));
        let mut progress = crate::art_progress::ArtProgress::new(&run.batch, run.waiting_for_agent, style);
        if let Some(note) = self.batch_note(run, Instant::now()) {
            progress.line = format!("{} · {note}", progress.line);
        }
        Some(progress)
    }

    /// While the batch draws, after its count: what it waits on once a run
    /// has stalled ("waiting on Codex 3:12", "waiting for the agent"),
    /// else the time left ([`Batch::progress_note_at`]).
    pub(super) fn batch_note(&self, run: &Running, now: Instant) -> Option<String> {
        if run.waiting_for_agent {
            return None;
        }
        let wait = run.batch.wait_at(now, crate::art::gate::global().waiting());
        run.batch.progress_note_at(now, wait, self.art_backend.name())
    }

    /// Whether a run of the batch has stalled: its status moves each second.
    pub(super) fn batch_stalled(&self, now: Instant) -> bool {
        self.batch.run.as_ref().is_some_and(|run| run.batch.stalled_at(now).is_some())
    }

    /// The confirmation's "at once" to begin with: the last batch's, else
    /// the "images at once" setting, at most the backend's most (Codex: 3).
    fn batch_parallel(&self) -> usize {
        let parallel = self.batch.run.as_ref().map_or_else(batch::parallel_from_settings, |run| run.batch.parallel);
        parallel.min(self.art_backend.max_parallel())
    }

    /// The art jobs the batch is running.
    pub(super) fn batch_jobs(&self) -> usize {
        self.batch.run.as_ref().map_or(0, |run| run.jobs.len())
    }
}
