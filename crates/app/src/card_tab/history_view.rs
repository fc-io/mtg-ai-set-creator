//! The tab's History view (any text file: a card, `set.toml`, the pick
//! order, template TOML, Markdown): the file's versions in the set's
//! history, newest first, paged ("Show more"), and the selected version's
//! line diff against the text now, with "Restore this version". The
//! workspace lists the versions ([`CardTab::set_history`]) and loads a
//! version's text when it is selected ([`CardCommand::LoadVersion`]).
//! The tab's label counts the versions ("History 12", [`summary`]): the
//! workspace counts them after each commit, with whether the file has
//! changed since the last one; a write by the tab marks it at once.
//! The diff is selectable text ([`crate::selectable`]): copied without
//! the gutter, or as a diff.

use crate::zoom::pt;
use std::collections::HashMap;

use card::diff;
use card::history::Entry;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::sidebar::CardCommand;
use super::{CardTab, CardView};
use crate::theme;

/// How many versions a tab lists at first, and how many more each "Show
/// more" adds.
pub const PAGE: usize = 50;
/// Unchanged lines kept around each change in the diff.
const CONTEXT: usize = 3;

/// The History view's state in a tab.
pub struct HistoryState {
    /// The file's versions, newest first.
    pub entries: Vec<Entry>,
    /// Whether there are older versions than those listed.
    pub more: bool,
    /// How many versions the workspace lists for this tab.
    pub limit: usize,
    /// The version the diff shows.
    pub selected: Option<String>,
    /// Versions' texts as loaded (`None`: not in that version).
    pub texts: HashMap<String, Option<String>>,
    /// Versions that couldn't be loaded, and why (an old version of a set
    /// opened from GitHub, offline); picking one again tries again.
    pub errors: HashMap<String, String>,
    /// How many versions the file has in all; `None` until counted.
    pub count: Option<usize>,
    /// The file changed since its last version (not yet recorded).
    pub uncommitted: bool,
    /// When the tab opened (Unix seconds), for "since you opened it".
    pub opened_at: i64,
}

impl Default for HistoryState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            more: false,
            limit: PAGE,
            selected: None,
            texts: HashMap::new(),
            errors: HashMap::new(),
            count: None,
            uncommitted: false,
            opened_at: card::archive::now(),
        }
    }
}

/// What the History tab says of the file's versions: its label ("History
/// 12", "History 12 •" while the file has changes not yet a version) and
/// its tooltip.
pub fn summary(state: &HistoryState) -> (SharedString, SharedString) {
    let Some(count) = state.count else {
        return ("History".into(), "The file's versions".into());
    };
    let since = state.entries.iter().filter(|entry| entry.time >= state.opened_at).count();
    let more = if state.more && since == state.entries.len() { "+" } else { "" };
    let mut tip = format!("{count} version{}", if count == 1 { "" } else { "s" });
    if since > 0 {
        tip.push_str(&format!(" · {since}{more} since you opened it"));
    }
    let dot = if state.uncommitted {
        tip.push_str("\n• Changed since the last version: recorded a few seconds after you stop");
        " •"
    } else {
        ""
    };
    (format!("History {count}{dot}").into(), tip.into())
}

/// "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn ago(time: i64, now: i64) -> String {
    let seconds = (now - time).max(0);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

pub(super) fn short(id: &str) -> &str {
    &id[..id.len().min(7)]
}

impl CardTab {
    /// The tab's versions: the newest `limit`, whether there are more, how
    /// many in all and whether the file changed since the last one.
    pub fn set_history(
        &mut self,
        entries: Vec<Entry>,
        more: bool,
        count: usize,
        uncommitted: bool,
        cx: &mut Context<Self>,
    ) {
        if self.history.count != Some(count) || self.history.uncommitted != uncommitted {
            self.history.count = Some(count);
            self.history.uncommitted = uncommitted;
            cx.notify();
        }
        if entries != self.history.entries || more != self.history.more {
            self.history.entries = entries;
            self.history.more = more;
            // A new commit may hold the text now: the diffs follow.
            if self.view == CardView::History && self.history.selected.is_none() {
                self.select_default_version(cx);
            }
            cx.notify();
        }
    }

    /// How many versions to list.
    pub fn history_limit(&self) -> usize {
        self.history.limit
    }

    /// The versions listed, as the workspace last gave them.
    #[cfg(test)]
    pub fn history_state(&self) -> &HistoryState {
        &self.history
    }

    /// "Show more…": lists [`PAGE`] more versions.
    #[cfg(test)]
    pub fn show_more_history(&mut self, cx: &mut Context<Self>) {
        self.history.limit += PAGE;
        cx.emit(CardCommand::MoreHistory);
    }

    /// Takes in the text of version `id`, as the workspace loaded it.
    pub fn set_version_text(&mut self, id: String, text: Option<String>, cx: &mut Context<Self>) {
        self.history.errors.remove(&id);
        self.history.texts.insert(id, text);
        cx.notify();
    }

