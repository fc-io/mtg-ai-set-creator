//! Open from GitHub's download: the clone in the background
//! (`sync::setup::clone_with`, a partial clone), its step and bar in the
//! dialog while it runs, and Cancel, which stops git and removes what it
//! downloaded (so does closing the dialog).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::button::Button;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::*;
use sync::engine::Outcome;
use sync::progress::Progress;
use sync::setup::{self, Identity};

use super::{DialogEvent, GithubDialog, Mode, account};
use crate::theme;

/// A download under way.
pub struct Cloning {
    /// `owner/name`.
    pub slug: String,
    pub progress: Progress,
    /// Said instead of the progress's step: before git starts ("Checking
    /// your access…"), when cancelled, once downloaded ("Opening the
    /// set…").
    pub note: Option<&'static str>,
    pub cancel: Arc<AtomicBool>,
}

impl Cloning {
    pub fn new(slug: String) -> Self {
        Self { slug, progress: Progress::CONNECTING, note: Some("Checking your access…"), cancel: Arc::default() }
    }

    /// The step, as the dialog says it.
    pub fn label(&self) -> String {
        self.note.map(String::from).unwrap_or_else(|| self.progress.label())
    }

    /// How far along the bar is, 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.note == Some("Opening the set…") { 1. } else { self.progress.fraction() }
    }
}

impl GithubDialog {
    /// Downloads `owner/name` into `dest`, showing its progress, then
    /// opens it.
    pub(super) fn clone_into(
        &mut self,
        owner: String,
        name: String,
        dest: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(token) = account::token() else {
            self.enter(Mode::SignIn, window, cx);
            return;
        };
        let identity = account::get(cx).identity();
        let cloning = Cloning::new(format!("{owner}/{name}"));
        let cancel = cloning.cancel.clone();
        self.cloning = Some(cloning);
        self.error = None;
        self.info = None;
        cx.notify();
        let latest: Arc<Mutex<Option<Progress>>> = Arc::default();
        let finished = Arc::new(AtomicBool::new(false));
        let target = dest.clone();
        let task = cx.background_spawn({
            let (latest, finished) = (latest.clone(), finished.clone());
            async move {
                let result = (|| {
                    let identity = match identity {
                        Some(identity) => identity,
                        None => {
                            let user = sync::github::user(&token)?;
                            Identity::github(&user.login, user.id, user.name.as_deref())
                        }
                    };
                    let auth = sync::git::Auth::new(&token);
                    let url = setup::github_url(&owner, &name);
                    // Opened here before: bring that copy up to date
                    // and open it, rather than refuse the folder.
                    if let Some(existing) = setup::update_existing(&url, &target, Some(&auth), &identity)? {
                        if !matches!(existing, setup::Existing::Copy | setup::Existing::Synced(Outcome::Synced { .. }))
                        {
                            eprintln!("mtg-ai-set-creator: syncing {} on opening: {existing:?}", target.display());
                        }
                        return Ok(());
                    }
                    let mut on_progress = |progress| *latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(progress);
                    setup::clone_with(&url, &target, Some(&auth), &identity, &mut on_progress, &cancel).map(drop)
                })();
                finished.store(true, Ordering::Relaxed);
                result
            }
        });
        // The progress, ten times a second, while it downloads.
        cx.spawn(async move |this, cx| {
            while !finished.load(Ordering::Relaxed) {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let Some(progress) = latest.lock().ok().and_then(|mut latest| latest.take()) else { continue };
                let alive = this
                    .update(cx, |this, cx| {
                        if let Some(cloning) = &mut this.cloning
                            && cloning.note != Some("Cancelling…")
                        {
                            cloning.progress = progress;
                            cloning.note = None;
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
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let opened = this
                .update(cx, |this, cx| match result {
                    Ok(()) => {
                        if let Some(cloning) = &mut this.cloning {
                            cloning.note = Some("Opening the set…");
                        }
                        if !dest.join(card::project::SET_FILE).is_file() {
                            this.info = Some("Downloaded, but it has no set.toml: it opens as a new set.".into());
                        }
                        cx.notify();
                        true
                    }
                    Err(err) => {
                        this.cloning = None;
                        if err.is::<sync::clone::Cancelled>() {
                            this.info = Some("Cancelled. Nothing was kept.".into());
                        } else {
                            this.error = Some(format!("{err:#}"));
                        }
                        cx.notify();
                        false
                    }
                })
                .unwrap_or(false);
            if opened {
                // A frame of "Opening the set…" before the workspace takes over.
                cx.background_executor().timer(Duration::from_millis(50)).await;
                this.update(cx, |this, cx| {
                    this.cloning = None;
                    cx.emit(DialogEvent::Open(dest));
                })
                .ok();
            }
        })
        .detach();
    }

    /// Stops the download; what it downloaded is removed.
    pub(super) fn cancel_clone(&mut self, cx: &mut Context<Self>) {
        if let Some(cloning) = &mut self.cloning {
            cloning.cancel.store(true, Ordering::Relaxed);
            cloning.note = Some("Cancelling…");
            cx.notify();
        }
    }

    /// The download's title, step, bar and Cancel.
    pub(super) fn render_cloning(&self, cloning: &Cloning, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let cancelling = cloning.note == Some("Cancelling…");
        let bar = div()
            .h(px(6.))
            .w_full()
            .rounded(px(3.))
            .bg(colors.border_variant)
            .child(div().h_full().rounded(px(3.)).bg(colors.text_accent).w(relative(cloning.fraction())));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_color(colors.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Downloading {}", cloning.slug)),
            )
            .child(div().text_color(colors.text_muted).child(cloning.label()))
            .child(bar)
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                "Only the newest version of each file comes now; older versions download when you look at \
                     them in History.",
            ))
            .child(
                div().flex().flex_row().justify_end().child(
                    Button::new("github-clone-cancel")
                        .label("Cancel")
                        .small()
                        .disabled(cancelling)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_clone(cx))),
                ),
            )
            .into_any_element()
    }
}

impl Drop for GithubDialog {
    /// Closing the dialog stops a download.
    fn drop(&mut self) {
        if let Some(cloning) = &self.cloning {
            cloning.cancel.store(true, Ordering::Relaxed);
        }
    }
}
