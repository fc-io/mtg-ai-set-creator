//! The Print page (File ▸ Print…, `⌥⇧⌘P`): pick what to print from the
//! set's booster files, print runs and every card once ([`sources`]), see
//! what it prints (cards, pages, warnings such as out of date or short),
//! set up the print (quality, paper, bleed, gap, files, crop marks,
//! backs; written to the source's file, as its configuration page does)
//! with a strip of its first pages, and Print, which writes the PDFs in
//! the background with progress and Cancel (`workspace/print_runs.rs`).
//! The page reads in the background and follows the files live: the
//! workspace passes on the watcher's paths ([`PrintPage::files_changed`]).

pub mod sources;

use crate::zoom::pt;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::print_run::{PrintSettings, Run};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::card_tab::{Control, Row, RunAction, apply_run_action, print_section};
use crate::project::Project;
use crate::{dropdown, theme};
use sources::{Source, SourceSummary};

/// The page's tab path: no file, a name of its own under `.mtg/`.
pub const TAB_FILE: &str = ".mtg/print";
/// Pages shown in the preview strip.
const PREVIEW_PAGES: usize = 4;
/// A card's width in the preview strip.
const THUMB: Pixels = px(30.);

pub enum PrintPageEvent {
    /// A print setup change: this text for the print file at the path.
    SetText(PathBuf, String),
    /// Write the PDFs for this source, All cards with this print setup.
    Print(Source, PrintSettings),
    /// Stop the print being written.
    Cancel,
    /// Open this file's tab.
    Open(PathBuf),
}

pub struct PrintPage {
    project: Entity<Project>,
    path: PathBuf,
    sources: Vec<SourceSummary>,
    selected: Source,
    /// All cards' recipe, not generated: its print setup is edited here.
    all_text: String,
    /// The chosen source's plan, or why there's none.
    plan: Option<Result<Arc<print::Plan>, String>>,
    /// The latest read, so an older one never overwrites it.
    generation: u64,
    /// While a print is written: its progress line.
    printing: Option<String>,
}

impl EventEmitter<PrintPageEvent> for PrintPage {}

