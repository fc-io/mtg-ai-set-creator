//! Draws the workspace: title bar, file tree, tab bar, the active tab,
//! the agent panel and the status bar, in One Dark as Zed draws them.

use std::path::Path;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::*;
use crate::build_info::Channel;
use crate::card_tab::SaveState;
use crate::{keys, theme};

pub(super) const TITLE_BAR_HEIGHT: Pixels = px(34.);
const STATUS_BAR_HEIGHT: Pixels = px(26.);

/// What a click on empty title bar does to the window.
#[derive(Debug, PartialEq, Eq)]
enum TitleBarDoubleClick {
    /// The macOS setting (Desktop & Dock ▸ "Double-click a window's title
    /// bar to"): zoom, minimize or nothing, read by
    /// `Window::titlebar_double_click`.
    System,
    /// Maximize or restore (Linux).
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

/// Windows' minimize, maximize and close buttons: the title bar is the
/// app's own there (`appears_transparent`), so it draws them, in Windows'
/// icon font, and Windows takes their clicks (`WindowControlArea`), as in
/// Zed.
pub(super) fn window_controls(maximized: bool, cx: &App) -> impl IntoElement + use<> {
    let colors = theme::colors(cx);
    let button = |id: &'static str, glyph: &'static str, area: WindowControlArea| {
        let close = area == WindowControlArea::Close;
        div()
            .id(id)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .w(px(46.))
            .h_full()
            .font_family("Segoe MDL2 Assets")
            .text_size(px(10.))
            .text_color(colors.text)
            .hover(
                move |el| {
                    if close { el.bg(rgb(0xc42b1c)).text_color(white()) } else { el.bg(colors.ghost_element_hover) }
                },
            )
            .window_control_area(area)
            .child(glyph)
    };
    div()
        .flex()
        .flex_row()
        .h_full()
        .child(button("window-minimize", "\u{e921}", WindowControlArea::Min))
        .child(button("window-maximize", if maximized { "\u{e923}" } else { "\u{e922}" }, WindowControlArea::Max))
        .child(button("window-close", "\u{e8bb}", WindowControlArea::Close))
}

/// "Card Set Creator (Dev)" or "(Beta)" in a dev build or a beta, so the
/// window isn't taken for an installed release's, which shares its
/// settings and recent sets (docs/production-builds.md, "The app's name").
/// A release shows none.
pub(super) fn build_badge(cx: &App) -> Option<impl IntoElement + use<>> {
    let colors = theme::colors(cx);
    let build = crate::build_info::current();
    let color: Hsla = match build.channel() {
        Channel::Stable => return None,
        Channel::Beta => colors.text_accent,
        // One Dark's orange, as the dev icon's band.
        Channel::Dev => rgb(0xd19a66).into(),
    };
    Some(
        div()
            .px_1p5()
            .rounded(px(4.))
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(color)
            .child(build.display_name()),
    )
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The window's title bar, empty: its height, colors and room for the
/// window's buttons, and its drag and double-click. `pressed` is where the
/// view keeps a press that may become a drag.
fn title_bar_frame<V: 'static>(_: &Window, cx: &mut Context<V>, pressed: fn(&mut V) -> &mut bool) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id("title-bar")
        .debug_selector(|| "title-bar".into())
        .flex()
        .flex_row()
        .items_center()
        .h(TITLE_BAR_HEIGHT)
        .flex_none()
        // Room for the traffic lights; on Windows the window's buttons
        // are on the right, drawn by the app.
        .pl(px(if cfg!(windows) { 12. } else { 80. }))
        .when(!cfg!(windows), |el| el.pr_3())
        .gap_2()
        .bg(colors.title_bar_background)
        .border_b_1()
        .border_color(colors.border)
        .text_size(theme::TEXT_UI_SIZE)
        // Empty title bar moves the window and a double-click zooms it,
        // as in Zed and forska. The switcher occludes it, so presses on
        // the switcher never reach these.
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, _| *pressed(this) = true))
        .on_mouse_up(MouseButton::Left, cx.listener(move |this, _, _, _| *pressed(this) = false))
        .on_mouse_down_out(cx.listener(move |this, _, _, _| *pressed(this) = false))
        .on_mouse_move(cx.listener(move |this, _, window, _| {
            if std::mem::take(pressed(this)) {
                window.start_window_move();
            }
        }))
        .on_click(|event, window, _| match title_bar_double_click(event.click_count()) {
            Some(TitleBarDoubleClick::System) => window.titlebar_double_click(),
            Some(TitleBarDoubleClick::Zoom) => window.zoom_window(),
            None => {}
        })
}

