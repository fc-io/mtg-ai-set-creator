//! A batch of art jobs, one image per card: "Generate Art for Cards Without
//! Art…" and "Draw All Art in a Style…" in the app
//! (`workspace/art_batch.rs`), `generate-art --missing` and `--all`
//! (`art_cli.rs`). [`Batch`] is the queue's state, with no window and no
//! backend: each item is pending, running, done, failed or canceled; at
//! most `parallel` run at once ([`Batch::start_next`]). [`run_all`] drives
//! a batch to the end with any async job, as the CLI and the tests do; the
//! workspace drives it with its own art jobs.
//!
//! A run that takes far longer than the backend's usual image
//! ([`stall_after`]: 4 × [`crate::art::ArtBackend::seconds_per_image`], at
//! least 2 minutes) is stalled: Codex's ChatGPT image allowance is spent
//! and the run waits, with no error, for the window to open. While one is,
//! no new item starts, since it would only wait too; starts resume (up to
//! `parallel`) when it finishes. Both drivers try to start items only when
//! the batch starts and after each finish, which is also when a stall can
//! end, so the gate needs no timer.
//!
//! The time left is the rounds still to draw at the backend's time per
//! image until the batch has measured its own pace (3 images done, 5
//! minutes gone), then the items left at that pace ([`Batch::remaining_at`]).
//! Past the stall threshold, the status says what the run waits on
//! ([`Wait`]): the agent, or the backend.

use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use card::art_missing::MissingArt;
use card::{Card, art_versions};
use futures::FutureExt as _;
use futures::StreamExt as _;
use futures::stream::FuturesUnordered;

/// The most a batch draws at once.
pub const MAX_PARALLEL: usize = 8;

/// A run counts as stalled after this many times the backend's seconds
/// per image ...
const STALL_FACTOR: u64 = 4;
/// ... and never before this, so a fast backend's slow image isn't one.
pub const STALL_FLOOR: Duration = Duration::from_secs(120);

/// How long a run goes before it counts as stalled, for a backend that
/// takes about `seconds_each` an image: Codex's (30 s) at 2 minutes, a
/// local mflux render's (60 s) at 4.
pub fn stall_after(seconds_each: u32) -> Duration {
    Duration::from_secs(u64::from(seconds_each) * STALL_FACTOR).max(STALL_FLOOR)
}

/// The time left comes from the batch's own pace once this many images
/// are done ...
const MEASURE_AFTER_IMAGES: usize = 3;
/// ... and this long has gone since the first started.
const MEASURE_AFTER: Duration = Duration::from_secs(5 * 60);

/// The "images at once" setting (`MTG_ART_PARALLEL`; 1 to 8, default 2).
pub fn parallel_from_settings() -> usize {
    (crate::settings::get_u32(crate::settings::Key::ArtParallel) as usize).clamp(1, MAX_PARALLEL)
}

/// Where an item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Running,
    /// Written, as this art path.
    Done(String),
    /// Why it failed.
    Failed(String),
    Cancelled,
}

/// One card (or face) of the batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchItem {
    pub card: PathBuf,
    pub name: String,
    /// The face to draw, 0 for the front.
    pub face: usize,
    pub status: Status,
    /// When it last started running.
    pub started: Option<Instant>,
}

/// How many items are in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pending: usize,
    pub running: usize,
    pub done: usize,
    pub failed: usize,
    pub cancelled: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub items: Vec<BatchItem>,
    pub parallel: usize,
    /// The backend's seconds per image ([`Batch::timed`]; 30, the
    /// default's, until told): the estimate, and when a run stalls.
    pub seconds_each: u32,
    /// When the first item started (since the last retry): the pace
    /// counts from it.
    first_start: Option<Instant>,
    /// The items done before the last retry, which the pace leaves out.
    done_before: usize,
}

/// What a run that has passed the stall threshold waits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Runs wait at the [`crate::art::gate::ArtGate`] while the agent
    /// answers.
    Agent,
    /// Inside the backend, this long: for Codex, its image allowance.
    Backend(Duration),
}

