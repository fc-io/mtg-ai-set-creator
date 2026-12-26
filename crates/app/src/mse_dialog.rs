//! The Magic Set Editor dialog over the window (`docs/mse.md`): File ▸
//! Import ▸ Magic Set Editor Set's choices (a new set or this one, what
//! to do with cards the set has already, the art), File ▸ Export ▸ Magic
//! Set Editor Set's (the stylesheet, the art), the work in progress and
//! the report: how many cards, what was skipped, renamed or overwritten,
//! and every warning. The workspace does the work (`workspace/mse_io.rs`)
//! and carries out what it emits ([`MseEvent`]).

use std::path::PathBuf;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::*;
use mse::{Conflict, ExportReport, ImportReport};

use crate::theme;

pub enum MseEvent {
    Dismiss,
    /// Import with the choices made (a new set asks where).
    Import,
    /// Export with the choices made (asks where).
    Export,
    /// Open the set an import made.
    OpenSet(PathBuf),
    /// Show the exported file in the Finder.
    Reveal(PathBuf),
}

/// The stylesheets offered, MSE's Magic pack's usual ones; the set's own
/// (from an import) is added when it isn't one of them.
pub const STYLESHEETS: [&str; 6] = ["m15", "m15-altered", "m15-mainframe-planeswalker", "new", "old", "future"];

/// Warnings' color, as the status bar's sync warning.
const WARNING: u32 = 0xdec184;

/// What the dialog shows.
#[derive(Clone)]
pub enum Stage {
    Import {
        file: PathBuf,
        /// The package's set title and card count.
        title: String,
        cards: usize,
        /// This set's name, and how many of the package's cards it has by name.
        current: String,
        conflicts: usize,
        into_new: bool,
        conflict: Conflict,
        art: bool,
    },
    Export {
        set: String,
        cards: usize,
        stylesheet: String,
        stylesheets: Vec<String>,
        art: bool,
    },
    Working(SharedString),
    Imported {
        report: Box<ImportReport>,
        root: PathBuf,
        file: String,
    },
    Exported(ExportReport),
    Failed(SharedString),
}

pub struct MseDialog {
    pub stage: Stage,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<MseEvent> for MseDialog {}

impl Focusable for MseDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MseDialog {
    pub fn new(stage: Stage, cx: &mut Context<Self>) -> Self {
        Self { stage, focus: cx.focus_handle(), scroll: ScrollHandle::new() }
    }

    pub fn set_stage(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.stage = stage;
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let event = match (event.keystroke.key.as_str(), &self.stage) {
            ("escape", _) => MseEvent::Dismiss,
            ("enter", Stage::Import { .. }) => MseEvent::Import,
            ("enter", Stage::Export { .. }) => MseEvent::Export,
            ("enter", Stage::Imported { report, root, .. }) if report.new_set => MseEvent::OpenSet(root.clone()),
            ("enter", Stage::Imported { .. } | Stage::Exported(_) | Stage::Failed(_)) => MseEvent::Dismiss,
            _ => return,
        };
        cx.stop_propagation();
        cx.emit(event);
    }

    fn update_import(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut bool, &mut Conflict, &mut bool)) {
        if let Stage::Import { into_new, conflict, art, .. } = &mut self.stage {
            change(into_new, conflict, art);
            cx.notify();
        }
    }

    fn button(&self, id: &'static str, label: &'static str, event: fn() -> MseEvent, cx: &mut Context<Self>) -> Button {
        Button::new(id).label(label).on_click(cx.listener(move |_, _, _, cx| cx.emit(event())))
    }

