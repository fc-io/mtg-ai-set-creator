//! First-row controls shared by every compact card filter.

use crate::zoom::pt;
use card::filter::{CardFilter, ColorMode, CostMode};
use card::stats::ColorGroup;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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

/// The color toggles: the key ('W'…'G', 'M' multicolor, 'C'
/// colorless, L land), its name, fill and text color.
const COLOURS: [(char, &str, u32, u32); 8] = [
    ('W', ColorGroup::White.label(), 0xf8f6d8, 0x2a2a2a),
    ('U', ColorGroup::Blue.label(), 0x0e68ab, 0xffffff),
    ('B', ColorGroup::Black.label(), 0x3d3a36, 0xffffff),
    ('R', ColorGroup::Red.label(), 0xd3202a, 0xffffff),
    ('G', ColorGroup::Green.label(), 0x00733e, 0xffffff),
    ('M', ColorGroup::Multicolor.label(), 0xc9a227, 0x2a2a2a),
    ('C', ColorGroup::Colorless.label(), 0xa8a39d, 0x2a2a2a),
    ('L', ColorGroup::Land.label(), 0x8a6d4b, 0xffffff),
];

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
    if filter.types.len() > 2 {
        return format!("Type: {} selected", filter.types.len());
    }
    let label = |word: &str| {
        TYPES
            .iter()
            .find(|(key, _)| *key == word)
            .map_or_else(|| crate::filters::type_label(word), |(_, l)| l.to_string())
    };
    format!("Type: {}", filter.types.iter().map(|word| label(word)).collect::<Vec<_>>().join(", "))
}

/// Picks one type (or all, for ""), replacing any others.
pub(super) fn pick_type(filter: &mut CardFilter, word: &str) {
    filter.types = if word.is_empty() { Vec::new() } else { vec![word.to_string()] };
}

/// Whether color toggle `key` is on.
pub(crate) fn colour_on(filter: &CardFilter, key: char) -> bool {
    match key {
        'M' => filter.multicolor,
        'C' => filter.colorless,
        'L' => filter.land,
        letter => filter.colors.contains(letter),
    }
}

/// Turns color toggle `key` on or off; the letters stay in WUBRG order.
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

/// The color match mode pill's label.
pub(super) fn color_mode_label(filter: &CardFilter) -> &'static str {
    match filter.color_mode {
        ColorMode::Including => "Including",
        ColorMode::Exactly => "Exactly",
    }
}

/// The color match mode pill's tooltip: Exactly with two colors is easily
/// taken for "either".
pub(super) fn color_mode_tip(filter: &CardFilter) -> &'static str {
    match filter.color_mode {
        ColorMode::Including => "Cards with any of the chosen colors. W and U: every white or blue card",
        ColorMode::Exactly => "Cards of all the chosen colors and no others. W and U: only white-blue cards",
    }
}

/// Switches the color letters between Including and Exactly, as the
/// Filters tab's Color row does; M and C add their cards either way.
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

/// The row's box: one line, wrapping in a narrow pane.
pub(crate) fn row(side: Pixels) -> Div {
    div().flex().flex_row().flex_wrap().items_center().gap_x_3().gap_y_1p5().px(side).py_1p5()
}

/// Clear all: every part of the filter.
pub(crate) fn clear_button(id: &'static str, filters: &Entity<FilterState>) -> Button {
    Button::new((id, 2usize))
        .label("Clear all")
        .ghost()
        .xsmall()
        .debug_selector(move || format!("{id}-clear"))
        .on_click({
            let filters = filters.clone();
            move |_, _, cx| filters.update(cx, |state, cx| state.clear(cx))
        })
}

/// "`shown` of `total` cards" ([`super::Count::text`]) at the row's end,
/// `extra` before it.
pub(crate) fn count<V: 'static>(
    count: super::Count,
    extra: Option<AnyElement>,
    filters: &Entity<FilterState>,
    cx: &mut Context<V>,
) -> Div {
    let colors = theme::colors(cx);
    let filtered = !filters.read(cx).with_search().is_empty();
    div()
        .flex_none()
        .ml_auto()
        .flex()
        .items_center()
        .gap_2()
        .justify_end()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .children(extra)
        .child(div().text_color(if filtered { colors.text } else { colors.text_placeholder }).child(count.text()))
}