impl Wait {
    /// Of a run that has gone `ran`, when it has passed `threshold`: the
    /// agent while runs wait at the gate (`gate_waiting`), else the backend.
    pub fn of(ran: Duration, threshold: Duration, gate_waiting: usize) -> Option<Wait> {
        (ran >= threshold).then_some(if gate_waiting > 0 { Wait::Agent } else { Wait::Backend(ran) })
    }

    /// "waiting for the agent", "waiting on Codex 3:12", with `backend`
    /// the backend's name ([`short_name`]).
    pub fn describe(self, backend: &str) -> String {
        match self {
            Wait::Agent => "waiting for the agent".into(),
            Wait::Backend(ran) => format!("waiting on {} {}", short_name(backend), clock(ran)),
        }
    }
}

/// Under the estimate, for a backend with an image allowance
/// ([`crate::art::ArtBackend::has_image_allowance`]) and more than
/// [`ALLOWANCE_NOTE_AFTER`] images: the confirmation's and the CLI's.
pub const ALLOWANCE_NOTE: &str = "Codex's ChatGPT image allowance may slow a long batch to a few images per 10 minutes; \
     the estimate updates as images arrive.";
pub const ALLOWANCE_NOTE_AFTER: usize = 5;

/// The CLI's line when a stall begins: `stalled` runs have waited
/// `waited` on `backend` (and, with an image allowance, why).
pub fn stall_line(stalled: usize, waited: Duration, backend: &str, allowance: bool) -> String {
    let runs = if stalled == 1 { "1 run has".to_string() } else { format!("{stalled} runs have") };
    let why = if allowance { ": the account's image allowance is probably spent;" } else { ";" };
    format!("{runs} waited {} on {}{why} no new runs start until one finishes", clock(waited), short_name(backend))
}

/// The CLI's line when it ends: the run that had waited longest ended
/// after `waited`.
pub fn stall_over_line(waited: Duration, backend: &str) -> String {
    format!("a run that waited {} on {} ended; new runs start again", clock(waited), short_name(backend))
}

