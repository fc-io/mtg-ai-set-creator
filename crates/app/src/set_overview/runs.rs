//! The overview's print runs: one line under the header listing the set's
//! runs (kind, boosters or copies, pages, a mark when out of date or not
//! generated), each opening its tab, with New Print Run… and Print….

use std::path::{Path, PathBuf};

use card::print_run::{self, Run};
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
    /// Out of date or not generated.
    pub stale: bool,
}

/// The set's runs, by file name.
pub(super) fn read_runs(root: &Path) -> Vec<RunSummary> {
    print_run::runs(root)
        .into_iter()
        .filter_map(|stem| {
            let path = print_run::path(root, &stem);
            let text = std::fs::read_to_string(&path).ok()?;
            let (run, _) = Run::parse(&text).ok()?;
            // Pages as the PDF prints them, double-faced cards' backs and all.
            let pages = print::plan_text(root, &stem, &text, None).map_or(0, |plan| plan.pages());
            let name = if run.recipe.name.is_empty() { stem.clone() } else { run.recipe.name.clone() };
            let what = format!("{} · {pages} page{}", print::describe(&run), if pages == 1 { "" } else { "s" });
            Some(RunSummary { path, name, what, stale: run.generated.is_none() || run.out_of_date() })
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
        let runs: Vec<AnyElement> = self
            .runs
            .iter()
            .enumerate()
            .map(|(ix, run)| {
                let path = run.path.clone();
                chip(("overview-run", ix).into(), cx)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(run.name.clone()))
                    .child(div().text_color(colors.text_muted).child(run.what.clone()))
                    .when(run.stale, |el| el.child(div().text_color(rgb(0xdec184)).child("⚠")))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::OpenRun(path.clone()))))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child("Print runs"))
            .when(runs.is_empty(), |el| {
                el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child("none yet"))
            })
            .children(runs)
            .child(
                chip("overview-new-run".into(), cx)
                    .child("New Print Run…")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::NewPrintRun))),
            )
            .child(
                chip("overview-print".into(), cx)
                    .child("Print…")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Print))),
            )
    }
}
