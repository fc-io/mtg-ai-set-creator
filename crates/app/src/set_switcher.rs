//! The set switcher, after Zed's recent projects picker: a fuzzy filter
//! over the sets opened lately ([`crate::recent`]), then "Open Folder…",
//! "New Set…", "Open Sample Set", "Open from GitHub…" and "Share on GitHub…". ↑/↓ choose, Enter opens (⌘Enter in a new window),
//! Escape closes. The workspace shows it over the window and carries out
//! what it emits ([`SwitcherEvent`]).

use std::path::PathBuf;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::palette::fuzzy::fuzzy_match;
use crate::recent::{self, RecentSet, RecentSets};
use crate::{keys, theme};

pub enum SwitcherEvent {
    Open { path: PathBuf, new_window: bool },
    OpenFolder,
    NewSet,
    AddMagicSet,
    OpenSample,
    OpenFromGitHub,
    ShareOnGitHub,
    Dismiss,
}

/// A row of the list.
#[derive(Clone)]
enum Row {
    Set(usize),
    OpenFolder,
    NewSet,
    AddMagicSet,
    OpenSample,
    OpenFromGitHub,
    ShareOnGitHub,
}

struct Item {
    set: RecentSet,
    cards: Option<usize>,
    exists: bool,
}

pub struct SetSwitcher {
    query: Entity<InputState>,
    items: Vec<Item>,
    /// The set open now, marked in the list; empty in a window with none
    /// (which has no set to share).
    current: PathBuf,
    rows: Vec<Row>,
    selected: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<SwitcherEvent> for SetSwitcher {}

impl SetSwitcher {
    pub fn new(current: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_recent(current, RecentSets::load(), window, cx)
    }

    /// [`Self::new`] over `recent` rather than the list on disk.
    fn with_recent(current: PathBuf, recent: RecentSets, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Switch to a set…"));
        let subscription = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => {
                this.selected = 0;
                this.filter(cx);
            }
            InputEvent::PressEnter { secondary, .. } => this.confirm(*secondary, cx),
            _ => {}
        });
        query.update(cx, |query, cx| query.focus(window, cx));
        let mut switcher = Self {
            query,
            items: Vec::new(),
            current,
            rows: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        switcher.reload(recent, cx);
        // The set open now is first; start on the one before it, as Zed does.
        if switcher.items.first().is_some_and(|item| item.set.path == switcher.current) && switcher.items.len() > 1 {
            switcher.selected = 1;
        }
        switcher
    }

