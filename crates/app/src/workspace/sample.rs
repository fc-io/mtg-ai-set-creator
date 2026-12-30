//! The downloadable sample set (`docs/sample-set.md`): File ▸ Open Sample
//! Set (the copy in `~/Documents/MTG Sets/Sample Set`, downloaded from the
//! newest `sample-set-v<N>` release the first time), File ▸ Reset Sample
//! Set… (the copy kept beside it as `Sample Set (before reset <date>)`, a
//! fresh one in its place) and File ▸ New
//! Set from Sample… (a fresh copy in the sets folder, under the name typed
//! in [`crate::set_dialog`]). The download,
//! checks and unpacking are `sync::sample`; the dialog over the window is
//! [`crate::sample_dialog`]. A copy made from a checkout's
//! `examples/sample-set` ([`crate::repo_sample`]) is marked
//! `sync::sample::checkout::FROM_CHECKOUT`, not a release: no newer one is
//! offered for it, and Reset Sample Set… puts the newest release in its place.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sync::sample::fetch::{self, Cache, FetchError, Fetched, Source};

use super::*;
use crate::github::dialog::Mode;
use crate::project::sets_dir;
use crate::sample_dialog::{SampleDialog, SampleEvent, Stage};

actions!(workspace, [OpenSampleSet, ResetSampleSet, NewSetFromSample]);

fn cache() -> Cache {
    Cache::new(dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("mtg-ai-set-creator").join("sample"))
}

fn source() -> Source {
    Source::github(&crate::settings::get(crate::settings::Key::SampleRepo))
}

/// The newest version the person said "Not Now" to, kept in the copy.
const DECLINED: &str = ".mtg/sample-declined";

/// Where Reset Sample Set… keeps `copy`: `Sample Set (before reset <today>)`.
fn kept_folder(copy: &Path) -> PathBuf {
    sync::sample::before_reset_folder(copy, &chrono::Local::now().format("%Y-%m-%d").to_string())
}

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
    /// A fresh copy at this path, named this, not the app's copy of the
    /// sample.
    NewFrom(PathBuf, String),
}

