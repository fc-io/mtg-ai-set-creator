//! The Constructed view's center: the editor's split panes and tab bars
//! (the models are the workspace's, `workspace::pane` and
//! `workspace::pane_group`; the dividers its `resize::handle`). Each pane
//! has its tabs, Chrome's widths and a tab menu (Close, Close Others,
//! Split Right, Left, Up, Down); a tab drags to another pane's tab bar; the
//! split button at the bar's end splits the pane, showing its tab in the
//! new one too. Closing a deck's last tab saves it first.
use super::*;
use crate::theme;
use crate::workspace::pane::{CloseKind, Tab as PaneTab};
use crate::workspace::pane_group::Member;
use crate::workspace::resize::{self, Drag};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;

const TAB_BAR_HEIGHT: Pixels = px(32.);

/// A tab being dragged to another place or pane.
#[derive(Clone)]
pub(crate) struct DraggedTab {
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
            .child(self.title.clone())
    }
}

impl ConstructedView {
    /// Closes tab `ix` of `pane`. A deck shown by no other tab is saved
    /// first; one whose edits can't be saved keeps its tab, once
    /// ([`DeckView::may_close`]).
    pub(crate) fn close_tab(&mut self, pane: PaneId, ix: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.pane(pane).and_then(|p| p.tabs.get(ix)).map(|t| t.item.clone()) else { return };
        if let Some(deck) = tab.deck(cx) {
            let shown =
                self.panes.iter().flat_map(|p| p.items()).filter(|t| t.deck(cx).is_some_and(|d| d == deck)).count();
            if shown == 1 {
                if !deck.update(cx, |deck, cx| deck.may_close(cx)) {
                    return;
                }
                self.decks_open.retain(|_, view| *view != deck);
            }
        }
        self.pane_mut(pane).remove(ix);
        self.remove_empty_panes();
        cx.notify();
    }

    /// Closes the tabs of `pane` a close of `kind` on tab `ix` closes.
    fn close_kind(&mut self, pane: PaneId, kind: CloseKind, ix: usize, cx: &mut Context<Self>) {
        let Some(p) = self.pane(pane) else { return };
        let mut targets = p.close_targets(kind, ix, |_| true);
        targets.sort_unstable();
        for ix in targets.into_iter().rev() {
            self.close_tab(pane, ix, cx);
        }
    }

    /// Moves tab `ix` of `from` before `at` in `to`; dropped where its
    /// item is already shown, it closes instead.
    pub(crate) fn move_tab(&mut self, from: PaneId, ix: usize, to: PaneId, at: usize, cx: &mut Context<Self>) {
        if from == to {
            let pane = self.pane_mut(from);
            if ix < pane.len() {
                let at = pane.move_tab(ix, at.min(pane.len().saturating_sub(1)));
                pane.active = at;
            }
            cx.notify();
            return;
        }
        let Some(tab) = self.pane_mut(from).remove(ix) else { return };
        let id = tab.item.entity_id();
        let target = self.pane_mut(to);
        if target.position(|item| item.entity_id() == id).is_none() {
            let at = target.insert_at(at.min(target.len()), tab.item, false);
            target.active = at;
        }
        self.active_pane = to;
        self.remove_empty_panes();
        cx.notify();
    }

