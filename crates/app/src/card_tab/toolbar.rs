//! The card tab's toolbar: the view switcher (Preview, TOML, History, a
//! card's or deck's Review; the Print Run tab's List and Preview), the flip and sidebar buttons, and
//! the file's problems. The zoom is the window's (`crate::zoom`), in the
//! status bar.

use crate::zoom::pt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;

use super::fit::ToolbarFit;
use super::{CardTab, CardView, SaveState};
use crate::{dropdown, keys, theme};

/// The bar over a tab's page: a file's here, an event's in Limited
/// (`draft_view/event_tab.rs`).
pub(crate) fn bar(cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .h(pt(32.))
        .px_2()
        .border_b_1()
        .border_color(colors.border_variant)
        .bg(colors.editor_background)
        .overflow_hidden()
}

/// The box its views' [`segment`]s are in.
pub(crate) fn segments(cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .flex()
        .flex_none()
        .flex_row()
        .gap(pt(2.))
        .p(pt(2.))
        .rounded(pt(6.))
        .bg(colors.element_background)
        .border_1()
        .border_color(colors.border_variant)
}

/// One view's segment, without its label; one not `enabled` is grayed out.
pub(crate) fn segment(id: &'static str, selected: bool, enabled: bool, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .flex_none()
        .whitespace_nowrap()
        .px_2()
        .py(px(1.))
        .rounded(pt(4.))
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
}