/// Type, color pips (including L for land), cost modes and rarities.
pub(crate) fn controls<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    cx: &mut Context<V>,
) -> [AnyElement; 3] {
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
        let custom: Vec<_> =
            filters.read(cx).type_words().iter().filter(|w| !card::filter::reserved_type(w)).cloned().collect();

        Button::new((id, 0usize)).label(type_label(&filter)).outline().xsmall().dropdown_caret(true).dropdown_menu(
            move |mut menu, _, _| {
                for (word, label) in TYPES
                    .iter()
                    .map(|(k, l)| (k.to_string(), l.to_string()))
                    .chain(custom.iter().map(|w| (w.clone(), crate::filters::type_label(w))))
                {
                    let checked = if word.is_empty() { current.is_empty() } else { current == [word.to_string()] };
                    menu = menu.item(
                        dropdown::choice(label, checked)
                            .on_click(menu_pick(Box::new(move |filter| pick_type(filter, &word)))),
                    );
                }
                menu
            },
        )
    };
    let colour_toggles = COLOURS.iter().enumerate().map(|(ix, &(key, name, fill, text))| {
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
        // Lit while it isn't the default, as the other controls are.
        let changed = filter.color_mode != ColorMode::default();
        let tip = color_mode_tip(&filter);
        // Only the letters follow the mode: dimmed while none is on.
        let letters = !filter.colors.is_empty();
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
            .when(changed, |el| el.bg(Hsla { a: 0.18, ..colors.text_accent }).border_color(colors.text_accent))
            .when(!changed, |el| el.border_color(colors.border_variant).hover(|el| el.bg(colors.ghost_element_hover)))
            .text_color(if !letters {
                colors.text_placeholder
            } else if changed {
                colors.text
            } else {
                colors.text_muted
            })
            .debug_selector(move || format!("{id}-color-mode"))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click({
                let change = change.clone();
                move |_, _, cx| change(&toggle_color_mode, cx)
            })
            .child(color_mode_label(&filter))
    };
    let costs = {
        let changed = filter.costs != CostMode::default();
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
            .when(changed, |el| el.bg(Hsla { a: 0.18, ..colors.text_accent }).border_color(colors.text_accent))
            .when(!changed, |el| el.border_color(colors.border_variant).hover(|el| el.bg(colors.ghost_element_hover)))
            .text_color(if changed { colors.text } else { colors.text_muted })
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
    let group = || div().flex().flex_row().flex_wrap().min_w_0().items_center().gap_1();
    [
        div().debug_selector(move || format!("{id}-type")).child(types).into_any_element(),
        group()
            .debug_selector(move || format!("{id}-color"))
            .children(colour_toggles)
            .child(color_mode)
            .child(costs)
            .into_any_element(),
        group().debug_selector(move || format!("{id}-rarity")).children(rarity_toggles).into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        CardFilter, ColorMode, color_mode_label, color_mode_tip, colour_on, costs_label, pick_type, toggle_color_mode,
        toggle_colour, toggle_costs, toggle_rarity, type_label,
    };

    #[test]
    fn the_row_changes_the_shared_filter() {
        let mut filter = CardFilter::default();
        pick_type(&mut filter, "creature");
        toggle_colour(&mut filter, 'U');
        assert_eq!((filter.types.clone(), filter.colors.clone()), (vec!["creature".to_string()], "U".to_string()));
        assert_eq!(type_label(&filter), "Type: Creature");
        // Colors keep WUBRG order; M and C are their own toggles.
        toggle_colour(&mut filter, 'W');
        toggle_colour(&mut filter, 'M');
        assert_eq!(filter.colors, "WU");
        assert!(colour_on(&filter, 'M') && !colour_on(&filter, 'C'));
        toggle_colour(&mut filter, 'W');
        assert_eq!(filter.colors, "U");
        // The match mode is the Filters tab's Including / Exactly.
        assert_eq!((filter.color_mode, color_mode_label(&filter)), (ColorMode::Exactly, "Exactly"));
        assert!(filter.active_groups().contains(&"Color: exactly U, multicolor".to_string()));
        assert!(color_mode_tip(&filter).contains("no others"), "it's what people meet first");
        toggle_color_mode(&mut filter);
        assert_eq!((filter.color_mode, color_mode_label(&filter)), (ColorMode::Including, "Including"));
        assert!(filter.active_groups().contains(&"Color: U, multicolor".to_string()));
        assert!(color_mode_tip(&filter).contains("any of"));
        toggle_color_mode(&mut filter);
        assert_eq!(filter.color_mode, ColorMode::Exactly);
        // The costs pill starts on Card cost.
        assert_eq!(costs_label(&filter), "Card cost");
        toggle_costs(&mut filter);
        assert_eq!(costs_label(&filter), "Each face");
        toggle_costs(&mut filter);
        toggle_rarity(&mut filter, "rare");
        toggle_rarity(&mut filter, "mythic");
        toggle_rarity(&mut filter, "rare");
        assert_eq!(filter.rarities, ["mythic"]);
        // The Filters tab sees the same parts.
        let groups = filter.active_groups();
        assert!(groups.contains(&"Card type: creature".to_string()), "{groups:?}");
        pick_type(&mut filter, "");
        assert!(filter.types.is_empty());
        assert_eq!(type_label(&filter), "Type: All");
        filter.types = vec!["creature".into(), "land".into()];
        assert_eq!(type_label(&filter), "Type: Creature, Land");
    }
}
