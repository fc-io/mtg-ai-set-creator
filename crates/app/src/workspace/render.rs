//! Draws the workspace: title bar, file tree, tab bar, the active tab,
//! the agent panel and the status bar, in One Dark as Zed draws them.

use std::path::Path;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::*;
use crate::card_tab::SaveState;
use crate::theme;

const LEFT_DOCK_WIDTH: Pixels = px(240.);
const RIGHT_DOCK_WIDTH: Pixels = px(360.);
const TITLE_BAR_HEIGHT: Pixels = px(34.);
const TAB_BAR_HEIGHT: Pixels = px(32.);
const STATUS_BAR_HEIGHT: Pixels = px(26.);

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A small glyph for a file tree row.
fn file_icon(path: &Path, is_dir: bool, open: bool) -> &'static str {
    if is_dir {
        return if open { "▾" } else { "▸" };
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("toml") if files::is_card_file(path) => "▤",
        Some("toml") => "⚙",
        Some("png" | "jpg" | "jpeg" | "webp" | "gif") => "◩",
        _ => "·",
    }
}

impl Workspace {
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let project = self.project.read(cx);
        let code = project.set.code.clone();
        let overview_open = matches!(self.tabs.get(self.active), Some(TabItem::Overview(_)));
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(TITLE_BAR_HEIGHT)
            .flex_none()
            // Room for the traffic lights.
            .pl(px(80.))
            .pr_3()
            .gap_2()
            .bg(colors.title_bar_background)
            .border_b_1()
            .border_color(colors.border)
            .text_size(theme::TEXT_UI_SIZE)
            .child(
                div()
                    .text_color(colors.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(project.display_name()),
            )
            .when(!code.is_empty(), |el| {
                el.child(
                    div()
                        .px_1p5()
                        .rounded(px(4.))
                        .bg(colors.element_background)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_muted)
                        .child(code),
                )
            })
            .child(
                div()
                    .id("titlebar-set")
                    .px_2()
                    .rounded(px(4.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if overview_open { colors.text } else { colors.text_muted })
                    .when(overview_open, |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.open_overview(window, cx)))
                    .child("▦ Set"),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(project.root.to_string_lossy().into_owned()),
            )
            .child(title_button("export-cockatrice", "Export to Cockatrice", cx).on_click(
                cx.listener(|this, _, window, cx| {
                    this.export_cockatrice(&ExportCockatrice, window, cx)
                }),
            ))
            .child(title_button("export-images", "Export card images", cx).on_click(
                cx.listener(|this, _, window, cx| {
                    this.export_card_images(&ExportCardImages, window, cx)
                }),
            ))
    }

    fn render_file_tree(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let set_file = self.root(cx).join(files::SET_FILE);
        // The overview shows as `set.toml` in the tree.
        let active_path = self.tabs.get(self.active).map(|tab| match tab {
            TabItem::Overview(_) => set_file.clone(),
            tab => tab.path(cx).to_path_buf(),
        });
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                let open = self.expanded.contains(&entry.path);
                let selected = active_path.as_deref() == Some(entry.path.as_path());
                let path = entry.path.clone();
                let is_dir = entry.is_dir;
                let is_set_file = path == set_file;
                div()
                    .id(("tree-row", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .h(px(24.))
                    .pl(px(10. + entry.depth as f32 * 14.))
                    .pr_2()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(if selected { colors.text } else { colors.text_muted })
                    .when(selected, |el| {
                        el.bg(colors.ghost_element_selected)
                            .border_l_2()
                            .border_color(colors.border_focused)
                    })
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if is_dir {
                            this.toggle_expanded(path.clone(), cx);
                        } else if is_set_file {
                            this.open_overview(window, cx);
                        } else {
                            this.open_path(path.clone(), window, cx);
                        }
                    }))
                    .child(
                        div()
                            .w(px(12.))
                            .flex_none()
                            .text_color(colors.icon_muted)
                            .child(file_icon(&entry.path, is_dir, open)),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(file_name(&entry.path)),
                    )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .w(LEFT_DOCK_WIDTH)
            .flex_none()
            .h_full()
            .bg(colors.panel_background)
            .border_r_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child("PROJECT"),
            )
            .child(
                div()
                    .id("file-tree")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py_1()
                    .children(rows),
            )
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(ix, tab)| {
                let active = ix == self.active;
                let (title, dirty, error) = match tab {
                    TabItem::Card(tab) => {
                        let tab = tab.read(cx);
                        (
                            tab.title(),
                            *tab.save_state() == SaveState::Pending,
                            tab.parse_error().is_some()
                                || matches!(tab.save_state(), SaveState::Failed(_)),
                        )
                    }
                    TabItem::Image(path) => (file_name(path).into(), false, false),
                    TabItem::Overview(_) => ("Set Overview".into(), false, false),
                };
                div()
                    .id(("tab", ix))
                    .group("tab")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .h_full()
                    .pl_3()
                    .pr_1()
                    .flex_none()
                    .border_r_1()
                    .border_color(colors.border)
                    .text_size(theme::TEXT_UI_SIZE)
                    .when(active, |el| {
                        el.bg(colors.tab_active_background)
                            .text_color(colors.text)
                    })
                    .when(!active, |el| {
                        el.bg(colors.tab_inactive_background)
                            .text_color(colors.text_muted)
                            .border_b_1()
                            .hover(|el| el.bg(colors.ghost_element_hover))
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
                    .child(
                        div()
                            .when(error, |el| el.text_color(colors.error))
                            .child(title),
                    )
                    .child(
                        div()
                            .id(("tab-close", ix))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.text))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_tab(ix, window, cx);
                            }))
                            .child(if dirty { "●" } else { "×" }),
                    )
            })
            .collect();
        div()
            .id("tab-bar")
            .flex()
            .flex_row()
            .h(TAB_BAR_HEIGHT)
            .flex_none()
            .bg(colors.tab_bar_background)
            .overflow_x_scroll()
            .children(tabs)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .border_b_1()
                    .border_color(colors.border),
            )
    }

    fn render_center(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let content = match self.tabs.get(self.active) {
            Some(TabItem::Card(tab)) => tab.clone().into_any_element(),
            Some(TabItem::Overview(overview)) => overview.clone().into_any_element(),
            Some(TabItem::Image(path)) => div()
                .size_full()
                .p_6()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.editor_background)
                .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .bg(colors.editor_background)
                .text_color(colors.text_placeholder)
                .text_size(theme::TEXT_UI_SIZE)
                .child("Open a card from the project tree")
                .child("⌘N new card · ⌘⇧O set overview · ⌘O open set folder · ⌘B / ⌘R toggle docks · ⌘E preview/TOML")
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .when(!self.tabs.is_empty(), |el| el.child(self.render_tab_bar(cx)))
            .child(div().flex_1().min_h_0().child(content))
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str, on: bool| {
            div()
                .id(id)
                .px_1p5()
                .rounded(px(4.))
                .text_color(if on { colors.text } else { colors.text_placeholder })
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let project = self.project.read(cx);
        let cards = files::card_files(&project.root).len();
        let (message, error) = match self.active_card_tab().map(|tab| tab.read(cx)) {
            Some(tab) if tab.parse_error().is_some() => (
                format!("{}: {}", file_name(tab.path()), tab.parse_error().unwrap_or_default()),
                true,
            ),
            Some(tab) => match tab.save_state() {
                SaveState::Failed(err) => (format!("Couldn't save: {err}"), true),
                SaveState::Pending => ("Saving…".into(), false),
                SaveState::Saved => (format!("{} saved", file_name(tab.path())), false),
            },
            None => (String::new(), false),
        };
        let message = match (&project.set_error, &self.notice) {
            (Some(err), _) => (format!("set.toml: {err}"), true),
            (None, Some(notice)) => (notice.to_string(), false),
            _ => (message, error),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(STATUS_BAR_HEIGHT)
            .flex_none()
            .px_2()
            .bg(colors.status_bar_background)
            .border_t_1()
            .border_color(colors.border)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .child(
                button("toggle-left", "☰ Project", self.left_open).on_click(cx.listener(
                    |this, _, window, cx| this.toggle_left_dock(&ToggleLeftDock, window, cx),
                )),
            )
            .child(format!("{cards} cards"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(message.1, |el| el.text_color(colors.error))
                    .child(message.0),
            )
            .child(
                button("toggle-right", "✦ Agent", self.right_open).on_click(cx.listener(
                    |this, _, window, cx| this.toggle_right_dock(&ToggleRightDock, window, cx),
                )),
            )
    }

    fn toggle_left_dock(&mut self, _: &ToggleLeftDock, _: &mut Window, cx: &mut Context<Self>) {
        self.left_open = !self.left_open;
        cx.notify();
    }

    fn toggle_right_dock(&mut self, _: &ToggleRightDock, _: &mut Window, cx: &mut Context<Self>) {
        self.right_open = !self.right_open;
        cx.notify();
    }

    fn toggle_card_view(&mut self, _: &ToggleCardView, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_card_tab().cloned() {
            tab.update(cx, |tab, cx| tab.toggle_view(window, cx));
            if tab.read(cx).view() == crate::card_tab::CardView::Preview {
                self.focus_handle.focus(window, cx);
            }
        }
    }

    fn close_active_tab(&mut self, _: &CloseActiveTab, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(self.active, window, cx);
    }

    fn next_tab(&mut self, _: &ActivateNextTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs.is_empty() {
            self.activate((self.active + 1) % self.tabs.len(), window, cx);
        }
    }

    fn previous_tab(&mut self, _: &ActivatePreviousTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs.is_empty() {
            let len = self.tabs.len();
            self.activate((self.active + len - 1) % len, window, cx);
        }
    }

    fn focus_agent(&mut self, _: &FocusAgent, window: &mut Window, cx: &mut Context<Self>) {
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.focus(window, cx));
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_left_dock))
            .on_action(cx.listener(Self::toggle_right_dock))
            .on_action(cx.listener(Self::toggle_card_view))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::previous_tab))
            .on_action(cx.listener(Self::focus_agent))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.open_folder(window, cx)))
            .on_action(cx.listener(|this, _: &NewCard, window, cx| this.new_card(window, cx)))
            .on_action(cx.listener(Self::export_cockatrice))
            .on_action(cx.listener(Self::export_card_images))
            .on_action(cx.listener(|this, _: &OpenSetOverview, window, cx| {
                this.open_overview(window, cx)
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .text_size(theme::UI_FONT_SIZE)
            .child(self.render_title_bar(cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .when(self.left_open, |el| el.child(self.render_file_tree(cx)))
                    .child(self.render_center(cx))
                    .when(self.right_open, |el| {
                        el.child(
                            div()
                                .w(RIGHT_DOCK_WIDTH)
                                .flex_none()
                                .h_full()
                                .border_l_1()
                                .border_color(colors.border)
                                .child(self.agent.clone()),
                        )
                    }),
            )
            .child(self.render_status_bar(cx))
    }
}

/// A small text button in the title bar.
fn title_button(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .px_1p5()
        .rounded(px(4.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_muted)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .child(label)
}