    fn reload(&mut self, recent: RecentSets, cx: &mut Context<Self>) {
        self.items = recent
            .sets
            .into_iter()
            .map(|set| {
                let exists = set.exists();
                let cards = exists.then(|| card::project::card_files(&set.path).len());
                Item { set, cards, exists }
            })
            .collect();
        self.filter(cx);
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        let mut sets: Vec<(i32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(ix, item)| {
                let haystack = format!("{} {} {}", item.set.name, item.set.code, item.set.path.display());
                fuzzy_match(&query, &haystack).map(|found| (found.score, ix))
            })
            .collect();
        if !query.trim().is_empty() {
            sets.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        self.rows = sets.into_iter().map(|(_, ix)| Row::Set(ix)).collect();
        for (row, label) in [
            (Row::OpenFolder, "open folder"),
            (Row::NewSet, "new set"),
            (Row::AddMagicSet, "add magic set"),
            (Row::OpenSample, "open sample set"),
            (Row::OpenFromGitHub, "open from github"),
            (Row::ShareOnGitHub, "share on github"),
        ] {
            let no_set = matches!(row, Row::ShareOnGitHub) && self.current.as_os_str().is_empty();
            if !no_set && fuzzy_match(&query, label).is_some() {
                self.rows.push(row);
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        cx.notify();
    }

    fn select(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let len = self.rows.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn confirm(&mut self, new_window: bool, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(self.selected).cloned() else { return };
        self.activate(row, new_window, cx);
    }

    fn activate(&mut self, row: Row, new_window: bool, cx: &mut Context<Self>) {
        match row {
            Row::Set(ix) => {
                let item = &self.items[ix];
                if item.exists {
                    cx.emit(SwitcherEvent::Open { path: item.set.path.clone(), new_window });
                }
            }
            Row::OpenFolder => cx.emit(SwitcherEvent::OpenFolder),
            Row::NewSet => cx.emit(SwitcherEvent::NewSet),
            Row::AddMagicSet => cx.emit(SwitcherEvent::AddMagicSet),
            Row::OpenSample => cx.emit(SwitcherEvent::OpenSample),
            Row::OpenFromGitHub => cx.emit(SwitcherEvent::OpenFromGitHub),
            Row::ShareOnGitHub => cx.emit(SwitcherEvent::ShareOnGitHub),
        }
    }

    /// Takes a set off the recent list (the others aren't read again).
    fn remove(&mut self, ix: usize, cx: &mut Context<Self>) {
        let item = self.items.remove(ix);
        let mut recent = RecentSets::load();
        recent.remove(&item.set.path);
        recent.save();
        self.filter(cx);
        crate::menus::refresh(cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "up" => self.select(-1, cx),
            "down" => self.select(1, cx),
            "n" | "j" if keys.modifiers.control => self.select(1, cx),
            "p" | "k" if keys.modifiers.control => self.select(-1, cx),
            "escape" => cx.emit(SwitcherEvent::Dismiss),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_set(&self, row_ix: usize, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let item = &self.items[ix];
        let selected = row_ix == self.selected;
        let name = if item.set.name.is_empty() {
            item.set.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
        } else {
            item.set.name.clone()
        };
        let current = item.set.path == self.current;
        let detail = match (item.exists, item.cards) {
            (false, _) => "folder missing".to_string(),
            (true, Some(1)) => "1 card".to_string(),
            (true, Some(n)) => format!("{n} cards"),
            (true, None) => String::new(),
        };
        let path = crate::set_dialog::tilde(&item.set.path);
        let text = if item.exists { colors.text } else { colors.text_placeholder };
        let row = Row::Set(ix);
        div()
            .id(("switcher-set", ix))
            .group("switcher-row")
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .rounded(px(4.))
            .when(selected, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .when(item.exists, |el| el.cursor_pointer())
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.activate(row.clone(), event.modifiers().secondary(), cx)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_color(text)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(!item.exists, |el| el.line_through())
                                    .child(name),
                            )
                            .when(!item.set.code.is_empty(), |el| {
                                el.child(
                                    div()
                                        .px_1p5()
                                        .rounded(px(4.))
                                        .bg(colors.element_background)
                                        .text_size(theme::TEXT_UI_SM_SIZE)
                                        .text_color(colors.text_muted)
                                        .child(item.set.code.clone()),
                                )
                            })
                            .when(current, |el| {
                                el.child(
                                    div()
                                        .text_size(theme::TEXT_UI_SM_SIZE)
                                        .text_color(colors.text_accent)
                                        .child("open"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(path),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .flex_none()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().text_color(if item.exists { colors.text_muted } else { colors.error }).child(detail))
                    .child(div().text_color(colors.text_placeholder).child(recent::ago(item.set.last_opened))),
            )
            .child(
                div()
                    .id(("switcher-remove", ix))
                    .size(px(18.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    // Missing sets always show it; others on hover.
                    .when(item.exists, |el| el.invisible().group_hover("switcher-row", |el| el.visible()))
                    .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.text))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove(ix, cx);
                    }))
                    .child("×"),
            )
            .into_any_element()
    }

    fn render_command(&self, row_ix: usize, label: &'static str, keys: String, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let row = self.rows[row_ix].clone();
        div()
            .id(("switcher-command", row_ix))
            .flex()
            .flex_row()
            .items_center()
            .px_3()
            .py_1()
            .rounded(px(4.))
            .when(row_ix == self.selected, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.activate(row.clone(), false, cx)))
            .child(div().flex_1().text_color(colors.text).child(label))
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(keys))
            .into_any_element()
    }
}

#[cfg(test)]
impl SetSwitcher {
    /// The rows shown, as text: a set's name, or a command's label.
    fn shown(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| match row {
                Row::Set(ix) => self.items[*ix].set.name.clone(),
                Row::OpenFolder => "Open Folder…".into(),
                Row::NewSet => "New Set…".into(),
                Row::AddMagicSet => "Add Magic Set…".into(),
                Row::OpenSample => "Open Sample Set".into(),
                Row::OpenFromGitHub => "Open from GitHub…".into(),
                Row::ShareOnGitHub => "Share This Set on GitHub…".into(),
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "set_switcher_tests.rs"]
mod tests;

impl Focusable for SetSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.read(cx).focus_handle(cx)
    }
}

impl Render for SetSwitcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let rows: Vec<AnyElement> = (0..self.rows.len())
            .map(|row_ix| match self.rows[row_ix] {
                Row::Set(ix) => self.render_set(row_ix, ix, cx),
                Row::OpenFolder => self.render_command(row_ix, "Open Folder…", keys::label("secondary-o"), cx),
                Row::NewSet => self.render_command(row_ix, "New Set…", keys::label("secondary-shift-n"), cx),
                Row::AddMagicSet => self.render_command(row_ix, "Add Magic Set…", String::new(), cx),
                Row::OpenSample => self.render_command(row_ix, "Open Sample Set", String::new(), cx),
                Row::OpenFromGitHub => self.render_command(row_ix, "Open from GitHub…", String::new(), cx),
                Row::ShareOnGitHub => self.render_command(row_ix, "Share This Set on GitHub…", String::new(), cx),
            })
            .collect();
        let sets = self.rows.iter().filter(|row| matches!(row, Row::Set(_))).count();
        div()
            .id("set-switcher")
            .key_context("SetSwitcher")
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(560.))
            .max_h(px(480.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(div().p_2().border_b_1().border_color(colors.border_variant).child(Input::new(&self.query)))
            .child(
                div()
                    .id("set-switcher-rows")
                    .flex()
                    .flex_col()
                    .p_1()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .when(sets == 0 && self.items.is_empty(), |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_1()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("No recent sets yet: they show here once opened."),
                        )
                    })
                    .children(rows),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(format!(
                        "{} open · {} open in new window · esc close",
                        keys::label("enter"),
                        keys::label("secondary-enter")
                    )),
            )
    }
}
