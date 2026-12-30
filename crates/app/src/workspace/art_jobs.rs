//! Generating art ([`crate::art`]) for cards: each request is a job that
//! runs in the background and writes its images as the card's next art
//! versions (`card art/<card>-<n>.png`). The numbers are taken when the job
//! starts, so jobs for the same card don't collide. The card's own
//! Generate art (and the agent's) makes the newest image
//! the card's art as it arrives; a batch's job adopts as it is
//! told ([`crate::art::batch::Adopt`]).
//! Card tabs show the jobs for their card as pending tiles
//! ([`PendingArt`]); a click on one cancels it, and failures stay there
//! until dismissed.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use card::{Card, art_versions, project as files};
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::card_tab::PendingArt;

/// How a job draws: in a one-off style (an art style id, over the card's
/// and the set's), from which of the face's art prompts (0 the first, the
/// default; [`card::art_prompts`]), and whether its image becomes the
/// card's art (a style batch's versions are only offered, unless the batch
/// uses them right away).
#[derive(Clone, Debug, Default)]
pub struct ArtOptions {
    pub style: Option<String>,
    pub prompt: usize,
    pub adopt: crate::art::batch::Adopt,
    /// Generate with Reference's image, handed on to the request: the job
    /// keeps nothing of it.
    pub image: Option<crate::art::role::RoleImage>,
}

/// How often a stalled run's wait moves.
const WAIT_TICK: Duration = Duration::from_secs(1);

/// The once-a-second refresh of stalled runs' waits while art jobs run
/// ([`Workspace::watch_art_waits`]).
#[derive(Default)]
pub struct WaitTick {
    on: bool,
    _task: Option<Task<()>>,
}

/// A request for art for one card.
pub struct ArtJob {
    pub id: usize,
    pub card: PathBuf,
    /// The face it draws, 0 for the front (`card::faces`).
    pub face: usize,
    /// The versions it will write, relative to the project.
    pub targets: Vec<String>,
    /// The art prompt it draws, when the face has several: "prompt 2",
    /// for the history.
    pub prompt: Option<String>,
    /// Why it failed; the job then stays until dismissed.
    pub error: Option<SharedString>,
    /// The work; dropping it cancels the backend.
    task: Option<Task<()>>,
    /// When it started: its tile says what it waits on once it has taken
    /// far longer than its images should.
    started: Instant,
}

impl Workspace {
    /// The art jobs still drawing.
    pub(super) fn running_art_jobs(&self) -> usize {
        self.art_jobs.iter().filter(|job| job.task.is_some() && job.error.is_none()).count()
    }