/// A backend's name without its model or account: "Codex" of "Codex
/// (ChatGPT)", "mflux" of "mflux schnell (local)".
pub fn short_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// "0:42", "12:05", "1:02:03".
pub fn clock(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    let (hours, minutes, seconds) = (secs / 3600, secs / 60 % 60, secs % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

impl Batch {
    pub fn new(missing: impl IntoIterator<Item = MissingArt>, parallel: usize) -> Self {
        let items = missing
            .into_iter()
            .map(|item| BatchItem {
                card: item.path,
                name: item.name,
                face: item.face,
                status: Status::Pending,
                started: None,
            })
            .collect();
        Self { items, parallel: parallel.clamp(1, MAX_PARALLEL), seconds_each: 30, first_start: None, done_before: 0 }
    }

    /// The batch for a backend that takes about `seconds_each` an image
    /// ([`crate::art::ArtBackend::seconds_per_image`]).
    pub fn timed(mut self, seconds_each: u32) -> Self {
        self.seconds_each = seconds_each.max(1);
        self
    }

    /// How long a run goes before it counts as stalled ([`stall_after`]).
    pub fn stall_after(&self) -> Duration {
        stall_after(self.seconds_each)
    }

    /// The running items that have run [`Self::stall_after`] or longer at
    /// `now`, and the longest of those runs; `None` when none has.
    pub fn stalled_at(&self, now: Instant) -> Option<(usize, Duration)> {
        let threshold = self.stall_after();
        let mut stalled = None::<(usize, Duration)>;
        for item in self.items.iter().filter(|item| item.status == Status::Running) {
            let ran = item.started.map_or(Duration::ZERO, |started| now.saturating_duration_since(started));
            if ran >= threshold {
                let (count, longest) = stalled.unwrap_or_default();
                stalled = Some((count + 1, longest.max(ran)));
            }
        }
        stalled
    }

    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for item in &self.items {
            match item.status {
                Status::Pending => counts.pending += 1,
                Status::Running => counts.running += 1,
                Status::Done(_) => counts.done += 1,
                Status::Failed(_) => counts.failed += 1,
                Status::Cancelled => counts.cancelled += 1,
            }
        }
        counts
    }

    /// Marks the next pending item running and returns it, while fewer
    /// than `parallel` run and none is stalled ([`Self::stalled_at`]).
    pub fn start_next(&mut self) -> Option<usize> {
        self.start_next_at(Instant::now())
    }

    /// [`Self::start_next`] at `now`.
    pub fn start_next_at(&mut self, now: Instant) -> Option<usize> {
        if self.counts().running >= self.parallel || self.stalled_at(now).is_some() {
            return None;
        }
        let ix = self.items.iter().position(|item| item.status == Status::Pending)?;
        self.items[ix].status = Status::Running;
        self.items[ix].started = Some(now);
        self.first_start.get_or_insert(now);
        Some(ix)
    }

    /// What the batch waits on at `now`, once a run has stalled
    /// ([`Wait::of`]; `gate_waiting`: the runs waiting at the gate).
    pub fn wait_at(&self, now: Instant, gate_waiting: usize) -> Option<Wait> {
        let (_, longest) = self.stalled_at(now)?;
        Wait::of(longest, self.stall_after(), gate_waiting)
    }

    /// The images done a second, measured since the first start (the last
    /// retry's) once 3 are done and 5 minutes have gone; `None` before.
    pub fn rate_at(&self, now: Instant) -> Option<f64> {
        let elapsed = now.saturating_duration_since(self.first_start?);
        let done = self.counts().done.saturating_sub(self.done_before);
        (done >= MEASURE_AFTER_IMAGES && elapsed >= MEASURE_AFTER).then(|| done as f64 / elapsed.as_secs_f64())
    }

    /// About how long the items left take: at the measured pace
    /// ([`Self::rate_at`]), else in rounds at the backend's time per image.
    pub fn remaining_at(&self, now: Instant) -> Duration {
        let counts = self.counts();
        let left = counts.pending + counts.running;
        match self.rate_at(now) {
            Some(rate) => Duration::from_secs_f64((left as f64 / rate).min(1e9)),
            None => estimate(left, self.seconds_each, self.parallel),
        }
    }

    /// "about 9 min left" while it runs.
    pub fn time_left_at(&self, now: Instant) -> Option<String> {
        (!self.is_finished()).then(|| format!("{} left", describe_duration(self.remaining_at(now))))
    }

    /// While it runs, after its count: what it waits on (`wait`, "waiting
    /// on Codex 3:12"), else the time left.
    pub fn progress_note_at(&self, now: Instant, wait: Option<Wait>, backend: &str) -> Option<String> {
        match wait {
            Some(wait) if !self.is_finished() => Some(wait.describe(backend)),
            _ => self.time_left_at(now),
        }
    }

    /// Records a running item's result: the art written, or the error.
    /// Items not running (canceled meanwhile) keep their state.
    pub fn finish(&mut self, ix: usize, result: Result<String, String>) {
        let Some(item) = self.items.get_mut(ix).filter(|item| item.status == Status::Running) else { return };
        item.status = match result {
            Ok(art) => Status::Done(art),
            Err(err) => Status::Failed(err),
        };
    }

    /// Cancels one pending or running item.
    pub fn cancel(&mut self, ix: usize) {
        if let Some(item) =
            self.items.get_mut(ix).filter(|item| matches!(item.status, Status::Pending | Status::Running))
        {
            item.status = Status::Cancelled;
        }
    }

    /// Cancels every pending and running item; returns the running ones,
    /// whose jobs the caller stops.
    pub fn cancel_all(&mut self) -> Vec<usize> {
        let mut running = Vec::new();
        for (ix, item) in self.items.iter_mut().enumerate() {
            match item.status {
                Status::Running => running.push(ix),
                Status::Pending => {}
                _ => continue,
            }
            item.status = Status::Cancelled;
        }
        running
    }

    /// Queues the failed (and canceled) items again; returns how many.
    pub fn retry_failed(&mut self) -> usize {
        let done = self.counts().done;
        let mut retried = 0;
        for item in &mut self.items {
            if matches!(item.status, Status::Failed(_) | Status::Cancelled) {
                item.status = Status::Pending;
                retried += 1;
            }
        }
        // The pace starts again: the time since the batch ended isn't drawing.
        if retried > 0 {
            self.first_start = None;
            self.done_before = done;
        }
        retried
    }

    /// Nothing left to run.
    pub fn is_finished(&self) -> bool {
        let counts = self.counts();
        counts.pending == 0 && counts.running == 0
    }

    /// For the status bar: "Art 3/12 · Counterspell…" while running (the
    /// number of the item drawing, the first running one's name), then
    /// "Art: 11 done, 1 failed".
    pub fn status_line(&self) -> String {
        let counts = self.counts();
        if let Some(item) = self.items.iter().find(|item| item.status == Status::Running) {
            let at = counts.done + counts.failed + counts.cancelled + 1;
            return format!("Art {at}/{} · {}…", self.items.len(), item.name);
        }
        let mut parts = vec![format!("{} done", counts.done)];
        if counts.failed > 0 {
            parts.push(format!("{} failed", counts.failed));
        }
        if counts.cancelled > 0 {
            parts.push(format!("{} canceled", counts.cancelled));
        }
        if counts.pending > 0 {
            parts.push(format!("{} waiting", counts.pending));
        }
        format!("Art: {}", parts.join(", "))
    }
}

impl Batch {
    /// For the progress strips (`crate::art_progress`): "3/12 ·
    /// Counterspell…" while running, then "11 done, 1 failed".
    pub fn count_line(&self) -> String {
        let line = self.status_line();
        match line.strip_prefix("Art: ").or_else(|| line.strip_prefix("Art ")) {
            Some(rest) => rest.to_string(),
            None => line,
        }
    }

    /// How far it is, 0 to 1: the items done, failed or canceled.
    pub fn fraction(&self) -> f32 {
        let counts = self.counts();
        let ended = counts.done + counts.failed + counts.cancelled;
        if self.items.is_empty() { 1. } else { ended as f32 / self.items.len() as f32 }
    }
}

/// Whether a finished image becomes its card's art (shown and printed),
/// as [`card::art_versions::adopt_art_text`] makes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Adopt {
    /// Only when the card has no real art yet: "Art for cards without
    /// art".
    #[default]
    IfNoArt,
    /// Never: a style batch's, versions to pick from.
    Never,
    /// Always: the card's own Generate art and Generate in
    /// style (the last image that comes), the agent's `generate_art`, and
    /// a style batch with "Use the new art right away".
    Always,
}

