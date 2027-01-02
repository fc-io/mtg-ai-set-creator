//! The downloads of Magic sets, one entity for the app: they go on when the
//! dialog or window that asked is closed. A set is announced
//! ([`Added`]) as soon as it is there with every card; its art comes after.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use card::magic_set::scryfall::SetInfo;
use gpui_kit::*;

use super::download::{self, Progress, Source, Stopped};

/// A set is on this computer, whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub root: PathBuf,
    pub name: String,
    /// Its code here, and at Scryfall.
    pub code: String,
    pub scryfall: String,
    /// Whether it was here, and got new cards: `notes` are their names.
    pub update: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Behind the one that runs: they come one at a time.
    Waiting,
    Running,
    /// Cancelled: Resume goes on.
    Stopped,
    Failed(String),
    /// The shared download stopped or failed before this set started.
    AwaitingData(String),
    /// Everything is there but this much art, which wasn't to be had.
    Done(usize),
}

pub struct Job {
    pub info: SetInfo,
    pub code: String,
    pub state: State,
    /// Once the cards are there.
    pub root: Option<PathBuf>,
    pub progress: Arc<Progress>,
    /// Whether it adds what is new to a set that is here.
    update: bool,
    _task: Option<Task<()>>,
}

impl Job {
    /// "Duskmourn: Art 12 of 280".
    pub fn say(&self) -> String {
        let what = match &self.state {
            State::Waiting => "waiting".to_owned(),
            State::Running => self.progress.say(),
            State::Stopped => "stopped".to_owned(),
            State::Failed(why) | State::AwaitingData(why) => why.clone(),
            State::Done(0) if self.update => "up to date".to_owned(),
            State::Done(0) => "added".to_owned(),
            State::Done(n) => format!("added; {} couldn't be downloaded", crate::ui::count(*n, "image", "images")),
        };
        format!("{}: {what}", self.info.name)
    }
}

pub struct Jobs {
    pub(super) catalog: super::catalog::Library,
    source: Arc<dyn Source>,
    /// Where new sets go.
    dir: PathBuf,
    pub list: Vec<Job>,
    _tick: Option<Task<()>>,
}

impl EventEmitter<Added> for Jobs {}

/// A set is complete, or as much so as it gets: its name, and how much art
/// wasn't to be had.
#[derive(Clone, Debug, PartialEq)]
pub struct Complete(pub String, pub usize);

impl EventEmitter<Complete> for Jobs {}

struct TheJobs(Entity<Jobs>);

impl Global for TheJobs {}

pub(super) fn library(cx: &App) -> Option<&super::catalog::Library> {
    Some(&cx.try_global::<TheJobs>()?.0.read(cx).catalog)
}

pub(super) fn waiting_for_data(cx: &App) -> bool {
    cx.try_global::<TheJobs>()
        .is_some_and(|j| j.0.read(cx).list.iter().any(|job| matches!(job.state, State::AwaitingData(_))))
}

/// The app's downloads.
pub fn jobs(cx: &mut App) -> Entity<Jobs> {
    if let Some(jobs) = cx.try_global::<TheJobs>() {
        return jobs.0.clone();
    }
    // Tests never reach the network: they set a source of their own.
    let source: Arc<dyn Source> = if cfg!(test) { Arc::new(Nothing) } else { Arc::new(super::client::Live) };
    set_source(source, crate::project::sets_dir(), cx)
}

/// What the status bar says while something comes; nothing before the first
/// download of a session.
pub fn status(cx: &App) -> Option<String> {
    cx.try_global::<TheJobs>()?.0.read(cx).status()
}

/// What the button that downloads the set `scryfall` says: Resume for one
/// that was begun.
pub fn download_word(scryfall: &str, cx: &App) -> &'static str {
    let begun = |job: &Job| {
        job.info.code == scryfall && matches!(job.state, State::Stopped | State::Failed(_) | State::AwaitingData(_))
    };
    match cx.try_global::<TheJobs>().is_some_and(|jobs| jobs.0.read(cx).list.iter().any(begun)) {
        true => "Resume",
        false => "Download",
    }
}

/// Whether the set `scryfall` is being downloaded, or waits to be.
pub fn coming(scryfall: &str, cx: &App) -> bool {
    cx.try_global::<TheJobs>().is_some_and(|jobs| jobs.0.read(cx).running(scryfall))
}

/// How the set `scryfall`, asked for already, is on its way; `None` for one
/// that isn't.
pub fn on_its_way(scryfall: &str, cx: &App) -> Option<&'static str> {
    let waits = |job: &Job| job.info.code == scryfall && job.state == State::Waiting;
    let waits = cx.try_global::<TheJobs>().is_some_and(|jobs| jobs.0.read(cx).list.iter().any(waits));
    coming(scryfall, cx).then_some(if waits { "waiting" } else { "downloading" })
}