/// The title bar's right end: which build this is (not a release's), then
/// Windows' window buttons.
fn title_bar_end(window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
    let badge = build_badge(cx);
    let controls = cfg!(windows).then(|| window_controls(window.is_maximized(), cx));
    (badge.is_some() || controls.is_some())
        .then(|| div().ml_auto().flex().flex_row().items_center().gap_2().h_full().children(badge).children(controls))
}

impl Workspace {
    fn active_collection_name(&self, cx: &App) -> Option<String> {
        let folder = self.active_collection(cx)?;
        self.collection(&folder).map(|collection| collection.name.clone())
    }

    // The target follows the active pane, not a chat. Draw it in the
    // workspace so a tab change updates it even when the agent is idle.
    fn agent_dock(&self, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let dock = div()
            .debug_selector(|| "agent-panel".into())
            .w(px(self.widths.right))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(colors.border);
        if !self.is_constructed() {
            return dock.child(self.agent.clone());
        }
        let name = self.active_collection_name(cx);
        let tip = match &name {
            Some(name) => format!("Card searches use the entire collection: {name}"),
            None => "Open a deck or collection to choose which sets to search.".into(),
        };
        let scope = div()
            .id("agent-collection")
            .debug_selector(|| "agent-collection".into())
            .flex()
            .flex_none()
            .min_w_0()
            .items_center()
            .gap_1p5()
            .px_3()
            .py_1()
            .bg(colors.panel_background)
            .border_b_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
        let scope = if let Some(name) = name {
            let label = name.clone();
            scope.child(div().flex_none().child("Collection")).child(
                div()
                    .debug_selector(move || format!("agent-collection-{label}"))
                    .min_w_0()
                    .truncate()
                    .text_color(colors.text)
                    .child(name),
            )
        } else {
            scope.child(
                div()
                    .debug_selector(|| "agent-no-collection".into())
                    .min_w_0()
                    .truncate()
                    .child("No active collection"),
            )
        };
        dock.flex().flex_col().child(scope).child(div().flex_1().min_h_0().child(self.agent.clone()))
    }

