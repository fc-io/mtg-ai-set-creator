//! The Filters tab, laid out as the Settings tab: a section per part of
//! the card filter ([`Criterion`]: color, rarity, card type, set (a deck
//! collection's), mana value, costs, rules text, lints, art, review),
//! each with a header, a line on what it does, its choices and a Reset,
//! and "Clear All Filters" at the top. Every click changes the shared
//! [`FilterState`] at once.

use crate::zoom::pt;
use std::path::PathBuf;

use card::filter::{CardFilter, ColorMode};
use card::play::SetChoice;
use card::stats::ColorGroup;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::criteria::Criterion;
use super::{FilterState, TAB_FILE};
use crate::filter_bar::{self, Item};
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
    /// The name of the deck collection whose filter it is; none for a set's.
    collection: Option<String>,
    state: Entity<FilterState>,
    _subscription: Subscription,
}

impl FiltersView {
    pub fn new(
        root: &std::path::Path,
        collection: Option<String>,
        state: Entity<FilterState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self { path: root.join(TAB_FILE), collection, state, _subscription: subscription }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Its tab's title: a collection's says whose it is.
    pub fn title(&self) -> SharedString {
        match &self.collection {
            Some(name) => format!("{name} · Filters").into(),
            None => "Filters".into(),
        }
    }

    /// Its collection's folder is `root` now, and its name `name`.
    pub fn set_collection(&mut self, root: &std::path::Path, name: String, cx: &mut Context<Self>) {
        self.path = root.join(TAB_FILE);
        self.collection = Some(name);
        cx.notify();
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

    /// A chip per set of the collection, as Set ▾ of the bar lists them.
    fn set_section(&self, filter: &CardFilter, sets: &[SetChoice], cx: &mut Context<Self>) -> AnyElement {
        let mut row = chips();
        for (ix, set) in sets.iter().enumerate() {
            let (on, code) = (filter.sets.contains(&set.code), set.code.clone());
            let selector = format!("filters-set-{code}");
            row = row.child(
                self.chip(("filters-set", ix), set.label(), on, move |f| f.toggle_set(&code), cx)
                    .debug_selector(move || selector.clone()),
            );
        }
        self.section(Criterion::Set, filter, row, cx)
    }

    /// "From [0 ▾] to [Any ▾]": the compact bar's selects
    /// ([`filter_bar::mana_range`]), at the tab's size.
    fn mana_section(&self, filter: &CardFilter, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let word = |text: String| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text).into_any_element()
        };
        let mut row = chips().gap_2().child(word("From".into()));
        for (ix, item) in filter_bar::mana_range(filter).into_iter().enumerate() {
            row = row.child(match item {
                Item::Select { label, choices } => {
                    let selector = format!("filters-mana-{ix}");
                    filter_bar::select(("filters-mana", ix), selector, label, choices, false, &self.state)
                }
                Item::Text(text) | Item::Chip { label: text, .. } => word(text),
            });
        }
        self.section(Criterion::ManaValue, filter, row, cx)
    }
}

impl Render for FiltersView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let state = self.state.read(cx);
        let filter = state.filter().clone();
        let words = state.type_words().to_vec();
        let sets = state.sets().to_vec();
        let (shown, total) = state.counts();
        let active = filter.active_groups().len() + usize::from(state.ai.is_some());
        let filters = crate::ui::count(active, "filter", "filters");
        let status = match (active, total) {
            // A collection's cards are counted once its overview reads them.
            (0, 0) if self.collection.is_some() => "No filter".into(),
            (_, 0) if self.collection.is_some() => filters,
            (0, _) => format!("No filter: all {total} cards show"),
            _ => format!("{filters} · {shown} of {total} cards show"),
        };
        let about = match self.collection {
            Some(_) => "For this deck collection's Cards overview.".to_owned(),
            None => format!(
                "For every card view: the file tree's cards (other files stay) and the set overview. Go to File \
                 ({}), print runs and printing always use every card.",
                crate::keys::label("secondary-p")
            ),
        };
        // A section per criterion, in their order.
        let sections: Vec<AnyElement> = Criterion::shown(!sets.is_empty())
            .map(|criterion| match criterion {
                Criterion::Colour => self.colour_section(&filter, cx),
                Criterion::CardType => self.type_section(&filter, &words, cx),
                Criterion::Set => self.set_section(&filter, &sets, cx),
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
                .child(div().pb_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(about))
                .child(super::semantic::section(&self.state, cx))
                .children(sections),
        )
    }
}