/// The button that shows or hides the sidebar, "◨ Commands": its icon alone
/// where the bar is narrow.
pub(crate) fn sidebar_toggle(label: &'static str, open: bool, fit: ToolbarFit, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id("toggle-sidebar")
        .flex_none()
        .whitespace_nowrap()
        .px_1p5()
        .py(px(1.))
        .rounded(pt(4.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if open { colors.text } else { colors.text_muted })
        .when(open, |el| el.bg(colors.ghost_element_selected))
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .tooltip(|window, cx| {
            Tooltip::new(format!("Toggle the sidebar ({})", keys::label("secondary-shift-k"))).build(window, cx)
        })
        .child(if fit == ToolbarFit::Full { format!("◨ {label}") } else { "◨".to_owned() })
}

impl CardTab {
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
        let fit = ToolbarFit::for_width(self.width(), self.is_run() || self.has_original());
        // Markdown: Edit, Preview, History ([`super::markdown_view`]).
        let mut views = if self.is_markdown() {
            vec![
                (if self.original { "Text" } else { "Edit" }, CardView::Toml, true),
                // Left out like a card's print preview (the second slot).
                ("Sheet", CardView::Sheet, false),
                ("Preview", CardView::Preview, true),
                ("History", CardView::History, true),
            ]
        } else {
            vec![
                // Other TOML has no Preview ([`super::kind`]).
                (if self.is_run() { "List" } else { "Preview" }, CardView::Preview, self.kind().has_preview()),
                ("Preview", CardView::Sheet, self.is_run()),
                (
                    if self.path.extension().is_some_and(|ext| ext == "toml") { "TOML" } else { "Text" },
                    CardView::Toml,
                    true,
                ),
                ("History", CardView::History, true),
                ("Review", CardView::Review, self.has_review()),
            ]
        };
        if self.has_original() {
            views.insert(0, ("Original", CardView::Original, true));
        }
        let view_menu = (fit == ToolbarFit::Tiny).then(|| self.render_view_menu(views.clone(), cx));
        // "History 12": the file's versions ([`super::history_view::summary`]).
        let (history_label, history_tip) = super::history_view::summary(&self.history);
        let segment = |id: &'static str, label: &'static str, view: CardView, enabled: bool| {
            let selected = self.view == view;
            let history = view == CardView::History;
            let label: SharedString = match view {
                CardView::History => history_label.clone(),
                CardView::Review => super::review_view::label(self.review.comments.len()),
                _ => label.into(),
            };
            let tip = history.then(|| history_tip.clone());
            self::segment(id, selected, enabled, cx)
                .when(enabled, |el| {
                    el.on_click(cx.listener(move |this, _, window, cx| this.set_view(view, window, cx)))
                })
                .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
                .child(label)
                .test_support()
        };
        // Only problems show: the file saves itself, and the tab's title
        // says which file it is.
        let status = match (&self.parse_error, &self.save) {
            _ if self.deleted => div().text_color(colors.error).child("Deleted outside the app — not saved"),
            _ if let Some(why) = self.unreadable() => div().text_color(colors.error).child(format!("This file {why}")),
            (Some(err), _) => div().text_color(colors.error).child(format!("TOML error: {err}")),
            (None, SaveState::Failed(err)) => div().text_color(colors.error).child(format!("Couldn't save: {err}")),
            (None, SaveState::Pending | SaveState::Saved) => div(),
        };
        bar(cx)
            .children(view_menu)
            .when(fit < ToolbarFit::Tiny, |el| {
                el.child(segments(cx).children(views.iter().enumerate().filter(|(_, (_, _, enabled))| *enabled).map(
                    |(ix, &(label, view, enabled))| {
                        segment(
                            if view == CardView::Original {
                                "view-original"
                            } else {
                                ["view-preview", "view-sheet", "view-toml", "view-history", "view-review"]
                                    [ix - usize::from(self.has_original())]
                            },
                            label,
                            view,
                            enabled,
                        )
                    },
                )))
            })
            .child(div().flex_1())
            .when(self.view == CardView::Preview && self.is_card() && self.sides() > 1, |el| {
                let both = self.shows_both(cx);
                let back = !both && self.side % self.sides() == 1;
                let flips = self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip);
                let fit_both = self.both_fit(cx);
                el.child(
                    div()
                        .id("flip-card")
                        .flex_none()
                        .whitespace_nowrap()
                        .px_1p5()
                        .py(px(1.))
                        .rounded(pt(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if back { colors.text } else { colors.text_muted })
                        .when(back, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            let label = match (back, flips) {
                                _ if both => "Show the front only",
                                (true, false) if fit_both => "Show both sides",
                                (false, true) => "Turn the card upside down",
                                (true, true) => "Turn the card back up",
                                (true, false) => "Show the front",
                                (false, false) => "Show the back",
                            };
                            Tooltip::new(format!("{label} ({})", keys::label("secondary-shift-f"))).build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.flip(cx)))
                        .child(match (back, fit) {
                            (_, ToolbarFit::Tiny) => "⇋",
                            _ if both => "⇋ Both",
                            (true, _) => "⇋ Back",
                            (false, _) => "⇋ Flip",
                        }),
                )
            })
            .when(self.view == CardView::Preview && self.is_card() && self.translated_set(cx), |el| {
                // The set's language or English: the code of the one shown.
                let english = self.english;
                let language = self.project.read(cx).set.language.clone();
                let code = card::lang::code(&language).to_uppercase();
                let other = if english { card::lang::english_name(&language) } else { "English".to_string() };
                el.child(
                    div()
                        .id("preview-language")
                        .flex_none()
                        .whitespace_nowrap()
                        .px_1p5()
                        .py(px(1.))
                        .rounded(pt(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if english { colors.text } else { colors.text_muted })
                        .when(english, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(move |window, cx| Tooltip::new(format!("Show the card in {other}")).build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_english(cx)))
                        .child(if english { "EN".to_string() } else { code }),
                )
            })
            .when(!self.original && self.has_sidebar(cx), |el| {
                let open = self.shows_sidebar(cx);
                let label = if self.is_card() || self.deck().is_some() { "Commands" } else { "References" };
                el.child(sidebar_toggle(label, open, fit, cx).on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_sidebar(cx);
                    // Other card tabs show it or not too.
                    window.refresh();
                })))
            })
            .child(
                div()
                    .min_w_0()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .max_w(pt(420.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(status),
            )
    }
}