impl Adopt {
    /// Whether the image becomes the art of a card that has real art
    /// (`has_real_art`) or not.
    pub fn adopts(self, has_real_art: bool) -> bool {
        match self {
            Adopt::IfNoArt => !has_real_art,
            Adopt::Never => false,
            Adopt::Always => true,
        }
    }

    /// A batch's: "Art for cards without art" (no `style`) only on cards
    /// without real art; a style batch only with `use_now`.
    pub fn for_batch(style: bool, use_now: bool) -> Adopt {
        match (style, use_now) {
            (false, _) => Adopt::IfNoArt,
            (true, true) => Adopt::Always,
            (true, false) => Adopt::Never,
        }
    }

    /// [`Adopt::adopts`] for `card` (a face, read as a card) in the set at
    /// `root`, by whether the art it shows is real (not a placeholder).
    /// Asked when its job starts, before the new image exists.
    pub fn adopts_face(self, root: &Path, card: &Card) -> bool {
        let has_real_art =
            art_versions::primary_art(root, card).is_some_and(|art| !card::art::is_placeholder(&root.join(art)));
        self.adopts(has_real_art)
    }
}

/// The card file `text` with `art` as the art shown and printed of face
/// `face` ([`art_versions::adopt_art_text`]): what the app's jobs and
/// `generate-art` write when an image is adopted. A file that isn't TOML
/// enough for that gets an `art` line on its front; another face stays
/// as it was.
pub fn adopted_text(root: &Path, text: &str, face: usize, art: &str) -> String {
    match art_versions::adopt_art_text(root, text, face, art) {
        Ok(text) => text,
        Err(_) if face == 0 => card::project::set_string_field(text, "art", art),
        Err(_) => text.to_string(),
    }
}