impl PrintPage {
    pub fn new(project: Entity<Project>, selected: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let root = project.read(cx).root.clone();
        let all_text = card::print_run::templates::run_text(
            "All cards (one of each)",
            card::print_run::Template::All,
            1,
            1,
            &PrintSettings::default(),
        );
        let mut page = Self {
            project,
            path: root.join(TAB_FILE),
            sources: Vec::new(),
            selected: selected.map(Source::File).unwrap_or(Source::AllCards),
            all_text,
            plan: None,
            generation: 0,
            printing: None,
        };
        page.reload(true, cx);
        page
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn root(&self, cx: &App) -> PathBuf {
        self.project.read(cx).root.clone()
    }

    /// Shows `path`'s source (a booster file or print run).
    pub fn select(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.choose(Source::File(path), cx);
    }

    fn choose(&mut self, source: Source, cx: &mut Context<Self>) {
        if self.selected != source {
            self.selected = source;
            self.plan = None;
            self.reload(false, cx);
        }
    }

    /// While printing, the progress; `None` once it ends.
    pub fn set_printing(&mut self, line: Option<String>, cx: &mut Context<Self>) {
        if self.printing != line {
            self.printing = line;
            cx.notify();
        }
    }

    /// Takes in a burst of changed paths: a print file, a card or the set
    /// read again.
    pub fn files_changed(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let dirs = [
            card::print_run::dir(&root, card::print_run::Folder::Runs),
            card::print_run::dir(&root, card::print_run::Folder::Boosters),
            card::folders::cards_dir(&root),
        ];
        if paths.iter().any(|p| dirs.iter().any(|d| p.starts_with(d)) || *p == root || p.ends_with("set.toml")) {
            self.reload(true, cx);
        }
    }

    /// All cards' print setup.
    fn all_settings(&self) -> PrintSettings {
        Run::parse(&self.all_text).map(|(run, _)| run.print).unwrap_or_default()
    }

    /// Reads the chosen source's plan (and, with `all`, the list) in the
    /// background.
    fn reload(&mut self, all: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let root = self.root(cx);
        let source = self.selected.clone();
        let settings = self.all_settings();
        let task = cx.background_spawn(async move {
            // The set's cards and art read once for the list and the plan.
            let art = card::art_match::ArtFolders::new(&root);
            let cards = card::print_run::generate::set_cards_in(&art);
            let list = all.then(|| sources::read_sources_in(&art, &cards));
            let plan =
                sources::plan_in(&art, &cards, &source, &settings).map(Arc::new).map_err(|err| format!("{err:#}"));
            (list, plan)
        });
        cx.spawn(async move |this, cx| {
            let (list, plan) = task.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                if let Some(list) = list {
                    // A source gone (renamed, deleted): back to the first.
                    if !list.iter().any(|s| s.source == this.selected)
                        && let Some(first) = list.first()
                    {
                        this.selected = first.source.clone();
                        this.sources = list;
                        this.reload(false, cx);
                        return;
                    }
                    this.sources = list;
                }
                this.plan = Some(plan);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A print setup change: All cards' kept here, a file's written to it.
    fn setup(&mut self, action: RunAction, cx: &mut Context<Self>) {
        let fresh = card::print_run::sheets::fresh_seed;
        match self.selected.clone() {
            Source::AllCards => {
                if let Ok(text) = apply_run_action(action, &self.all_text, fresh) {
                    self.all_text = text;
                    self.reload(false, cx);
                }
            }
            Source::File(path) => {
                let Ok(old) = std::fs::read_to_string(&path) else { return };
                if let Ok(text) = apply_run_action(action, &old, fresh)
                    && text != old
                {
                    cx.emit(PrintPageEvent::SetText(path, text));
                    // After the workspace has written it.
                    let this = cx.entity().downgrade();
                    cx.defer(move |cx| {
                        this.update(cx, |this, cx| this.reload(true, cx)).ok();
                    });
                }
            }
        }
    }

    fn summary(&self) -> Option<&SourceSummary> {
        self.sources.iter().find(|s| s.source == self.selected)
    }
}

impl Render for PrintPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let list = self.render_sources(cx);
        let detail = self.render_detail(window, cx);
        div().id("print-page").size_full().overflow_y_scroll().bg(colors.editor_background).child(
            div()
                .flex()
                .flex_col()
                .max_w(pt(960.))
                .mx_auto()
                .px_8()
                .py_6()
                .child(div().text_xl().text_color(colors.text).child("Print"))
                .child(div().pt_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                    "Choose what to print, check its setup and print it: the PDFs go to export/print/ \
                         and open when done. Print them at 100% (actual size).",
                ))
                .child(div().flex().flex_row().flex_wrap().items_start().gap_8().pt_4().child(list).child(detail)),
        )
    }
}

impl PrintPage {
    fn render_sources(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let heading = |text: &'static str| {
            div()
                .pt_3()
                .pb_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .child(text.to_uppercase())
        };
        let mut items: Vec<AnyElement> = Vec::new();
        let mut last: Option<&'static str> = None;
        for (ix, source) in self.sources.iter().enumerate() {
            let group = match (&source.source, source.boosters) {
                (Source::AllCards, _) => "Cards",
                (_, true) => "Boosters",
                (_, false) => "Print runs",
            };
            if last != Some(group) {
                items.push(heading(group).into_any_element());
                last = Some(group);
            }
            let chosen = source.source == self.selected;
            let pick = source.source.clone();
            items.push(
                div()
                    .id(("print-source", ix))
                    .flex()
                    .flex_col()
                    .px_2()
                    .py_1()
                    .rounded(pt(4.))
                    .cursor_pointer()
                    .when(chosen, |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(pick.clone(), cx)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .text_size(theme::TEXT_UI_SIZE)
                            .text_color(colors.text)
                            .child(source.name.clone())
                            .when(source.stale, |el| el.child(div().text_color(rgb(0xdec184)).child("⚠"))),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child(source.what.clone()),
                    )
                    .into_any_element(),
            );
        }
        div().flex().flex_col().w(pt(280.)).flex_none().children(items)
    }