/// Downloads from `source` into `dir` from now on.
pub fn set_source(source: Arc<dyn Source>, dir: PathBuf, cx: &mut App) -> Entity<Jobs> {
    let catalog = super::catalog::Library::open(&*source);
    let jobs = cx.new(|_| Jobs { catalog, source, dir, list: Vec::new(), _tick: None });
    cx.set_global(TheJobs(jobs.clone()));
    jobs
}

/// A source with no network.
struct Nothing;

impl Source for Nothing {
    fn text(&self, _: &str) -> anyhow::Result<String> {
        anyhow::bail!("Scryfall can't be reached")
    }

    fn image(&self, _: &str) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Scryfall can't be reached")
    }
}

impl Jobs {
    pub fn source(&self) -> Arc<dyn Source> {
        self.source.clone()
    }

    pub fn running(&self, scryfall: &str) -> bool {
        self.list.iter().any(|job| job.info.code == scryfall && matches!(job.state, State::Running | State::Waiting))
    }

    /// What the status bar says while something comes: "Ice Age: Art 12 of
    /// 280, 2 more waiting".
    pub fn status(&self) -> Option<String> {
        if let Some(status) = self.catalog.progress() {
            return Some(status);
        }
        let Some(job) = self.list.iter().find(|job| job.state == State::Running) else {
            return self
                .list
                .iter()
                .any(|job| matches!(job.state, State::AwaitingData(_)))
                .then(|| "Set imports paused · Retry in Add Magic Set".to_owned());
        };
        let waiting = self.list.iter().filter(|job| job.state == State::Waiting).count();
        let more = if waiting > 0 { format!(", {waiting} more waiting") } else { String::new() };
        Some(format!("{}{more}", job.say()))
    }

    /// Downloads the set `info`, to be called by `code` here. One that is
    /// being downloaded goes on as it is.
    pub fn add(&mut self, info: SetInfo, code: String, cx: &mut Context<Self>) {
        self.queue(info, code, None, false, cx);
    }

    /// Adds the cards Scryfall has got since to its set in `root`.
    pub fn update(&mut self, info: SetInfo, code: String, root: PathBuf, cx: &mut Context<Self>) {
        self.queue(info, code, Some(root), true, cx);
    }

    /// Goes on with the art of the set in `root`, if some is still to come.
    pub fn resume(&mut self, root: &Path, cx: &mut Context<Self>) {
        let Ok(meta) = card::project::load_set(root) else { return };
        let Some(scryfall) = card::magic_set::scryfall_code(&meta) else { return };
        if download::left(root).is_empty() {
            return;
        }
        let info = SetInfo { code: scryfall.to_owned(), name: meta.name.clone(), ..SetInfo::default() };
        self.queue(info, meta.code.clone(), Some(root.to_path_buf()), false, cx);
    }

    pub fn stop(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        for job in self.list.iter_mut().filter(|job| job.info.code == scryfall) {
            job.progress.stop.store(true, Ordering::Relaxed);
            if job.state == State::Waiting {
                job.state = State::Stopped;
            }
        }
        if self.catalog.details.is_none()
            && !self.list.iter().any(|j| j.state == State::Waiting && (j.root.is_none() || j.update))
        {
            self.catalog.cancel();
        }
        cx.notify();
    }

    /// Goes on with a download that was stopped or failed.
    pub fn again(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.list.iter().find(|job| job.info.code == scryfall) {
            // The cards of an update that came are there: all are asked for
            // again, and only new ones written.
            self.queue(job.info.clone(), job.code.clone(), job.root.clone(), job.update, cx);
        }
    }

    /// Forgets a job that ended.
    pub fn dismiss(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        self.list.retain(|job| job.info.code != scryfall || matches!(job.state, State::Running | State::Waiting));
        cx.notify();
    }

    fn queue(&mut self, info: SetInfo, code: String, root: Option<PathBuf>, update: bool, cx: &mut Context<Self>) {
        if self.running(&info.code) {
            return;
        }
        self.list.retain(|job| job.info.code != info.code);
        let (state, progress) = (State::Waiting, Arc::default());
        self.list.push(Job { info, code, state, root, progress, update, _task: None });
        self.next(cx);
        cx.notify();
    }

    /// Pause a whole batch together rather than retrying the same failed download once per set.
    pub(super) fn data_failed(&mut self, why: &str, cx: &mut Context<Self>) {
        for job in &mut self.list {
            if job.state == State::Waiting && (job.root.is_none() || job.update) {
                job.state = State::AwaitingData(why.to_owned());
            }
        }
        self.next(cx);
    }

    pub(super) fn resume_data(&mut self, cx: &mut Context<Self>) {
        for job in &mut self.list {
            if matches!(job.state, State::AwaitingData(_)) {
                job.state = State::Waiting;
            }
        }
        self.next(cx);
        cx.notify();
    }

