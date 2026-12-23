//! The Filters tab, laid out as the Settings tab: a section per part of
//! the card filter ([`Criterion`]: color, rarity, card type, mana value,
//! costs, rules text, lints, art, review),
//! each with a header, a line on what it does, its choices and a Reset,
//! and "Clear All Filters" at the top. Every click changes the shared
//! [`FilterState`] at once.

use crate::zoom::pt;
use std::path::PathBuf;

use card::filter::{CardFilter, ColorMode};
use card::stats::ColorGroup;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::criteria::{Criterion, MAX_STEPS, MIN_STEPS, Step};
use super::{FilterState, TAB_FILE};
use crate::theme;

/// The color toggles: letter, name, fill and text color.
const COLORS: [(char, &str, u32, u32); 5] = [
    ('W', "White", 0xf8f6d8, 0x2a2a2a),
    ('U', "Blue", 0x0e68ab, 0xffffff),
    ('B', "Black", 0x3d3a36, 0xffffff),
    ('R', "Red", 0xd3202a, 0xffffff),
    ('G', "Green", 0x00733e, 0xffffff),
];

pub struct FiltersView {
    path: PathBuf,
    state: Entity<FilterState>,
    _subscription: Subscription,
}

impl FiltersView {
    pub fn new(root: &std::path::Path, state: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self { path: root.join(TAB_FILE), state, _subscription: subscription }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn change(&mut self, change: impl FnOnce(&mut CardFilter), cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.change(change, cx));
    }
}

/// A type word as a chip reads it.
pub(crate) fn type_label(word: &str) -> String {
    match word {
        card::filter::ALL_CUSTOM_TYPES => "All custom types".into(),
        "modal_dfc" => "Modal DFC".into(),
        "transform" => "Transform (DFC)".into(),
        word => {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

/// The accent, faint, for a choice that is on.
fn accent_tint(colors: &theme::ThemeColors, alpha: f32) -> Hsla {
    Hsla { a: alpha, ..colors.text_accent }
}

/// A choice that is on or off: the Filters tab's, or with `small` the
/// compact filter bar's ([`crate::filter_bar`]).
pub(crate) fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    small: bool,
    colors: &theme::ThemeColors,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .when(small, |el| el.px_1p5().h(pt(20.)).rounded(pt(4.)).text_size(theme::TEXT_UI_SM_SIZE))
        .when(!small, |el| el.px_2p5().h(pt(26.)).rounded(pt(5.)).text_size(theme::TEXT_UI_SIZE))
        .flex()
        .items_center()
        .border_1()
        .cursor_pointer()
        .when(on, |el| el.bg(accent_tint(colors, 0.18)).border_color(accent_tint(colors, 0.6)).text_color(colors.text))
        .when(!on, |el| {
            el.border_color(colors.border_variant)
                .text_color(colors.text_muted)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
        })
        .child(label.into())
}

fn chips() -> Div {
    div().flex().flex_row().flex_wrap().items_center().gap_1p5()
}

impl FiltersView {
    fn chip(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
        change: impl Fn(&mut CardFilter) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        chip(id, label, on, false, &colors).on_click(cx.listener(move |this, _, _, cx| this.change(&change, cx)))
    }

    /// `criterion`'s section: its header with a Reset while it filters,
    /// what it does, then its choices (`body`).
    fn section(
        &self,
        criterion: Criterion,
        filter: &CardFilter,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let (id, title, active) = (criterion.id(), criterion.title(), criterion.active(filter));
        div()
            .debug_selector(move || format!("filters-section-{id}"))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded(pt(8.))
            .border_1()
            .border_color(if active { accent_tint(&colors, 0.45) } else { colors.border_variant })
            .bg(colors.panel_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h(pt(22.))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SIZE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .child(title),
                    )
                    .when(active, |el| el.child(div().size(pt(6.)).rounded_full().bg(colors.text_accent)))
                    .child(div().flex_1())
                    .when(active, |el| {
                        el.child(
                            Button::new(SharedString::from(format!("filters-reset-{id}")))
                                .label("Reset")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(move |this, _, _, cx| this.change(|f| criterion.reset(f), cx))),
                        )
                    }),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(criterion.help()))
            .child(div().pt_1().child(body))
            .into_any_element()
    }

    fn colour_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let mut dots = chips().gap_2();
        for (letter, name, fill, text) in COLORS {
            let on = filter.colors.contains(letter);
            dots = dots.child(
                div()
                    .id(("filters-color", letter as usize))
                    .size(pt(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(fill))
                    .text_color(rgb(text))
                    .text_size(theme::TEXT_UI_SIZE)
                    .font_weight(FontWeight::BOLD)
                    .border_2()
                    .border_color(if on { colors.text_accent } else { hsla(0., 0., 0., 0.) })
                    .when(!on, |el| el.opacity(0.35).hover(|el| el.opacity(0.7)))
                    .cursor_pointer()
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(name).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(
                            |f| {
                                let mut letters: Vec<char> = f.colors.chars().collect();
                                match letters.iter().position(|&c| c == letter) {
                                    Some(ix) => {
                                        letters.remove(ix);
                                    }
                                    None => letters.push(letter),
                                }
                                f.colors = "WUBRG".chars().filter(|c| letters.contains(c)).collect();
                            },
                            cx,
                        )
                    }))
                    .child(letter.to_string()),
            );
        }
        let dots = dots
            .child(div().w(pt(8.)))
            .child(self.chip(
                "filters-multi",
                ColorGroup::Multicolor.label(),
                filter.multicolor,
                |f| f.multicolor = !f.multicolor,
                cx,
            ))
            .child(self.chip(
                "filters-colorless",
                ColorGroup::Colorless.label(),
                filter.colorless,
                |f| f.colorless = !f.colorless,
                cx,
            ))
            .child(self.chip("filters-land", "Land", filter.land, |f| f.land = !f.land, cx));
        let mode = chips()
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .mr_1()
                    .child("Colors match"),
            )
            .child(self.chip(
                "filters-including",
                "Including",
                filter.color_mode == ColorMode::Including,
                |f| f.color_mode = ColorMode::Including,
                cx,
            ))
            .child(self.chip(
                "filters-exactly",
                "Exactly",
                filter.color_mode == ColorMode::Exactly,
                |f| f.color_mode = ColorMode::Exactly,
                cx,
            ));
        self.section(Criterion::Colour, filter, div().flex().flex_col().gap_3().child(dots).child(mode), cx)
    }

    /// A plain criterion's section: a chip per choice, with its tooltip
    /// if it has one.
    fn choice_section(&self, criterion: Criterion, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        let id = criterion.id();
        for (ix, choice) in criterion.choices().iter().enumerate() {
            let pick = choice.pick;
            let chip = self
                .chip((SharedString::from(format!("filters-{id}")), ix), choice.label, (choice.on)(filter), pick, cx)
                .debug_selector(move || format!("filters-{id}-{ix}"));
            row = row.child(chip.when_some(choice.tip, |el, tip| {
                el.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
            }));
        }
        self.section(criterion, filter, row, cx)
    }

    fn type_section(&self, filter: &CardFilter, words: &[String], cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, word) in words.iter().cloned().enumerate() {
            let on = filter.types.contains(&word);
            row = row.child(self.chip(("filters-type", ix), type_label(&word), on, move |f| f.toggle_type(&word), cx));
        }
        self.section(Criterion::CardType, filter, row, cx)
    }

    fn mana_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let step = |id: &'static str, step: &'static Step, cx: &mut Context<Self>| {
            let change = step.step;
            Button::new(id)
                .label(step.label)
                .outline()
                .small()
                .disabled(!(step.can)(filter))
                .on_click(cx.listener(move |this, _, _, cx| this.change(change, cx)))
        };
        let value = |text: String| {
            div().w(pt(36.)).flex().justify_center().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(text)
        };
        let label = |text: &'static str| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text)
        };
        let row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(label("From"))
            .child(step("filters-mv-min-down", &MIN_STEPS[0], cx))
            .child(value(filter.mana_min.unwrap_or(0).to_string()))
            .child(step("filters-mv-min-up", &MIN_STEPS[1], cx))
            .child(div().w(pt(12.)))
            .child(label("to"))
            .child(step("filters-mv-max-down", &MAX_STEPS[0], cx))
            .child(value(filter.mana_max.map_or("any".into(), |n| n.to_string())))
            .child(step("filters-mv-max-up", &MAX_STEPS[1], cx));
        self.section(Criterion::ManaValue, filter, row, cx)
    }
}

