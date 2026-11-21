//! Generating art ([`crate::art`]) for cards: each request is a job that
//! runs in the background and writes its images as the card's next art
//! versions (`art/<card>-<n>.png`). The numbers are taken when the job
//! starts, so jobs for the same card don't collide. A new version is made
//! the card's art only when the card has no real art yet (none, a missing
//! file or placeholder art); otherwise the user picks it in the sidebar.
//! Card tabs show the jobs for their card as pending tiles
//! ([`PendingArt`]); a click on one cancels it, and failures stay there
//! until dismissed.

use std::path::{Path, PathBuf};

use card::{Card, art, art_versions, project as files};
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::card_tab::PendingArt;

/// A request for art for one card.
pub struct ArtJob {
    pub id: usize,
    pub card: PathBuf,
    /// The versions it will write, relative to the project.
    pub targets: Vec<String>,
    /// Why it failed; the job then stays until dismissed.
    pub error: Option<SharedString>,
    /// The work; dropping it cancels the backend.
    task: Option<Task<()>>,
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
        let tab = self.card_tab_for(path, cx);
        if let Some(tab) = &tab {
            tab.update(cx, |tab, cx| tab.write_now(cx));
        }
        let text = match &tab {
            Some(tab) => tab.read(cx).text(cx),
            None => std::fs::read_to_string(path)?,
        };
        let card = Card::from_toml(&text).map_err(|err| anyhow::anyhow!("Fix the card's TOML first: {err}"))?;
        let root = self.root(cx);
        let base = crate::art::version_base(&root, &card);
        let reserved = self
            .art_jobs
            .iter()
            .flat_map(|job| &job.targets)
            .filter(|target| art_versions::numbered_path(target, 1, "png") == art_versions::numbered_path(&base, 1, "png"))
            .filter_map(|target| {
                let stem = Path::new(target).file_stem()?.to_str()?;
                Some(art_versions::split_version(stem).1)
            })
            .max();
        let first = match reserved {
            Some(reserved) => art_versions::next_card_version(&root, &card).max(reserved + 1),
            None => art_versions::next_card_version(&root, &card),
        };
        let targets: Vec<String> = (first..first + n)
            .map(|number| art_versions::numbered_path(&base, number, "png"))
            .collect();
        let has_real_art = art_versions::primary_art(&root, &card).is_some_and(|art| !art::is_placeholder(&root.join(art)));

        let set = self.project.read(cx).set.clone();
        let request = crate::art::prompt::request(&card, &set, n);
        let generate = cx.background_spawn(self.art_backend.generate(request));
        self.next_art_job += 1;
        let id = self.next_art_job;
        let card_path = path.to_path_buf();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = generate.await;
            this.update_in(cx, |this, window, cx| {
                this.finish_art_job(id, result, has_real_art, window, cx)
            })
            .ok();
        });
        self.art_jobs.push(ArtJob {
            id,
            card: card_path,
            targets,
            error: None,
            task: Some(task),
        });
        self.sync_art_jobs(cx);
        Ok(id)
    }

    fn finish_art_job(
        &mut self,
        id: usize,
        result: anyhow::Result<Vec<crate::art::GeneratedImage>>,
        has_real_art: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.art_jobs.iter().position(|job| job.id == id) else { return };
        let root = self.root(cx);
        let written = result.and_then(|images| {
            let job = &self.art_jobs[ix];
            let mut written = Vec::new();
            for (image, target) in images.iter().zip(&job.targets) {
                let path = root.join(target);
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                // Through a temporary file, so the watcher never sees half an image.
                let partial = path.with_extension("png.partial");
                std::fs::write(&partial, &image.bytes)?;
                std::fs::rename(&partial, &path)?;
                written.push(target.clone());
            }
            Ok(written)
        });
        match written {
            Ok(written) if !written.is_empty() => {
                let job = self.art_jobs.remove(ix);
                let name = job.card.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                if !has_real_art {
                    self.set_card_art(&job.card, &written[0], window, cx);
                }
                self.notice = Some(match written.len() {
                    1 => format!("New art for {name}: {}", written[0]).into(),
                    count => format!("{count} new versions of {name}'s art").into(),
                });
                // One step in the history, with the card's new art line.
                self.write_all(cx);
                let card = job.card.strip_prefix(&root).unwrap_or(&job.card).display().to_string();
                let message = card::history::describe(&format!("Generate art for {card}:"), &written);
                self.commit_history(Some(message), cx);
            }
            Ok(_) => self.art_jobs[ix].error = Some("The art backend sent no images".into()),
            Err(err) => self.art_jobs[ix].error = Some(format!("{err:#}").into()),
        }
        if let Some(job) = self.art_jobs.get_mut(ix).filter(|job| job.id == id) {
            job.task = None;
        }
        self.sync_art_jobs(cx);
        cx.notify();
    }

    /// Cancels a pending job, or dismisses a failed one.
    pub(super) fn drop_art_job(&mut self, id: usize, cx: &mut Context<Self>) {
        self.art_jobs.retain(|job| job.id != id);
        self.sync_art_jobs(cx);
    }

    /// Points the card at `path` at `art`, through its tab if it is open.
    fn set_card_art(&mut self, path: &Path, art: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.card_tab_for(path, cx) {
            Some(tab) => {
                let text = files::set_string_field(&tab.read(cx).text(cx), "art", art);
                tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
            }
            None => {
                if let Ok(text) = std::fs::read_to_string(path) {
                    let text = files::set_string_field(&text, "art", art);
                    if let Err(err) = files::atomic_write(path, &text) {
                        self.notice = Some(format!("Couldn't use the new art: {err}").into());
                    }
                }
            }
        }
    }

    pub(super) fn card_tab_for(&self, path: &Path, cx: &App) -> Option<Entity<crate::card_tab::CardTab>> {
        self.tabs.iter().find_map(|tab| match tab {
            TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
            _ => None,
        })
    }

    /// Shows every card tab the jobs for its card.
    pub(super) fn sync_art_jobs(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            let TabItem::Card(tab) = tab else { continue };
            let path = tab.read(cx).path().to_path_buf();
            let pending: Vec<PendingArt> = self
                .art_jobs
                .iter()
                .filter(|job| job.card == path)
                .flat_map(|job| {
                    let error = job.error.clone();
                    job.targets.iter().map(move |target| PendingArt {
                        job: job.id,
                        target: target.clone(),
                        error: error.clone(),
                    })
                })
                .collect();
            tab.update(cx, |tab, cx| tab.set_pending_art(pending, cx));
        }
    }
}
