//! Draws the workspace: title bar, file tree, tab bar, the active tab,
//! the agent panel and the status bar, in One Dark as Zed draws them.

use std::path::Path;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::*;
use crate::card_tab::SaveState;
use crate::theme;

const RIGHT_DOCK_WIDTH: Pixels = px(360.);
const TITLE_BAR_HEIGHT: Pixels = px(34.);
const TAB_BAR_HEIGHT: Pixels = px(32.);
const STATUS_BAR_HEIGHT: Pixels = px(26.);

/// What a click on empty title bar does to the window.
#[derive(Debug, PartialEq, Eq)]
enum TitleBarDoubleClick {
    /// The macOS setting (Desktop & Dock ▸ "Double-click a window's title
    /// bar to"): zoom, minimise or nothing, read by
    /// `Window::titlebar_double_click`.
    System,
    /// Maximise or restore (Linux).
    Zoom,
}

/// A double-click does the platform's action; Windows does it itself on
/// the caption (`WindowControlArea::Drag`).
fn title_bar_double_click(click_count: usize) -> Option<TitleBarDoubleClick> {
    if click_count != 2 {
        None
    } else if cfg!(target_os = "macos") {
        Some(TitleBarDoubleClick::System)
    } else if cfg!(target_os = "linux") {
        Some(TitleBarDoubleClick::Zoom)
    } else {
        None
    }
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Workspace {
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let project = self.project.read(cx);
        let code = project.set.code.clone();
        div()
            .id("title-bar")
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
            // Empty title bar moves the window and a double-click zooms it,
            // as in Zed and forska. The switcher occludes it, so presses on
            // the switcher never reach these.
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.title_bar_should_move = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.title_bar_should_move = false))
            .on_mouse_down_out(cx.listener(|this, _, _, _| this.title_bar_should_move = false))
            .on_mouse_move(cx.listener(|this, _, window, _| {
                if this.title_bar_should_move {
                    this.title_bar_should_move = false;
                    window.start_window_move();
                }
            }))
            .on_click(|event, window, _| match title_bar_double_click(event.click_count()) {
                Some(TitleBarDoubleClick::System) => window.titlebar_double_click(),
                Some(TitleBarDoubleClick::Zoom) => window.zoom_window(),
                None => {}
            })
            .child(
                div()
                    .id("titlebar-switch-set")
                    .occlude()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .rounded(px(4.))
                    .text_color(colors.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(self.switcher.is_some(), |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_switcher(window, cx)))
                    .child(project.display_name())
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child("▾")),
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
                                || tab.is_deleted()
                                || matches!(tab.save_state(), SaveState::Failed(_)),
                        )
                    }
                    TabItem::Image(path) => (file_name(path).into(), false, false),
                    TabItem::Overview(_) => ("Set Overview".into(), false, false),
                    TabItem::Archive(_) => ("Archive".into(), false, false),
                    TabItem::Timeline(_) => ("Set History".into(), false, false),
                    TabItem::Settings(_) => ("Settings".into(), false, false),
                    TabItem::Filters(_) => ("Filters".into(), false, false),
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
                    .when(active, |el| el.bg(colors.tab_active_background).text_color(colors.text))
                    .when(!active, |el| {
                        el.bg(colors.tab_inactive_background)
                            .text_color(colors.text_muted)
                            .border_b_1()
                            .hover(|el| el.bg(colors.ghost_element_hover))
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
                    .child(div().when(error, |el| el.text_color(colors.error)).child(title))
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
            .child(div().flex_1().h_full().border_b_1().border_color(colors.border))
    }

    fn render_center(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let content = match self.tabs.get(self.active) {
            Some(TabItem::Card(tab)) => tab.clone().into_any_element(),
            Some(TabItem::Overview(overview)) => overview.clone().into_any_element(),
            Some(TabItem::Archive(view)) => view.clone().into_any_element(),
            Some(TabItem::Timeline(view)) => view.clone().into_any_element(),
            Some(TabItem::Settings(view)) => view.clone().into_any_element(),
            Some(TabItem::Filters(view)) => view.clone().into_any_element(),
            Some(TabItem::Image(path)) => div()
                .size_full()
                .p_6()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.editor_background)
                .child(if path.is_file() {
                    crate::live_image::file_img(path.clone(), cx)
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    div()
                        .text_color(colors.text_placeholder)
                        .text_size(theme::TEXT_UI_SIZE)
                        .child(format!(
                            "{} was deleted; it shows again if it comes back.",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ))
                        .into_any_element()
                })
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
                .child("⌘N new card · ⌘⇧O set overview · ⌃R switch set · ⌘O open set folder · ⌘B / ⌘R toggle docks · ⌘E preview/TOML")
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
            Some(tab) if tab.is_deleted() => (format!("{} was deleted outside the app", file_name(tab.path())), true),
            Some(tab) if tab.parse_error().is_some() => {
                (format!("{}: {}", file_name(tab.path()), tab.parse_error().unwrap_or_default()), true)
            }
            Some(tab) => match tab.save_state() {
                SaveState::Failed(err) => (format!("Couldn't save: {err}"), true),
                SaveState::Pending => ("Saving…".into(), false),
                SaveState::Saved if tab.has_written() => (format!("{} saved", file_name(tab.path())), false),
                SaveState::Saved => (String::new(), false),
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
                button("toggle-left", "☰ Project", self.left_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_left_dock(&ToggleLeftDock, window, cx))),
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
            .children(self.render_batch_status(cx))
            .child(
                button("toggle-right", "✦ Agent", self.right_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_right_dock(&ToggleRightDock, window, cx))),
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

    pub(super) fn toggle_card_view(&mut self, _: &ToggleCardView, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_card_tab().cloned() {
            tab.update(cx, |tab, cx| tab.toggle_view(window, cx));
            if tab.read(cx).view() != crate::card_tab::CardView::Toml {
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let root = div().id("workspace");
        self.filter_actions(self.palette_actions(root, cx), cx)
            .relative()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_left_dock))
            .on_action(cx.listener(Self::toggle_right_dock))
            .on_action(cx.listener(Self::toggle_card_view))
            .on_action(cx.listener(Self::toggle_card_sidebar))
            .on_action(cx.listener(Self::flip_card))
            .on_action(cx.listener(Self::rotate_clockwise))
            .on_action(cx.listener(Self::rotate_counterclockwise))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::previous_tab))
            .on_action(cx.listener(Self::focus_agent))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.open_folder(window, cx)))
            .on_action(cx.listener(|this, _: &NewCard, window, cx| this.new_card(window, cx)))
            .on_action(cx.listener(|this, _: &NewSet, window, cx| this.new_set(window, cx)))
            .on_action(cx.listener(|this, _: &SwitchSet, window, cx| this.toggle_switcher(window, cx)))
            .on_action(cx.listener(Self::open_recent))
            .on_action(cx.listener(Self::eject_template))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_preview(crate::card_tab::zoom::zoomed_in, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_preview(crate::card_tab::zoom::zoomed_out, cx)))
            .on_action(cx.listener(|this, _: &ResetZoom, _, cx| this.zoom_preview(|_| 1., cx)))
            .on_action(cx.listener(|_, _: &ToggleLayoutOverlay, window, cx| {
                crate::card_tab::overlay::toggle(cx);
                window.refresh();
            }))
            .on_action(cx.listener(|_, _: &OverlayMoreOpaque, window, cx| {
                crate::card_tab::overlay::change_opacity(0.1, cx);
                window.refresh();
            }))
            .on_action(cx.listener(|_, _: &OverlayLessOpaque, window, cx| {
                crate::card_tab::overlay::change_opacity(-0.1, cx);
                window.refresh();
            }))
            .on_action(cx.listener(Self::export_cockatrice))
            .on_action(cx.listener(Self::rename_legacy_folders))
            .on_action(cx.listener(Self::focus_project_panel))
            .on_action(cx.listener(Self::export_card_images))
            .on_action(cx.listener(Self::print))
            .on_action(cx.listener(|this, _: &OpenPickOrder, window, cx| this.open_pick_order(window, cx)))
            .on_action(cx.listener(|this, _: &OpenArchive, window, cx| this.open_archive(window, cx)))
            .on_action(cx.listener(|this, _: &GenerateMissingArt, _, cx| this.open_missing_art(cx)))
            .on_action(cx.listener(|this, _: &OpenHistory, window, cx| this.open_timeline(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSetOverview, window, cx| this.open_overview(window, cx)))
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
                    .when(self.left_open, |el| el.child(self.render_file_tree(window, cx)))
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
            .children(self.render_switcher(cx))
            .children(self.render_batch_panel(cx))
            .children(self.render_batch_confirm(cx))
            .children(self.render_palette(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{TitleBarDoubleClick, title_bar_double_click};

    #[test]
    fn only_a_double_click_on_the_title_bar_acts() {
        assert_eq!(title_bar_double_click(1), None);
        assert_eq!(title_bar_double_click(3), None);
        let expected = if cfg!(target_os = "macos") {
            Some(TitleBarDoubleClick::System)
        } else if cfg!(target_os = "linux") {
            Some(TitleBarDoubleClick::Zoom)
        } else {
            None
        };
        assert_eq!(title_bar_double_click(2), expected);
    }
}
