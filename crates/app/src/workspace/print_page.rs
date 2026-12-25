//! The Print page's tab ([`crate::print_page`]): File ▸ Print… (`⌥⇧⌘P`)
//! and the palette open it, the active booster or print run tab's file
//! chosen; its Print writes the PDFs — a booster file's boosters in
//! booster order, a print run's cards in sheet order, every card once by
//! name — to `export/print/<code>-<file>-<paper>.pdf` (or one per
//! `split_every` boosters or `split_pages` pages) with the `print` crate
//! in the background, progress and Cancel on the page and in the status
//! bar, and opens the PDF in Preview (a split job: its folder).

use gpui_kit::*;

use super::*;
use crate::print_page::sources::{self, Source};
use crate::print_page::{PrintPage, PrintPageEvent};

actions!(workspace, [Print]);

/// A PDF being written in the background: Cancel sets `cancel`; the
/// job's latest progress, for the status bar and the Print page.
#[derive(Default)]
pub(super) struct PrintJob {
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: std::sync::Arc<std::sync::Mutex<Option<print::Progress>>>,
}

impl Workspace {
    /// The active tab's file, if it is a print run or booster tab.
    fn active_run(&self, cx: &App) -> Option<PathBuf> {
        self.active_card_tab().map(|tab| tab.read(cx)).filter(|tab| tab.is_run()).map(|tab| tab.path().to_path_buf())
    }

