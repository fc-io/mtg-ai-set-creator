//! The overview's filter bar (`card::filter`): free text; the WUBRG,
//! multicolour, colourless and land toggles with "including"/"exactly";
//! rarities; type words (more appear as the set has tokens, sagas, …);
//! a mana value range; lint and art state; the set's archetypes; the sort;
//! and whether the numbers above count the whole set or the cards shown.
//! Every change is kept in the set's `.mtg/session.toml`.

use card::filter::{ArtFilter, CardFilter, ColorMode, LintFilter, SortKey};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SetOverview;
use super::header::hex;
use crate::theme;

/// The colour toggles: letter, fill and text colour.
const COLOR_TOGGLES: [(char, u32, u32); 5] = [
    ('W', 0xf8f6d8, 0x2a2a2a),
    ('U', 0x0e68ab, 0xffffff),
    ('B', 0x3d3a36, 0xffffff),
    ('R', 0xd3202a, 0xffffff),
    ('G', 0x00733e, 0xffffff),
];
const RARITIES: [(&str, &str); 5] =
    [("common", "C"), ("uncommon", "U"), ("rare", "R"), ("mythic", "M"), ("special", "S")];
/// The highest mana value the range steps to before "any".
const MANA_MAX: u32 = 16;

fn toggle(list: &mut Vec<String>, key: &str) {
    if let Some(ix) = list.iter().position(|item| item == key) {
        list.remove(ix);
    } else {
        list.push(key.to_string());
    }
}

/// A small pill that is on or off.
fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    colors: &theme::ThemeColors,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px_1p5()
        .h(px(20.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .cursor_pointer()
        .when(on, |el| el.bg(colors.ghost_element_selected).text_color(colors.text))
        .when(!on, |el| el.text_color(colors.text_muted).hover(|el| el.bg(colors.ghost_element_hover)))
        .child(label.into())
}

fn label(text: &'static str, colors: &theme::ThemeColors) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text)
}

/// A group of chips with a label, kept together when the bar wraps.
fn group(title: &'static str, colors: &theme::ThemeColors) -> Div {
    div().flex().flex_row().flex_wrap().items_center().gap_0p5().child(label(title, colors).mr_1())
}

/// A number between − and + steppers.
fn value(text: String, colors: &theme::ThemeColors) -> Div {
    div().min_w(px(20.)).flex().justify_center().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text).child(text)
}

