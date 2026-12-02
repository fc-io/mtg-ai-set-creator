//! A batch of art jobs, one image per card: "Generate Art for Cards Without
//! Art…" and "Draw All Art in a Style…" in the app
//! (`workspace/art_batch.rs`), `generate-art --missing` and `--all`
//! (`art_cli.rs`). [`Batch`] is the queue's state, with no window and no
//! backend: each item is pending, running, done, failed or cancelled; at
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
        Self { items, parallel: parallel.clamp(1, MAX_PARALLEL), seconds_each: 30 }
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
        Some(ix)
    }

    /// Records a running item's result: the art written, or the error.
    /// Items not running (cancelled meanwhile) keep their state.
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

    /// Queues the failed (and cancelled) items again; returns how many.
    pub fn retry_failed(&mut self) -> usize {
        let mut retried = 0;
        for item in &mut self.items {
            if matches!(item.status, Status::Failed(_) | Status::Cancelled) {
                item.status = Status::Pending;
                retried += 1;
            }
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
            parts.push(format!("{} cancelled", counts.cancelled));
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

    /// How far it is, 0 to 1: the items done, failed or cancelled.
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
    /// Only when the card has no real art yet: a single "Generate art"
    /// and "Art for cards without art".
    #[default]
    IfNoArt,
    /// Never: a style batch's or a test image's, versions to pick from.
    Never,
    /// Always: a style batch with "Use the new art right away".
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

    /// A batch's: "Art for cards without art" (no `style`) adopts as a
    /// single image does; a style batch only with `use_now`.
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

/// About how long `images` take at `seconds_each` with `parallel` at once.
pub fn estimate(images: usize, seconds_each: u32, parallel: usize) -> Duration {
    let rounds = images.div_ceil(parallel.max(1)) as u64;
    Duration::from_secs(rounds * u64::from(seconds_each))
}

/// "about 3 min", "about 40 s".
pub fn describe_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 90 { format!("about {seconds} s") } else { format!("about {} min", seconds.div_ceil(60)) }
}

/// Runs every pending item of `batch` with `job`, `parallel` at a time,
/// calling `report` after each finishes.
pub async fn run_all<F, Fut>(batch: &mut Batch, mut job: F, mut report: impl FnMut(&Batch, usize))
where
    F: FnMut(&BatchItem) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let mut running = FuturesUnordered::new();
    loop {
        while let Some(ix) = batch.start_next() {
            running.push(job(&batch.items[ix]).map(move |result| (ix, result)));
        }
        let Some((ix, result)) = running.next().await else { break };
        batch.finish(ix, result);
        report(batch, ix);
    }
}

/// The agent request "Write missing art prompts first" sends, for
/// `cards` ("card/x.toml (Name)"). AI prompt: art-batch
pub fn prompts_request(cards: &[String]) -> String {
    format!(
        "Write an art_prompt for each of these cards, as update_card actions that change only the art_prompt \
         line: {}. One clear scene each, a sentence or two, fitting the card and the set's art_style; nothing \
         written in the picture. Vary the framing from card to card (a close-up, a full figure, a wide shot with \
         the subject small; from low, from above, from behind, head-on; looking at the viewer, away or up) instead \
         of a figure in side profile each time. Don't generate art: the art batch starts when you're done.",
        cards.join(", ")
    )
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