    fn render_title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        // File, Edit, … where the system draws no menu bar (Windows, Linux).
        let menu_bar = crate::menu_bar::shown().then(|| self.render_menu_bar(window, cx));
        let name = self.render_title_name(cx);
        let project = self.project.read(cx);
        // In Constructed: the collection of the active tab.
        let code = match self.kind() {
            WorkspaceKind::Set => project.set.code.clone(),
            WorkspaceKind::Constructed => self.active_collection_name(cx).unwrap_or_default(),
            // The active tab's set.
            WorkspaceKind::Limited => self.active_limited_set(cx).map(|set| set.code.clone()).unwrap_or_default(),
        };
        title_bar_frame(window, cx, |this: &mut Self| &mut this.title_bar_should_move)
            .children(menu_bar)
            .child(name)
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
            .children(title_bar_end(window, cx))
    }

    /// The set's name, which opens the set switcher; in Constructed, where
    /// Play Mode's other pages are.
    fn render_title_name(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let (kind, open) = (self.kind(), self.switcher.is_some() || self.play_menu_open());
        let label = match kind {
            WorkspaceKind::Set => self.project.read(cx).display_name(),
            WorkspaceKind::Constructed | WorkspaceKind::Limited => kind.title().to_owned(),
        };
        let name = div()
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
            .when(open, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(label)
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child("▾"));
        match kind {
            WorkspaceKind::Constructed | WorkspaceKind::Limited => self.render_play_menu(name, cx).into_any_element(),
            WorkspaceKind::Set => {
                name.on_click(cx.listener(|this, _, window, cx| this.toggle_switcher(window, cx))).into_any_element()
            }
        }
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
        let count = match self.kind() {
            WorkspaceKind::Set => format!("{} cards", self.card_count()),
            WorkspaceKind::Constructed => self.library_counts(),
            WorkspaceKind::Limited => self.limited_counts(),
        };
        let project = self.project.read(cx);
        let update = crate::updates::status_item(&project.root, cx);
        // A Magic set on its way.
        let coming = crate::magic_set::jobs::status(cx);
        let message = self.status_message(cx);
        div()
            .debug_selector(|| "status-bar".into())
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
            .child(count)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(message.1, |el| el.text_color(colors.error))
                    .child(message.0),
            )
            .children(self.render_limited_status(cx))
            .children(self.render_transfer_offers(cx))
            .children(self.render_print_status(cx))
            .children(self.render_batch_status(cx))
            .children(self.render_lock_status(cx))
            .children(coming.map(|say| {
                div()
                    .id("magic-status")
                    .debug_selector(|| "magic-status".into())
                    .cursor_pointer()
                    .hover(|el| el.text_color(colors.text))
                    .child(format!("↓ {say}"))
                    .on_click(cx.listener(|this, _, window, cx| this.add_magic_set(window, cx)))
            }))
            .children(self.render_sync_status(cx))
            .children(update)
            .child(self.render_zoom_status(cx))
            .children(crate::ai_gate::off_link("status-ai-off", cx).map(|link| link.test_support()))
            .child(
                button("toggle-right", "✦ Agent", self.right_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_right_dock(&ToggleRightDock, window, cx))),
            )
    }

    /// The window's zoom ([`crate::zoom`]): −, the percentage (a click goes
    /// back to 100%), +.
    fn render_zoom_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let percent = crate::zoom::percent(cx);
        let button = |id: &'static str, label: String, tooltip: String, step: crate::zoom::Step| {
            div()
                .id(id)
                .px_1()
                .rounded(px(4.))
                .whitespace_nowrap()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .on_click(move |_, _, cx| crate::zoom::step(step, cx))
                .child(label)
        };
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .child(button(
                "zoom-out",
                "−".into(),
                format!("Zoom out ({})", keys::label("secondary--")),
                crate::zoom::Step::Out,
            ))
            .child(
                button(
                    "zoom-reset",
                    crate::zoom::label(percent),
                    format!("Every tab's zoom; click for 100% ({})", keys::label("secondary-0")),
                    crate::zoom::Step::Reset,
                )
                .when(percent != 100, |el| el.text_color(colors.text)),
            )
            .child(button(
                "zoom-in",
                "+".into(),
                format!("Zoom in ({})", keys::label("secondary-+")),
                crate::zoom::Step::In,
            ))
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
                self.focus_active_tab(window, cx);
            }
        }
    }

    fn close_active_tab(&mut self, _: &CloseActiveTab, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.pane().active;
        self.close_tab(active, window, cx);
    }

    fn next_tab(&mut self, _: &ActivateNextTab, window: &mut Window, cx: &mut Context<Self>) {
        let (active, len) = (self.pane().active, self.pane().len());
        if len > 0 {
            self.activate((active + 1) % len, window, cx);
        }
    }

    fn previous_tab(&mut self, _: &ActivatePreviousTab, window: &mut Window, cx: &mut Context<Self>) {
        let (active, len) = (self.pane().active, self.pane().len());
        if len > 0 {
            self.activate((active + len - 1) % len, window, cx);
        }
    }

    /// Follows a dock's or the card sidebar's border being dragged.
    fn drag_border(&mut self, event: &DragMoveEvent<resize::Drag>, window: &mut Window, cx: &mut Context<Self>) {
        let window_width = f32::from(window.viewport_size().width);
        let x = f32::from(event.event.position.x);
        match event.drag(cx) {
            resize::Drag::LeftDock => {
                let others = if self.right_open { self.widths.right } else { 0. };
                self.widths.left = resize::clamp_width(x - f32::from(event.bounds.left()), window_width, others);
            }
            resize::Drag::RightDock => {
                let others = if self.left_open { self.widths.left } else { 0. };
                self.widths.right = resize::clamp_width(f32::from(event.bounds.right()) - x, window_width, others);
            }
            resize::Drag::CardSidebar | resize::Drag::Pane { .. } => return,
        }
        cx.notify();
    }

    /// The handle on a dock's inner edge.
    fn dock_handle(&self, drag: resize::Drag, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let left = drag == resize::Drag::LeftDock;
        resize::handle(
            if left { "left-dock-handle" } else { "right-dock-handle" },
            Axis::Horizontal,
            drag,
            move |_, cx| {
                this.update(cx, |this, cx| {
                    if left {
                        this.widths.left = resize::LEFT_DOCK_DEFAULT;
                    } else {
                        this.widths.right = resize::RIGHT_DOCK_DEFAULT;
                    }
                    this.save_session(cx);
                    cx.notify();
                })
                .ok();
            },
            cx,
        )
    }

    /// A saved card search can need an answer while the dock is hidden.
    /// Show it without moving focus into the composer.
    pub(crate) fn reveal_agent(&mut self, cx: &mut Context<Self>) {
        self.leave_expanded(cx);
        self.right_open = true;
        cx.notify();
    }

    fn focus_agent(&mut self, _: &FocusAgent, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_agent(cx);
        self.agent.update(cx, |agent, cx| agent.focus(window, cx));
    }
}