    pub(super) fn next(&mut self, cx: &mut Context<Self>) {
        if self.list.iter().any(|job| job.state == State::Running) {
            return;
        }
        let Some(at) = self.list.iter().position(|job| job.state == State::Waiting) else { return };
        let job = &self.list[at];
        // One preparation for the whole queue, including sets requested
        // while it runs. An art-only resume doesn't need card data.
        if (job.root.is_none() || job.update) && self.catalog.supported() {
            if self.catalog.busy() {
                return;
            }
            if self.catalog.needs_data(&job.info.code) {
                self.install_catalog(cx);
                return;
            }
        }
        let (info, code, update) = (job.info.clone(), job.code.clone(), job.update);
        let (root, progress) = (job.root.clone(), job.progress.clone());
        let (source, dir) = (self.source.clone(), self.dir.clone());
        let task = cx.spawn(async move |this, cx| {
            let result = async {
                let text = cx.background_spawn({
                    let (source, info, code, progress) = (source.clone(), info.clone(), code.clone(), progress.clone());
                    async move { cards_of(&*source, &info, &code, root, update, &dir, &progress) }
                });
                let (info, added, came) = text.await?;
                if came {
                    this.update(cx, |this, cx| this.there(&info, &code, &added, cx))?;
                    if !download::was_cut_short(&added.root) {
                        return Ok(0);
                    }
                }
                progress.at_start_of_art();
                let (source, progress) = (source.clone(), progress.clone());
                cx.background_spawn(async move { download::fetch_art(&*source, &added.root, &progress) }).await
            }
            .await;
            this.update(cx, |this, cx| {
                if let Some(job) = this.list.iter_mut().find(|job| job.info.code == info.code) {
                    job.state = match result {
                        Ok(missing) => {
                            cx.emit(Complete(job.info.name.clone(), missing));
                            State::Done(missing)
                        }
                        Err(err) if err.is::<Stopped>() => State::Stopped,
                        Err(err) => State::Failed(format!("{err:#}")),
                    };
                }
                this.next(cx);
                cx.notify();
            })
            .ok();
        });
        self.list[at].state = State::Running;
        self.list[at]._task = Some(task);
        self.tick(cx);
    }

    /// The set's cards are all there.
    fn there(&mut self, info: &SetInfo, code: &str, added: &download::Added, cx: &mut Context<Self>) {
        if let Some(job) = self.list.iter_mut().find(|job| job.info.code == info.code) {
            job.root = Some(added.root.clone());
            // One known by its code alone: what Scryfall calls it.
            job.info = info.clone();
        }
        crate::recent::remember(&added.root, &info.name, code);
        let update = self.list.iter().any(|job| job.info.code == info.code && job.update);
        cx.emit(Added {
            update,
            root: added.root.clone(),
            name: info.name.clone(),
            code: code.to_owned(),
            scryfall: info.code.clone(),
            notes: added.notes.clone(),
        });
        cx.notify();
    }

    /// Redraws who shows the progress while something runs.
    pub(super) fn tick(&mut self, cx: &mut Context<Self>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let more = this.update(cx, |this, cx| {
                    cx.notify();
                    this.catalog.busy() || this.list.iter().any(|job| job.state == State::Running)
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        }));
    }
}

/// The cards of a job's set: downloaded into a new one, the new ones added
/// to the one in `root`, or (`root` with no `update`) there already. The
/// set's facts, where it is, and whether cards came.
fn cards_of(
    source: &dyn Source,
    info: &SetInfo,
    code: &str,
    root: Option<PathBuf>,
    update: bool,
    dir: &Path,
    progress: &Progress,
) -> anyhow::Result<(SetInfo, download::Added, bool)> {
    if (root.is_none() || update) && source.catalog_dir().is_some() {
        anyhow::ensure!(source.catalog()?.is_some(), "Shared card data was removed. Retry the download.");
    }
    match root {
        Some(root) if update => Ok((info.clone(), download::update(source, &root, info, progress)?, true)),
        Some(root) => Ok((info.clone(), download::Added { root, notes: Vec::new() }, false)),
        None => {
            // A set known by its code alone (a collection from someone else
            // names it): its year is on every card.
            let info = match info.released_at.is_empty() {
                false => info.clone(),
                true => {
                    let sets = download::list_sets(source)?;
                    let set = sets.into_iter().find(|set| set.code == info.code);
                    set.ok_or_else(|| anyhow::anyhow!("Scryfall has no set {}", info.code.to_uppercase()))?
                }
            };
            let added = download::add_text(source, &info, code, dir, progress)?;
            Ok((info, added, true))
        }
    }
}

#[cfg(test)]
impl Job {
    /// A queue entry without a worker, so tests can hold an import at each
    /// stage without sleeping or making requests.
    pub(crate) fn fixture(code: &str, state: State) -> Self {
        let info = SetInfo { code: code.into(), name: code.to_uppercase(), ..Default::default() };
        Self {
            info,
            code: code.to_uppercase(),
            state,
            root: None,
            progress: Arc::default(),
            update: false,
            _task: None,
        }
    }
}