impl Render for FiltersView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let state = self.state.read(cx);
        let filter = state.filter().clone();
        let words = state.type_words().to_vec();
        let (shown, total) = state.counts();
        let active = filter.active_groups().len();
        let status = if active == 0 {
            format!("No filter: all {total} cards show")
        } else {
            format!("{} · {shown} of {total} cards show", crate::ui::count(active, "filter", "filters"))
        };
        // A section per criterion, in their order.
        let sections: Vec<AnyElement> = Criterion::ALL
            .into_iter()
            .map(|criterion| match criterion {
                Criterion::Colour => self.colour_section(&filter, cx),
                Criterion::CardType => self.type_section(&filter, &words, cx),
                Criterion::ManaValue => self.mana_section(&filter, cx),
                Criterion::Rarity
                | Criterion::Costs
                | Criterion::RulesText
                | Criterion::Lints
                | Criterion::Art
                | Criterion::Review => self.choice_section(criterion, &filter, cx),
            })
            .collect();
        div().id("filters").size_full().overflow_y_scroll().bg(colors.editor_background).child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .max_w(pt(820.))
                .mx_auto()
                .px_8()
                .py_6()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(div().flex_1().text_xl().text_color(colors.text).child("Filters"))
                        .child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(if active > 0 { colors.text_accent } else { colors.text_muted })
                                .child(status),
                        )
                        .child(
                            Button::new("filters-clear-all")
                                .label("Clear All Filters")
                                .outline()
                                .small()
                                .disabled(active == 0)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.state.update(cx, |state, cx| state.clear(cx))),
                                ),
                        ),
                )
                .child(div().pb_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(format!(
                    "For every card view: the file tree's cards (other files stay) and the set overview. Go to File \
                         ({}), print runs and printing always use every card.",
                    crate::keys::label("secondary-p")
                )))
                .children(sections),
        )
    }
}