    /// Starts generating `n` versions of the art of the card at `path`;
    /// returns the job's id, or why it can't start.
    pub fn generate_art(
        &mut self,
        path: &Path,
        n: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<usize> {
        self.generate_face_art(path, 0, 0, n, window, cx)
    }

    /// [`Self::generate_art`] for face `face` of the card (0 the front),
    /// whose versions match the face's name, from its art prompt `prompt`
    /// (0 the first). The last image that comes becomes the face's art,
    /// whatever it showed.
    pub fn generate_face_art(
        &mut self,
        path: &Path,
        face: usize,
        prompt: usize,
        n: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<usize> {
        let options = ArtOptions { prompt, adopt: crate::art::batch::Adopt::Always, ..Default::default() };
        self.generate_face_art_with(path, face, n, options, window, cx)
    }

    /// [`Self::generate_face_art`] with `options`.
    pub fn generate_face_art_with(
        &mut self,
        path: &Path,
        face: usize,
        n: u32,
        options: ArtOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<usize> {
        card::magic_set::managed::editable(&self.root(cx))?;
        // A card behind a link out of the set nobody allowed isn't sent.
        if let Some(link) = card::links::taking_through(path) {
            anyhow::bail!("{}", link.refusal());
        }
        if options.image.is_some() && !self.art_backend.takes_references() {
            anyhow::bail!("{}", crate::photo_dialog::refusal(self.art_backend.name()));
        }
        let tab = self.card_tab_for(path, cx);
        if let Some(tab) = &tab {
            tab.update(cx, |tab, cx| tab.write_now(cx));
        }
        // Never the text of a tab that couldn't read its file: the file's.
        let text = match tab.as_ref().and_then(|tab| tab.read(cx).file_text(cx)) {
            Some(text) => text,
            None => card::platform::read_text(path)?,
        };
        let card = Card::from_toml(&text).map_err(|err| anyhow::anyhow!("Fix the card's TOML first: {err}"))?;
        let card = card.face(face).ok_or_else(|| anyhow::anyhow!("The card has no face {}", face + 1))?;
        let prompt = card.art_prompt.as_ref().and_then(|prompts| prompts.which(options.prompt));
        let card = card
            .with_art_prompt(options.prompt)
            .ok_or_else(|| anyhow::anyhow!("The card has no art prompt {}", options.prompt + 1))?;
        let root = self.root(cx);
        let base = art_versions::version_base_at(&root, &card, Some(path));
        let reserved = self
            .art_jobs
            .iter()
            .flat_map(|job| &job.targets)
            .filter(|target| {
                art_versions::numbered_path(target, 1, "png") == art_versions::numbered_path(&base, 1, "png")
            })
            .filter_map(|target| {
                let stem = Path::new(target).file_stem()?.to_str()?;
                Some(art_versions::split_version(stem).1)
            })
            .max();
        let first = match reserved {
            Some(reserved) => art_versions::next_card_version_at(&root, &card, Some(path)).max(reserved + 1),
            None => art_versions::next_card_version_at(&root, &card, Some(path)),
        };
        let targets: Vec<String> =
            (first..first + n).map(|number| art_versions::numbered_path(&base, number, "png")).collect();
        let adopt = options.adopt.adopts_face(&root, &card);

        let set = self.project.read(cx).set.clone();
        let images = options.image.into_iter().collect();
        let request = crate::art::prompt::request_with(&card, &set, &root, options.style.as_deref(), n, images);
        let generate = cx.background_spawn(self.art_backend.generate(request));
        self.next_art_job += 1;
        let id = self.next_art_job;
        let card_path = path.to_path_buf();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = generate.await;
            this.update_in(cx, |this, window, cx| this.finish_art_job(id, result, adopt, window, cx)).ok();
        });
        let started = Instant::now();
        self.art_jobs.push(ArtJob {
            id,
            card: card_path,
            face,
            targets,
            prompt,
            error: None,
            task: Some(task),
            started,
        });
        self.sync_art_jobs(cx);
        self.watch_art_waits(cx);
        Ok(id)
    }

    /// Each second while art jobs run, brings the tiles' and the status
    /// bar's waits up to date ("waiting on Codex 3:12", once a run has
    /// passed [`crate::art::batch::stall_after`]); stops when none runs.
    fn watch_art_waits(&mut self, cx: &mut Context<Self>) {
        if self.art_tick.on {
            return;
        }
        self.art_tick.on = true;
        self.art_tick._task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WAIT_TICK).await;
                let going = this.update(cx, |this, cx| {
                    if this.running_art_jobs() == 0 {
                        this.art_tick.on = false;
                        return false;
                    }
                    this.sync_art_jobs(cx);
                    if this.batch_stalled(Instant::now()) {
                        cx.notify();
                    }
                    true
                });
                if !matches!(going, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn finish_art_job(
        &mut self,
        id: usize,
        result: anyhow::Result<crate::art::Generated>,
        adopt: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.art_jobs.iter().position(|job| job.id == id) else { return };
        let root = self.root(cx);
        let mut failures = None;
        let written = result.and_then(|generated| {
            failures = generated.failures();
            let job = &self.art_jobs[ix];
            let mut written = Vec::new();
            for (image, target) in generated.images.iter().zip(&job.targets) {
                written.push(crate::art::write_art(&root, target, &image.bytes)?);
            }
            Ok(written)
        });
        match written {
            Ok(written) if !written.is_empty() => {
                let job = self.art_jobs.remove(ix);
                self.batch_job_ended(id, Some(Ok(written[0].clone())), window, cx);
                let name = job.card.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                // The newest (highest-numbered) image the job wrote.
                if adopt && let Some(last) = written.last() {
                    self.set_card_art(&job.card, job.face, last, window, cx);
                }
                let made = match written.len() {
                    1 => format!("New art for {name}: {}", written[0]),
                    count => format!("{count} new versions of {name}'s art"),
                };
                // The images that came are kept; the notice says what didn't.
                self.notice = Some(match failures {
                    Some(failures) => format!("{made}; {failures}").into(),
                    None => made.into(),
                });
                // One step in the history, with the card's new art line.
                self.write_all(cx);
                let card = card::paths::rel(&root, &job.card);
                let from = job.prompt.map(|prompt| format!(" ({prompt})")).unwrap_or_default();
                let message = card::history::describe(&format!("Generate art for {card}{from}:"), &written);
                let mark = crate::attribution::art_mark(self.art_backend.as_ref(), &self.requester(cx));
                self.commit_history_as(Some(message), Some(mark), cx);
            }
            Ok(_) => self.art_jobs[ix].error = Some("The art backend sent no images".into()),
            Err(err) => self.art_jobs[ix].error = Some(format!("{err:#}").into()),
        }
        // A batch's failure shows in its panel, not as a tile.
        if let Some(error) = self.art_jobs.get(ix).filter(|job| job.id == id).and_then(|job| job.error.clone())
            && self.batch_job_ended(id, Some(Err(error.to_string())), window, cx)
        {
            self.art_jobs.remove(ix);
        }
        if let Some(job) = self.art_jobs.get_mut(ix).filter(|job| job.id == id) {
            job.task = None;
        }
        self.sync_art_jobs(cx);
        cx.notify();
    }

    /// Cancels a pending job, or dismisses a failed one.
    pub(super) fn drop_art_job(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.art_jobs.retain(|job| job.id != id);
        self.batch_job_ended(id, None, window, cx);
        self.sync_art_jobs(cx);
    }

    /// Makes `art` the art shown and printed of face `face` of the card at
    /// `path` ([`crate::art::batch::adopted_text`], as `generate-art --use`
    /// writes it), through its tab if it is
    /// open.
    fn set_card_art(&mut self, path: &Path, face: usize, art: &str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let adopt = |text: &str| crate::art::batch::adopted_text(&root, text, face, art);
        match self.card_tab_for(path, cx) {
            Some(tab) => match tab.read(cx).file_text(cx) {
                Some(text) => {
                    let text = adopt(&text);
                    tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
                }
                None => {
                    let why = tab.read(cx).unreadable().unwrap_or_default();
                    self.notice = Some(format!("Couldn't use the new art: {} {why}", path.display()).into());
                }
            },
            None => {
                if let Ok(text) = std::fs::read_to_string(path)
                    && let Err(err) = files::atomic_write(path, &adopt(&text))
                {
                    self.notice = Some(format!("Couldn't use the new art: {err}").into());
                }
            }
        }
    }

    /// Shows every card tab the jobs for its card.
    pub(super) fn sync_art_jobs(&mut self, cx: &mut Context<Self>) {
        use crate::art::batch::{self, Wait};
        let now = Instant::now();
        let gate_waiting = crate::art::gate::global().waiting();
        // Asked of the backend only with jobs to show: with none (a set
        // opening), its pick isn't waited for.
        let (threshold, parallel, backend) = if self.art_jobs.is_empty() {
            Default::default()
        } else {
            (
                batch::stall_after(self.art_backend.seconds_per_image()),
                batch::parallel_from_settings().min(self.art_backend.max_parallel()),
                self.art_backend.name().to_string(),
            )
        };
        for tab in self.all_items() {
            let TabItem::Card(tab) = tab else { continue };
            let path = tab.read(cx).path().to_path_buf();
            let pending: Vec<PendingArt> = self
                .art_jobs
                .iter()
                // The sidebar shows those of the face it is on.
                .filter(|job| job.card == path)
                .flat_map(|job| {
                    let error = job.error.clone();
                    // Several images draw in rounds of `parallel`.
                    let rounds = job.targets.len().div_ceil(parallel).max(1) as u32;
                    let wait = (job.task.is_some() && error.is_none())
                        .then(|| Wait::of(now.saturating_duration_since(job.started), threshold * rounds, gate_waiting))
                        .flatten()
                        .map(|wait| SharedString::from(wait.describe(&backend)));
                    job.targets.iter().map(move |target| PendingArt {
                        job: job.id,
                        face: job.face,
                        target: target.clone(),
                        error: error.clone(),
                        wait: wait.clone(),
                    })
                })
                .collect();
            tab.update(cx, |tab, cx| tab.set_pending_art(pending, cx));
        }
    }
}
