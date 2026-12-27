//! The History tab (Set ▸ History…): the whole set's history, newest
//! first, each commit with when, who (you or the agent) and the files it
//! changed. Clicking a text file opens it on its History view with that
//! version selected, diffed against the text now and ready to restore.
//! The workspace loads the commits ([`HistoryTimeline::set_commits`]),
//! more on "Show more" ([`TimelineEvent::More`]). The commits' messages
//! are selectable text ([`crate::selectable`]).

use crate::zoom::pt;
use std::path::PathBuf;

use card::history::Commit;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;

/// How many commits the tab lists at first, and how many more each "Show
/// more" adds.
pub const PAGE: usize = 100;
/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/history";

pub enum TimelineEvent {
    /// List more commits (the tab's limit went up).
    More,
    /// Open this file (relative to the set) at this commit.
    Open { file: String, id: String },
}

pub struct HistoryTimeline {
    path: PathBuf,
    commits: Vec<Commit>,
    more: bool,
    pub limit: usize,
    loaded: bool,
    /// Why the history couldn't be read.
    failed: Option<String>,
    text: crate::selectable::Pane,
}

impl EventEmitter<TimelineEvent> for HistoryTimeline {}

/// Whether the History view can show `file`: a text file.
pub fn is_text(file: &str) -> bool {
    [".toml", ".md", ".txt", ".markdown"].iter().any(|ext| file.ends_with(ext))
}

impl HistoryTimeline {
    pub fn new(root: &std::path::Path, cx: &mut App) -> Self {
        Self {
            path: root.join(TAB_FILE),
            commits: Vec::new(),
            more: false,
            limit: PAGE,
            loaded: false,
            failed: None,
            text: crate::selectable::Pane::new(cx),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn set_commits(&mut self, commits: Vec<Commit>, more: bool, cx: &mut Context<Self>) {
        self.commits = commits;
        self.more = more;
        self.loaded = true;
        self.failed = None;
        cx.notify();
    }

    /// The history can't be read: `why` shows instead of waiting.
    pub fn set_failed(&mut self, why: String, cx: &mut Context<Self>) {
        self.failed = Some(why);
        cx.notify();
    }
}

impl Render for HistoryTimeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let now = card::archive::now();
        let rows: Vec<AnyElement> = self
            .commits
            .iter()
            .map(|commit| {
                let entry = &commit.entry;
                let files = commit.files.iter().map(|(status, file)| {
                    let openable = is_text(file) && *status != 'D';
                    let (file, id) = (file.clone(), entry.id.clone());
                    let color = match status {
                        'A' => rgb(0xa1c181).into(),
                        'D' => rgb(0xd07277).into(),
                        _ => colors.text_muted,
                    };
                    div()
                        .id(SharedString::from(format!("{}-{file}", entry.id)))
                        .px_1p5()
                        .rounded(pt(4.))
                        .bg(colors.element_background)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(color)
                        .child(format!("{status} {file}"))
                        .when(openable, |el| {
                            el.cursor_pointer()
                                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(TimelineEvent::Open { file: file.clone(), id: id.clone() })
                                }))
                        })
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .items_baseline()
                            .child(
                                div().flex_1().min_w_0().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(
                                    crate::selectable::text(
                                        SharedString::from(format!("commit-{}", entry.id)),
                                        entry.message.clone(),
                                    ),
                                ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("by-{}", entry.id)))
                                    .flex_none()
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .text_color(colors.text_placeholder)
                                    // An agent change: who asked, the AI and what they asked.
                                    .when_some(entry.who.detail().map(SharedString::from), |el, tip| {
                                        el.tooltip(move |window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                                        })
                                    })
                                    .child(format!(
                                        "{} · {} · {}",
                                        crate::card_tab::ago(entry.time, now),
                                        entry.who.label(),
                                        &entry.id[..entry.id.len().min(7)]
                                    )),
                            ),
                    )
                    .child(div().flex().flex_row().flex_wrap().gap_1().children(files.take(40)))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .h(pt(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Set History"))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child("Click a file to see that version's diff and restore it"),
                    ),
            )
            .child(
                div()
                    .id("timeline")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(empty, |el| {
                        if let Some(git) = crate::git_notice::no_history(cx) {
                            return el.child(div().p_4().child(crate::git_notice::help("timeline-git", git, cx)));
                        }
                        let text = match &self.failed {
                            Some(why) => why.clone(),
                            None if self.loaded => "No history yet".into(),
                            None => "Loading…".into(),
                        };
                        el.child(
                            div().p_4().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_placeholder).child(text),
                        )
                    })
                    .child(self.text.region(div().id("timeline-commits").children(rows)))
                    .when(self.more, |el| {
                        el.child(
                            div()
                                .id("timeline-more")
                                .m_2()
                                .px_2()
                                .py_1()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_accent)
                                .cursor_pointer()
                                .hover(|el| el.bg(colors.ghost_element_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.limit += PAGE;
                                    cx.emit(TimelineEvent::More);
                                }))
                                .child(format!("Show {PAGE} more…")),
                        )
                    }),
            )
    }
}
