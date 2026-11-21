//! The line over the overview: how many cards show and why (the search's
//! words and each part of the shared card filter, [`crate::filters`]),
//! with Edit Filters and Clear; then the sort, and whether the numbers
//! above count the whole set or the cards shown (kept in
//! `.mtg/session.toml`, `[overview]`).

use card::filter::SortKey;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{OverviewEvent, SetOverview};
use crate::theme;

/// A small pill naming one thing that filters.
fn pill(text: String, colors: &theme::ThemeColors) -> Div {
    div()
        .px_1p5()
        .h(px(20.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .bg(Hsla { a: 0.14, ..colors.text_accent })
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text)
        .child(text)
}

impl SetOverview {
    pub(super) fn render_filter_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let state = self.filters.read(cx);
        let search = state.search().to_string();
        let groups = state.filter().active_groups();
        let total = self.cards.len();
        let shown = self.shown.len();
        let filtering = !self.applied.is_empty();
        let sort = self.prefs.sort;
        let this = cx.entity().downgrade();
        let sort_menu =
            Button::new("overview-sort").label(sort.label()).ghost().xsmall().dropdown_caret(true).dropdown_menu(
                move |mut menu, _, _| {
                    for key in SortKey::ALL {
                        let this = this.clone();
                        menu =
                            menu.item(crate::dropdown::choice(key.label(), key == sort).on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.change_prefs(|prefs| prefs.sort = key, cx)).ok();
                            }));
                    }
                    menu
                },
            );
        let stats = self.prefs.stats_filtered;
        let label = |text: &'static str| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text)
        };
        div()
            .id("overview-filter-line")
            .flex_none()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_4()
            .py_1p5()
            .min_h(px(36.))
            .border_b_1()
            .border_color(colors.border)
            .bg(colors.panel_background)
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if filtering { colors.text_accent } else { colors.text_muted })
                    .child(if filtering {
                        format!("Showing {shown} of {total} cards")
                    } else {
                        format!("{total} cards")
                    }),
            )
            .when(!search.is_empty(), |el| el.child(pill(format!("Search: {search}"), &colors)))
            .children(groups.into_iter().map(|group| pill(group, &colors)))
            .child(
                Button::new("overview-edit-filters")
                    .label(if filtering { "Edit Filters" } else { "Filters…" })
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::EditFilters))),
            )
            .when(filtering, |el| {
                el.child(
                    Button::new("overview-clear-filters")
                        .label("Clear")
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::ClearFilters))),
                )
            })
            .child(div().flex_1())
            .child(label("Sort"))
            .child(sort_menu)
            .child(label("Numbers"))
            .child(
                Button::new("overview-stats")
                    .label(if stats { "Cards shown" } else { "Whole set" })
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_prefs(|prefs| prefs.stats_filtered = !prefs.stats_filtered, cx)
                    })),
            )
    }
}
