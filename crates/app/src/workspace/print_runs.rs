//! Print runs, boosters and printing (`docs/print-runs.md`): Print…
//! (`⌘P`) writes the active tab's PDF — a booster file's boosters in
//! booster order, a print run's cards in sheet order —
//! `export/print/<code>-<file>-<paper>.pdf` (or one per `split_every`
//! boosters), with the `print` crate in the background and opens it in
//! Preview (a split job: its folder in Finder); with several files and
//! none active it asks which; with none, New Boosters…. New Print Run…
//! writes a run from a template; New Boosters… a booster file fed by the
//! set's runs (sized for 24 boosters when a slot has none); Size runs
//! (the booster tab) makes the runs fill exactly N boosters. `⌘⇧R` opens
//! the last-used file. Renaming or deleting a card in the app rewrites
//! every file that names it.

use std::path::PathBuf;

use card::print_run::{self, Folder, Kind, Template};
use gpui_kit::*;

use super::palette::PaletteKind;
use super::*;
use crate::card_tab::CardPick;
use crate::palette::{Palette, PaletteItem};

actions!(workspace, [Print, NewPrintRun, NewBoosters, OpenPrintRun]);

/// A choice in New Print Run…: a template, or commons split over sheets A and B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewRun {
    Template(Template),
    CommonsSplit,
}

/// A PDF being written in the background: Cancel sets `cancel`; the
/// job's latest progress, for the status bar.
#[derive(Default)]
pub(super) struct PrintJob {
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: std::sync::Arc<std::sync::Mutex<Option<print::Progress>>>,
}

/// What the Print… confirmation says it writes: one file, or each file of
/// a split job (the first and last few of a long list).
fn files_line(parts: &[print::Part], shown: &dyn Fn(&std::path::Path) -> String) -> String {
    if let [only] = parts {
        return format!("Writes {} and opens it in Preview; print it at 100% (actual size).", shown(&only.path));
    }
    let mut lines = vec![format!("Writes {} PDFs and opens their folder:", parts.len())];
    let line = |p: &print::Part| format!("  • {} ({} pages)", shown(&p.path), p.plan.pages());
    if parts.len() <= 12 {
        lines.extend(parts.iter().map(line));
    } else {
        lines.extend(parts[..5].iter().map(line));
        lines.push(format!("  … {} more", parts.len() - 10));
        lines.extend(parts[parts.len() - 5..].iter().map(line));
    }
    lines.push("Print them at 100% (actual size).".into());
    lines.join("\n")
}

/// A booster type's line in New Boosters…: what it makes.
fn kind_detail(kind: Kind) -> &'static str {
    match kind {
        Kind::PlayBooster => "24 boosters of 14: R/M, 3 U, 7 C, land, 2 wildcards (2024 on)",
        Kind::DraftBooster => "24 boosters of 15: R/M, 3 U, 10 C, land (2009–2023)",
        Kind::ClassicBooster => "24 boosters of 15: R, 3 U, 11 C (1993–2008; Time Spiral slot in the header)",
        Kind::PrintRun => "",
    }
}

/// The slot a run made from `template` feeds, for a new booster file.
fn slot_of(template: Template) -> Option<&'static str> {
    match template {
        Template::RareMythic => Some("rare"),
        Template::Uncommon => Some("uncommon"),
        Template::Common | Template::CommonA | Template::CommonB => Some("common"),
        Template::BasicLands => Some("land"),
        _ => None,
    }
}

impl Workspace {
    /// The set's print files: runs, then booster files.
    fn run_paths(&self, cx: &App) -> Vec<PathBuf> {
        print_run::all_paths(&self.root(cx))
    }

    /// The active tab's file, if it is a print run or booster tab.
    fn active_run(&self, cx: &App) -> Option<PathBuf> {
        self.active_card_tab().map(|tab| tab.read(cx)).filter(|tab| tab.is_run()).map(|tab| tab.path().to_path_buf())
    }