/// A style batch's cards: of `faces` (every card face that wants art,
/// [`card::art_missing::all_art_faces`]), those whose card file the card
/// filter doesn't hide (`hidden`), and how many faces it hides. The app's
/// dialog and `generate-art --all --filtered` pick with it.
pub fn style_batch_faces(faces: Vec<MissingArt>, hidden: &HashSet<PathBuf>) -> (Vec<MissingArt>, usize) {
    let total = faces.len();
    let shown: Vec<MissingArt> = faces.into_iter().filter(|item| !hidden.contains(&item.path)).collect();
    let hidden = total - shown.len();
    (shown, hidden)
}

/// How long `images` should take with `backend`, `parallel` at once: a
/// range from its recorded batches, else its own guess
/// ([`super::timing::estimate`]), e.g. "about 2–5 h".
pub fn describe_estimate(backend: &dyn super::ArtBackend, images: usize, parallel: usize) -> String {
    let history = super::timing::history(backend.name());
    super::timing::estimate(images, backend.seconds_per_image(), parallel, backend.images_per_minute(), &history)
        .describe()
}

/// About how long `images` take at `seconds_each` with `parallel` at once.
pub fn estimate(images: usize, seconds_each: u32, parallel: usize) -> Duration {
    let rounds = images.div_ceil(parallel.max(1)) as u64;
    Duration::from_secs(rounds * u64::from(seconds_each))
}

/// "about 3 min", "about 40 s", "about 2 h 30 min".
pub fn describe_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let minutes = seconds.div_ceil(60);
    match minutes % 60 {
        _ if seconds < 90 => format!("about {seconds} s"),
        _ if minutes < 90 => format!("about {minutes} min"),
        0 => format!("about {} h", minutes / 60),
        rest => format!("about {} h {rest} min", minutes / 60),
    }
}

/// How long a batch took: "46.2 s", "12 min", "2 h 31 min".
pub fn describe_took(took: Duration) -> String {
    let (seconds, minutes) = (took.as_secs(), (took.as_secs() + 30) / 60);
    if seconds < 90 {
        format!("{:.1} s", took.as_secs_f32())
    } else if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

/// The pace of `images` drawn in `took`: "about 5 images per 10 min";
/// `None` for none.
pub fn describe_rate(images: usize, took: Duration) -> Option<String> {
    if images == 0 || took.is_zero() {
        return None;
    }
    let per_ten = images as f64 * 600. / took.as_secs_f64();
    Some(match per_ten.round() as u64 {
        0 => format!("about 1 image per {} min", (took.as_secs_f64() / 60. / images as f64).round().max(11.)),
        1 => "about 1 image per 10 min".into(),
        n => format!("about {n} images per 10 min"),
    })
}

/// What [`run_all`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// This item finished: done or failed.
    Finished(usize),
    /// `every` passed with runs going: a stall may have begun.
    Tick,
}

