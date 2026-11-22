//! The downloadable sample set (`docs/sample-set.md`): File ▸ Open Sample
//! Set (the copy in `~/Documents/MTG Sets/Sample Set`, downloaded from the
//! newest `sample-set-v<N>` release the first time), File ▸ Reset Sample
//! Set… (the copy to the Trash, a fresh one in its place) and File ▸ New
//! Set from Sample… (a fresh copy under a name picked). The download,
//! checks and unpacking are `sync::sample`; the dialog over the window is
//! [`crate::sample_dialog`].

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sync::sample::fetch::{self, Cache, FetchError, Fetched, Source};

use super::*;
use crate::github::dialog::Mode;
use crate::sample_dialog::{SampleDialog, SampleEvent, Stage};

actions!(workspace, [OpenSampleSet, ResetSampleSet, NewSetFromSample]);

/// Where the copy goes: `~/Documents/MTG Sets`.
pub fn sets_dir() -> PathBuf {
    dirs::document_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from(".")).join("MTG Sets")
}

fn cache() -> Cache {
    Cache::new(dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("mtg-ai-set-creator").join("sample"))
}

fn source() -> Source {
    Source::github(&crate::settings::get(crate::settings::Key::SampleRepo))
}

/// The newest version the person said "Not Now" to, kept in the copy.
const DECLINED: &str = ".mtg/sample-declined";

fn declined(copy: &Path) -> u32 {
    std::fs::read_to_string(copy.join(DECLINED)).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0)
}

/// What a download is for.
#[derive(Clone, Debug)]
enum Job {
    /// The first copy, opened.
    Open,
    /// A fresh copy in place of the one at this path.
    Reset(PathBuf),
    /// A fresh copy at this path, named after its folder, not the app's
    /// copy of the sample.
    NewFrom(PathBuf),
}

/// What a finished download left to do here.
enum Done {
    Open(PathBuf),
    /// Swap the old copy (to the Trash) for the new one, unpacked beside it.
    Swap {
        copy: PathBuf,
        fresh: PathBuf,
    },
}

#[derive(Default)]
pub(super) struct SampleState {
    dialog: Option<Entity<SampleDialog>>,
    /// The last download, for Try Again and after signing in.
    job: Option<Job>,
    running: bool,
    /// Retry once the account changes (Sign In with GitHub… was clicked).
    retry_on_sign_in: bool,
    observing_account: bool,
}

impl Workspace {
    fn show_sample_dialog(&mut self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.sample.dialog {
            dialog.update(cx, |dialog, cx| dialog.set_stage(stage, cx));
            return;
        }
        self.switcher = None;
        self.palette = None;
        let dialog = cx.new(|cx| SampleDialog::new(stage, cx));
        self._subscriptions.push(cx.subscribe_in(&dialog, window, |this, _, event: &SampleEvent, window, cx| {
            this.sample_event(event, window, cx);
            cx.notify();
        }));
        dialog.update(cx, |dialog, cx| dialog.focus_handle(cx).focus(window, cx));
        self.sample.dialog = Some(dialog);
        cx.notify();
    }

    fn close_sample_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sample.dialog = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn sample_event(&mut self, event: &SampleEvent, window: &mut Window, cx: &mut Context<Self>) {
        let copy = sync::sample::local_copy(&sets_dir());
        match event {
            SampleEvent::Dismiss => self.close_sample_dialog(window, cx),
            SampleEvent::Reset | SampleEvent::GetNewer => match copy {
                Some(copy) => self.run_sample_job(Job::Reset(copy), window, cx),
                None => self.run_sample_job(Job::Open, window, cx),
            },
            SampleEvent::Decline => {
                if let (Some(copy), Some(dialog)) = (copy, &self.sample.dialog)
                    && let Stage::Newer { latest, .. } = dialog.read(cx).stage
                {
                    std::fs::write(copy.join(DECLINED), latest.to_string()).ok();
                }
                self.close_sample_dialog(window, cx);
            }
            SampleEvent::Retry => {
                let job = self.sample.job.clone().unwrap_or(Job::Open);
                self.run_sample_job(job, window, cx);
            }
            SampleEvent::SignIn => {
                self.sample.retry_on_sign_in = true;
                if !self.sample.observing_account {
                    self.sample.observing_account = true;
                    let observer =
                        cx.observe_global_in::<crate::github::account::Account>(window, |this, window, cx| {
                            if this.sample.retry_on_sign_in && crate::github::account::get(cx).signed_in {
                                this.sample.retry_on_sign_in = false;
                                let job = this.sample.job.clone().unwrap_or(Job::Open);
                                this.run_sample_job(job, window, cx);
                            }
                        });
                    self._subscriptions.push(observer);
                }
                self.close_sample_dialog(window, cx);
                self.open_github_dialog(Mode::SignIn, window, cx);
            }
        }
    }