    /// Print…: the active file; else the only one; else asks which (or,
    /// with none, makes boosters).
    pub(super) fn print(&mut self, _: &Print, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.active_run(cx) {
            self.print_run(path, window, cx);
            return;
        }
        let runs = self.run_paths(cx);
        let root = self.root(cx);
        match runs.len() {
            0 => self.new_boosters(window, cx),
            1 => self.print_run(runs[0].clone(), window, cx),
            _ => {
                let items = runs
                    .iter()
                    .map(|path| {
                        let text = std::fs::read_to_string(path).unwrap_or_default();
                        let run = print_run::Run::parse(&text).map(|(run, _)| run).ok();
                        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        PaletteItem {
                            label: run
                                .as_ref()
                                .map(|r| r.recipe.name.clone())
                                .filter(|n| !n.is_empty())
                                .unwrap_or(stem.clone()),
                            detail: run.as_ref().map(print::describe).unwrap_or_default(),
                            keys: path.strip_prefix(&root).unwrap_or(path).display().to_string(),
                            boost: i32::from(self.last_run.as_ref() == Some(path)) * 100,
                            ..Default::default()
                        }
                    })
                    .collect();
                let view = cx.new(|cx| Palette::new("Print which file?", "No file matches", items, window, cx));
                self.show_palette(view, PaletteKind::Runs(runs), window, cx);
            }
        }
    }