    /// Version `id` couldn't be loaded: `error` shows in its place.
    pub fn set_version_error(&mut self, id: String, error: String, cx: &mut Context<Self>) {
        self.history.errors.insert(id, error);
        cx.notify();
    }

    /// The version the History view shows.
    pub fn selected_version(&self) -> Option<&str> {
        self.history.selected.as_deref()
    }

    /// Shows version `id` in the History view.
    pub fn show_version(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.history.selected = Some(id.clone());
        if !self.history.texts.contains_key(&id) {
            self.history.errors.remove(&id);
            cx.emit(CardCommand::LoadVersion(id));
        }
        self.set_view(CardView::History, window, cx);
    }

    /// Selects the version before the latest (the latest is usually the
    /// text now), or the latest if there is one only.
    pub(super) fn select_default_version(&mut self, cx: &mut Context<Self>) {
        let entry = self.history.entries.get(1).or(self.history.entries.first());
        if let Some(id) = entry.map(|entry| entry.id.clone()) {
            self.history.selected = Some(id.clone());
            if !self.history.texts.contains_key(&id) {
                cx.emit(CardCommand::LoadVersion(id));
            }
        }
    }

    pub(super) fn render_history_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        if self.history.entries.is_empty()
            && let Some(git) = crate::git_notice::no_history(cx)
        {
            return div()
                .size_full()
                .p_4()
                .bg(colors.editor_background)
                .child(crate::git_notice::help("history-git", git, cx))
                .into_any_element();
        }
        let now = card::archive::now();
        let selected = self.history.selected.clone();
        let rows: Vec<AnyElement> = self
            .history
            .entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                let is_selected = selected.as_deref() == Some(entry.id.as_str());
                let id = entry.id.clone();
                let detail = format!(
                    "{}{} · {} · {}",
                    ago(entry.time, now),
                    if ix == 0 { " · latest" } else { "" },
                    entry.who.label(),
                    short(&entry.id)
                );
                // An agent change: who asked, the AI and what they asked.
                let tip = entry.who.detail().map(SharedString::from);
                div()
                    .id(SharedString::from(format!("version-{}", entry.id)))
                    .when_some(tip, |el, tip| {
                        el.tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                        })
                    })
                    .flex()
                    .flex_col()
                    .px_2()
                    .py_1()
                    .rounded(pt(4.))
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(colors.ghost_element_selected))
                    .when(!is_selected, |el| el.hover(|el| el.bg(colors.ghost_element_hover)))
                    .on_click(cx.listener(move |this, _, window, cx| this.show_version(id.clone(), window, cx)))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SIZE)
                            .text_color(if is_selected { colors.text } else { colors.text_muted })
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(entry.message.clone()),
                    )
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(detail))
                    .into_any_element()
            })
            .collect();
        let list = div()
            .id("history-list")
            .w(pt(300.))
            // Zoomed in, the diff keeps most of the tab.
            .max_w(relative(0.4))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(1.))
            .p_1()
            .overflow_y_scroll()
            .bg(colors.panel_background)
            .border_r_1()
            .border_color(colors.border)
            .when(rows.is_empty(), |el| {
                el.child(
                    div()
                        .p_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No versions yet: the history records this file a few seconds after it changes."),
                )
            })
            .children(rows)
            .when(self.history.more, |el| {
                el.child(
                    div()
                        .id("history-more")
                        .m_1()
                        .px_2()
                        .py_1()
                        .rounded(pt(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_accent)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history.limit += PAGE;
                            cx.emit(CardCommand::MoreHistory);
                        }))
                        .child(format!("Show {PAGE} more…")),
                )
            });
        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(colors.editor_background)
            .child(list)
            .child(self.render_version_diff(window, cx))
            .into_any_element()
    }

    fn render_version_diff(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let muted = |text: String| {
            div()
                .p_4()
                .text_size(theme::TEXT_UI_SIZE)
                .text_color(colors.text_placeholder)
                .child(text)
                .into_any_element()
        };
        let Some(id) = self.history.selected.clone() else {
            return muted("Pick a version on the left to compare it with the text now.".into());
        };
        let Some(old) = self.history.texts.get(&id) else {
            if let Some(error) = self.history.errors.get(&id) {
                return div()
                    .p_4()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.error)
                    .child(format!("{error} Pick it again to try again."))
                    .into_any_element();
            }
            return muted("Loading…".into());
        };
        let Some(old) = old else {
            return muted("The file wasn't there in this version.".into());
        };
        let current = self.shown_text(cx);
        let lines = diff::hunks(old, &current, CONTEXT);
        let (added, removed) = diff::counts(&lines);
        let entry = self.history.entries.iter().find(|entry| entry.id == id);
        let title = entry.map(|entry| entry.message.clone()).unwrap_or_else(|| short(&id).to_string());
        let summary = if lines.is_empty() {
            "Same as the text now".to_string()
        } else {
            format!("Restoring removes {added} line{} and adds back {removed}", if added == 1 { "" } else { "s" })
        };
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(title))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!("{} → now · {summary}", short(&id))),
                    ),
            )
            .when(!lines.is_empty(), |el| {
                let id = id.clone();
                el.child(
                    div()
                        .id("restore-version")
                        .flex_none()
                        .px_2()
                        .py(pt(2.))
                        .rounded(pt(4.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.element_background)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::RestoreVersion(id.clone()))))
                        .child("Restore this version"),
                )
            });
        let body = self.history_text.lines("history-line", lines, true, window, cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("history-diff")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py_2()
                    .text_size(theme::BUFFER_FONT_SIZE)
                    .child(body),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, HistoryState, ago, summary};

    fn entry(time: i64) -> Entry {
        Entry {
            id: time.to_string(),
            time,
            author: card::history::Author::You,
            who: card::news::Who::You,
            message: String::new(),
        }
    }

    #[test]
    fn counts_versions_on_the_tab() {
        let mut state = HistoryState { opened_at: 1000, ..Default::default() };
        assert_eq!(summary(&state).0, "History");
        state.count = Some(12);
        state.entries = vec![entry(1200), entry(1100), entry(900), entry(800)];
        let (label, tip) = summary(&state);
        assert_eq!(label, "History 12");
        assert_eq!(tip, "12 versions · 2 since you opened it");
        state.uncommitted = true;
        let (label, tip) = summary(&state);
        assert_eq!(label, "History 12 •");
        assert!(tip.contains("Changed since the last version"), "{tip}");
        let one = HistoryState { count: Some(1), entries: vec![entry(10)], opened_at: 20, ..Default::default() };
        assert_eq!(summary(&one).1, "1 version");
        // Every listed version is newer than the tab, and there are more.
        let busy =
            HistoryState { count: Some(80), entries: vec![entry(30)], more: true, opened_at: 20, ..Default::default() };
        assert_eq!(summary(&busy).1, "80 versions · 1+ since you opened it");
    }

    const DELVER: &str = "name = \"Delver of Secrets\"\nlayout = \"transform\"\ntype_line = \"Creature\"\n\
                          [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature\"\n";
    const OLD: &str = "name = \"Delver of Secrets\"\nlayout = \"transform\"\ntype_line = \"Creature — Human\"\n\n\
                       [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature\"\n";

    #[gpui_kit::test]
    fn the_diff_selects_and_copies_without_the_gutter(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        use gpui_kit::{AppContext as _, VisualTestContext, point, px};
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::selectable::bind_keys(cx);
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir(dir.path().join("card")).unwrap();
        let path = dir.path().join("card/delver_of_secrets.toml");
        std::fs::write(&path, DELVER).unwrap();
        let root = dir.path().to_path_buf();
        let mut tab = None;
        let window = cx.add_window(|window, cx| {
            let project = cx.new(|_| crate::project::Project::open(root));
            let view = cx.new(|cx| super::CardTab::open(path, project, window, cx));
            tab = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        let tab = tab.unwrap();
        tab.update_in(cx, |tab, window, cx| {
            tab.set_history(vec![entry(20), entry(10)], false, 2, false, cx);
            tab.set_version_text("10".into(), Some(OLD.into()), cx);
            tab.show_version("10".into(), window, cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        let lines = card::diff::hunks(OLD, DELVER, super::CONTEXT);
        let row =
            |ix: usize, cx: &mut VisualTestContext| cx.update(|window, _| window.find(("history-line", ix))).bounds();
        let copied = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.press("secondary-c", cx));
            cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
        };

        // From the gutter of the second line to the end of the one after
        // the blank line: the blank line is copied too.
        let end = lines.iter().position(|line| line.text.is_empty()).unwrap() + 1;
        assert!(!lines[end].text.is_empty(), "{lines:?}");
        let (from, to) = (row(1, cx), row(end, cx));
        let from = point(from.left() + px(2.), from.center().y);
        let to = point(to.right() - px(2.), to.center().y);
        cx.update(|window, cx| window.drag(from, to, cx));
        cx.update(|window, cx| window.render_frame(cx));
        let text = copied(cx);
        assert_eq!(text, crate::selectable::plain_text(&lines[1..=end]));
        assert!(text.contains("\n\n"), "{text:?}");
        // Copy as Diff: the same lines, whole, with their signs.
        let diff = tab.update_in(cx, |tab, window, cx| tab.history_text.copied(Some(&lines), true, window, cx));
        assert_eq!(diff.as_deref(), Some(crate::selectable::diff_text(&lines[1..=end]).as_str()));
        assert!(diff.unwrap().lines().any(|line| line.starts_with('-')));
        assert!(!text.contains('−') && !text.starts_with(' '), "{text:?}");

        // ⌘A selects the whole diff, blank lines and all.
        cx.update(|window, cx| window.press("secondary-a", cx));
        cx.update(|window, cx| window.render_frame(cx));
        assert_eq!(copied(cx), crate::selectable::plain_text(&lines));
        assert!(lines.iter().any(|line| line.text.is_empty()), "the diff has a blank line: {lines:?}");
    }

    #[test]
    fn says_how_long_ago() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 3 * 86400), "3 d ago");
    }
}
