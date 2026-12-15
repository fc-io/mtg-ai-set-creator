//! The compact filter row above Cards' grid: Type ▾, the
//! colour toggles (WUBRG, multicolour, colourless) and their match mode
//! (Including or Exactly), Mana value ▾, the
//! rarity toggles, Clear and "n of N cards". It changes the same shared
//! card filter as the Filters tab ([`crate::filters::FilterState`]), so
//! the search box's funnel badge, the file tree and Go to follow it. One
//! line, wrapping in a narrow pane. It is the list's second item, and
//! pinned over the top of the grid once scrolled past ([`super::grid`]).

use crate::zoom::pt;
use card::filter::{CardFilter, ColorMode, CostMode};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardsView;
use crate::filters::FilterState;
use crate::{dropdown, theme};

/// Type ▾'s choices: the type word and its label; "" is all types.
pub(super) const TYPES: [(&str, &str); 10] = [
    ("", "All types"),
    ("creature", "Creature"),
    ("instant", "Instant"),
    ("sorcery", "Sorcery"),
    ("enchantment", "Enchantment"),
    ("artifact", "Artifact"),
    ("planeswalker", "Planeswalker"),
    ("land", "Land"),
    ("battle", "Battle"),
    (card::filter::OTHER_TYPE, "Other"),
];

/// Mana value ▾'s choices: the range (min, max) and its label.
pub(super) const MANA: [(Option<u32>, Option<u32>, &str); 11] = [
    (None, None, "Any"),
    (Some(0), Some(0), "0"),
    (Some(1), Some(1), "1"),
    (Some(2), Some(2), "2"),
    (Some(3), Some(3), "3"),
    (Some(4), Some(4), "4"),
    (Some(5), Some(5), "5"),
    (Some(6), Some(6), "6"),
    (Some(7), None, "7+"),
    (None, Some(2), "0–2"),
    (Some(5), None, "5+"),
];

/// The colour toggles: the key ('W'…'G', 'M' multicolour, 'C'
/// colourless), its name, fill and text colour.
const COLOURS: [(char, &str, u32, u32); 7] = [
    ('W', "White", 0xf8f6d8, 0x2a2a2a),
    ('U', "Blue", 0x0e68ab, 0xffffff),
    ('B', "Black", 0x3d3a36, 0xffffff),
    ('R', "Red", 0xd3202a, 0xffffff),
    ('G', "Green", 0x00733e, 0xffffff),
    ('M', "Multicolour", 0xc9a227, 0x2a2a2a),
    ('C', "Colourless", 0xa8a39d, 0x2a2a2a),
];

/// The compact filter bar's Land toggle after them ([`controls`]'s
/// `land`), as [`COLOURS`].
const LAND: (char, &str, u32, u32) = ('L', "Land", 0x8a6d4b, 0xffffff);

/// The rarity toggles: letter, key, name.
const RARITIES: [(&str, &str, &str); 5] = [
    ("C", "common", "Common"),
    ("U", "uncommon", "Uncommon"),
    ("R", "rare", "Rare"),
    ("M", "mythic", "Mythic"),
    ("S", "special", "Special"),
];

/// Type ▾'s label: "Type: All", "Type: Creature", "Type: Creature, Land"
/// (several picked on the Filters tab).
pub(super) fn type_label(filter: &CardFilter) -> String {
    if filter.types.is_empty() {
        return "Type: All".into();
    }
    let label = |word: &str| {
        TYPES.iter().find(|(key, _)| *key == word).map_or_else(|| word.replace('_', " "), |(_, l)| l.to_string())
    };
    format!("Type: {}", filter.types.iter().map(|word| label(word)).collect::<Vec<_>>().join(", "))
}

/// Picks one type (or all, for ""), replacing any others.
pub(super) fn pick_type(filter: &mut CardFilter, word: &str) {
    filter.types = if word.is_empty() { Vec::new() } else { vec![word.to_string()] };
}

/// Mana value ▾'s label: "MV: Any", "MV: 3", "MV: 7+", "MV: 2–4".
pub(super) fn mana_label(filter: &CardFilter) -> String {
    let range = match (filter.mana_min, filter.mana_max) {
        (None, None) => "Any".into(),
        (Some(min), Some(max)) if min == max => min.to_string(),
        (Some(min), None) => format!("{min}+"),
        (None, Some(max)) => format!("0–{max}"),
        (Some(min), Some(max)) => format!("{min}–{max}"),
    };
    format!("MV: {range}")
}

pub(super) fn pick_mana(filter: &mut CardFilter, min: Option<u32>, max: Option<u32>) {
    filter.mana_min = min;
    filter.mana_max = max;
}