    fn render_detail(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let column = div().flex().flex_col().flex_1().min_w(pt(360.)).gap_2();
        let name = self.summary().map(|s| s.name.clone()).unwrap_or_default();
        let column = column.child(div().text_size(pt(18.)).font_weight(FontWeight::SEMIBOLD).child(name));
        let plan = match &self.plan {
            None => return column.child(div().text_color(colors.text_placeholder).child("Reading…")),
            Some(Err(err)) => {
                return column
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(err.clone()));
            }
            Some(Ok(plan)) => plan.clone(),
        };
        let stale = self.summary().is_some_and(|s| s.stale);
        let mut lines: Vec<(String, Hsla)> = Vec::new();
        if stale {
            lines.push((
                "⚠ Out of date: generate it again in its tab to print the latest.".into(),
                rgb(0xdec184).into(),
            ));
        }
        for line in
            plan.skipped.iter().map(|s| format!("⚠ Skipped {s}")).chain(plan.warnings.iter().map(|w| format!("⚠ {w}")))
        {
            lines.push((line, rgb(0xdec184).into()));
        }
        let empty = plan.total() == 0;
        let numbers = if empty {
            "Nothing to print: generate it first.".to_string()
        } else {
            let parts = print::parts(&plan, &plan.default_out()).len();
            format!(
                "{} cards ({} different) on {}{}",
                plan.total(),
                plan.cards.len(),
                sources::pages_line(plan.pages()),
                if parts > 1 { format!(", in {parts} PDFs") } else { String::new() }
            )
        };
        let out = plan.default_out();
        let root = self.root(cx);
        let shown = card::paths::rel(&root, &out);
        let file = match &self.selected {
            Source::File(path) => Some(path.clone()),
            Source::AllCards => None,
        };
        let boosters = plan.boosters;
        let setup = print_section(&plan.settings, boosters);
        let rows: Vec<AnyElement> = setup
            .settings
            .into_iter()
            .map(|setting| {
                let control = self.render_control(setting.control, cx);
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_4()
                    .py_1p5()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(setting.label))
                            .child(
                                div()
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .text_color(colors.text_muted)
                                    .child(setting.help),
                            ),
                    )
                    .child(div().flex_none().text_size(theme::TEXT_UI_SM_SIZE).child(control))
                    .into_any_element()
            })
            .collect();
        let setup_note = match &file {
            Some(path) => {
                format!("Saved in {}, as its settings page does.", card::paths::rel(&root, path))
            }
            None => "Kept for this window.".to_string(),
        };
        let printing = self.printing.clone();
        let print_button = Button::new("print-page-print")
            .label("Print")
            .primary()
            .small()
            .tooltip("Write the PDFs and open them")
            .on_click(cx.listener(|this, _, _, cx| {
                if this.printing.is_none() {
                    cx.emit(PrintPageEvent::Print(this.selected.clone(), this.all_settings()));
                }
            }));
        column
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(plan.what.clone()))
            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(numbers))
            .children(
                lines
                    .into_iter()
                    .map(|(line, color)| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(color).child(line)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .when(printing.is_none() && !empty, |el| el.child(print_button))
                    .when_some(printing, |el, line| {
                        el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text).child(line)).child(
                            Button::new("print-page-cancel")
                                .label("Cancel")
                                .outline()
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(PrintPageEvent::Cancel))),
                        )
                    })
                    .when_some(file.filter(|_| empty || stale), |el, path| {
                        el.child(
                            Button::new("print-page-open")
                                .label("Open to Generate")
                                .outline()
                                .small()
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PrintPageEvent::Open(path.clone())))),
                        )
                    })
                    .when(!empty, |el| {
                        el.child(
                            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(shown),
                        )
                    }),
            )
            .when(!empty, |el| el.child(self.render_strip(&plan, window, cx)))
            .child(
                div()
                    .pt_3()
                    .pb_1()
                    .border_b_1()
                    .border_color(colors.border)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child("PRINT SETUP"),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(setup_note))
            .children(rows)
    }

    /// A print setup control: a dropdown or a switch.
    fn render_control(&self, control: Control, cx: &mut Context<Self>) -> AnyElement {
        match control {
            Control::Menu(menu) => {
                let this = cx.entity().downgrade();
                let rows = menu.rows;
                Button::new(SharedString::from(format!("print-page-{}", menu.id)))
                    .label(menu.label)
                    .outline()
                    .small()
                    .dropdown_caret(true)
                    .dropdown_menu(move |menu, _, _| {
                        rows.iter().fold(menu, |menu, row| match row {
                            Row::Label(label) => menu.item(PopupMenuItem::label(label.clone())),
                            Row::Separator => menu.item(PopupMenuItem::separator()),
                            Row::Item { label, checked, action } => {
                                let (this, action) = (this.clone(), action.clone());
                                menu.item(dropdown::choice(label.clone(), *checked).on_click(move |_, _, cx| {
                                    this.update(cx, |this, cx| this.setup(action.clone(), cx)).ok();
                                }))
                            }
                        })
                    })
                    .into_any_element()
            }
            Control::Switch { id, on, action } => Switch::new(SharedString::from(format!("print-page-{id}")))
                .checked(on)
                .on_click(cx.listener(move |this, _: &bool, _, cx| this.setup(action.clone(), cx)))
                .into_any_element(),
            _ => div().into_any_element(),
        }
    }

    /// The first pages as they print, each a 3 × 3 grid of small cards.
    fn render_strip(&self, plan: &print::Plan, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let places = plan.places();
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let pages = places.len().div_ceil(9);
        let thumb = crate::zoom::scaled(THUMB, cx);
        let height = crate::card_image::height_for(thumb);
        let page_views: Vec<AnyElement> = (0..pages.min(PREVIEW_PAGES))
            .map(|page| {
                let rows = (0..3).map(|row| {
                    div().flex().flex_row().gap(pt(2.)).children((0..3).map(|column| {
                        let slot = page * 9 + row * 3 + column;
                        match places.get(slot) {
                            Some(place) => {
                                let card = &plan.cards[place.item];
                                let art = plan.copies[place.copy].arts.get(place.side).cloned().flatten();
                                crate::card_image::view_side_with_art(
                                    &card.card,
                                    &set,
                                    &root,
                                    thumb,
                                    art,
                                    place.side,
                                    format!("print-page:{slot}"),
                                    window,
                                    cx,
                                )
                            }
                            None => div().w(thumb).h(height).into_any_element(),
                        }
                    }))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(pt(2.))
                    .p_1p5()
                    .rounded(pt(3.))
                    .bg(hsla(0., 0., 1., 0.92))
                    .children(rows)
                    .into_any_element()
            })
            .collect();
        let more = pages.saturating_sub(PREVIEW_PAGES);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(div().flex().flex_row().flex_wrap().gap_2().children(page_views))
            .when(more > 0, |el| {
                el.child(
                    div()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child(format!("The first {PREVIEW_PAGES} pages; {} more", sources::pages_line(more))),
                )
            })
    }
}
