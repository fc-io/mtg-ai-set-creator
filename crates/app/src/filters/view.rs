//! The Filters tab, laid out as the Settings tab: a section per part of
//! the card filter (colour, rarity, card type, mana value, rules text,
//! lints, art),
//! each with a header, a line on what it does, its choices and a Reset,
//! and "Clear All Filters" at the top. Every click changes the shared
//! [`FilterState`] at once.

use crate::zoom::pt;
use std::path::PathBuf;

use card::filter::{ArtFilter, CardFilter, ColorMode, CostMode, LintFilter, RulesFilter};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{FilterState, TAB_FILE};
use crate::theme;

/// The colour toggles: letter, name, fill and text colour.
const COLORS: [(char, &str, u32, u32); 5] = [
    ('W', "White", 0xf8f6d8, 0x2a2a2a),
    ('U', "Blue", 0x0e68ab, 0xffffff),
    ('B', "Black", 0x3d3a36, 0xffffff),
    ('R', "Red", 0xd3202a, 0xffffff),
    ('G', "Green", 0x00733e, 0xffffff),
];
const RARITIES: [(&str, &str); 5] =
    [("common", "Common"), ("uncommon", "Uncommon"), ("rare", "Rare"), ("mythic", "Mythic"), ("special", "Special")];
/// The highest mana value the range steps to before "any".
const MANA_MAX: u32 = 16;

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

fn toggle(list: &mut Vec<String>, key: &str) {
    if let Some(ix) = list.iter().position(|item| item == key) {
        list.remove(ix);
    } else {
        list.push(key.to_string());
    }
}

