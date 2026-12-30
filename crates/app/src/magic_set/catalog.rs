//! The local Scryfall catalog lives outside sets and collections. Checking
//! dates never authorizes a large download. Jobs owns it across windows.
use super::{
    client,
    download::{self, Source},
    jobs::Jobs,
};
use anyhow::{Context as _, Result, ensure};
use card::magic_set::bulk::{self, Details, Feed, Manifest};
use gpui_kit::{AppContext, Context};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const FEEDS: &str = "https://api.scryfall.com/bulk-data";
const PREFS: &str = "imports.json";
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Preferences {
    pub language: String,
    pub art: bool,
}

fn load(dir: &Path) -> Preferences {
    std::fs::read(dir.join(PREFS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub(super) fn preferences(source: &dyn Source) -> Preferences {
    if let Some(dir) = source.catalog_dir().filter(|dir| bulk::Catalog::installed(dir)) {
        return load(&dir);
    }
    Preferences { language: String::new(), art: true }
}

#[derive(Default)]
struct Progress {
    stop: AtomicBool,
    label: Mutex<String>,
}

impl Progress {
    fn report(&self, caption: String) -> Result<()> {
        ensure!(!self.stop.load(Ordering::Relaxed), "Download canceled");
        *self.label.lock().unwrap() = caption;
        Ok(())
    }
}

pub(super) struct Library {
    dir: Option<PathBuf>,
    pub details: Option<Details>,
    pub available: Option<Manifest>,
    pub tags: bool,
    pub preferences: Preferences,
    pub message: Option<String>,
    checked: Option<Instant>,
    pub checking: bool,
    active: Option<Arc<Progress>>,
}

impl Library {
    pub fn open(source: &dyn Source) -> Self {
        let dir = source.catalog_dir();
        let data = source.catalog().and_then(|db| db.map(|db| db.details()).transpose());
        let message = data.as_ref().err().map(|_| "Can't read the local catalog. Download it again.".into());
        let details = data.unwrap_or(None);
        let tags = details.as_ref().is_none_or(|d| d.manifest.tags());
        let preferences = dir.as_deref().map(load).unwrap_or_default();
        let available = details.as_ref().map(|d| d.manifest.clone());
        Self { dir, details, tags, preferences, message, available, checked: None, checking: false, active: None }
    }

    pub fn supported(&self) -> bool {
        self.dir.is_some()
    }
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn needs_setup(&self, sets: usize) -> bool {
        self.supported() && self.details.is_none() && sets > 1
    }
    pub fn progress(&self) -> Option<String> {
        self.active.as_ref().map(|p| format!("Scryfall · {}", p.label.lock().unwrap()))
    }
    pub fn cancel(&self) {
        if let Some(p) = &self.active {
            p.stop.store(true, Ordering::Relaxed);
        }
    }
    pub fn selected(&self) -> Option<Manifest> {
        Some(self.available.as_ref()?.with_tags(self.tags))
    }
    pub fn bytes(&self) -> Option<u64> {
        Some(self.selected()?.bytes_needed(self.details.as_ref().map(|d| &d.manifest)))
    }
    pub fn save(&mut self, prefs: Preferences) {
        let Some(dir) = &self.dir else { return };
        match card::project::atomic_write(&dir.join(PREFS), &serde_json::to_string(&prefs).unwrap()) {
            Ok(()) => {
                self.preferences = prefs;
                self.message = None;
            }
            Err(err) => self.message = Some(format!("Couldn't save import preferences: {err}")),
        }
    }
}

impl Jobs {
    /// Called when browsing Magic sets. The HTTP cache also covers restarts.
    pub(super) fn check_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        let lib = &mut self.catalog;
        if !lib.supported() || lib.busy() || lib.checking {
            return;
        }
        if !force && lib.checked.is_some_and(|at| at.elapsed() < Duration::from_secs(86400)) {
            return;
        }
        lib.checking = true;
        lib.checked = Some(Instant::now());
        let source = self.source();
        let task = cx.background_spawn(async move {
            let text = if force { source.fresh(FEEDS) } else { source.text(FEEDS) }?;
            Manifest::parse(&text)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let lib = &mut this.catalog;
                lib.checking = false;
                match result {
                    Ok(list) => {
                        lib.tags &= list.tags();
                        lib.available = Some(list);
                        lib.message = None;
                    }
                    Err(e) => lib.message = Some(format!("Can't check for updates: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn install_catalog(&mut self, cx: &mut Context<Self>) {
        let lib = &mut self.catalog;
        let (Some(dir), Some(list)) = (lib.dir.clone(), lib.selected()) else { return };
        if lib.busy() || lib.checking || lib.details.as_ref().is_some_and(|d| d.manifest == list) {
            return;
        }
        let reuse_sets = lib.bytes() == Some(0);
        let progress = Arc::new(Progress::default());
        lib.message = None;
        lib.active = Some(progress.clone());
        let source = self.source();
        let task = cx.background_spawn(async move {
            progress.report("Reading sets…".into())?;
            let sets = if reuse_sets { download::list_sets(&*source)? } else { download::fresh_sets(&*source)? };
            let need = list.0.iter().map(|f| f.compressed_size).sum::<u64>() * 7;
            ensure!(
                super::free_space(&dir).is_none_or(|free| free >= need),
                "Allow at least {:.1} GB free for the catalog and its temporary files.",
                need as f64 / 1e9
            );
            bulk::install(
                &dir,
                &list,
                &sets,
                &super::today(),
                |feed, file| fetch(feed, file, &progress),
                |phase, n| {
                    progress.report(if n == 0 { format!("{phase}…") } else { format!("{phase} · {n} records") })
                },
            )
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let lib = &mut this.catalog;
                lib.active = None;
                match result {
                    Ok(details) => {
                        lib.details = Some(details);
                        lib.message = Some("Ready for offline use.".into());
                    }
                    Err(e) => lib.message = Some(format!("{e:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.tick(cx);
        cx.notify();
    }
}

/// Validated, size-bounded HTTPS URLs only. curl writes straight to the
/// staged file. Kill and reap the child when the person cancels.
fn fetch(feed: &Feed, file: &Path, progress: &Progress) -> Result<()> {
    use std::process::Stdio;
    let status = |bytes: u64| {
        progress.report(format!(
            "{} · {:.1} / {:.1} MB",
            feed.title(),
            bytes as f64 / 1e6,
            feed.compressed_size as f64 / 1e6
        ))
    };
    status(0)?;
    let mut child = card::platform::command("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--globoff",
            "--proto",
            "=https",
            "--connect-timeout",
            "20",
            "--max-time",
            "1800",
            "--max-filesize",
            &feed.compressed_size.to_string(),
            "-H",
            "Accept: application/gzip",
            "-A",
            &client::agent(),
            "-o",
        ])
        .arg(file)
        .arg("--")
        .arg(&feed.jsonl_download_uri)
        .stderr(Stdio::piped())
        .spawn()
        .context("Couldn't start curl")?;
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if let Err(e) = status(file.metadata().map_or(0, |m| m.len())) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let output = child.wait_with_output()?;
    ensure!(output.status.success(), "{}: {}", feed.title(), String::from_utf8_lossy(&output.stderr).trim());
    status(feed.compressed_size)
}
