//! The overview's print runs and boosters: two lines under the header,
//! the set's booster files (type, boosters, pages, a mark when out of
//! date, a run changed since, or not generated) and print runs (copies
//! per sheet × sheets, pages), each opening its tab, with New Boosters…,
//! New Print Run… and Print….

use std::path::{Path, PathBuf};

use card::print_run::{self, Folder, Run};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{OverviewEvent, SetOverview};
use crate::theme;

/// A run as the overview lists it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RunSummary {
    pub path: PathBuf,
    pub name: String,
    /// `24 Play Boosters (seed 36591) · 40 pages`.
    pub what: String,
    /// Out of date, collated from a run changed since, or not generated.
    pub stale: bool,
    pub boosters: bool,
}

/// The set's booster files, then its runs, by file name.
pub(super) fn read_runs(root: &Path) -> Vec<RunSummary> {
    let cards = print_run::generate::set_cards(root);
    print_run::all_paths(root)
        .into_iter()
        .filter_map(|path| {
            let stem = path.file_stem()?.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).ok()?;
            let (run, problems) = Run::parse(&text).ok()?;
            // Pages as the PDF prints them, double-faced cards' backs and all.
            let pages = print::plan_text(root, &path, &text, None).map_or(0, |plan| plan.pages());
            let what = format!("{} · {pages} page{}", print::describe(&run), if pages == 1 { "" } else { "s" });
            let runs = print::runs_of(root, &run, &cards);
            let stale = run.generated.is_none()
                || print_run::check(&run, &problems, &cards, &runs).iter().any(print_run::Warning::stale);
            let boosters = print_run::folder_of(&path) == Some(Folder::Boosters);
            Some(RunSummary { path, name: run.title(&stem), what, stale, boosters })
        })
        .collect()
}

impl SetOverview {
    pub(super) fn render_runs(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let chip = |id: ElementId, cx: &App| {
            let colors = theme::colors(cx);
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_baseline()
                .gap_1p5()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
        };
        let line = |boosters: bool, cx: &mut Context<Self>| -> Vec<AnyElement> {
            self.runs
                .iter()
                .enumerate()
                .filter(|(_, run)| run.boosters == boosters)
                .map(|(ix, run)| {
                    let path = run.path.clone();
                    chip(("overview-run", ix).into(), cx)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(run.name.clone()))
                        .child(div().text_color(colors.text_muted).child(run.what.clone()))
                        .when(run.stale, |el| el.child(div().text_color(rgb(0xdec184)).child("⚠")))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::OpenRun(path.clone()))))
                        .into_any_element()
                })
                .collect()
        };
        let boosters = line(true, cx);
        let runs = line(false, cx);
        let label = |text: &'static str| {
            div().w(px(84.)).flex_none().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text)
        };
        let none = || div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child("none yet");
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(label("Boosters"))
                    .when(boosters.is_empty(), |el| el.child(none()))
                    .children(boosters)
                    .child(
                        chip("overview-new-boosters".into(), cx)
                            .child("New Boosters…")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::NewBoosters))),
                    )
                    .child(
                        chip("overview-print".into(), cx)
                            .child("Print…")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Print))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(label("Print runs"))
                    .when(runs.is_empty(), |el| el.child(none()))
                    .children(runs)
                    .child(
                        chip("overview-new-run".into(), cx)
                            .child("New Print Run…")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::NewPrintRun))),
                    ),
            )
    }
}
