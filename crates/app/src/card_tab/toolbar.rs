//! The card tab's toolbar: the view switcher (Preview, TOML, History; the
//! Pick Order tab's List and Print preview), the flip, zoom and sidebar
//! buttons, and the file's problems.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardCommand, CardTab, CardView, SaveState, sidebar, zoom};
use crate::theme;

impl CardTab {
    /// The toolbar's zoom: −, the percentage (a click resets it), +.
    fn render_zoom_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let factor = self.zoom(cx);
        let button = |id: &'static str, label: String, tooltip: &'static str| {
            div()
                .id(id)
                .px_1p5()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                .child(label)
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .child(
                button("zoom-out", "−".into(), "Zoom out (⌘−)")
                    .on_click(cx.listener(move |this, _, _, cx| this.set_zoom(zoom::zoomed_out(factor), cx))),
            )
            .child(
                button("zoom-reset", zoom::label(factor), "Reset zoom (⌘0)")
                    .min_w(px(44.))
                    .flex()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| this.set_zoom(1., cx))),
            )
            .child(
                button("zoom-in", "+".into(), "Zoom in (⌘+)")
                    .on_click(cx.listener(move |this, _, _, cx| this.set_zoom(zoom::zoomed_in(factor), cx))),
            )
    }

    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let segment = |id: &'static str, label: &'static str, view: CardView, enabled: bool| {
            let selected = self.view == view;
            div()
                .id(id)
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
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.))
                    .p(px(2.))
                    .rounded(px(6.))
                    .bg(colors.element_background)
                    .border_1()
                    .border_color(colors.border_variant)
                    .child(segment(
                        "view-preview",
                        if self.is_pick_order() { "List" } else { "Preview" },
                        CardView::Preview,
                        self.is_card() || self.is_pick_order(),
                    ))
                    .when(self.is_pick_order(), |el| {
                        el.child(segment("view-sheet", "Print preview", CardView::Sheet, true))
                    })
                    .child(segment(
                        "view-toml",
                        if self.path.extension().is_some_and(|ext| ext == "toml") { "TOML" } else { "Text" },
                        CardView::Toml,
                        true,
                    ))
                    .child(segment("view-history", "History", CardView::History, true)),
            )
            .child(div().flex_1())
            .when(self.view == CardView::Sheet, |el| el.child(self.render_zoom_controls(cx)))
            .when(self.view == CardView::Preview && self.is_card() && self.sides() > 1, |el| {
                let back = self.side % self.sides() == 1;
                let flips = self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip);
                el.child(
                    div()
                        .id("flip-card")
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
                        .child(if back { "⇋ Back" } else { "⇋ Flip" }),
                )
            })
            .when(self.view == CardView::Preview && self.is_card(), |el| {
                let open = sidebar::is_open(cx);
                el.child(self.render_zoom_controls(cx)).child(
                    div()
                        .id("toggle-sidebar")
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if open { colors.text } else { colors.text_muted })
                        .when(open, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(|window, cx| Tooltip::new("Toggle the sidebar (⌘⇧K)").build(window, cx))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::ToggleSidebar)))
                        .child("◨ Commands"),
                )
            })
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .max_w(px(420.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(status),
            )
    }
}
