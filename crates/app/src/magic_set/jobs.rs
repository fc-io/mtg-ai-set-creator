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
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    /// Cancelled: Resume goes on.
    Stopped,
    Failed(String),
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
    _task: Task<()>,
}

impl Job {
    /// "Duskmourn: Art 12 of 280".
    pub fn say(&self) -> String {
        let what = match &self.state {
            State::Running => self.progress.say(),
            State::Stopped => "stopped".to_owned(),
            State::Failed(why) => why.clone(),
            State::Done(0) => "added".to_owned(),
            State::Done(n) => format!("added; {} couldn't be downloaded", crate::ui::count(*n, "image", "images")),
        };
        format!("{}: {what}", self.info.name)
    }
}

pub struct Jobs {
    source: Arc<dyn Source>,
    /// Where new sets go.
    dir: PathBuf,
    pub list: Vec<Job>,
    _tick: Option<Task<()>>,
}

impl EventEmitter<Added> for Jobs {}

struct TheJobs(Entity<Jobs>);

impl Global for TheJobs {}

/// The app's downloads.
pub fn jobs(cx: &mut App) -> Entity<Jobs> {
    if let Some(jobs) = cx.try_global::<TheJobs>() {
        return jobs.0.clone();
    }
    // Tests never reach the network: they set a source of their own.
    let source: Arc<dyn Source> = if cfg!(test) { Arc::new(Nothing) } else { Arc::new(super::client::Live) };
    set_source(source, crate::project::sets_dir(), cx)
}

/// Downloads from `source` into `dir` from now on.
pub fn set_source(source: Arc<dyn Source>, dir: PathBuf, cx: &mut App) -> Entity<Jobs> {
    let jobs = cx.new(|_| Jobs { source, dir, list: Vec::new(), _tick: None });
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
        self.list.iter().any(|job| job.info.code == scryfall && job.state == State::Running)
    }

    /// Downloads the set `info`, to be called by `code` here. One that is
    /// being downloaded goes on as it is.
    pub fn add(&mut self, info: SetInfo, code: String, cx: &mut Context<Self>) {
        if self.running(&info.code) {
            return;
        }
        self.start(info, code, None, cx);
    }

    /// Goes on with the art of the set in `root`, if some is still to come.
    pub fn resume(&mut self, root: &Path, cx: &mut Context<Self>) {
        let Ok(meta) = card::project::load_set(root) else { return };
        let Some(scryfall) = card::magic_set::scryfall_code(&meta) else { return };
        if self.running(scryfall) || download::left(root).is_empty() {
            return;
        }
        let info = SetInfo { code: scryfall.to_owned(), name: meta.name.clone(), ..SetInfo::default() };
        self.start(info, meta.code.clone(), Some(root.to_path_buf()), cx);
    }

    pub fn stop(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        for job in self.list.iter().filter(|job| job.info.code == scryfall) {
            job.progress.stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Goes on with a download that was stopped or failed.
    pub fn again(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.list.iter().find(|job| job.info.code == scryfall && job.state != State::Running) {
            self.start(job.info.clone(), job.code.clone(), job.root.clone(), cx);
        }
    }

    /// Forgets a job that ended.
    pub fn dismiss(&mut self, scryfall: &str, cx: &mut Context<Self>) {
        self.list.retain(|job| job.info.code != scryfall || job.state == State::Running);
        cx.notify();
    }

    fn start(&mut self, info: SetInfo, code: String, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self.list.retain(|job| job.info.code != info.code);
        let progress = Arc::new(Progress::default());
        let (source, dir) = (self.source.clone(), self.dir.clone());
        let task = cx.spawn({
            let (info, code, progress, root) = (info.clone(), code.clone(), progress.clone(), root.clone());
            async move |this, cx| {
                let (id, wanted) = (info.code.clone(), info.clone());
                let result = async {
                    let root = match root {
                        Some(root) => root,
                        None => {
                            let (source, wanted, progress) = (source.clone(), wanted.clone(), progress.clone());
                            let local = code.clone();
                            let text = cx.background_spawn(async move {
                                download::add_text(&*source, &wanted, &local, &dir, &progress)
                            });
                            let added = text.await?;
                            this.update(cx, |this, cx| this.there(&info, &code, &added, cx))?;
                            added.root
                        }
                    };
                    let (source, progress) = (source.clone(), progress.clone());
                    progress.at_start_of_art();
                    cx.background_spawn(async move { download::fetch_art(&*source, &root, &progress) }).await
                }
                .await;
                this.update(cx, |this, cx| {
                    if let Some(job) = this.list.iter_mut().find(|job| job.info.code == id) {
                        job.state = match result {
                            Ok(missing) => State::Done(missing),
                            Err(err) if err.is::<Stopped>() => State::Stopped,
                            Err(err) => State::Failed(format!("{err:#}")),
                        };
                    }
                    cx.notify();
                })
                .ok();
            }
        });
        self.list.push(Job { info, code, state: State::Running, root, progress, _task: task });
        self.tick(cx);
        cx.notify();
    }

    /// The set's cards are all there.
    fn there(&mut self, info: &SetInfo, code: &str, added: &download::Added, cx: &mut Context<Self>) {
        if let Some(job) = self.list.iter_mut().find(|job| job.info.code == info.code) {
            job.root = Some(added.root.clone());
        }
        crate::recent::remember(&added.root, &info.name, code);
        cx.emit(Added {
            root: added.root.clone(),
            name: info.name.clone(),
            code: code.to_owned(),
            scryfall: info.code.clone(),
            notes: added.notes.clone(),
        });
        cx.notify();
    }

    /// Redraws who shows the progress while something runs.
    fn tick(&mut self, cx: &mut Context<Self>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let more = this.update(cx, |this, cx| {
                    cx.notify();
                    this.list.iter().any(|job| job.state == State::Running)
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        }));
    }
}