    /// File ▸ Print…: shows the Print page, the active booster or print
    /// run tab's file chosen.
    pub(super) fn print(&mut self, _: &Print, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let active = self.active_run(cx);
        if let Some(path) = &active {
            self.last_run = Some(path.clone());
        }
        let open = self.all_items().find_map(|tab| match tab {
            TabItem::Print(view) => Some(view.clone()),
            _ => None,
        });
        if let Some(view) = open {
            if let Some(path) = active {
                view.update(cx, |view, cx| view.select(path, cx));
            }
            self.show_existing(|tab, _| matches!(tab, TabItem::Print(_)), window, cx);
            return;
        }
        let item = self.new_print_page(active.or_else(|| self.last_run.clone()), window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_print_page(
        &mut self,
        selected: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TabItem {
        let view = cx.new(|cx| PrintPage::new(self.project.clone(), selected, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, _, event: &PrintPageEvent, window, cx| {
            match event {
                PrintPageEvent::SetText(path, text) => this.set_print_file(path, text, window, cx),
                PrintPageEvent::Print(source, settings) => this.print_source(source, settings, window, cx),
                PrintPageEvent::Cancel => this.cancel_print(cx),
                PrintPageEvent::Open(path) => {
                    this.last_run = Some(path.clone());
                    this.open_path(path.clone(), window, cx)
                }
            }
        }));
        TabItem::Print(view)
    }

    /// A print setup change from the Print page, into the file (and its
    /// open tab).
    fn set_print_file(&mut self, path: &std::path::Path, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.card_tab_for(path, cx) {
            Some(tab) => tab.update(cx, |tab, cx| {
                tab.set_text(text, window, cx);
                tab.write_now(cx);
            }),
            None => {
                if let Err(err) = card::project::atomic_write(path, text) {
                    self.notice = Some(format!("Couldn't write {}: {err}", path.display()).into());
                    cx.notify();
                }
            }
        }
    }

    /// Every open Print page shows `line` as the print's progress.
    fn show_print_progress(&mut self, line: Option<String>, cx: &mut Context<Self>) {
        let pages: Vec<Entity<PrintPage>> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::Print(view) => Some(view.clone()),
                _ => None,
            })
            .collect();
        for page in pages {
            page.update(cx, |page, cx| page.set_printing(line.clone(), cx));
        }
    }

    fn cancel_print(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.print_job {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.notice = Some("Canceling the print…".into());
            self.show_print_progress(Some("Canceling…".into()), cx);
        }
        cx.notify();
    }

    /// Plans `source` and writes its PDFs: the cards drawn in the
    /// background (progress and Cancel on the Print page and in the status
    /// bar), then the one PDF opened in Preview, or a split job's folder.
    fn print_source(
        &mut self,
        source: &Source,
        settings: &card::print_run::PrintSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.print_job.is_some() {
            self.notice = Some("Already printing: wait for it, or Cancel it".into());
            cx.notify();
            return;
        }
        self.write_all(cx);
        let root = self.root(cx);
        if let Source::File(path) = source {
            self.last_run = Some(path.clone());
        }
        let plan = match sources::plan(&root, source, settings) {
            Ok(plan) => plan,
            Err(err) => {
                self.notice = Some(format!("Can't print: {err:#}").into());
                cx.notify();
                return;
            }
        };
        if plan.total() == 0 {
            self.notice = Some(format!("Nothing to print in {}: Generate it first", plan.title).into());
            cx.notify();
            return;
        }
        let out = plan.default_out();
        let parts = print::parts(&plan, &out);
        let shown = |path: &std::path::Path| card::paths::rel(&root, path);
        let folder = out.parent().map(|dir| dir.to_path_buf()).unwrap_or_else(|| root.clone());
        let folder_shown = shown(&folder);
        let first_shown = shown(&parts[0].path);
        let job = PrintJob::default();
        let (cancel, progress) = (job.cancel.clone(), job.progress.clone());
        self.print_job = Some(job);
        let drawing = format!("Drawing {} cards for the PDF…", plan.cards.len());
        self.notice = Some(drawing.clone().into());
        self.show_print_progress(Some(drawing), cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let started = std::time::Instant::now();
            let mut task = cx.background_spawn(async move {
                let report = |p: print::Progress| *progress.lock().expect("not poisoned") = Some(p);
                // Renders the app has on disk are read, not drawn again.
                let cache = crate::card_image::store::disk_dir();
                let renders = |card: &card::Card,
                               set: &card::SetMeta,
                               root: &std::path::Path,
                               opts: &card_render::RenderOptions| {
                    crate::render::from_disk_cache(cache.as_deref()?, card, set, root, opts)
                };
                let job = print::Job { cancel: Some(&cancel), progress: Some(&report), renders: Some(&renders) };
                print::write_parts(&plan, &parts, &job)
            });
            // Shows the progress until the job ends.
            let written = loop {
                let tick = cx.background_executor().timer(std::time::Duration::from_millis(150));
                match futures::future::select(&mut task, Box::pin(tick)).await {
                    futures::future::Either::Left((written, _)) => break written,
                    futures::future::Either::Right(_) => {
                        this.update(cx, |this, cx| {
                            let line = this.print_job.as_ref().and_then(|job| {
                                let cancelling = job.cancel.load(std::sync::atomic::Ordering::Relaxed);
                                let p = *job.progress.lock().expect("not poisoned");
                                (!cancelling).then_some(p).flatten().map(|p| p.line())
                            });
                            if let Some(line) = line {
                                this.notice = Some(line.clone().into());
                                this.show_print_progress(Some(line), cx);
                                cx.notify();
                            }
                        })
                        .ok();
                    }
                }
            };
            let seconds = started.elapsed().as_secs_f64();
            let notice: SharedString = match written {
                Ok(written) => {
                    let pages: usize = written.iter().map(|w| w.pages).sum();
                    let mb = written.iter().map(|w| w.bytes).sum::<u64>() as f64 / 1_000_000.;
                    if let [only] = written.as_slice() {
                        open_in_default_app(&only.path);
                        format!("Wrote {first_shown}: {pages} pages, {mb:.1} MB in {seconds:.0} s")
                    } else {
                        open_in_default_app(&folder);
                        format!(
                            "Wrote {} PDFs to {folder_shown}: {pages} pages, {mb:.1} MB in {seconds:.0} s",
                            written.len()
                        )
                    }
                    .into()
                }
                Err(err) if err.is::<print::Cancelled>() => "Printing canceled: no PDF written".into(),
                Err(err) => format!("Print failed: {err:#}").into(),
            };
            this.update(cx, |this, cx| {
                this.print_job = None;
                this.notice = Some(notice);
                this.show_print_progress(None, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// While printing: Cancel, beside the progress in the status bar.
    pub(super) fn render_print_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let job = self.print_job.as_ref()?;
        let colors = crate::theme::colors(cx);
        let cancelling = job.cancel.load(std::sync::atomic::Ordering::Relaxed);
        Some(
            div()
                .id("print-cancel")
                .px_1p5()
                .rounded(px(4.))
                .whitespace_nowrap()
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.cancel_print(cx)))
                .child(if cancelling { "Canceling…" } else { "✕ Cancel print" }),
        )
    }
}

/// Opens `path` in the app the system picks for it (Preview, for a PDF on
/// macOS), without waiting for it.
fn open_in_default_app(path: &std::path::Path) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    // Explorer opens a file in its default app (`cmd /C start` would
    // misread a path with `&` or `^` in it).
    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");
    command.arg(path).spawn().ok();
}
