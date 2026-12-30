//! Draws the panes: the split layout with its dividers, and each pane's
//! tab bar (fixed-width tabs as Chrome's, pinned ones first and compact,
//! the tab menu, the split button) over its active tab.

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::pane::{CloseKind, PINNED_TAB_WIDTH, PaneId};
use super::pane_group::{Member, SplitDirection};
use super::render::file_name;
use super::resize::{self, Drag};
use super::*;
use crate::card_tab::SaveState;
use crate::theme;

pub(super) const TAB_BAR_HEIGHT: Pixels = px(32.);

/// A tab being dragged to another place or pane.
#[derive(Clone)]
pub(super) struct DraggedTab {
    pane: PaneId,
    ix: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        div()
            .px_3()
            .py_1()
            .rounded(px(4.))
            .bg(colors.tab_active_background)
            .border_1()
            .border_color(colors.border_focused)
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .child(self.title.clone())
    }
}

/// What a tab says of itself: its title, whether a write is pending and
/// whether something is wrong.
struct TabLabel {
    title: SharedString,
    /// Its tooltip: the title, and a card's English name when the title
    /// is in the set's language ([`crate::card_names::english_hint`]).
    tip: SharedString,
    dirty: bool,
    error: bool,
    read_only: bool,
    /// The card is flagged for review (`card::flags`).
    flagged: bool,
}

fn tab_label(item: &TabItem, cx: &App) -> TabLabel {
    let plain = |title: SharedString| TabLabel {
        tip: title.clone(),
        title,
        dirty: false,
        error: false,
        read_only: false,
        flagged: false,
    };
    match item {
        TabItem::Card(tab) => {
            let tab = tab.read(cx);
            TabLabel {
                title: tab.title(cx),
                tip: tab.title_tip(cx),
                dirty: *tab.save_state() == SaveState::Pending,
                error: tab.parse_error().is_some()
                    || tab.is_deleted()
                    || tab.unreadable().is_some()
                    || matches!(tab.save_state(), SaveState::Failed(_)),
                read_only: tab.is_read_only(),
                flagged: tab.is_flagged(cx),
            }
        }
        TabItem::Image(path) => plain(file_name(path).into()),
        TabItem::Overview(_) => plain("Set Overview".into()),
        TabItem::Cards(view) => plain(view.read(cx).title().into()),
        TabItem::Issues(_) => plain("Issues".into()),
        TabItem::Compare(view) => plain(view.read(cx).kind().title().into()),
        TabItem::Archive(_) => plain("Archive".into()),
        TabItem::News(_) => plain("Set News".into()),
        TabItem::SetSymbol(_) => plain("Set symbol overview".into()),
        TabItem::Timeline(_) => plain("Set History".into()),
        TabItem::Settings(_) => plain("Settings".into()),
        TabItem::Filters(view) => plain(view.read(cx).title()),
        TabItem::Resolve(_) => plain("Resolve Changes".into()),
        TabItem::AiPrompts(_) => plain("AI Prompts".into()),
        TabItem::Licenses(_) => plain("Open Source Licenses".into()),
        TabItem::ArtStyles(_) => plain("Create New Art Style".into()),
        TabItem::Keywords(_) => plain("Keywords".into()),
        TabItem::Print(_) => plain("Print".into()),
        TabItem::Setup(view) => plain(view.read(cx).page().title().into()),
        TabItem::FormatCards(view) => plain(format!("{} · Cards", view.read(cx).collection_name()).into()),
        TabItem::Games(view) => plain(view.read(cx).tab_title().into()),
        TabItem::Limited(page) => plain(page.read(cx).title()),
        TabItem::Decks(view) => plain(format!("{} · Overview", view.read(cx).collection_name()).into()),
    }
}

/// A pinned tab's few letters.
fn short_title(title: &str) -> String {
    title.chars().filter(|c| !c.is_whitespace()).take(3).collect()
}

/// A menu row: the label and, as Zed's, the action's keys on the right.
fn menu_entry(label: &'static str, action: Option<Box<dyn Action>>) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let keys = action.as_ref().map(|action| crate::commands::keys_for(action.as_ref(), cx)).unwrap_or_default();
        div().flex().flex_1().items_center().justify_between().gap_4().child(label).when(!keys.is_empty(), |el| {
            el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(keys))
        })
    })
}