    pub(super) fn render_center(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let empty = self.panes.len() == 1 && self.panes[0].is_empty();
        let content = if empty {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .text_color(colors.text_placeholder)
                .child(
                    "Open a format's Cards overview or a deck from the sidebar. Drag cards from the overview onto a \
                     deck, or into a deck's preview in a split pane.",
                )
                .into_any_element()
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
            Member::Pane(id) => return self.render_pane(*id, window, cx),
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
                        SharedString::from(format!("constructed-divider-{path:?}-{ix}")),
                        axis.axis,
                        Drag::Pane { path: path.clone(), ix: ix - 1 },
                        move |_, cx| {
                            this.update(cx, |this, cx| {
                                if let Some(axis) = this.center.axis_at_mut(&reset_path) {
                                    axis.equalize();
                                }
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
            .id(SharedString::from(format!("constructed-axis-{path:?}")))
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

    fn render_pane(&self, id: PaneId, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane(id) else { return div().into_any_element() };
        let content = match pane.active_item() {
            Some(Tab::Overview(view)) => view.clone().into_any_element(),
            Some(Tab::Deck(view)) => view.clone().into_any_element(),
            Some(Tab::Toml(view)) => view.clone().into_any_element(),
            Some(Tab::Format(view)) => view.clone().into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_placeholder)
                .child("Empty pane: open a format's cards or a deck from the sidebar")
                .into_any_element(),
        };
        div()
            .id(("constructed-pane", id.0))
            .debug_selector(move || format!("constructed-pane {}", id.0))
            .flex()
            .flex_col()
            .size_full()
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                if this.active_pane != id {
                    this.active_pane = id;
                    cx.notify();
                }
            }))
            .child(self.render_tab_bar(id, window, cx))
            // A box of its own size: the tabs' lists need a definite height.
            .child(
                div().relative().flex_1().min_h_0().child(div().absolute().top_0().left_0().size_full().child(content)),
            )
            .into_any_element()
    }

    fn render_tab_bar(&self, id: PaneId, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane(id) else { return div().into_any_element() };
        let width = pane.widths.width(pane.bar_width.get(), pane.len());
        let tabs: Vec<AnyElement> = (0..pane.len()).map(|ix| self.render_tab(id, ix, width, cx)).collect();
        let bar_width = pane.bar_width.clone();
        let end = pane.len();
        let this = cx.entity().downgrade();
        let split_menu = move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            let entry = |label: &'static str, direction: SplitDirection| {
                let this = this.clone();
                PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.active_pane = id;
                        this.split(direction, cx)
                    })
                    .ok();
                })
            };
            menu.item(entry("Split Right", SplitDirection::Right))
                .item(entry("Split Left", SplitDirection::Left))
                .item(entry("Split Up", SplitDirection::Up))
                .item(entry("Split Down", SplitDirection::Down))
        };
        div()
            .id(("constructed-tab-bar", id.0))
            .flex()
            .flex_row()
            .h(TAB_BAR_HEIGHT)
            .flex_none()
            .bg(colors.tab_bar_background)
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
                            .id(("constructed-tab-scroll", id.0))
                            .flex()
                            .flex_row()
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&pane.scroll)
                            .children(tabs)
                            .child(
                                div()
                                    .id(("constructed-tab-bar-end", id.0))
                                    .flex_1()
                                    .min_w(px(24.))
                                    .h_full()
                                    .border_b_1()
                                    .border_color(colors.border)
                                    .drag_over::<DraggedTab>(|style, _, _, cx| {
                                        style.bg(theme::colors(cx).ghost_element_hover)
                                    })
                                    .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                                        this.move_tab(dragged.pane, dragged.ix, id, end, cx)
                                    })),
                            ),
                    ),
            )
            .child(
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
                        Button::new(("constructed-split", id.0))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Columns2)
                            .tooltip("Split Pane")
                            .dropdown_menu_with_anchor(Anchor::TopRight, split_menu),
                    )
                    .when(self.panes.len() > 1, |el| {
                        el.child(
                            Button::new(("constructed-close-pane", id.0))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .tooltip("Close Pane")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let len = this.pane(id).map_or(0, Pane::len);
                                    for ix in (0..len).rev() {
                                        this.close_tab(id, ix, cx);
                                    }
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_tab(&self, pane_id: PaneId, ix: usize, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(pane) = self.pane(pane_id) else { return div().into_any_element() };
        let PaneTab { item, .. } = &pane.tabs[ix];
        let title: SharedString = item.title(cx).into();
        let active = ix == pane.active;
        let focused = active && pane_id == self.active_pane && self.panes.len() > 1;
        let close = div()
            .id(("constructed-tab-close", ix))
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
            .child("×")
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.close_tab(pane_id, ix, cx);
            }));
        let element = div()
            .id(SharedString::from(format!("constructed-tab-{}-{ix}", pane_id.0)))
            .debug_selector({
                let title = title.clone();
                move || format!("constructed-tab {} {title}", pane_id.0)
            })
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h_full()
            .w(width)
            .flex_none()
            .overflow_hidden()
            .pl(px(12.))
            .pr_1()
            .border_r_1()
            .border_color(colors.border)
            .when(active, |el| el.bg(colors.tab_active_background).text_color(colors.text))
            .when(focused, |el| el.border_t_1().border_color(colors.border_focused))
            .when(!active, |el| {
                el.bg(colors.tab_inactive_background)
                    .text_color(colors.text_muted)
                    .border_b_1()
                    .hover(|el| el.bg(colors.ghost_element_hover))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_pane = pane_id;
                if let Some(index) = this.panes.iter().position(|p| p.id == pane_id) {
                    this.panes[index].active = ix;
                }
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_tab(pane_id, ix, cx)))
            .on_drag(DraggedTab { pane: pane_id, ix, title: title.clone() }, |tab, _, _, cx| cx.new(|_| tab.clone()))
            .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(theme::colors(cx).ghost_element_hover))
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                this.move_tab(dragged.pane, dragged.ix, pane_id, ix, cx)
            }))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(title))
            .child(close);
        let this = cx.entity().downgrade();
        element
            .context_menu(move |menu: PopupMenu, _, _| {
                let on = |f: fn(&mut ConstructedView, PaneId, usize, &mut Context<ConstructedView>)| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| f(this, pane_id, ix, cx)).ok();
                    }
                };
                let split = |direction: SplitDirection| -> fn(&mut ConstructedView, PaneId, usize, &mut Context<ConstructedView>) {
                    match direction {
                        SplitDirection::Right => |this, pane, ix, cx| this.split_tab(pane, ix, SplitDirection::Right, cx),
                        SplitDirection::Left => |this, pane, ix, cx| this.split_tab(pane, ix, SplitDirection::Left, cx),
                        SplitDirection::Up => |this, pane, ix, cx| this.split_tab(pane, ix, SplitDirection::Up, cx),
                        SplitDirection::Down => |this, pane, ix, cx| this.split_tab(pane, ix, SplitDirection::Down, cx),
                    }
                };
                menu.item(PopupMenuItem::new("Close").on_click(on(|this, pane, ix, cx| this.close_tab(pane, ix, cx))))
                    .item(PopupMenuItem::new("Close Others").on_click(on(|this, pane, ix, cx| this.close_kind(pane, CloseKind::Others, ix, cx))))
                    .item(PopupMenuItem::new("Close All").on_click(on(|this, pane, ix, cx| this.close_kind(pane, CloseKind::All, ix, cx))))
                    .item(PopupMenuItem::separator())
                    .item(PopupMenuItem::new("Split Right").on_click(on(split(SplitDirection::Right))))
                    .item(PopupMenuItem::new("Split Left").on_click(on(split(SplitDirection::Left))))
                    .item(PopupMenuItem::new("Split Up").on_click(on(split(SplitDirection::Up))))
                    .item(PopupMenuItem::new("Split Down").on_click(on(split(SplitDirection::Down))))
            })
            .into_any_element()
    }

    /// Shows tab `ix` of `pane` and splits it `direction`.
    pub(crate) fn split_tab(&mut self, pane: PaneId, ix: usize, direction: SplitDirection, cx: &mut Context<Self>) {
        self.active_pane = pane;
        if let Some(index) = self.panes.iter().position(|p| p.id == pane) {
            self.panes[index].active = ix;
        }
        self.split(direction, cx);
    }
}