/// Runs every pending item of `batch` with `job`, `parallel` at a time,
/// reporting each that finishes and, with `every`, a [`Progress::Tick`]
/// that often while items run, so the CLI can say when a stall begins.
pub async fn run_all<F, Fut>(
    batch: &mut Batch,
    mut job: F,
    every: Option<Duration>,
    mut report: impl FnMut(&Batch, Progress),
) where
    F: FnMut(&BatchItem) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let mut running = FuturesUnordered::new();
    loop {
        // The app quitting stops the cards drawing ("was stopped"), and
        // none starts in their place: its CLI couldn't start anyway.
        while !crate::cli_process::quitting()
            && let Some(ix) = batch.start_next()
        {
            running.push(job(&batch.items[ix]).map(move |result| (ix, result)));
        }
        let finished = match every {
            None => running.next().await,
            Some(_) if running.is_empty() => None,
            Some(every) => match futures::future::select(running.next(), sleep(every)).await {
                futures::future::Either::Left((finished, _)) => finished,
                futures::future::Either::Right(_) => {
                    report(batch, Progress::Tick);
                    continue;
                }
            },
        };
        let Some((ix, result)) = finished else { break };
        batch.finish(ix, result);
        report(batch, Progress::Finished(ix));
    }
}

/// Ready after `after`, from a thread of its own: the CLI's batch runs on
/// a plain executor, with no timer.
pub(crate) fn sleep(after: Duration) -> futures::channel::oneshot::Receiver<()> {
    let (done, wait) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        done.send(()).ok();
    });
    wait
}

/// What [`prompts_request`] lists of `items` in the set at `root` (those
/// without an art_prompt): each as "card/x.toml (Name) in <style id>", and
/// a [`super::prompt::style_line`] per style they are drawn in, with
/// `one_off` (a style batch's) over the cards' and the set's.
pub fn prompt_cards(
    root: &Path,
    set: &card::SetMeta,
    items: &[MissingArt],
    one_off: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    // Never a style file behind a link out of the set nobody allowed.
    let all = crate::agent::linked::art_styles(root);
    let (mut cards, mut styles) = (Vec::new(), Vec::new());
    for item in items.iter().filter(|item| !item.has_prompt) {
        let mut line = format!("{} ({})", card::paths::rel(root, &item.path), item.name);
        let face = std::fs::read_to_string(&item.path)
            .ok()
            .and_then(|text| card::Card::from_toml(&text).ok())
            .and_then(|card| card.face(item.face));
        if let Some(face) = face {
            let resolved = card::art_styles::resolve_in(&all, &set.art_style, &[one_off, face.art_style.as_deref()]);
            let style = super::prompt::style_line(&resolved);
            line.push_str(&format!(" in {}", resolved.id().unwrap_or("the set's text style")));
            if !styles.contains(&style) {
                styles.push(style);
            }
        }
        cards.push(line);
    }
    (cards, styles)
}

/// The agent request "Write missing art prompts first" sends, for
/// `cards` ("card/x.toml (Name) in 0-red"), with `styles`, a line each
/// for the styles they are drawn in ([`super::prompt::style_line`]).
/// AI prompt: art-batch
pub fn prompts_request(cards: &[String], styles: &[String]) -> String {
    let mut out = format!(
        "Write an art_prompt for each of these cards, as update_card actions that change only the art_prompt \
         line: {}. One clear scene each, a sentence or two, fitting the card, in English even in a set in another \
         language; nothing written in the picture. {} Vary the framing from card to card (a close-up, a full \
         figure, a wide shot with the subject small; eye level, slightly low or high, head-on; looking at the \
         viewer, away or up) instead of a figure in side profile each time. Don't generate art: the art batch \
         starts when you're done. {} With several cards, that is one short line a card.",
        cards.join(", "),
        crate::agent::prompt::ART_PROMPT_CONTENT,
        crate::agent::prompt::LORE_ART,
    );
    if !styles.is_empty() {
        out.push_str(&format!("\nThe art styles they are drawn in ({}):\n", super::prompt::STYLE_CONTEXT));
        for style in styles {
            out.push_str(&format!("- {style}\n"));
        }
    }
    out
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