/// Whether colour toggle `key` is on.
pub(crate) fn colour_on(filter: &CardFilter, key: char) -> bool {
    match key {
        'M' => filter.multicolor,
        'C' => filter.colorless,
        'L' => filter.land,
        letter => filter.colors.contains(letter),
    }
}

/// Turns colour toggle `key` on or off; the letters stay in WUBRG order.
pub(crate) fn toggle_colour(filter: &mut CardFilter, key: char) {
    match key {
        'M' => filter.multicolor = !filter.multicolor,
        'C' => filter.colorless = !filter.colorless,
        'L' => filter.land = !filter.land,
        letter => {
            let on = !filter.colors.contains(letter);
            filter.colors =
                "WUBRG".chars().filter(|c| if *c == letter { on } else { filter.colors.contains(*c) }).collect();
        }
    }
}

/// The colour match mode pill's label.
pub(super) fn color_mode_label(filter: &CardFilter) -> &'static str {
    match filter.color_mode {
        ColorMode::Including => "Including",
        ColorMode::Exactly => "Exactly",
    }
}

/// Switches the colour letters between Including and Exactly, as the
/// Filters tab's Colour row does; M and C add their cards either way.
pub(crate) fn toggle_color_mode(filter: &mut CardFilter) {
    filter.color_mode = match filter.color_mode {
        ColorMode::Including => ColorMode::Exactly,
        ColorMode::Exactly => ColorMode::Including,
    };
}

/// The costs pill's label ([`CostMode`]).
pub(super) fn costs_label(filter: &CardFilter) -> &'static str {
    match filter.costs {
        CostMode::EachFace => "Each face",
        CostMode::Card => "Card cost",
    }
}

/// Switches between counting each face by its own cost and each card by
/// its mana cost, as the Filters tab's Costs row does.
pub(crate) fn toggle_costs(filter: &mut CardFilter) {
    filter.costs = match filter.costs {
        CostMode::EachFace => CostMode::Card,
        CostMode::Card => CostMode::EachFace,
    };
}

pub(super) fn toggle_rarity(filter: &mut CardFilter, key: &str) {
    match filter.rarities.iter().position(|r| r == key) {
        Some(ix) => {
            filter.rarities.remove(ix);
        }
        None => filter.rarities.push(key.to_string()),
    }
}

impl CardsView {
    /// The row; `id` keeps the pinned copy's elements apart from the
    /// list's.
    /// The compact filter bar instead on Cards overview 2.
    pub(super) fn render_filter_row(&self, id: &'static str, cx: &mut Context<Self>) -> Div {
        if self.compact_bar {
            return crate::filter_bar::render(id, &self.filters, self.shown.len(), self.total, cx);
        }
        render(id, &self.filters, self.shown.len(), self.total, cx)
    }
}

/// The filter row on `filters`, saying "`shown` of `total` cards": Cards'
/// and the Creature and Mana cost overviews' ([`crate::compare_view`]);
/// `id` keeps a page's elements apart.
pub fn render<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    shown: usize,
    total: usize,
    cx: &mut Context<V>,
) -> Div {
    let filtered = !filters.read(cx).filter().is_empty();
    row(cx)
        .children(controls(id, filters, true, false, cx))
        .when(filtered, |el| el.child(clear_button(id, filters)))
        .child(count(shown, total, filters, cx))
}

/// The row's box: one line, wrapping in a narrow pane.
pub(crate) fn row<V: 'static>(cx: &mut Context<V>) -> Div {
    let side = crate::zoom::scaled(px(24.), cx);
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y_1p5()
        .px(side)
        .py_1p5()
        .bg(theme::colors(cx).editor_background)
}

/// Clear: every part of the filter.
pub(crate) fn clear_button(id: &'static str, filters: &Entity<FilterState>) -> Button {
    Button::new((id, 2usize)).label("Clear").ghost().xsmall().on_click({
        let filters = filters.clone();
        move |_, _, cx| filters.update(cx, |state, cx| state.clear(cx))
    })
}

/// "`shown` of `total` cards", at the row's end.
pub(crate) fn count<V: 'static>(shown: usize, total: usize, filters: &Entity<FilterState>, cx: &mut Context<V>) -> Div {
    let colors = theme::colors(cx);
    let filtered = !filters.read(cx).with_search().is_empty();
    div()
        .flex_1()
        .flex()
        .justify_end()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if filtered { colors.text } else { colors.text_placeholder })
        .child(format!("{shown} of {total} cards"))
}

/// The colour match mode pill's tooltip, with `helpers` (never in the
/// compact filter bar, which shows labels only).
pub(crate) fn color_mode_tip(exactly: bool, helpers: bool) -> Option<&'static str> {
    helpers.then_some(if exactly {
        "Exactly: the chosen colours and no others. Click for Including."
    } else {
        "Including: any of the chosen colours. Click for Exactly."
    })
}