impl Workspace {
    /// What only a set's editor does, on the workspace's root.
    fn set_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let root = self.sample_actions(self.github_actions(root, cx), cx);
        let root = self.mse_actions(root, cx);
        let root =
            self.flag_actions(self.lore_actions(self.filter_actions(self.palette_actions(root, cx), cx), cx), cx);
        root.on_action(cx.listener(Self::flip_card))
            .on_action(cx.listener(Self::rotate_clockwise))
            .on_action(cx.listener(Self::rotate_counterclockwise))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.open_folder(window, cx)))
            .on_action(cx.listener(|this, _: &NewCard, window, cx| this.new_card(window, cx)))
            .on_action(cx.listener(|this, _: &NewSet, window, cx| this.new_set(window, cx)))
            .on_action(cx.listener(|this, _: &DuplicateSet, window, cx| this.duplicate_set(window, cx)))
            .on_action(cx.listener(|this, _: &SwitchSet, window, cx| this.toggle_switcher(window, cx)))
            .on_action(cx.listener(Self::open_recent))
            .on_action(cx.listener(Self::eject_template))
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
            .on_action(cx.listener(Self::export_card_images))
            .on_action(cx.listener(Self::print))
            .on_action(cx.listener(|this, _: &OpenPrintRun, window, cx| this.open_print_run(window, cx)))
            .on_action(cx.listener(|this, _: &NewPrintRun, window, cx| this.new_print_run(window, cx)))
            .on_action(cx.listener(|this, _: &NewBoosters, window, cx| this.new_boosters(window, cx)))
            .on_action(cx.listener(|this, _: &GenerateMissingArt, _, cx| this.open_missing_art(cx)))
            .on_action(cx.listener(|this, _: &DrawAllArtInStyle, _, cx| this.open_style_batch(None, cx)))
            .on_action(cx.listener(|this, _: &OpenArtStyles, window, cx| this.open_art_styles(window, cx)))
            .on_action(cx.listener(|this, _: &OpenKeywords, window, cx| this.open_keywords(None, window, cx)))
            .on_action(cx.listener(|this, _: &NewCardType, window, cx| this.new_card_type(window, cx)))
            .on_action(cx.listener(|this, _: &NewKeyword, window, cx| this.new_keyword(window, cx)))
            .on_action(cx.listener(|this, _: &RenameKeyword, window, cx| this.rename_active_keyword(window, cx)))
            .on_action(cx.listener(|this, _: &CopyDefaultArtStyles, _, cx| this.copy_default_art_styles(cx)))
            .on_action(cx.listener(|this, _: &WriteArtStyleFromLore, w, cx| this.write_art_style_from_lore(w, cx)))
            .on_action(cx.listener(|this, _: &OpenHistory, window, cx| this.open_timeline(window, cx)))
            .on_action(cx.listener(|this, _: &OpenNews, window, cx| this.open_news(window, cx)))
            .on_action(cx.listener(Self::toggle_card_names))
            .on_action(cx.listener(|this, _: &SetUpGitHub, window, cx| {
                this.open_setup(crate::setup::SetupPage::GitHub, window, cx)
            }))
            .on_action(cx.listener(|this, _: &EditGoals, window, cx| this.open_goals(window, cx)))
            .map(|el| self.set_view_actions(el, cx))
            .on_action(cx.listener(|this, _: &OpenSetOverview, window, cx| this.open_overview(window, cx)))
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The set asked for at launch is open in another app ([`super::set_lock`]).
        if !self.has_set_open() {
            return self.render_parked(window, cx);
        }
        let colors = theme::colors(cx);
        if self.reveal_active_tab(window, cx) {
            self.redraw_tree(cx);
        }
        self.follow_limited(cx);
        self.take_pending_resolve(window, cx);
        self.push_menu_state(window, cx);
        // A deck's section that fills the window.
        let expanded = self.expanded_deck(cx);
        let whole = expanded.is_some();
        self.update_game_panes(!whole, cx);
        // What every workspace does, and what only a set's or Constructed does.
        let root = self.search_action(self.picker_actions(div().id("workspace"), cx), cx);
        let root = self.window_actions(self.pane_actions(root, cx), cx);
        let root = root
            .on_action(cx.listener(|this, _: &AddMagicSet, window, cx| this.add_magic_set(window, cx)))
            .on_action(cx.listener(|this, _: &FindMissingCards, window, cx| this.find_missing_cards(window, cx)));
        let root = match self.kind() {
            WorkspaceKind::Set => self.set_actions(root, cx),
            WorkspaceKind::Constructed => self.constructed_actions(root, cx),
            WorkspaceKind::Limited => self.limited_actions(root, cx),
        };
        super::tree_moves::drag_follows_keys(self.menu_bar_keys(root, cx))
            .relative()
            .key_context(self.kind().key_context())
            .track_focus(&self.focus_handle)
            // The art batch's confirmation: Return generates, Escape cancels.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.lock_prompt_key(event, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if this.batch.confirm.is_none() {
                    if this.escape_expanded(event, window, cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                match event.keystroke.key.as_str() {
                    "enter" => this.start_missing_art(window, cx),
                    "escape" => {
                        this.batch.confirm = None;
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_action(cx.listener(Self::toggle_left_dock))
            .on_action(cx.listener(Self::toggle_right_dock))
            .on_action(cx.listener(Self::toggle_card_view))
            .on_action(cx.listener(Self::toggle_card_sidebar))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::previous_tab))
            .on_action(cx.listener(Self::focus_agent))
            .on_action(|_: &ZoomIn, _, cx| crate::zoom::step(crate::zoom::Step::In, cx))
            .on_action(|_: &ZoomOut, _, cx| crate::zoom::step(crate::zoom::Step::Out, cx))
            .on_action(|_: &ResetZoom, _, cx| crate::zoom::step(crate::zoom::Step::Reset, cx))
            .on_action(cx.listener(Self::focus_project_panel))
            .on_action(cx.listener(|this, _: &OpenArchive, window, cx| this.open_archive(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)))
            .on_action(cx.listener(|this, _: &OpenAiPrompts, window, cx| this.open_ai_prompts(window, cx)))
            .on_action(cx.listener(|this, _: &OpenLicenses, window, cx| this.open_licenses(window, cx)))
            .on_action(
                cx.listener(|this, _: &SetUpAi, window, cx| this.open_setup(crate::setup::SetupPage::Ai, window, cx)),
            )
            .on_drag_move(cx.listener(Self::drag_border))
            // A border let go: its width is kept.
            .on_drop(cx.listener(|this, _: &resize::Drag, _, cx| this.save_widths(cx)))
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .text_size(theme::UI_FONT_SIZE)
            .child(self.render_title_bar(window, cx))
            .children(self.original_banner(cx))
            .child(match expanded {
                Some(deck) => self.render_expanded(deck, window, cx),
                None => div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .when(self.left_open, |el| {
                        el.child(self.render_file_tree()).child(self.dock_handle(resize::Drag::LeftDock, cx))
                    })
                    .child(self.render_center(window, cx))
                    .when(self.right_open, |el| {
                        el.child(self.dock_handle(resize::Drag::RightDock, cx)).child(self.agent_dock(cx))
                    }),
            })
            .children(crate::git_notice::banner(cx))
            .children(self.render_conflict_banner(cx))
            .children(self.render_copy_banner(cx))
            .children(self.render_links_banner(cx))
            .when(!whole, |el| el.child(self.render_status_bar(cx)))
            .children(self.render_switcher(cx))
            .children(self.render_batch_panel(cx))
            .children(self.render_batch_confirm(cx))
            .children(self.render_palette(cx))
            .children(self.render_github_dialog(cx))
            .children(self.render_force_confirm(cx))
            .children(self.render_sample_dialog(cx))
            .children(self.render_set_dialog(cx))
            .children(self.render_mse_dialog(cx))
            .children(self.render_about(cx))
            .children(self.render_photo_dialog(cx))
            .children(self.render_lock_prompt(cx))
            .children(self.render_leaving(cx))
            .children(self.import_dialog())
            .children(self.magic_dialog())
            .into_any_element()
    }
}

impl Workspace {
    /// The status bar's words, and whether they tell of a problem.
    pub(super) fn status_message(&self, cx: &App) -> (String, bool) {
        match (&self.project.read(cx).set_error, &self.notice) {
            (Some(err), _) => (err.clone(), true),
            (None, Some(notice)) => (notice.to_string(), false),
            _ => self.tab_status(cx),
        }
    }

    /// The status bar's words about the active tab, and whether they tell
    /// of a problem.
    pub(super) fn tab_status(&self, cx: &App) -> (String, bool) {
        match self.active_card_tab().map(|tab| tab.read(cx)) {
            Some(tab) if tab.is_deleted() => (format!("{} was deleted outside the app", file_name(tab.path())), true),
            Some(tab) if let Some(why) = tab.unreadable() => (format!("{} {why}", file_name(tab.path())), true),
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
        }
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