    /// Says what the run at `path` will print and which files it writes,
    /// and on "Create PDF" draws the cards in the background (progress and
    /// Cancel in the status bar), writes the PDFs and opens the one PDF in
    /// Preview, or the folder of a split job in Finder.
    pub(super) fn print_run(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.print_job.is_some() {
            self.notice = Some("Already printing: wait for it, or Cancel it in the status bar".into());
            cx.notify();
            return;
        }
        self.write_all(cx);
        self.last_run = Some(path.clone());
        let root = self.root(cx);
        let plan = match print::plan(&root, &path, None) {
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
        let shown = |path: &std::path::Path| path.strip_prefix(&root).unwrap_or(path).display().to_string();
        let detail = format!("{}\n\n{}", plan.summary(), files_line(&parts, &shown));
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Print {}?", plan.title),
            Some(&detail),
            &["Create PDF", "Cancel"],
            cx,
        );
        let folder = out.parent().map(|dir| dir.to_path_buf()).unwrap_or_else(|| root.clone());
        let folder_shown = shown(&folder);
        let first_shown = shown(&parts[0].path);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            let job = PrintJob::default();
            let (cancel, progress) = (job.cancel.clone(), job.progress.clone());
            let ok = this
                .update(cx, |this, cx| {
                    this.print_job = Some(job);
                    this.notice = Some(format!("Drawing {} cards for the PDF…", plan.cards.len()).into());
                    cx.notify();
                })
                .is_ok();
            if !ok {
                return;
            }
            let started = std::time::Instant::now();
            let mut task = cx.background_spawn(async move {
                let report = |p: print::Progress| *progress.lock().expect("not poisoned") = Some(p);
                let job = print::Job { cancel: Some(&cancel), progress: Some(&report) };
                print::write_parts(&plan, &parts, &job)
            });
            // Shows the progress until the job ends.
            let written = loop {
                let tick = cx.background_executor().timer(std::time::Duration::from_millis(150));
                match futures::future::select(&mut task, Box::pin(tick)).await {
                    futures::future::Either::Left((written, _)) => break written,
                    futures::future::Either::Right(_) => {
                        this.update(cx, |this, cx| {
                            if let Some(job) = &this.print_job
                                && let Some(p) = *job.progress.lock().expect("not poisoned")
                            {
                                this.notice = Some(p.line().into());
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
                Err(err) if err.is::<print::Cancelled>() => "Printing cancelled: no PDF written".into(),
                Err(err) => format!("Print failed: {err:#}").into(),
            };
            this.update(cx, |this, cx| {
                this.print_job = None;
                this.notice = Some(notice);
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
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(job) = &this.print_job {
                        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        this.notice = Some("Cancelling the print…".into());
                    }
                    cx.notify();
                }))
                .child(if cancelling { "Cancelling…" } else { "✕ Cancel print" }),
        )
    }

    /// New Print Run…: picks a template (the rare sheet first), then
    /// writes, generates and opens the run.
    pub(super) fn new_print_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut choices: Vec<NewRun> = Template::ALL.iter().map(|&t| NewRun::Template(t)).collect();
        choices.insert(3, NewRun::CommonsSplit);
        let items = choices
            .iter()
            .map(|choice| match choice {
                NewRun::Template(t) => {
                    PaletteItem { label: t.name().to_string(), detail: t.detail().to_string(), ..Default::default() }
                }
                NewRun::CommonsSplit => PaletteItem {
                    label: "Commons split A/B".into(),
                    detail: "two runs, each half the commons in mixed colours, as C1/C2 sheets".into(),
                    ..Default::default()
                },
            })
            .collect();
        let view = cx.new(|cx| Palette::new("New print run: which sheet?", "No template matches", items, window, cx));
        self.show_palette(view, PaletteKind::NewRun(choices), window, cx);
    }

    /// Writes `print runs/<name>.toml` (a free name) for `choice` (two
    /// files for the commons split), generates and opens it.
    pub(super) fn create_run(&mut self, choice: NewRun, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let templates = match choice {
            NewRun::Template(t) => vec![t],
            NewRun::CommonsSplit => vec![Template::CommonA, Template::CommonB],
        };
        let mut made = Vec::new();
        for template in templates {
            let stem = print_run::free_stem(&root, Folder::Runs, template.name());
            let path = print_run::run_path(&root, &stem);
            let text = print_run::templates::run_text(
                template.name(),
                template,
                print_run::sheets::fresh_seed(),
                1,
                &Default::default(),
            );
            let written = std::fs::create_dir_all(print_run::dir(&root, Folder::Runs))
                .map_err(anyhow::Error::from)
                .and_then(|_| card::project::atomic_write(&path, &text).map_err(anyhow::Error::from))
                .and_then(|_| print_run::generate::generate_file(&root, &path));
            match written {
                Ok(_) => made.push((stem, path)),
                Err(err) => {
                    self.notice = Some(format!("Couldn't make a print run: {err:#}").into());
                    cx.notify();
                    return;
                }
            }
        }
        let names: Vec<String> = made.iter().map(|(stem, _)| format!("{}/{stem}.toml", print_run::RUNS_DIR)).collect();
        self.notice = Some(
            format!(
                "Made {}: set its sheets in the header, or let a booster file's Size runs do it",
                names.join(" and ")
            )
            .into(),
        );
        self.expanded.insert(print_run::dir(&root, Folder::Runs));
        self.refresh_entries_from(cx);
        for (_, path) in made {
            self.last_run = Some(path.clone());
            self.open_path(path, window, cx);
        }
        cx.notify();
    }

    /// New Boosters…: picks a booster type (Play Booster first), then
    /// writes the booster file, collates it and opens it.
    pub(super) fn new_boosters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kinds = Kind::BOOSTERS.to_vec();
        let items = kinds
            .iter()
            .map(|&kind| PaletteItem {
                label: kind.label().to_string(),
                detail: kind_detail(kind).to_string(),
                ..Default::default()
            })
            .collect();
        let view = cx.new(|cx| Palette::new("New boosters: which type?", "No type matches", items, window, cx));
        self.show_palette(view, PaletteKind::NewBoosters(kinds), window, cx);
    }

    /// Writes `boosters/<kind>.toml` for 24 boosters of `kind`, fed by the
    /// set's runs whose templates match the slots; when a slot has none,
    /// the runs are sized for the 24 (made where missing). Then collates
    /// and opens it.
    pub(super) fn create_boosters(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let mut sources: Vec<(String, Vec<String>)> = Vec::new();
        for stem in print_run::runs(&root) {
            let text = std::fs::read_to_string(print_run::run_path(&root, &stem)).unwrap_or_default();
            let Ok((run, _)) = print_run::Run::parse(&text) else { continue };
            let Some(slot) = slot_of(run.recipe.template) else { continue };
            match sources.iter_mut().find(|(k, _)| k == slot) {
                Some((_, runs)) => runs.push(stem),
                None => sources.push((slot.to_string(), vec![stem])),
            }
        }
        let stem = print_run::free_stem(&root, Folder::Boosters, kind.label());
        let path = print_run::path(&root, Folder::Boosters, &stem);
        let n = print_run::DEFAULT_BOOSTERS;
        let text = print_run::templates::booster_text(
            kind.label(),
            kind,
            print_run::sheets::fresh_seed(),
            Some(n),
            &sources,
            &Default::default(),
        );
        let cards = print_run::generate::set_cards(&root);
        let (recipe, _) = match print_run::Run::parse(&text) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.notice = Some(format!("Couldn't make boosters: {err}").into());
                cx.notify();
                return;
            }
        };
        let slots = print_run::boosters::slots_for(kind, &recipe.recipe.booster);
        let fed = slots
            .iter()
            .all(|&slot| slot.varies() || !print_run::collate::sources_for(&recipe.recipe, slot).is_empty());
        let result: anyhow::Result<(String, Vec<String>, usize)> = (|| {
            std::fs::create_dir_all(print_run::dir(&root, Folder::Boosters))?;
            if fed {
                let (text, notes) = print_run::generate::generate_text(&root, &text).map_err(anyhow::Error::msg)?;
                Ok((text, notes, 0))
            } else {
                let sized = print_run::sizing::size(&root, &text, n, &cards).map_err(anyhow::Error::msg)?;
                std::fs::create_dir_all(print_run::dir(&root, Folder::Runs))?;
                for (run, run_text) in &sized.runs {
                    card::project::atomic_write(run, run_text)?;
                }
                Ok((sized.boosters, sized.notes, sized.runs.len()))
            }
        })();
        match result.and_then(|(text, notes, runs)| {
            card::project::atomic_write(&path, &text)?;
            Ok((notes, runs))
        }) {
            Ok((notes, runs)) => {
                let made =
                    if runs > 0 { format!(" and sized {runs} print runs for {n} boosters") } else { String::new() };
                let note = notes.first().map(|n| format!(" ({n})")).unwrap_or_default();
                self.notice = Some(format!("Made boosters/{stem}.toml{made}{note}").into());
                self.expanded.insert(print_run::dir(&root, Folder::Boosters));
                self.expanded.insert(print_run::dir(&root, Folder::Runs));
                self.refresh_entries_from(cx);
                self.last_run = Some(path.clone());
                self.open_path(path, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't make boosters: {err:#}").into()),
        }
        cx.notify();
    }

    /// The booster tab's Size runs for `n`: every run it uses made or
    /// changed and generated (written, and taken in by their open tabs),
    /// then the boosters collated from them into the tab.
    pub(super) fn size_runs(&mut self, tab: &Entity<CardTab>, n: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let text = tab.read(cx).text(cx);
        let cards = print_run::generate::set_cards(&root);
        let sized = match print_run::sizing::size(&root, &text, n, &cards) {
            Ok(sized) => sized,
            Err(err) => {
                self.notice = Some(format!("Couldn't size the runs: {err}").into());
                cx.notify();
                return;
            }
        };
        if let Err(err) = std::fs::create_dir_all(print_run::dir(&root, Folder::Runs)) {
            self.notice = Some(format!("Couldn't size the runs: {err}").into());
            cx.notify();
            return;
        }
        for (path, run_text) in &sized.runs {
            if let Err(err) = card::project::atomic_write(path, run_text) {
                self.notice = Some(format!("Couldn't write {}: {err}", path.display()).into());
                cx.notify();
                return;
            }
            if let Some(open) = self.card_tab_for(path, cx) {
                open.update(cx, |open, cx| open.set_text(run_text, window, cx));
            }
        }
        tab.update(cx, |tab, cx| tab.set_text(&sized.boosters, window, cx));
        let lines: Vec<String> = sized
            .sizing
            .runs
            .iter()
            .map(|r| {
                let cut = if r.total > 0 { format!(", cut at {}", r.total) } else { String::new() };
                format!("{} {}× {}{cut}", r.stem, r.sheets, r.per_sheet)
            })
            .collect();
        let note = sized.notes.first().map(|n| format!(" — {n}")).unwrap_or_default();
        self.notice = Some(format!("Sized for {n} boosters: {}{note}", lines.join(" · ")).into());
        self.expanded.insert(print_run::dir(&root, Folder::Runs));
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// `⌘⇧R`: the last-used file, else the first, else New Boosters….
    pub(super) fn open_print_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let runs = self.run_paths(cx);
        let last = self.last_run.clone().filter(|path| runs.contains(path));
        match last.or_else(|| runs.first().cloned()) {
            Some(path) => {
                self.last_run = Some(path.clone());
                self.open_path(path, window, cx);
            }
            None => self.new_boosters(window, cx),
        }
    }

    /// The card picker for a print run or booster tab: Replace with… (the copy's
    /// rarity first) or Add a card….
    pub(super) fn pick_card_for(
        &mut self,
        tab: &Entity<CardTab>,
        pick: CardPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        let cards = print_run::generate::set_cards(&root);
        let rarity = match pick {
            CardPick::Replace(at) => {
                let text = tab.read(cx).text(cx);
                let line = print_run::Run::parse(&text)
                    .ok()
                    .and_then(|(run, _)| Some(run.generated?.groups.get(at.group)?.cards.get(at.line)?.card.clone()));
                line.and_then(|name| cards.iter().find(|c| c.name == name)).map(|c| c.card.rarity())
            }
            CardPick::Add(_) => None,
        };
        let items = cards
            .iter()
            .map(|c| PaletteItem {
                label: c.card.name.clone(),
                detail: c.card.type_line.clone().unwrap_or_default(),
                keys: card::filter::rarity_key(c.card.rarity()).to_string(),
                extra: c.name.clone(),
                boost: if Some(c.card.rarity()) == rarity { 50 } else { 0 },
            })
            .collect();
        let names = cards.into_iter().map(|c| c.name).collect();
        let placeholder = match pick {
            CardPick::Replace(_) => "Replace with…",
            CardPick::Add(_) => "Add which card?",
        };
        let view = cx.new(|cx| Palette::new(placeholder, "No card matches", items, window, cx));
        self.show_palette(view, PaletteKind::Cards(tab.downgrade(), pick, names), window, cx);
    }

    /// Changes every print file's text with `change` (`None`: no change):
    /// through its tab when it is open, else on disk.
    fn edit_runs(&mut self, change: impl Fn(&str) -> Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        for path in self.run_paths(cx) {
            match self.card_tab_for(&path, cx) {
                Some(tab) => {
                    let text = tab.read(cx).text(cx);
                    if let Some(new) = change(&text) {
                        tab.update(cx, |tab, cx| tab.set_text(&new, window, cx));
                    }
                }
                None => {
                    let Ok(text) = std::fs::read_to_string(&path) else { continue };
                    if let Some(new) = change(&text)
                        && let Err(err) = card::project::atomic_write(&path, &new)
                    {
                        self.notice = Some(format!("Couldn't update {}: {err}", path.display()).into());
                    }
                }
            }
        }
    }

    /// After a card file was renamed in the app: every run follows.
    pub(super) fn runs_renamed(&mut self, from: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_runs(|text| print_run::edit::rename_card(text, from, to), window, cx);
    }

    /// The runs a card's deletion would change, as the archive's fix-ups
    /// (so restoring the card puts it back).
    pub(super) fn run_fixups(&self, card: &str, cx: &App) -> Vec<card::archive::Fixup> {
        let root = self.root(cx);
        self.run_paths(cx)
            .into_iter()
            .filter_map(|path| {
                let before = self.current_text(&path, cx)?;
                let after = print_run::edit::remove_card(&before, card)?;
                let file = super::archive::relative(&root, &path)?;
                Some(card::archive::Fixup { file, before, after })
            })
            .collect()
    }

    /// After a card file was deleted in the app: it goes from every run.
    pub(super) fn runs_removed(&mut self, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_runs(|text| print_run::edit::remove_card(text, card), window, cx);
    }
}

/// Opens `path` in the app the system picks for it (Preview, for a PDF on
/// macOS), without waiting for it.
fn open_in_default_app(path: &std::path::Path) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        // `start`'s first quoted argument is the window title.
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");
    command.arg(path).spawn().ok();
}