    /// A row of choices, the current one selected.
    fn choices<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        current: T,
        options: &[(T, &'static str)],
        set: fn(&mut MseDialog, T, &mut Context<MseDialog>),
        cx: &mut Context<Self>,
    ) -> Div {
        div().flex().flex_row().gap_1().children(options.iter().enumerate().map(|(ix, (value, label))| {
            let value = *value;
            let button = Button::new(SharedString::from(format!("{id}-{ix}")))
                .label(*label)
                .small()
                .on_click(cx.listener(move |this, _, _, cx| set(this, value, cx)));
            if value == current { button.primary() } else { button.outline() }
        }))
    }

    fn body(&self, cx: &mut Context<Self>) -> (Vec<AnyElement>, Vec<Button>) {
        let colors = theme::colors(cx);
        let text = |text: String| div().text_color(colors.text).child(text).into_any_element();
        let note = |text: String| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text).into_any_element()
        };
        let label = |text: &'static str| div().w(px(96.)).flex_none().text_color(colors.text_muted).child(text);
        let row = || div().flex().flex_row().items_center().gap_2();
        match self.stage.clone() {
            Stage::Import { file, title, cards, current, conflicts, into_new, conflict, art } => {
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let mut lines = vec![
                    text(format!(
                        "{name}: {} ({})",
                        if title.is_empty() { "untitled set" } else { &title },
                        plural(cards, "card")
                    )),
                    row()
                        .child(label("Import into"))
                        .child(self.choices(
                            "mse-into",
                            into_new,
                            &[(true, "A new set…"), (false, "This set")],
                            |this, value, cx| this.update_import(cx, |into_new, _, _| *into_new = value),
                            cx,
                        ))
                        .into_any_element(),
                ];
                if !into_new {
                    lines.push(note(format!(
                        "{} of its cards have the name of one in “{current}”.",
                        if conflicts == 0 { "None".to_string() } else { conflicts.to_string() }
                    )));
                    lines.push(
                        row()
                            .child(label("Same name"))
                            .child(self.choices(
                                "mse-conflict",
                                conflict,
                                &[
                                    (Conflict::Skip, "Skip"),
                                    (Conflict::Rename, "Rename"),
                                    (Conflict::Overwrite, "Overwrite"),
                                ],
                                |this, value, cx| this.update_import(cx, |_, conflict, _| *conflict = value),
                                cx,
                            ))
                            .into_any_element(),
                    );
                    lines.push(note(
                        match conflict {
                            Conflict::Skip => "Keep the set's card; leave the imported one out.",
                            Conflict::Rename => "Import it as “Name (imported)”.",
                            Conflict::Overwrite => "Replace the set's card file (its images become new art versions).",
                        }
                        .into(),
                    ));
                }
                lines.push(
                    row()
                        .child(label("Art"))
                        .child(
                            Switch::new("mse-import-art")
                                .checked(art)
                                .label("Copy card images into card art/")
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    let on = *on;
                                    this.update_import(cx, |_, _, art| *art = on);
                                })),
                        )
                        .into_any_element(),
                );
                let go = if into_new { "Import into a New Set…" } else { "Import" };
                (
                    lines,
                    vec![
                        self.button("mse-cancel", "Cancel", || MseEvent::Dismiss, cx).ghost(),
                        Button::new("mse-import")
                            .label(go)
                            .primary()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(MseEvent::Import))),
                    ],
                )
            }
            Stage::Export { set, cards, stylesheet, stylesheets, art } => {
                let this = cx.entity().downgrade();
                let current = stylesheet.clone();
                let picker = Button::new("mse-stylesheet")
                    .label(stylesheet.clone())
                    .outline()
                    .small()
                    .dropdown_caret(true)
                    .dropdown_menu(move |menu, _, _| {
                        stylesheets.iter().fold(menu, |menu, style| {
                            let (this, style) = (this.clone(), style.clone());
                            menu.item(crate::dropdown::choice(style.clone(), style == current).on_click(
                                move |_, _, cx| {
                                    this.update(cx, |this, cx| {
                                        if let Stage::Export { stylesheet, .. } = &mut this.stage {
                                            *stylesheet = style.clone();
                                            cx.notify();
                                        }
                                    })
                                    .ok();
                                },
                            ))
                        })
                    });
                (
                    vec![
                        text(format!("Export “{set}” ({}) as a Magic Set Editor set", plural(cards, "card"))),
                        row().child(label("Stylesheet")).child(picker).into_any_element(),
                        note("Double-faced, split, adventure, flip, saga, token, battle and planeswalker cards get MSE's own frames for them.".into()),
                        row()
                            .child(label("Art"))
                            .child(Switch::new("mse-export-art").checked(art).label("Include each card's art").on_click(
                                cx.listener(|this, on: &bool, _, cx| {
                                    if let Stage::Export { art, .. } = &mut this.stage {
                                        *art = *on;
                                        cx.notify();
                                    }
                                }),
                            ))
                            .into_any_element(),
                    ],
                    vec![
                        self.button("mse-cancel", "Cancel", || MseEvent::Dismiss, cx).ghost(),
                        self.button("mse-export", "Export…", || MseEvent::Export, cx).primary(),
                    ],
                )
            }
            Stage::Working(what) => (vec![text(what.to_string())], vec![]),
            Stage::Failed(message) => (
                vec![div().text_color(colors.error).child(message).into_any_element()],
                vec![self.button("mse-close", "Close", || MseEvent::Dismiss, cx)],
            ),
            Stage::Imported { report, root, file } => {
                let mut lines = vec![text(format!("{} from {file}", report.summary()))];
                let into = if report.new_set { "into the new set" } else { "into" };
                lines.push(note(format!("{into} “{}”", report.set_name)));
                lines.push(self.details(&report_lines(&report), cx));
                let mut buttons = vec![];
                if report.new_set {
                    buttons.push(self.button("mse-close", "Close", || MseEvent::Dismiss, cx).ghost());
                    buttons.push(
                        Button::new("mse-open")
                            .label("Open the Set")
                            .primary()
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(MseEvent::OpenSet(root.clone())))),
                    );
                } else {
                    buttons.push(self.button("mse-done", "Done", || MseEvent::Dismiss, cx).primary());
                }
                (lines, buttons)
            }
            Stage::Exported(report) => {
                let path = report.path.clone();
                let mut lines = vec![text(report.summary()), note(path.display().to_string())];
                let warnings: Vec<Line> = report.warnings.iter().map(|w| Line::Warning(w.to_string())).collect();
                if !warnings.is_empty() {
                    let mut all = vec![Line::Heading(format!("{} to know", plural(warnings.len(), "thing")))];
                    all.extend(warnings);
                    lines.push(self.details(&all, cx));
                }
                (
                    lines,
                    vec![
                        Button::new("mse-reveal")
                            .label("Show in Finder")
                            .ghost()
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(MseEvent::Reveal(path.clone())))),
                        self.button("mse-done", "Done", || MseEvent::Dismiss, cx).primary(),
                    ],
                )
            }
        }
    }

    /// The report's lists, scrolling, in selectable text.
    fn details(&self, lines: &[Line], cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        div()
            .id("mse-details")
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded(px(4.))
            .bg(colors.editor_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .children(lines.iter().map(|line| match line {
                Line::Heading(text) => {
                    div().pt_1().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(text.clone())
                }
                Line::Item(text) => div().text_color(colors.text_muted).child(text.clone()),
                Line::Warning(text) => div().text_color(rgb(WARNING)).child(text.clone()),
            }))
            .into_any_element()
    }
}

