//! Print runs and boosters (`docs/print-runs.md`; printing them is the
//! Print page, [`super::print_page`]). New Print Run…
//! writes a run from a template; New Boosters… a booster file fed by the
//! set's runs (sized for 24 boosters when a slot has none); Size runs
//! (the booster tab) makes the runs fill exactly N boosters. `⌘⇧R` opens
//! the last-used file. Renaming or deleting a card in the app rewrites
//! every file that names it. Opening a set from before print runs moves
//! its pick order and old print files to them ([`Workspace::migrate_pick_order`]).

use std::path::PathBuf;

use card::print_run::{self, Folder, Kind, Template};
use gpui_kit::*;

use super::palette::PaletteKind;
use super::*;
use crate::card_tab::CardPick;
use crate::palette::{Palette, PaletteItem};

actions!(workspace, [NewPrintRun, NewBoosters, OpenPrintRun]);

/// A choice in New Print Run…: a template, or commons split over sheets A and B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewRun {
    Template(Template),
    CommonsSplit,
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

impl Workspace {
    /// The set's print files: runs, then booster files.
    fn run_paths(&self, cx: &App) -> Vec<PathBuf> {
        print_run::all_paths(&self.root(cx))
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
                    detail: "two runs, each half the commons in mixed colors, as C1/C2 sheets".into(),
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
            let written = card::links::create_dir_all(&print_run::dir(&root, Folder::Runs))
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
        let sources = print_run::templates::matching_sources(print_run::runs(&root).into_iter().filter_map(|stem| {
            let text = std::fs::read_to_string(print_run::run_path(&root, &stem)).ok()?;
            let (run, _) = print_run::Run::parse(&text).ok()?;
            Some((stem, run.recipe.template))
        }));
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
            card::links::create_dir_all(&print_run::dir(&root, Folder::Boosters))?;
            if fed {
                let (text, notes) = print_run::generate::generate_text(&root, &text).map_err(anyhow::Error::msg)?;
                Ok((text, notes, 0))
            } else {
                let sized = print_run::sizing::size(&root, &text, n, &cards).map_err(anyhow::Error::msg)?;
                card::links::create_dir_all(&print_run::dir(&root, Folder::Runs))?;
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
        let Some(text) = tab.read(cx).file_text(cx) else {
            self.notice =
                Some(format!("Couldn't size the runs: {}", tab.read(cx).unreadable().unwrap_or_default()).into());
            cx.notify();
            return;
        };
        let cards = print_run::generate::set_cards(&root);
        let sized = match print_run::sizing::size(&root, &text, n, &cards) {
            Ok(sized) => sized,
            Err(err) => {
                self.notice = Some(format!("Couldn't size the runs: {err}").into());
                cx.notify();
                return;
            }
        };
        if let Err(err) = card::links::create_dir_all(&print_run::dir(&root, Folder::Runs)) {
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

    /// The file at `path` in a tab, its text at `line` (from 1) when there
    /// is one: where it doesn't read.
    pub(super) fn open_at_line(
        &mut self,
        path: PathBuf,
        line: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_path(path.clone(), window, cx);
        if let (Some(line), Some(tab)) = (line, self.card_tab_for(&path, cx)) {
            tab.update(cx, |tab, cx| {
                tab.set_view(crate::card_tab::CardView::Toml, window, cx);
                tab.cursor_at_line(line, window, cx);
            });
        }
    }

    /// Play Mode's Size the Print Runs: the booster file's tab, and its
    /// Size runs for `n` boosters, or for as many as it asks for already.
    pub(super) fn size_runs_of(&mut self, path: PathBuf, n: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(path.clone(), window, cx);
        let Some(tab) = self.card_tab_for(&path, cx) else { return };
        let text = tab.read(cx).file_text(cx).unwrap_or_default();
        let asked = print_run::Run::parse(&text).ok().and_then(|(run, _)| run.recipe.booster_count()).unwrap_or(n);
        self.size_runs(&tab, n.max(asked), window, cx);
    }

    /// Writes the print files an agent's print action made (through their
    /// tabs when open; `None` archives the file) and opens the last one
    /// written; a chip for each.
    pub(super) fn write_agent_print(
        &mut self,
        change: crate::agent::print::PrintChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<crate::agent::Applied>> {
        let root = self.root(cx);
        let mut applied = Vec::new();
        let mut last = None;
        let mut dictionary = false;
        for (path, text) in change.writes {
            // A file there that can't be read is never taken for a new one
            // and written over ([`Self::text_to_change`]); archived, it is
            // moved, not written.
            let old = match &text {
                Some(_) => self.text_to_change(&path, cx)?,
                None => self.current_text(&path, cx),
            };
            let Some(text) = text else {
                self.archive_path(&path, None, Vec::new(), window, cx)?;
                let mut chip = crate::agent::Applied::new("Archived", path);
                chip.before = old;
                applied.push(chip);
                continue;
            };
            match self.card_tab_for(&path, cx) {
                Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                None => {
                    if let Some(dir) = path.parent() {
                        card::links::create_dir_all(dir)?;
                    }
                    card::project::atomic_write(&path, &text)?;
                }
            }
            if let Some(folder) = print_run::folder_of(&path) {
                self.expanded.insert(print_run::dir(&root, folder));
            }
            let mut chip = crate::agent::Applied::new(if old.is_some() { "Updated" } else { "Created" }, path.clone());
            if let Ok((run, _)) = print_run::Run::parse(&text) {
                let copies = run.generated.as_ref().map_or(0, |g| g.copies());
                chip.changes = vec![format!("{} · {copies} cards", print::describe(&run))];
            }
            // A dictionary (`update_dictionary`) says what it set and opens no tab.
            let is_dictionary = crate::agent::dictionary::is_dictionary(&root, &path);
            // The Agent Instructions (`update_notes`) too.
            let is_notes = crate::agent::memory::notes::is_notes(&root, &path);
            if is_dictionary || is_notes {
                chip.changes = change.summary.first().cloned().into_iter().collect();
            }
            chip.before = old;
            applied.push(chip);
            dictionary |= is_dictionary;
            if !is_dictionary && !is_notes {
                last = Some(path);
            }
        }
        // The cards redraw in the dictionary's new words now, not when the watcher comes.
        if dictionary {
            self.project.update(cx, |project, cx| {
                project.reload_set();
                cx.notify();
            });
        }
        self.refresh_entries_from(cx);
        if let Some(path) = last {
            self.last_run = Some(path.clone());
            self.open_path(path, window, cx);
        }
        Ok(applied)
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
                let text = tab.read(cx).file_text(cx).unwrap_or_default();
                let line = print_run::Run::parse(&text)
                    .ok()
                    .and_then(|(run, _)| Some(run.generated?.groups.get(at.group)?.cards.get(at.line)?.card.clone()));
                line.and_then(|name| cards.iter().find(|c| c.name == name)).map(|c| c.card.rarity())
            }
            CardPick::Add(_) => None,
        };
        // Named as the app lists cards (`crate::card_names`), found by
        // their other names and by the run's id too.
        let set = &self.project.read(cx).set;
        let names = crate::card_names::locale(set);
        let items = cards
            .iter()
            .map(|c| {
                let label = names.name(&c.card).to_string();
                let mut aliases = card::lang::names_in(&c.card, &set.locale.code);
                aliases.retain(|name| *name != label);
                PaletteItem {
                    label,
                    detail: names.type_line(&c.card),
                    keys: c.card.rarity().name().to_string(),
                    extra: c.name.clone(),
                    boost: if Some(c.card.rarity()) == rarity { 50 } else { 0 },
                    aliases,
                }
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
                    // A tab that couldn't read its file: left as it is.
                    let Some(text) = tab.read(cx).file_text(cx) else { continue };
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
}

impl Workspace {
    /// A set from before print runs: its `pickorder.toml` becomes a print
    /// run (or boosters with their runs); a set from before boosters were
    /// collated from print runs: its `print/*.toml` become print runs and
    /// booster files (`card::print_run::layout_migrate`). The old files go
    /// to the archive, in a history commit of their own (the history is
    /// held meanwhile, so the opening snapshot can't take half of it).
    /// What to tell the user, if anything happened.
    pub(super) fn migrate_pick_order(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        use card::print_run::{layout_migrate, migrate};
        if !migrate::needed(root) && !layout_migrate::needed(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let mut told = Vec::new();
        match migrate::migrate(root) {
            Ok(Some(migrated)) => told.push(format!(
                "Moved the pick order to {} (pickorder.toml is in the archive)",
                card::paths::rel(root, &migrated.run)
            )),
            Ok(None) => {}
            Err(err) => told.push(format!("Couldn't move the pick order: {err:#}")),
        }
        match layout_migrate::migrate(root) {
            Ok(Some(migrated)) => {
                let mut line = format!(
                    "Moved {} old print run{} to print runs/ and boosters/ (the old files are in the archive)",
                    migrated.archived.len(),
                    if migrated.archived.len() == 1 { "" } else { "s" }
                );
                if let Some(note) = migrated.notes.first() {
                    line.push_str(&format!("; {note}"));
                }
                told.push(line);
            }
            Ok(None) => {}
            Err(err) => told.push(format!("Couldn't move the old print runs: {err:#}")),
        }
        snapshot("Move print runs to print runs/ and boosters/");
        drop(guard);
        self.refresh_entries_from(cx);
        (!told.is_empty()).then(|| told.join(". "))
    }
}