/// A type word as a chip reads it.
fn type_label(word: &str) -> String {
    match word {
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

/// A choice that is on or off.
fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    colors: &theme::ThemeColors,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px_2p5()
        .h(pt(26.))
        .flex()
        .items_center()
        .rounded(pt(5.))
        .border_1()
        .text_size(theme::TEXT_UI_SIZE)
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
        chip(id, label, on, &colors).on_click(cx.listener(move |this, _, _, cx| this.change(&change, cx)))
    }

    /// A section: its header with a Reset while it filters, what it does,
    /// then its choices.
    fn section(
        &self,
        id: &'static str,
        title: &'static str,
        help: impl Into<SharedString>,
        active: bool,
        reset: impl Fn(&mut CardFilter) + 'static,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        div()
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
                                .on_click(cx.listener(move |this, _, _, cx| this.change(&reset, cx))),
                        )
                    }),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(help.into()))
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
            .child(self.chip("filters-multi", "Multicolour", filter.multicolor, |f| f.multicolor = !f.multicolor, cx))
            .child(self.chip("filters-colorless", "Colourless", filter.colorless, |f| f.colorless = !f.colorless, cx))
            .child(self.chip("filters-land", "Land", filter.land, |f| f.land = !f.land, cx));
        let mode = chips()
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .mr_1()
                    .child("Colours match"),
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
        let active = !filter.colors.is_empty() || filter.multicolor || filter.colorless || filter.land;
        self.section(
            "colour",
            "Colour",
            "By the mana cost. Including: any of the chosen colours; exactly: those colours and no others. \
             Multicolour, colourless and land add those cards.",
            active,
            |f| {
                f.colors.clear();
                f.color_mode = ColorMode::default();
                f.multicolor = false;
                f.colorless = false;
                f.land = false;
            },
            div().flex().flex_col().gap_3().child(dots).child(mode),
            cx,
        )
    }

    fn rarity_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, (key, label)) in RARITIES.into_iter().enumerate() {
            let on = filter.rarities.iter().any(|r| r == key);
            row = row.child(self.chip(("filters-rarity", ix), label, on, move |f| toggle(&mut f.rarities, key), cx));
        }
        self.section(
            "rarity",
            "Rarity",
            "Cards of any chosen rarity.",
            !filter.rarities.is_empty(),
            |f| f.rarities.clear(),
            row,
            cx,
        )
    }

    fn type_section(&self, filter: &CardFilter, words: &[&'static str], cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, word) in words.iter().copied().enumerate() {
            let on = filter.types.iter().any(|t| t == word);
            row = row.child(self.chip(
                ("filters-type", ix),
                type_label(word),
                on,
                move |f| toggle(&mut f.types, word),
                cx,
            ));
        }
        self.section(
            "type",
            "Card type",
            "Cards with any chosen word in their type line (a face's too) or that layout. Tokens, sagas, \
             double-faced cards and the like show once the set has one.",
            !filter.types.is_empty(),
            |f| f.types.clear(),
            row,
            cx,
        )
    }

    fn mana_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let min = filter.mana_min.unwrap_or(0);
        let max = filter.mana_max;
        let step = |id: &'static str,
                    label: &'static str,
                    enabled: bool,
                    change: fn(&mut CardFilter),
                    cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .outline()
                .small()
                .disabled(!enabled)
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
            .child(step(
                "filters-mv-min-down",
                "−",
                min > 0,
                |f| f.mana_min = f.mana_min.and_then(|n| n.checked_sub(1)).filter(|&n| n > 0),
                cx,
            ))
            .child(value(min.to_string()))
            .child(step(
                "filters-mv-min-up",
                "+",
                min < max.unwrap_or(MANA_MAX),
                |f| f.mana_min = Some(f.mana_min.unwrap_or(0) + 1),
                cx,
            ))
            .child(div().w(pt(12.)))
            .child(label("to"))
            .child(step(
                "filters-mv-max-down",
                "−",
                max.unwrap_or(MANA_MAX) > min,
                |f| f.mana_max = Some(f.mana_max.unwrap_or(MANA_MAX).saturating_sub(1)),
                cx,
            ))
            .child(value(max.map_or("any".into(), |n| n.to_string())))
            .child(step(
                "filters-mv-max-up",
                "+",
                max.is_some(),
                |f| f.mana_max = f.mana_max.map(|n| n + 1).filter(|&n| n < MANA_MAX),
                cx,
            ));
        self.section(
            "mana",
            "Mana value",
            "Cards whose mana value is in the range (lands and tokens count as 0).",
            filter.mana_min.is_some() || filter.mana_max.is_some(),
            |f| {
                f.mana_min = None;
                f.mana_max = None;
            },
            row,
            cx,
        )
    }

    fn costs_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let row = chips()
            .child(self.chip(
                "filters-costs-each",
                "Each face",
                filter.costs == CostMode::EachFace,
                |f| f.costs = CostMode::EachFace,
                cx,
            ))
            .child(self.chip(
                "filters-costs-card",
                "Card's mana cost only",
                filter.costs == CostMode::Card,
                |f| f.costs = CostMode::Card,
                cx,
            ));
        self.section(
            "costs",
            "Costs",
            "What card type, colour and mana value judge, and the overviews count. Each face: with a card type \
             chosen, an adventure, each half of a split card and each face of a modal double-faced card by its \
             own type and cost (one face must match them all). Card's mana cost only: each card once, by its \
             front's type and its own mana cost and mana value.",
            filter.costs != CostMode::default(),
            |f| f.costs = CostMode::default(),
            row,
            cx,
        )
    }

    fn rules_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, (value, tip)) in [
            (RulesFilter::Any, None),
            (RulesFilter::Has, Some("Rules text beyond flavour text, on any face")),
            (RulesFilter::Vanilla, Some("No rules text, only flavor text if any")),
            (RulesFilter::FrenchVanilla, Some("Only keyword abilities like Flying")),
        ]
        .into_iter()
        .enumerate()
        {
            let label = match value {
                RulesFilter::Vanilla => "Vanilla (none)",
                RulesFilter::FrenchVanilla => "French vanilla (keywords only)",
                value => value.label(),
            };
            let chip =
                self.chip(("filters-rules", ix), label, filter.rules_text == value, move |f| f.rules_text = value, cx);
            let chip = chip.debug_selector(move || format!("filters-rules-{ix}"));
            row = row.child(chip.when_some(tip, |el, tip| {
                el.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
            }));
        }
        self.section(
            "rules",
            "Rules text",
            "By the card's rules text (not flavour text, type line or P/T). Vanilla: none on any face. French \
             vanilla: only keyword abilities, Magic's or the set's, reminder text included. Has rules text: any face \
             has some.",
            filter.rules_text != RulesFilter::Any,
            |f| f.rules_text = RulesFilter::Any,
            row,
            cx,
        )
    }

    fn lint_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, (value, label)) in [
            (LintFilter::Any, "Any"),
            (LintFilter::Errors, "Has errors"),
            (LintFilter::Warnings, "Has warnings"),
            (LintFilter::Clean, "No issues"),
        ]
        .into_iter()
        .enumerate()
        {
            row =
                row.child(self.chip(("filters-lints", ix), label, filter.lints == value, move |f| f.lints = value, cx));
        }
        self.section(
            "lints",
            "Lints",
            "By the card's lint issues (rules, art and format checks). No issues allows suggestions.",
            filter.lints != LintFilter::Any,
            |f| f.lints = LintFilter::Any,
            row,
            cx,
        )
    }

    fn art_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, (value, label)) in
            [(ArtFilter::Any, "Any"), (ArtFilter::Has, "Has art"), (ArtFilter::Missing, "Missing art")]
                .into_iter()
                .enumerate()
        {
            row = row.child(self.chip(("filters-art", ix), label, filter.art == value, move |f| f.art = value, cx));
        }
        self.section(
            "art",
            "Art",
            "Whether the card has real art yet (a placeholder counts as missing).",
            filter.art != ArtFilter::Any,
            |f| f.art = ArtFilter::Any,
            row,
            cx,
        )
    }

    fn flag_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let row = chips()
            .child(self.chip("filters-flag-any", "Any", !filter.flagged, |f| f.flagged = false, cx))
            .child(self.chip("filters-flag-on", "Flagged", filter.flagged, |f| f.flagged = true, cx));
        self.section(
            "flag",
            "Review",
            format!(
                "Only the cards flagged for review (Card ▸ Flag for Review…, {}; `flag:` in the search box too).",
                crate::keys::label("secondary-shift-l")
            ),
            filter.flagged,
            |f| f.flagged = false,
            row,
            cx,
        )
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
            format!("{active} filter{} · {shown} of {total} cards show", if active == 1 { "" } else { "s" })
        };
        let sections = vec![
            self.colour_section(&filter, cx),
            self.rarity_section(&filter, cx),
            self.type_section(&filter, &words, cx),
            self.mana_section(&filter, cx),
            self.costs_section(&filter, cx),
            self.rules_section(&filter, cx),
            self.lint_section(&filter, cx),
            self.art_section(&filter, cx),
            self.flag_section(&filter, cx),
        ];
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