impl SetOverview {
    /// A round colour toggle.
    fn color_dot(&self, letter: char, fill: u32, text: u32, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let on = self.filter.colors.contains(letter);
        div()
            .id(("filter-color", letter as usize))
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(hex(fill))
            .text_color(hex(text))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .font_weight(FontWeight::BOLD)
            .border_2()
            .border_color(if on { colors.text_accent } else { hsla(0., 0., 0., 0.) })
            .when(!on, |el| el.opacity(0.4))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_filter(
                    |filter| {
                        let mut letters: Vec<char> = filter.colors.chars().collect();
                        match letters.iter().position(|&c| c == letter) {
                            Some(ix) => {
                                letters.remove(ix);
                            }
                            None => letters.push(letter),
                        }
                        filter.colors = "WUBRG".chars().filter(|c| letters.contains(c)).collect();
                    },
                    cx,
                )
            }))
            .child(letter.to_string())
    }

    /// A chip that changes the filter when clicked.
    fn filter_chip(
        &self,
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        on: bool,
        change: impl Fn(&mut CardFilter) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        chip(id, text, on, &colors).on_click(cx.listener(move |this, _, _, cx| this.change_filter(&change, cx)))
    }

    pub(super) fn render_filter_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let filter = &self.filter;
        let total = self.cards.len();
        let shown = self.shown.len();
        let filtering = !filter.is_empty();

        let mut colours = group("Colour", &colors).gap_1();
        for (letter, fill, text) in COLOR_TOGGLES {
            colours = colours.child(self.color_dot(letter, fill, text, cx));
        }
        colours = colours
            .child(self.filter_chip("filter-multi", "Multi", filter.multicolor, |f| f.multicolor = !f.multicolor, cx))
            .child(self.filter_chip(
                "filter-colorless",
                "Colourless",
                filter.colorless,
                |f| f.colorless = !f.colorless,
                cx,
            ))
            .child(self.filter_chip("filter-land", "Land", filter.land, |f| f.land = !f.land, cx))
            .child(self.filter_chip(
                "filter-color-mode",
                match filter.color_mode {
                    ColorMode::Including => "including",
                    ColorMode::Exactly => "exactly",
                },
                false,
                |f| {
                    f.color_mode = match f.color_mode {
                        ColorMode::Including => ColorMode::Exactly,
                        ColorMode::Exactly => ColorMode::Including,
                    }
                },
                cx,
            ));

        let mut rarity = group("Rarity", &colors);
        for (ix, (key, letter)) in RARITIES.into_iter().enumerate() {
            let on = filter.rarities.iter().any(|r| r == key);
            rarity = rarity.child(self.filter_chip(
                ("filter-rarity", ix),
                letter,
                on,
                move |f| toggle(&mut f.rarities, key),
                cx,
            ));
        }

        let mut types = group("Type", &colors);
        for (ix, word) in self.type_words.iter().copied().enumerate() {
            let on = filter.types.iter().any(|t| t == word);
            let text = word.replace('_', " ");
            types =
                types.child(self.filter_chip(("filter-type", ix), text, on, move |f| toggle(&mut f.types, word), cx));
        }

        let min = filter.mana_min.map_or("0".to_string(), |n| n.to_string());
        let max = filter.mana_max.map_or("any".to_string(), |n| n.to_string());
        let mana = group("Mana value", &colors)
            .child(self.filter_chip(
                "filter-mv-min-down",
                "−",
                false,
                |f| f.mana_min = f.mana_min.and_then(|n| n.checked_sub(1)).filter(|&n| n > 0),
                cx,
            ))
            .child(value(min, &colors))
            .child(self.filter_chip(
                "filter-mv-min-up",
                "+",
                false,
                |f| {
                    let next = f.mana_min.unwrap_or(0) + 1;
                    if next <= f.mana_max.unwrap_or(MANA_MAX) {
                        f.mana_min = Some(next);
                    }
                },
                cx,
            ))
            .child(label("to", &colors).mx_1())
            .child(self.filter_chip(
                "filter-mv-max-down",
                "−",
                false,
                |f| {
                    let next = f.mana_max.unwrap_or(MANA_MAX).saturating_sub(1);
                    if next >= f.mana_min.unwrap_or(0) {
                        f.mana_max = Some(next);
                    }
                },
                cx,
            ))
            .child(value(max, &colors))
            .child(self.filter_chip(
                "filter-mv-max-up",
                "+",
                false,
                |f| f.mana_max = f.mana_max.map(|n| n + 1).filter(|&n| n < MANA_MAX),
                cx,
            ));

        let mut lints = group("Lints", &colors);
        for (ix, (value, text)) in [
            (LintFilter::Any, "Any"),
            (LintFilter::Errors, "Errors"),
            (LintFilter::Warnings, "Warnings"),
            (LintFilter::Clean, "None"),
        ]
        .into_iter()
        .enumerate()
        {
            lints = lints.child(self.filter_chip(
                ("filter-lints", ix),
                text,
                filter.lints == value,
                move |f| f.lints = value,
                cx,
            ));
        }

        let mut art = group("Art", &colors);
        for (ix, (value, text)) in
            [(ArtFilter::Any, "Any"), (ArtFilter::Has, "Has art"), (ArtFilter::Missing, "Missing")]
                .into_iter()
                .enumerate()
        {
            art =
                art.child(self.filter_chip(("filter-art", ix), text, filter.art == value, move |f| f.art = value, cx));
        }

        let archetypes = self.project.read(cx).set.archetypes.clone();
        let archetype = (!archetypes.is_empty()).then(|| {
            let mut el = group("Archetype", &colors);
            for (ix, archetype) in archetypes.into_iter().enumerate() {
                let pair = archetype.pair.to_uppercase();
                let on = filter.archetype.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&pair));
                let text = if archetype.name.is_empty() { pair.clone() } else { format!("{pair} {}", archetype.name) };
                el = el.child(self.filter_chip(
                    ("filter-archetype", ix),
                    text,
                    on,
                    move |f| f.archetype = if on { None } else { Some(pair.clone()) },
                    cx,
                ));
            }
            el
        });

        let mut sort = group("Sort", &colors);
        for (ix, key) in SortKey::ALL.into_iter().enumerate() {
            sort = sort.child(self.filter_chip(
                ("filter-sort", ix),
                key.label(),
                filter.sort == key,
                move |f| f.sort = key,
                cx,
            ));
        }

        let stats = self.filter_chip(
            "filter-stats",
            if filter.stats_filtered { "Numbers: cards shown" } else { "Numbers: whole set" },
            filter.stats_filtered,
            |f| f.stats_filtered = !f.stats_filtered,
            cx,
        );

        div()
            .id("overview-filter-bar")
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(colors.border)
            .bg(colors.panel_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(240.)).flex_none().child(Input::new(&self.filter_input).small()))
                    .child(colours)
                    .child(rarity)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(if filtering { colors.text_accent } else { colors.text_muted })
                            .child(if filtering {
                                format!("{shown} of {total} cards")
                            } else {
                                format!("{total} cards")
                            }),
                    )
                    .when(filtering, |el| {
                        el.child(
                            chip("filter-clear", "× Clear", false, &colors)
                                .on_click(cx.listener(|this, _, window, cx| this.clear_filter(window, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_x_4()
                    .gap_y_1()
                    .child(types)
                    .child(mana)
                    .child(lints)
                    .child(art)
                    .children(archetype)
                    .child(sort)
                    .child(stats),
            )
    }
}