/// A line of a report's details.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Heading(String),
    Item(String),
    Warning(String),
}

/// What an import report lists: cards skipped, renamed and overwritten,
/// the warnings, the MSE fields kept.
pub fn report_lines(report: &ImportReport) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut list = |heading: String, items: Vec<String>, warning: bool| {
        if !items.is_empty() {
            lines.push(Line::Heading(heading));
            lines.extend(items.into_iter().map(|item| if warning { Line::Warning(item) } else { Line::Item(item) }));
        }
    };
    list(format!("Skipped: the set has them ({})", report.skipped.len()), report.skipped.clone(), false);
    list(
        format!("Renamed ({})", report.renamed.len()),
        report.renamed.iter().map(|(from, to)| format!("{from} → {to}")).collect(),
        false,
    );
    list(format!("Overwritten ({})", report.overwritten.len()), report.overwritten.clone(), false);
    list(format!("Keywords added to the set ({})", report.keywords.len()), report.keywords.clone(), false);
    list("Set symbol".into(), report.symbol_line().into_iter().collect(), false);
    list(
        format!("Warnings ({})", report.warnings.len()),
        report.warnings.iter().map(ToString::to_string).collect(),
        true,
    );
    if report.unnamed > 0 {
        list("Not imported".into(), vec![format!("{} without a name", plural(report.unnamed, "card"))], true);
    }
    list(
        "Kept in each card's [mse] table for export".into(),
        report.kept.iter().map(|(field, n)| format!("{field} ({})", plural(*n, "card"))).collect(),
        false,
    );
    if lines.is_empty() {
        lines.push(Line::Item("Nothing was left out.".into()));
    }
    lines
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

impl Render for MseDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let (lines, buttons) = self.body(cx);
        let title = match &self.stage {
            Stage::Export { .. } | Stage::Exported(_) => "Export to Magic Set Editor",
            Stage::Working(_) | Stage::Failed(_) => "Magic Set Editor",
            _ => "Import from Magic Set Editor",
        };
        div()
            .id("mse-dialog")
            .key_context("MseDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(560.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().flex_1().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        Button::new("mse-dialog-close")
                            .label("×")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(MseEvent::Dismiss))),
                    ),
            )
            .child(div().flex().flex_col().gap_2().px_4().py_3().children(lines))
            .child(div().flex().flex_row().justify_end().gap_2().px_4().pb_3().children(buttons))
    }
}

#[cfg(test)]
mod tests {
    use mse::ImportReport;

    use super::{Line, report_lines};

    #[test]
    fn lists_what_an_import_left_out() {
        let report = ImportReport {
            skipped: vec!["Rajang".into()],
            renamed: vec![("M".into(), "M (imported)".into())],
            warnings: vec![mse::Warning {
                card: Some("Will".into()),
                message: "rarity “masterpiece” is special here".into(),
            }],
            kept: [("notes".to_string(), 3)].into(),
            ..Default::default()
        };
        assert_eq!(
            report_lines(&report),
            [
                Line::Heading("Skipped: the set has them (1)".into()),
                Line::Item("Rajang".into()),
                Line::Heading("Renamed (1)".into()),
                Line::Item("M → M (imported)".into()),
                Line::Heading("Warnings (1)".into()),
                Line::Warning("Will: rarity “masterpiece” is special here".into()),
                Line::Heading("Kept in each card's [mse] table for export".into()),
                Line::Item("notes (3 cards)".into()),
            ]
        );
        assert_eq!(report_lines(&ImportReport::default()), [Line::Item("Nothing was left out.".into())]);
    }
}