    /// File ▸ Open Sample Set: the copy if there is one (then a look, in
    /// the background, for a newer sample), else the download.
    pub(super) fn open_sample_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match sync::sample::local_copy(&sets_dir()) {
            Some(copy) => {
                self.switch_to(copy.clone(), window, cx);
                self.check_newer_sample(copy, window, cx);
            }
            None => self.run_sample_job(Job::Open, window, cx),
        }
    }

    /// File ▸ Reset Sample Set…: asks first, if there is a copy to lose.
    pub(super) fn reset_sample_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match sync::sample::local_copy(&sets_dir()) {
            Some(copy) => {
                let version = sync::sample::marked(&copy).map(|manifest| manifest.version);
                self.show_sample_dialog(Stage::ConfirmReset { version }, window, cx);
            }
            None => self.run_sample_job(Job::Open, window, cx),
        }
    }

    /// File ▸ New Set from Sample…: a fresh copy where the person says.
    pub(super) fn new_set_from_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parent = sets_dir();
        std::fs::create_dir_all(&parent).ok();
        let picked = cx.prompt_for_new_path(&parent, Some("My Set"));
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = picked.await.ok().and_then(Result::ok).flatten() else { return };
            this.update_in(cx, |this, window, cx| this.run_sample_job(Job::NewFrom(dir), window, cx)).ok();
        })
        .detach();
    }

    /// Asks GitHub for the newest sample; offers it if the copy is older
    /// and the person hasn't said "Not Now" to it. Quiet when offline.
    fn check_newer_sample(&mut self, copy: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(have) = sync::sample::marked(&copy).map(|manifest| manifest.version) else { return };
        if self.sample.running {
            return;
        }
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move { fetch::latest(&source(), token.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(release) = task.await else { return };
            this.update_in(cx, |this, window, cx| {
                if release.version > have && release.version > declined(&copy) && !this.sample.running {
                    this.show_sample_dialog(Stage::Newer { have, latest: release.version }, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn run_sample_job(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        if self.sample.running {
            self.notice = Some("The sample set is downloading already".into());
            cx.notify();
            return;
        }
        self.sample.running = true;
        self.sample.job = Some(job.clone());
        let what = match &job {
            Job::NewFrom(_) => "Downloading a fresh copy of the sample set…",
            _ => "Downloading the sample set…",
        };
        self.show_sample_dialog(Stage::Working { what: what.into(), done: 0, total: 0 }, window, cx);
        let progress = Arc::new((AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false)));
        let token = crate::github::account::token();
        let shared = progress.clone();
        let task = cx.background_spawn(async move {
            let fetched = fetch::fetch(&source(), token.as_deref(), &cache(), &|done, total| {
                shared.0.store(done, Ordering::Relaxed);
                shared.1.store(total, Ordering::Relaxed);
            });
            shared.2.store(true, Ordering::Relaxed);
            let fetched = fetched?;
            let done = unpack(&job, &fetched).map_err(FetchError::Other)?;
            Ok::<_, FetchError>((done, fetched))
        });
        // The progress, while it downloads.
        let watched = progress.clone();
        cx.spawn_in(window, async move |this, cx| {
            while !watched.2.load(Ordering::Relaxed) {
                cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
                let (done, total) = (watched.0.load(Ordering::Relaxed), watched.1.load(Ordering::Relaxed));
                let alive = this
                    .update(cx, |this, cx| {
                        if let Some(dialog) = &this.sample.dialog {
                            dialog.update(cx, |dialog, cx| dialog.progress(done, total, cx));
                        } else if total > 0 {
                            this.notice = Some(format!("Downloading the sample set… {}%", done * 100 / total).into());
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.sample.running = false;
                this.sample_finished(result, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn sample_finished(
        &mut self,
        result: Result<(Done, Fetched), FetchError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (done, fetched) = match result {
            Ok(ok) => ok,
            Err(err) => {
                let sign_in = matches!(err, FetchError::NeedsSignIn);
                self.show_sample_dialog(Stage::Failed { message: err.to_string().into(), sign_in }, window, cx);
                return;
            }
        };
        let version = fetched.manifest.version;
        let offline = if fetched.offline.is_some() { " (offline: from the copy downloaded before)" } else { "" };
        match done {
            Done::Open(path) => {
                self.close_sample_dialog(window, cx);
                self.switch_to(path, window, cx);
                self.notice = Some(format!("Opened the sample set (v{version}){offline}").into());
            }
            Done::Swap { copy, fresh } => self.swap_sample(copy, fresh, version, offline, window, cx),
        }
        cx.notify();
    }

    /// Puts the fresh copy in place of the old one (to the Trash), in the
    /// background, and opens it.
    fn swap_sample(
        &mut self,
        copy: PathBuf,
        fresh: PathBuf,
        version: u32,
        offline: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.root(cx) == copy.canonicalize().unwrap_or(copy.clone());
        if open {
            self.let_go_of_project(cx);
        }
        self.sample.running = true;
        let what = "Moving your copy to the Trash…".into();
        self.show_sample_dialog(Stage::Working { what, done: 0, total: 0 }, window, cx);
        let task = cx.background_spawn({
            let copy = copy.clone();
            async move { swap(&copy, &fresh) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.sample.running = false;
                match result {
                    Ok(()) => {
                        this.close_sample_dialog(window, cx);
                        if open {
                            this.open_project(copy, window, cx);
                        } else {
                            this.switch_to(copy, window, cx);
                        }
                        this.notice = Some(
                            format!("Reset the sample set to v{version}{offline}; your old copy is in the Trash")
                                .into(),
                        );
                    }
                    Err(err) => {
                        if open {
                            this.open_project(copy, window, cx);
                        }
                        let message = format!("{err:#}").into();
                        this.show_sample_dialog(Stage::Failed { message, sign_in: false }, window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Lets go of the open set before its folder goes: its edits written
    /// and committed, its tabs closed and its watcher stopped, so nothing
    /// writes into the folder that takes its place.
    fn let_go_of_project(&mut self, cx: &mut Context<Self>) {
        self.write_all(cx);
        self.commit_history_now(None);
        self.history = None;
        self.history_idle = None;
        self._watcher = None;
        self._watch_task = None;
        self.reset_panes();
    }

    pub(super) fn render_sample_dialog(&self, _cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.sample.dialog.clone()?;
        Some(
            div()
                .id("sample-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(96.))
                .occlude()
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }

    /// The commands' handlers, on the workspace's root element.
    pub(super) fn sample_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &OpenSampleSet, window, cx| this.open_sample_set(window, cx)))
            .on_action(cx.listener(|this, _: &ResetSampleSet, window, cx| this.reset_sample_set(window, cx)))
            .on_action(cx.listener(|this, _: &NewSetFromSample, window, cx| this.new_set_from_sample(window, cx)))
    }
}

/// Unpacks a downloaded sample for `job` (in the background).
fn unpack(job: &Job, fetched: &Fetched) -> anyhow::Result<Done> {
    match job {
        Job::Open => {
            let parent = sets_dir();
            std::fs::create_dir_all(&parent)?;
            let dest = sync::sample::free_folder(&parent, sync::sample::FOLDER_NAME);
            fetch::install(fetched, &dest, true)?;
            Ok(Done::Open(dest))
        }
        Job::Reset(copy) => {
            let name = copy.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let fresh = copy.with_file_name(format!(".{name} (fresh)"));
            if fresh.exists() {
                std::fs::remove_dir_all(&fresh)?;
            }
            fetch::install(fetched, &fresh, true)?;
            Ok(Done::Swap { copy: copy.clone(), fresh })
        }
        Job::NewFrom(dir) => {
            fetch::install(fetched, dir, false)?;
            if let Some(name) = dir.file_name().and_then(|name| name.to_str()) {
                rename_set(dir, name)?;
            }
            Ok(Done::Open(dir.clone()))
        }
    }
}

/// The old copy to the Trash, the fresh one (unpacked beside it) in its
/// place. On macOS through NSFileManager: the default, asking Finder, can
/// wait on a permission prompt.
fn swap(copy: &Path, fresh: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    let trashed = {
        use trash::macos::{DeleteMethod, TrashContextExtMacos as _};
        let mut context = trash::TrashContext::default();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete(copy)
    };
    #[cfg(not(target_os = "macos"))]
    let trashed = trash::delete(copy);
    if let Err(err) = trashed {
        std::fs::remove_dir_all(fresh).ok();
        anyhow::bail!("Couldn't move your copy to the Trash: {err}");
    }
    std::fs::rename(fresh, copy).map_err(|err| anyhow::anyhow!("Couldn't put the fresh copy in place: {err}"))
}

/// Names the set in its `set.toml` (a copy from New Set from Sample…).
fn rename_set(dir: &Path, name: &str) -> anyhow::Result<()> {
    let path = dir.join(files::SET_FILE);
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(&path)?.parse()?;
    doc["name"] = toml_edit::value(name);
    std::fs::write(&path, doc.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::rename_set;

    #[test]
    fn a_new_set_from_the_sample_takes_its_folders_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "# The set\nname = \"Sample Set\"\ncode = \"SMP\"\n").unwrap();
        rename_set(dir.path(), "Draft Night").unwrap();
        let text = std::fs::read_to_string(dir.path().join("set.toml")).unwrap();
        assert_eq!(text, "# The set\nname = \"Draft Night\"\ncode = \"SMP\"\n");
    }
}