impl Workspace {
    /// The center: the panes as split, or the welcome and hints when
    /// nothing is open ([`crate::setup::welcome`]).
    pub(super) fn render_center(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nothing_open = self.panes.len() == 1 && self.panes[0].is_empty();
        let content = if nothing_open {
            match self.kind() {
                WorkspaceKind::Set => crate::setup::welcome::render(cx),
                WorkspaceKind::Constructed => crate::setup::welcome::render_constructed(cx),
                WorkspaceKind::Limited => crate::setup::welcome::render_limited(self.get_limited_set(cx), cx),
            }
        } else {
            self.render_member(&self.center.root, Vec::new(), window, cx)
        };
        div().flex().flex_col().flex_1().min_w_0().h_full().child(content)
    }

    fn render_member(
        &self,
        member: &Member,
        path: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let axis = match member {
            Member::Pane(id) => return self.render_pane(*id, window, cx).into_any_element(),
            Member::Axis(axis) => axis,
        };
        let colors = theme::colors(cx);
        let mut children = Vec::new();
        for (ix, (child, flex)) in axis.members.iter().zip(&axis.flexes).enumerate() {
            if ix > 0 {
                let reset_path = path.clone();
                let this = cx.entity().downgrade();
                let border = div().flex_none().bg(colors.border).map(|el| match axis.axis {
                    Axis::Horizontal => el.w(px(1.)).h_full(),
                    Axis::Vertical => el.h(px(1.)).w_full(),
                });
                children.push(border.into_any_element());
                children.push(
                    resize::handle(
                        SharedString::from(format!("pane-divider-{path:?}-{ix}")),
                        axis.axis,
                        Drag::Pane { path: path.clone(), ix: ix - 1 },
                        move |_, cx| {
                            this.update(cx, |this, cx| {
                                if let Some(axis) = this.center.axis_at_mut(&reset_path) {
                                    axis.equalize();
                                }
                                this.save_session(cx);
                                cx.notify();
                            })
                            .ok();
                        },
                        cx,
                    )
                    .into_any_element(),
                );
            }
            let mut child_path = path.clone();
            child_path.push(ix);
            children.push(
                div()
                    .flex()
                    .flex_basis(relative(0.))
                    .flex_grow(*flex)
                    .flex_shrink(1.)
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_member(child, child_path, window, cx))
                    .into_any_element(),
            );
        }
        let drag_path = path.clone();
        div()
            .id(SharedString::from(format!("pane-axis-{path:?}")))
            .flex()
            .size_full()
            .when(axis.axis == Axis::Vertical, |el| el.flex_col())
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<Drag>, _, cx| {
                let Drag::Pane { path, ix } = event.drag(cx) else { return };
                if *path != drag_path {
                    return;
                }
                let ix = *ix;
                let Some(axis) = this.center.axis_at_mut(&drag_path) else { return };
                let (cursor, length) = match axis.axis {
                    Axis::Horizontal => (event.event.position.x - event.bounds.left(), event.bounds.size.width),
                    Axis::Vertical => (event.event.position.y - event.bounds.top(), event.bounds.size.height),
                };
                axis.resize(ix, f32::from(cursor), f32::from(length));
                cx.notify();
            }))
            .children(children)
            .into_any_element()
    }

    fn render_pane(&self, id: PaneId, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane_by_id(id) else { return div().into_any_element() };
        let content = match pane.active_item() {
            Some(item) => self.render_item(item, cx),
            // Wraps in a narrow pane rather than running under its neighbors.
            None => div()
                .size_full()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .px_4()
                .bg(colors.editor_background)
                .text_color(colors.text_placeholder)
                .text_size(theme::TEXT_UI_SIZE)
                .child(div().w_full().text_center().child("Empty pane: open a file from the project tree"))
                .into_any_element(),
        };
        div()
            .id(("pane", id.0))
            .flex()
            .flex_col()
            .size_full()
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| this.focus_pane(id, cx)))
            .child(self.render_tab_bar(id, window, cx))
            .child(div().flex_1().min_h_0().child(crate::zoom::zoomed(content, crate::zoom::get(cx))))
            .into_any_element()
    }

    /// What a tab shows below the tab bar.
    fn render_item(&self, item: &TabItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        match item {
            TabItem::Card(tab) => tab.clone().into_any_element(),
            TabItem::Overview(overview) => {
                overview.clone().cached(StyleRefinement::default().size_full()).into_any_element()
            }
            TabItem::Cards(view) => view.clone().cached(StyleRefinement::default().size_full()).into_any_element(),
            TabItem::Issues(view) => view.clone().cached(StyleRefinement::default().size_full()).into_any_element(),
            TabItem::Compare(view) => view.clone().cached(StyleRefinement::default().size_full()).into_any_element(),
            TabItem::Archive(view) => view.clone().into_any_element(),
            TabItem::News(view) => view.clone().into_any_element(),
            TabItem::SetSymbol(view) => view.clone().into_any_element(),
            TabItem::Timeline(view) => view.clone().into_any_element(),
            TabItem::Settings(view) => view.clone().into_any_element(),
            TabItem::Filters(view) => view.clone().into_any_element(),
            TabItem::Resolve(view) => view.clone().into_any_element(),
            TabItem::AiPrompts(view) => view.clone().into_any_element(),
            TabItem::Licenses(view) => view.clone().into_any_element(),
            TabItem::ArtStyles(view) => view.clone().into_any_element(),
            TabItem::Keywords(view) => view.clone().into_any_element(),
            TabItem::Print(view) => view.clone().into_any_element(),
            TabItem::Setup(view) => view.clone().into_any_element(),
            TabItem::FormatCards(view) => view.clone().into_any_element(),
            TabItem::Decks(view) => view.clone().into_any_element(),
            TabItem::Games(view) => view.clone().into_any_element(),
            TabItem::Limited(page) => page.clone().into_any_element(),
            TabItem::Image(path) if crate::symbol_preview::is_symbol_file(&self.root(cx), path) => {
                let set = self.project.read(cx).set.clone();
                crate::symbol_preview::view(&self.root(cx), path, &set, cx)
            }
            TabItem::Image(path) => div()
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
        }
    }

    fn render_tab_bar(&self, id: PaneId, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane_by_id(id) else { return div().into_any_element() };
        let pinned = pane.pinned_count();
        let unpinned = pane.len() - pinned;
        let width = pane.widths.width(pane.bar_width.get(), unpinned);
        let tabs: Vec<_> = (0..pane.len()).map(|ix| self.render_tab(id, ix, width, cx)).collect();
        let mut tabs = tabs.into_iter();
        let pinned_tabs: Vec<_> = tabs.by_ref().take(pinned).collect();
        let bar_width = pane.bar_width.clone();
        let end = pane.len();
        div()
            .id(("tab-bar", id.0))
            .debug_selector(|| "tab-bar".into())
            .flex()
            .flex_row()
            .h(TAB_BAR_HEIGHT)
            .flex_none()
            .bg(colors.tab_bar_background)
            // Chrome: the tabs fit again once the mouse leaves the bar.
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if !*hovered
                    && let Some(pane) = this.panes.iter_mut().find(|pane| pane.id == id)
                    && pane.widths.release()
                {
                    cx.notify();
                }
            }))
            .children(pinned_tabs)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        canvas(move |bounds, _, _| bar_width.set(bounds.size.width), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .id(("tab-scroll", id.0))
                            .flex()
                            .flex_row()
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&pane.scroll)
                            .children(tabs)
                            .child(
                                div()
                                    .id(("tab-bar-end", id.0))
                                    .flex_1()
                                    .min_w(px(24.))
                                    .h_full()
                                    .border_b_1()
                                    .border_color(colors.border)
                                    .drag_over::<DraggedTab>(|style, _, _, cx| {
                                        style.bg(theme::colors(cx).ghost_element_hover)
                                    })
                                    .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                                        this.move_tab(dragged.pane, dragged.ix, id, end, window, cx)
                                    })),
                            ),
                    ),
            )
            .child(self.render_tab_bar_buttons(id, cx))
            .into_any_element()
    }

    fn render_tab(&self, pane_id: PaneId, ix: usize, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane_by_id(pane_id) else { return div().into_any_element() };
        let tab = &pane.tabs[ix];
        let pinned = tab.pinned;
        let is_card = matches!(tab.item, TabItem::Card(_));
        let original = self.project.read(cx).original;
        let label = tab_label(&tab.item, cx);
        let active = ix == pane.active;
        let focused = active && pane_id == self.active_pane && self.panes.len() > 1;
        let len = pane.len();
        let pinned_count = pane.pinned_count();
        let (title, tip) = (label.title.clone(), label.tip.clone());
        let icon = |name: IconName, color: Hsla| svg().path(name.path()).size(px(12.)).flex_none().text_color(color);
        let close = div()
            .id(("tab-close", ix))
            .size(px(18.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .map(|el| {
                if pinned {
                    // As Zed's: the pin unpins.
                    el.child(icon(IconName::Pin, colors.text_muted)).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_pin(pane_id, ix, cx);
                    }))
                } else {
                    el.child(if label.dirty { "●" } else { "×" }).on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_tab_by_mouse(pane_id, ix, window, cx);
                    }))
                }
            });
        let element = div()
            .id(SharedString::from(format!("tab-{}-{ix}", pane_id.0)))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h_full()
            .w(if pinned { PINNED_TAB_WIDTH } else { width })
            .flex_none()
            .overflow_hidden()
            .pl(if pinned { px(8.) } else { px(12.) })
            .pr_1()
            .border_r_1()
            .border_color(colors.border)
            .text_size(theme::TEXT_UI_SIZE)
            .when(active, |el| el.bg(colors.tab_active_background).text_color(colors.text))
            .when(focused, |el| el.border_t_1().border_color(colors.border_focused))
            .when(!active, |el| {
                el.bg(colors.tab_inactive_background)
                    .text_color(colors.text_muted)
                    .border_b_1()
                    .hover(|el| el.bg(colors.ghost_element_hover))
            })
            .cursor_pointer()
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.activate_in(pane_id, ix, window, cx)))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    // As in Zed, a middle click leaves a pinned tab open.
                    if !pinned {
                        this.close_tab_by_mouse(pane_id, ix, window, cx);
                    }
                }),
            )
            .on_drag(DraggedTab { pane: pane_id, ix, title: title.clone() }, |tab, _, _, cx| cx.new(|_| tab.clone()))
            .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(theme::colors(cx).ghost_element_hover))
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                this.move_tab(dragged.pane, dragged.ix, pane_id, ix, window, cx)
            }))
            .when(label.read_only, |el| el.child(icon(IconName::Lock, colors.text_muted)))
            .when(label.flagged, |el| el.child(crate::icons::flag(px(12.))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(label.error, |el| el.text_color(colors.error))
                    .child(if pinned { short_title(&title).into() } else { title.clone() }),
            )
            .child(close);
        let this = cx.entity().downgrade();
        let panes = self.panes.len();
        element
            .context_menu(move |menu: PopupMenu, _, _| {
                let on = |f: fn(&mut Workspace, PaneId, usize, &mut Window, &mut Context<Workspace>)| {
                    let this = this.clone();
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| f(this, pane_id, ix, window, cx)).ok();
                    }
                };
                let close = |kind: CloseKind| -> fn(&mut Workspace, PaneId, usize, &mut Window, &mut Context<Workspace>) {
                    match kind {
                        CloseKind::Others => |this, pane, ix, w, cx| this.close_kind(pane, CloseKind::Others, ix, w, cx),
                        CloseKind::Left => |this, pane, ix, w, cx| this.close_kind(pane, CloseKind::Left, ix, w, cx),
                        CloseKind::Right => |this, pane, ix, w, cx| this.close_kind(pane, CloseKind::Right, ix, w, cx),
                        CloseKind::Clean => |this, pane, ix, w, cx| this.close_kind(pane, CloseKind::Clean, ix, w, cx),
                        CloseKind::All => |this, pane, ix, w, cx| this.close_kind(pane, CloseKind::All, ix, w, cx),
                    }
                };
                let split = |direction: SplitDirection| -> fn(&mut Workspace, PaneId, usize, &mut Window, &mut Context<Workspace>) {
                    match direction {
                        SplitDirection::Right => |this, pane, ix, w, cx| {
                            this.activate_in(pane, ix, w, cx);
                            this.split(SplitDirection::Right, w, cx)
                        },
                        SplitDirection::Left => |this, pane, ix, w, cx| {
                            this.activate_in(pane, ix, w, cx);
                            this.split(SplitDirection::Left, w, cx)
                        },
                        SplitDirection::Up => |this, pane, ix, w, cx| {
                            this.activate_in(pane, ix, w, cx);
                            this.split(SplitDirection::Up, w, cx)
                        },
                        SplitDirection::Down => |this, pane, ix, w, cx| {
                            this.activate_in(pane, ix, w, cx);
                            this.split(SplitDirection::Down, w, cx)
                        },
                    }
                };
                let others = len - pinned_count - usize::from(!pinned);
                let left = (pinned_count..ix).count();
                let right = if pinned { len - pinned_count } else { len - ix - 1 };
                menu.item(
                    menu_entry("Close", Some(Box::new(CloseActiveTab)))
                        .on_click(on(|this, pane, ix, w, cx| this.close_tabs_in(pane, vec![ix], ix, w, cx))),
                )
                .item(
                    menu_entry("Close Others", Some(Box::new(CloseOtherTabs)))
                        .disabled(others == 0)
                        .on_click(on(close(CloseKind::Others))),
                )
                .separator()
                .item(
                    menu_entry("Close Left", Some(Box::new(CloseTabsToTheLeft)))
                        .disabled(left == 0)
                        .on_click(on(close(CloseKind::Left))),
                )
                .item(
                    menu_entry("Close Right", Some(Box::new(CloseTabsToTheRight)))
                        .disabled(right == 0)
                        .on_click(on(close(CloseKind::Right))),
                )
                .separator()
                .item(menu_entry("Close Clean", Some(Box::new(CloseCleanTabs))).on_click(on(close(CloseKind::Clean))))
                .item(menu_entry("Close All", Some(Box::new(CloseAllTabs))).on_click(on(close(CloseKind::All))))
                .separator()
                .item(
                    menu_entry(
                        if original { "Read-Only Magic Set" } else if label.read_only { "Make Tab Editable" } else { "Make Tab Read-Only" },
                        Some(Box::new(ToggleReadOnlyTab)),
                    )
                    .disabled(!is_card || original)
                    .on_click(on(|this, pane, ix, _, cx| this.toggle_read_only(pane, ix, cx))),
                )
                .item(
                    menu_entry(if pinned { "Unpin Tab" } else { "Pin Tab" }, Some(Box::new(TogglePinTab)))
                        .on_click(on(|this, pane, ix, _, cx| this.toggle_pin(pane, ix, cx))),
                )
                .separator()
                .item(menu_entry("Split Right", Some(Box::new(SplitRight))).on_click(on(split(SplitDirection::Right))))
                .item(menu_entry("Split Left", Some(Box::new(SplitLeft))).on_click(on(split(SplitDirection::Left))))
                .item(menu_entry("Split Up", Some(Box::new(SplitUp))).on_click(on(split(SplitDirection::Up))))
                .item(menu_entry("Split Down", Some(Box::new(SplitDown))).on_click(on(split(SplitDirection::Down))))
                .item(
                    menu_entry(
                        if panes > 1 { "Move Tab to Next Pane" } else { "Move Tab to New Pane" },
                        Some(Box::new(MoveTabToNextPane)),
                    )
                    .on_click(on(|this, pane, ix, w, cx| {
                        this.activate_in(pane, ix, w, cx);
                        w.dispatch_action(Box::new(MoveTabToNextPane), cx);
                    })),
                )
            })
            .into_any_element()
    }

    /// The bar's end: Zed's split button with its menu, and a pane's
    /// close button once there are more panes.
    fn render_tab_bar_buttons(&self, id: PaneId, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let this = cx.entity().downgrade();
        let split_menu = move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            let entry = |label: &'static str, direction: SplitDirection, action: Box<dyn Action>| {
                let this = this.clone();
                menu_entry(label, Some(action)).on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| {
                        let ix = this.pane_by_id(id).map_or(0, |pane| pane.active);
                        if this.pane_by_id(id).is_some_and(|pane| !pane.is_empty()) {
                            this.activate_in(id, ix, window, cx);
                        } else {
                            this.active_pane = id;
                        }
                        this.split(direction, window, cx)
                    })
                    .ok();
                })
            };
            menu.item(entry("Split Right", SplitDirection::Right, Box::new(SplitRight)))
                .item(entry("Split Left", SplitDirection::Left, Box::new(SplitLeft)))
                .item(entry("Split Up", SplitDirection::Up, Box::new(SplitUp)))
                .item(entry("Split Down", SplitDirection::Down, Box::new(SplitDown)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px(px(6.))
            .h_full()
            .border_b_1()
            .border_l_1()
            .border_color(colors.border)
            .child(
                Button::new(("split-pane", id.0))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Columns2)
                    .tooltip("Split Pane")
                    .dropdown_menu_with_anchor(Anchor::TopRight, split_menu),
            )
            .when(self.panes.len() > 1, |el| {
                el.child(
                    Button::new(("close-pane", id.0))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip("Close Pane")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.active_pane = id;
                            this.close_active_pane(window, cx)
                        })),
                )
            })
    }
}