/// What a finished download left to do here.
enum Done {
    Open(PathBuf),
    /// Swap the old copy (kept as `kept`) for the new one, unpacked beside it.
    Swap {
        copy: PathBuf,
        fresh: PathBuf,
        kept: PathBuf,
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
                    card::project::atomic_write(&copy.join(DECLINED), &latest.to_string()).ok();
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
                let version = released_version(&copy);
                let kept = folder_name(&kept_folder(&copy)).into();
                self.show_sample_dialog(Stage::ConfirmReset { version, kept }, window, cx);
            }
            None => self.run_sample_job(Job::Open, window, cx),
        }
    }

    /// File ▸ New Set from Sample…: asks for the name
    /// ([`crate::set_dialog`]), then [`Self::new_set_from_sample_at`].
    pub(super) fn new_set_from_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_set_dialog(crate::set_dialog::Kind::FromSample, window, cx);
    }

    /// A fresh copy of the sample at `dir` (in the sets folder), named `name`.
    pub(super) fn new_set_from_sample_at(
        &mut self,
        dir: PathBuf,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_sample_job(Job::NewFrom(dir, name), window, cx);
    }

    /// Asks GitHub for the newest sample; offers it if the copy is older
    /// and the person hasn't said "Not Now" to it. Quiet when offline, and
    /// for a copy of a checkout's sample (which may be newer than any).
    fn check_newer_sample(&mut self, copy: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(have) = released_version(&copy) else { return };
        if self.sample.running {
            return;
        }
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move { fetch::latest(&source(), token.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(release) = task.await else { return };
            this.update_in(cx, |this, window, cx| {
                if release.version > have && release.version > declined(&copy) && !this.sample.running {
                    let kept = folder_name(&kept_folder(&copy)).into();
                    this.show_sample_dialog(Stage::Newer { have, latest: release.version, kept }, window, cx);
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
            Job::NewFrom(..) => "Downloading a fresh copy of the sample set…",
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
                        } else if let Some(percent) = (done * 100).checked_div(total) {
                            this.notice = Some(format!("Downloading the sample set… {percent}%").into());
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
            Done::Swap { copy, fresh, kept } => self.swap_sample(copy, fresh, kept, version, offline, window, cx),
        }
        cx.notify();
    }

    /// Puts the fresh copy in place of the old one (kept beside it, and in
    /// the recent sets), in the background, and opens it.
    #[allow(clippy::too_many_arguments)]
    fn swap_sample(
        &mut self,
        copy: PathBuf,
        fresh: PathBuf,
        kept: PathBuf,
        version: u32,
        offline: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.root(cx) == card::platform::canonical_or_same(&copy);
        if open {
            self.let_go_of_project(cx);
        }
        self.sample.running = true;
        let name = folder_name(&kept);
        let what = format!("Keeping your copy as “{name}”…").into();
        self.show_sample_dialog(Stage::Working { what, done: 0, total: 0 }, window, cx);
        let task = cx.background_spawn({
            let (copy, kept, name) = (copy.clone(), kept.clone(), name.clone());
            async move { swap(&copy, &fresh, &kept, &name) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.sample.running = false;
                match result {
                    Ok(code) => {
                        crate::recent::touch(&kept, &name, &code);
                        this.close_sample_dialog(window, cx);
                        if open {
                            this.open_project(copy, window, cx);
                        } else {
                            this.switch_to(copy, window, cx);
                        }
                        this.notice = Some(
                            format!("Reset the sample set to v{version}{offline}; your old copy is “{name}”").into(),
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
        self.renumber_idle = None;
        self.renumber_still = Default::default();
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
            Ok(Done::Swap { copy: copy.clone(), fresh, kept: kept_folder(copy) })
        }
        Job::NewFrom(dir, name) => {
            std::fs::create_dir_all(dir.parent().unwrap_or(dir))?;
            fetch::install(fetched, dir, false)?;
            rename_set(dir, name)?;
            Ok(Done::Open(dir.clone()))
        }
    }
}

/// The old copy kept at `kept` as a set of the person's own named `name`
/// (its history with it), the fresh one (unpacked beside it) in its place.
/// The set's code, for the recent sets.
fn swap(copy: &Path, fresh: &Path, kept: &Path, name: &str) -> anyhow::Result<String> {
    if let Err(err) = std::fs::rename(copy, kept) {
        std::fs::remove_dir_all(fresh).ok();
        anyhow::bail!("Couldn't keep your copy as “{name}”: {err}");
    }
    if let Err(err) = std::fs::rename(fresh, copy) {
        std::fs::rename(kept, copy).ok();
        std::fs::remove_dir_all(fresh).ok();
        anyhow::bail!("Couldn't put the fresh copy in place: {err}");
    }
    // The swap is done; a kept copy still marked or named "Sample Set" is
    // only confusing, so these don't fail it.
    sync::sample::unmark(kept).ok();
    Ok(rename_set(kept, name).unwrap_or_default())
}

/// The release the app's copy at `copy` was unpacked from: none for a copy
/// made from a checkout ([`sync::sample::checkout::FROM_CHECKOUT`]).
fn released_version(copy: &Path) -> Option<u32> {
    let version = sync::sample::marked(copy)?.version;
    (version != sync::sample::checkout::FROM_CHECKOUT).then_some(version)
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Names the set in its `set.toml` (a copy from New Set from Sample…, the
/// copy kept by Reset Sample Set…); its code.
fn rename_set(dir: &Path, name: &str) -> anyhow::Result<String> {
    let path = dir.join(files::SET_FILE);
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(&path)?.parse()?;
    doc["name"] = toml_edit::value(name);
    card::project::atomic_write(&path, &doc.to_string())?;
    Ok(doc.get("code").and_then(|code| code.as_str()).unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::{rename_set, swap};

    #[test]
    fn a_new_set_from_the_sample_takes_the_name_given() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "# The set\nname = \"Sample Set\"\ncode = \"SMP\"\n").unwrap();
        assert_eq!(rename_set(dir.path(), "Draft Night").unwrap(), "SMP");
        let text = std::fs::read_to_string(dir.path().join("set.toml")).unwrap();
        assert_eq!(text, "# The set\nname = \"Draft Night\"\ncode = \"SMP\"\n");
    }

    #[test]
    fn reset_keeps_the_old_copy_beside_the_fresh_one() {
        let dir = tempfile::tempdir().unwrap();
        let (copy, fresh) = (dir.path().join("Sample Set"), dir.path().join(".Sample Set (fresh)"));
        let kept = dir.path().join("Sample Set (before reset 2026-11-22)");
        for (path, name) in [(&copy, "edited"), (&fresh, "fresh")] {
            std::fs::create_dir_all(path.join(".mtg")).unwrap();
            std::fs::write(path.join(".mtg/sample.json"), "{}").unwrap();
            std::fs::write(path.join("set.toml"), format!("name = \"Sample Set\"\ncode = \"SMP\"\n# {name}\n"))
                .unwrap();
        }
        assert_eq!(swap(&copy, &fresh, &kept, "Sample Set (before reset 2026-11-22)").unwrap(), "SMP");
        assert!(!fresh.exists());
        assert!(std::fs::read_to_string(copy.join("set.toml")).unwrap().ends_with("# fresh\n"));
        assert!(copy.join(".mtg/sample.json").exists(), "the fresh copy is the app's copy");
        let text = std::fs::read_to_string(kept.join("set.toml")).unwrap();
        assert_eq!(text, "name = \"Sample Set (before reset 2026-11-22)\"\ncode = \"SMP\"\n# edited\n");
        assert!(!kept.join(".mtg/sample.json").exists(), "the kept copy is a set of the person's own");
    }
}
