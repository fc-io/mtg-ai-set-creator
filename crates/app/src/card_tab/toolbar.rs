//! The card tab's toolbar: the view switcher (Preview, TOML, History; the
//! Print Run tab's List and Preview), the flip, zoom and sidebar
//! buttons, and the file's problems.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use super::fit::ToolbarFit;
use super::{CardTab, CardView, SaveState, zoom};
use crate::{dropdown, theme};

impl CardTab {
    /// The toolbar's zoom: −, the percentage ("Fit 74%" when the pane
    /// made it smaller; a click resets it), +; in a narrow tab, the
    /// percentage alone with the three in its menu.
    fn render_zoom_controls(&self, fit: ToolbarFit, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let label = self.zoom_label(cx);
        let sheet = self.view == CardView::Sheet;
        let reset: &'static str = if sheet { "Fit   ⌘0" } else { "Actual Size   ⌘0" };
        if fit > ToolbarFit::Full {
            let this = cx.entity().downgrade();
            return Button::new("zoom-menu")
                .ghost()
                .xsmall()
                .label(label)
                .dropdown_caret(true)
                .tooltip("Zoom")
                .dropdown_menu(move |menu, _, _| {
                    let item = |label: &'static str, step: zoom::Step| {
                        let this = this.clone();
                        PopupMenuItem::new(label).on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.step_zoom(step, cx)).ok();
                        })
                    };
                    menu.item(item("Zoom In   ⌘+", zoom::Step::In))
                        .item(item("Zoom Out   ⌘−", zoom::Step::Out))
                        .item(item(reset, zoom::Step::Reset))
                })
                .into_any_element();
        }
        let button = |id: &'static str, label: String, tooltip: &'static str| {
            div()
                .id(id)
                .flex_none()
                .px_1p5()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .whitespace_nowrap()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                .child(label)
        };
        div()
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .child(
                button("zoom-out", "−".into(), "Zoom out (⌘−)")
                    .on_click(cx.listener(|this, _, _, cx| this.step_zoom(zoom::Step::Out, cx))),
            )
            .child(
                button("zoom-reset", label, if sheet { "Fit a page to the pane (⌘0)" } else { "Reset zoom (⌘0)" })
                    .min_w(px(44.))
                    .flex()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| this.step_zoom(zoom::Step::Reset, cx))),
            )
            .child(
                button("zoom-in", "+".into(), "Zoom in (⌘+)")
                    .on_click(cx.listener(|this, _, _, cx| this.step_zoom(zoom::Step::In, cx))),
            )
            .when(sheet, |el| {
                el.child(
                    button("zoom-fit", "Fit".into(), "A page across the pane, cards at least 240 pt (⌘0)")
                        .on_click(cx.listener(|this, _, _, cx| this.step_zoom(zoom::Step::Reset, cx))),
                )
            })
            .into_any_element()
    }

    /// The views as a menu, "Preview ▾", for a tab too narrow for the
    /// segmented control.
    fn render_view_menu(&self, views: Vec<(&'static str, CardView, bool)>, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.view;
        let current = views.iter().find(|(_, view, _)| *view == selected).map_or("View", |(label, _, _)| *label);
        let this = cx.entity().downgrade();
        Button::new("view-menu")
            .ghost()
            .xsmall()
            .label(current)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                views.iter().filter(|(_, _, enabled)| *enabled).fold(menu, |menu, &(label, view, _)| {
                    let this = this.clone();
                    menu.item(dropdown::choice(label, view == selected).on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| this.set_view(view, window, cx)).ok();
                    }))
                })
            })
            .into_any_element()
    }

    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let fit = ToolbarFit::for_width(self.width(), self.is_run());
        // Markdown: Edit, Preview, History ([`super::markdown_view`]).
        let views = if self.is_markdown() {
            vec![
                ("Edit", CardView::Toml, true),
                // Left out like a card's print preview (the second slot).
                ("Sheet", CardView::Sheet, false),
                ("Preview", CardView::Preview, true),
                ("History", CardView::History, true),
            ]
        } else {
            vec![
                (if self.is_run() { "List" } else { "Preview" }, CardView::Preview, self.is_card() || self.is_run()),
                ("Preview", CardView::Sheet, self.is_run()),
                (
                    if self.path.extension().is_some_and(|ext| ext == "toml") { "TOML" } else { "Text" },
                    CardView::Toml,
                    true,
                ),
                ("History", CardView::History, true),
            ]
        };
        let view_menu = (fit == ToolbarFit::Tiny).then(|| self.render_view_menu(views.clone(), cx));
        let segment = |id: &'static str, label: &'static str, view: CardView, enabled: bool| {
            let selected = self.view == view;
            div()
                .id(id)
                .flex_none()
                .whitespace_nowrap()
                .px_2()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if selected {
                    colors.text
                } else if enabled {
                    colors.text_muted
                } else {
                    colors.text_placeholder
                })
                .when(selected, |el| el.bg(colors.ghost_element_selected))
                .when(enabled && !selected, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .when(enabled, |el| {
                    el.on_click(cx.listener(move |this, _, window, cx| this.set_view(view, window, cx)))
                })
                .child(label)
        };
        // Only problems show: the file saves itself, and the tab's title
        // says which file it is.
        let status = match (&self.parse_error, &self.save) {
            _ if self.deleted => div().text_color(colors.error).child("Deleted outside the app — not saved"),
            (Some(err), _) => div().text_color(colors.error).child(format!("TOML error: {err}")),
            (None, SaveState::Failed(err)) => div().text_color(colors.error).child(format!("Couldn't save: {err}")),
            (None, SaveState::Pending | SaveState::Saved) => div(),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(32.))
            .px_2()
            .border_b_1()
            .border_color(colors.border_variant)
            .bg(colors.editor_background)
            .overflow_hidden()
            .children(view_menu)
            .when(fit < ToolbarFit::Tiny, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .flex_row()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(6.))
                        .bg(colors.element_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .children(views.iter().enumerate().filter(|(ix, _)| *ix != 1 || self.is_run()).map(
                            |(ix, &(label, view, enabled))| {
                                segment(
                                    ["view-preview", "view-sheet", "view-toml", "view-history"][ix],
                                    label,
                                    view,
                                    enabled,
                                )
                            },
                        )),
                )
            })
            .child(div().flex_1())
            .when(self.view == CardView::Sheet, |el| el.child(self.render_zoom_controls(fit, cx)))
            .when(self.view == CardView::Preview && self.is_card() && self.sides() > 1, |el| {
                let back = self.side % self.sides() == 1;
                let flips = self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip);
                el.child(
                    div()
                        .id("flip-card")
                        .flex_none()
                        .whitespace_nowrap()
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if back { colors.text } else { colors.text_muted })
                        .when(back, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            let label = match (back, flips) {
                                (false, true) => "Turn the card upside down (⌘⇧F)",
                                (true, true) => "Turn the card back up (⌘⇧F)",
                                (true, false) => "Show the front (⌘⇧F)",
                                (false, false) => "Show the back (⌘⇧F)",
                            };
                            Tooltip::new(label).build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.flip(cx)))
                        .child(match (back, fit) {
                            (_, ToolbarFit::Tiny) => "⇋",
                            (true, _) => "⇋ Back",
                            (false, _) => "⇋ Flip",
                        }),
                )
            })
            .when(self.view == CardView::Preview && (self.is_card() || self.is_lore(cx)), |el| {
                let open = self.shows_sidebar(cx);
                let el = if self.is_card() { el.child(self.render_zoom_controls(fit, cx)) } else { el };
                el.child(
                    div()
                        .id("toggle-sidebar")
                        .flex_none()
                        .whitespace_nowrap()
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if open { colors.text } else { colors.text_muted })
                        .when(open, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(|window, cx| Tooltip::new("Toggle the sidebar (⌘⇧K)").build(window, cx))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_sidebar(cx);
                            // Other card tabs show it or not too.
                            window.refresh();
                        }))
                        .child(match (fit, self.is_card()) {
                            (ToolbarFit::Full, true) => "◨ Commands",
                            (ToolbarFit::Full, false) => "◨ References",
                            _ => "◨",
                        }),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .max_w(px(420.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(status),
            )
    }
}