/// The costs pill's tooltip, with `helpers` ([`color_mode_tip`]).
pub(crate) fn costs_tip(card_only: bool, helpers: bool) -> Option<&'static str> {
    helpers.then_some(if card_only {
        "Card's mana cost only: each card once, by its front's type and its own mana cost and mana \
         value; no adventure or split-half costs. Click for Each face."
    } else {
        "Each face: with a card type chosen, an adventure, each split half and each modal face counts by \
         its own type, colour and mana value. Click for Card's mana cost only."
    })
}

/// The row's controls: Type ▾, the colour toggles with their match mode
/// and costs, Mana value ▾ and the rarity toggles; the compact filter
/// bar's default row too ([`crate::filter_bar`]). `helpers`: the mode and
/// costs pills explain themselves on hover. `land`: an L toggle for Land
/// after C. Each has the debug selector `{id}-type`, `-colour`, `-mana`,
/// `-costs`, `-rarity`, and each colour toggle `{id}-pip-{key}`.
pub(crate) fn controls<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    helpers: bool,
    land: bool,
    cx: &mut Context<V>,
) -> [AnyElement; 4] {
    {
        let colors = theme::colors(cx);
        let filter = filters.read(cx).filter().clone();
        let change = {
            let filters = filters.clone();
            move |change: &dyn Fn(&mut CardFilter), cx: &mut App| {
                filters.update(cx, |state, cx| state.change(|filter| change(filter), cx))
            }
        };
        let menu_pick = {
            let change = change.clone();
            move |pick: Box<dyn Fn(&mut CardFilter)>| {
                let change = change.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| change(&*pick, cx)
            }
        };
        let types = {
            let current = filter.types.clone();
            let menu_pick = menu_pick.clone();
            Button::new((id, 0usize)).label(type_label(&filter)).outline().xsmall().dropdown_caret(true).dropdown_menu(
                move |mut menu, _, _| {
                    for (word, label) in TYPES {
                        let checked = if word.is_empty() { current.is_empty() } else { current == [word.to_string()] };
                        menu = menu.item(
                            dropdown::choice(label, checked)
                                .on_click(menu_pick(Box::new(move |filter| pick_type(filter, word)))),
                        );
                    }
                    menu
                },
            )
        };
        let mana = {
            let (min, max) = (filter.mana_min, filter.mana_max);
            Button::new((id, 1usize)).label(mana_label(&filter)).outline().xsmall().dropdown_caret(true).dropdown_menu(
                move |mut menu, _, _| {
                    for (lo, hi, label) in MANA {
                        menu = menu.item(
                            dropdown::choice(label, (lo, hi) == (min, max))
                                .on_click(menu_pick(Box::new(move |filter| pick_mana(filter, lo, hi)))),
                        );
                    }
                    menu
                },
            )
        };
        let pips = COLOURS.iter().chain(land.then_some(&LAND));
        let colour_toggles = pips.enumerate().map(|(ix, &(key, name, fill, text))| {
            let on = colour_on(&filter, key);
            div()
                .id((id, 10 + ix))
                .debug_selector(move || format!("{id}-pip-{key}"))
                .size(pt(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .font_weight(FontWeight::BOLD)
                .cursor_pointer()
                .border_1()
                .when(on, |el| el.bg(rgb(fill)).text_color(rgb(text)).border_color(colors.text))
                .when(!on, |el| {
                    el.border_color(colors.border_variant)
                        .text_color(colors.text_muted)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                })
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(name).build(window, cx))
                .on_click({
                    let change = change.clone();
                    move |_, _, cx| change(&|f| toggle_colour(f, key), cx)
                })
                .child(key.to_string())
        });
        let color_mode = {
            let exactly = filter.color_mode == ColorMode::Exactly;
            // Only the letters follow the mode: dimmed while none is on.
            let letters = !filter.colors.is_empty();
            let tip = color_mode_tip(exactly, helpers);
            div()
                .id((id, 3usize))
                .h(pt(20.))
                .px_1p5()
                .flex()
                .items_center()
                .rounded(pt(4.))
                .border_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .cursor_pointer()
                .when(exactly, |el| el.bg(Hsla { a: 0.18, ..colors.text_accent }).border_color(colors.text_accent))
                .when(!exactly, |el| {
                    el.border_color(colors.border_variant).hover(|el| el.bg(colors.ghost_element_hover))
                })
                .text_color(if !letters {
                    colors.text_placeholder
                } else if exactly {
                    colors.text
                } else {
                    colors.text_muted
                })
                .when_some(tip, |el, tip| {
                    el.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
                })
                .on_click({
                    let change = change.clone();
                    move |_, _, cx| change(&toggle_color_mode, cx)
                })
                .child(color_mode_label(&filter))
        };
        let costs = {
            let card_only = filter.costs == CostMode::Card;
            let tip = costs_tip(card_only, helpers);
            div()
                .id((id, 4usize))
                .h(pt(20.))
                .px_1p5()
                .flex()
                .items_center()
                .rounded(pt(4.))
                .border_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .cursor_pointer()
                .when(card_only, |el| el.bg(Hsla { a: 0.18, ..colors.text_accent }).border_color(colors.text_accent))
                .when(!card_only, |el| {
                    el.border_color(colors.border_variant).hover(|el| el.bg(colors.ghost_element_hover))
                })
                .text_color(if card_only { colors.text } else { colors.text_muted })
                .when_some(tip, |el, tip| {
                    el.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
                })
                .debug_selector(move || format!("{id}-costs"))
                .on_click({
                    let change = change.clone();
                    move |_, _, cx| change(&toggle_costs, cx)
                })
                .child(costs_label(&filter))
        };
        let rarity_toggles = RARITIES.iter().enumerate().map(|(ix, &(letter, key, name))| {
            let on = filter.rarities.iter().any(|r| r == key);
            div()
                .id((id, 20 + ix))
                .h(pt(20.))
                .min_w(pt(20.))
                .px_1()
                .flex()
                .items_center()
                .justify_center()
                .rounded(pt(4.))
                .border_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .cursor_pointer()
                .when(on, |el| el.bg(Hsla { a: 0.18, ..colors.text_accent }).border_color(colors.text_accent))
                .when(!on, |el| el.border_color(colors.border_variant).hover(|el| el.bg(colors.ghost_element_hover)))
                .text_color(if on { colors.text } else { colors.text_muted })
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(name).build(window, cx))
                .on_click({
                    let change = change.clone();
                    move |_, _, cx| change(&|f| toggle_rarity(f, key), cx)
                })
                .child(letter)
        });
        let group = || div().flex().flex_row().items_center().gap_1();
        [
            div().debug_selector(move || format!("{id}-type")).child(types).into_any_element(),
            group()
                .debug_selector(move || format!("{id}-colour"))
                .children(colour_toggles)
                .child(color_mode)
                .child(costs)
                .into_any_element(),
            div().debug_selector(move || format!("{id}-mana")).child(mana).into_any_element(),
            group().debug_selector(move || format!("{id}-rarity")).children(rarity_toggles).into_any_element(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CardFilter, ColorMode, color_mode_label, colour_on, mana_label, pick_mana, pick_type, toggle_color_mode,
        toggle_colour, toggle_rarity, type_label,
    };

    #[test]
    fn the_row_changes_the_shared_filter() {
        let mut filter = CardFilter::default();
        pick_type(&mut filter, "creature");
        toggle_colour(&mut filter, 'U');
        assert_eq!((filter.types.clone(), filter.colors.clone()), (vec!["creature".to_string()], "U".to_string()));
        assert_eq!(type_label(&filter), "Type: Creature");
        // Colours keep WUBRG order; M and C are their own toggles.
        toggle_colour(&mut filter, 'W');
        toggle_colour(&mut filter, 'M');
        assert_eq!(filter.colors, "WU");
        assert!(colour_on(&filter, 'M') && !colour_on(&filter, 'C'));
        toggle_colour(&mut filter, 'W');
        assert_eq!(filter.colors, "U");
        // The match mode is the Filters tab's Including / Exactly.
        assert_eq!(color_mode_label(&filter), "Including");
        toggle_color_mode(&mut filter);
        assert_eq!((filter.color_mode, color_mode_label(&filter)), (ColorMode::Exactly, "Exactly"));
        assert!(filter.active_groups().contains(&"Colour: exactly U, multicolour".to_string()));
        toggle_color_mode(&mut filter);
        assert_eq!(filter.color_mode, ColorMode::Including);
        pick_mana(&mut filter, Some(7), None);
        assert_eq!(mana_label(&filter), "MV: 7+");
        pick_mana(&mut filter, Some(3), Some(3));
        assert_eq!(mana_label(&filter), "MV: 3");
        toggle_rarity(&mut filter, "rare");
        toggle_rarity(&mut filter, "mythic");
        toggle_rarity(&mut filter, "rare");
        assert_eq!(filter.rarities, ["mythic"]);
        // The Filters tab sees the same parts.
        let groups = filter.active_groups();
        assert!(groups.contains(&"Card type: creature".to_string()), "{groups:?}");
        assert!(groups.contains(&"Mana value: 3–3".to_string()) || groups.iter().any(|g| g.starts_with("Mana value")));
        pick_type(&mut filter, "");
        assert!(filter.types.is_empty());
        assert_eq!(type_label(&filter), "Type: All");
        filter.types = vec!["creature".into(), "land".into()];
        assert_eq!(type_label(&filter), "Type: Creature, Land");
    }
}
