//! The Creature overview and the Mana cost overview: the set's creatures
//! (power, toughness, the P/T grid, stats by mana value) or its mana
//! costs (curve, pip intensity, generic against coloured mana, X, cost
//! shapes) beside its goal preset's real cards (`card::compare`), at
//! their real counts. Each is a virtual row of the file tree under
//! `set.toml`, beside Cards overview and Issues, with a tab of its own;
//! no file ([`Kind::tab_file`] is only a name). The filter row at the top
//! is Cards overview's, on the same shared card filter
//! ([`crate::filter_bar`]). A mana value bar filters Cards
//! overview to those cards and opens it; any other bar or cell lists its
//! cards under its chart, a click on one opening its tab.

mod charts;
mod creatures;
mod mana;

use std::path::{Path, PathBuf};

use card::compare::{Comparison, Selection};
use card::filter::CardFilter;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::filters::FilterState;
use crate::set_cards::SetCards;
use crate::set_overview::{CardsFocus, OverviewEvent};
use crate::theme;
use crate::zoom::pt;

/// Which overview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Creatures,
    ManaCosts,
}

impl Kind {
    /// Its tab path: no file, the file tree's row.
    pub fn tab_file(self) -> &'static str {
        match self {
            Kind::Creatures => ".mtg/creatures",
            Kind::ManaCosts => ".mtg/mana-costs",
        }
    }

    /// The overview whose [`Kind::tab_file`] is `rel`.
    pub fn of_tab_file(rel: &str) -> Option<Kind> {
        [Kind::Creatures, Kind::ManaCosts].into_iter().find(|kind| kind.tab_file() == rel)
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Creatures => "Creature overview",
            Kind::ManaCosts => "Mana cost overview",
        }
    }
}

/// A set card the page can list: its file and name (as the app lists it,
/// [`crate::card_names`]).
pub(crate) struct Listed {
    pub path: PathBuf,
    pub name: String,
}

pub struct CompareView {
    kind: Kind,
    set_cards: Entity<SetCards>,
    filters: Entity<FilterState>,
    path: PathBuf,
    /// The filter (and search) as last applied.
    applied: CardFilter,
    /// The comparison, as the cards and filter last were.
    comparison: Option<Comparison>,
    /// The same with the filter's types left out, for the Mana cost
    /// overview's type summary (its share of the cards shown).
    untyped: Option<Comparison>,
    /// Whether the set has goals of its own (`goals.toml`, or `[targets]`).
    has_goals: bool,
    /// The set's cards by the ids `comparison` has.
    listed: Vec<Listed>,
    /// How many cards the filter lets through, of how many.
    shown: usize,
    total: usize,
    /// The bar or cell whose cards are listed under its chart.
    selection: Option<Selection>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for CompareView {}

impl CompareView {
    pub fn new(kind: Kind, set_cards: Entity<SetCards>, filters: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        let subscriptions = vec![
            cx.observe(&set_cards, |this: &mut Self, _, cx| this.recompute(cx)),
            cx.observe(&filters, |this: &mut Self, filters, cx| {
                if filters.read(cx).with_search() != this.applied {
                    this.recompute(cx);
                } else {
                    // The shared bar expanded or its available types changed.
                    cx.notify();
                }
            }),
        ];
        let mut view = Self {
            kind,
            set_cards,
            filters,
            path: root.join(kind.tab_file()),
            applied: CardFilter::default(),
            comparison: None,
            untyped: None,
            has_goals: true,
            listed: Vec::new(),
            shown: 0,
            total: 0,
            selection: None,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        view.recompute(cx);
        view
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[cfg(test)]
    pub fn comparison(&self) -> Option<&Comparison> {
        self.comparison.as_ref()
    }

    /// The Mana cost overview's summary of the type the filter picks.
    #[cfg(test)]
    pub fn type_summary_shown(&self) -> Option<card::compare::types::TypeSummary> {
        self.comparison.as_ref().map(|comparison| self.type_summary(comparison))
    }

    /// How many cards the filter lets through, of how many.
    #[cfg(test)]
    pub fn counts(&self) -> (usize, usize) {
        (self.shown, self.total)
    }

    /// Compares the cards the filter lets through with the goal's.
    fn recompute(&mut self, cx: &mut Context<Self>) {
        self.applied = self.filters.read(cx).with_search();
        let set_cards = self.set_cards.read(cx);
        let report = set_cards.report();
        self.has_goals = report.has_targets;
        let preset = report.targets.preset;
        let mut listed = Vec::new();
        let mut cards = Vec::new();
        let untyped_filter = self.applied.untyped();
        let summarised = self.kind == Kind::ManaCosts && !self.applied.types.is_empty();
        let mut untyped = Vec::new();
        let names = crate::card_names::locale(&set_cards.project().read(cx).set);
        self.total = 0;
        for (ix, (path, cached)) in set_cards.in_order().enumerate() {
            self.total += 1;
            if summarised && untyped_filter.matches(&cached.card, cached.facts()) {
                untyped.push((ix, &cached.card));
            }
            if self.applied.matches(&cached.card, cached.facts()) {
                cards.push((listed.len(), &cached.card));
                listed.push(Listed { path: path.clone(), name: names.name(&cached.card).to_string() });
            }
        }
        self.shown = listed.len();
        self.comparison = Some(Comparison::new(cards, &self.applied, preset));
        self.untyped = summarised.then(|| Comparison::new(untyped, &untyped_filter, preset));
        self.listed = listed;
        cx.notify();
    }

    /// Lists `selection`'s cards, or stops listing them when it was.
    pub(crate) fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.selection = if self.selection.as_ref() == Some(&selection) { None } else { Some(selection) };
        cx.notify();
    }

    /// Filters Cards overview to the cards of mana value column `v` (and
    /// creatures, on the Creature overview) and opens it.
    pub(crate) fn open_cards_at(&mut self, v: usize, creatures: bool, cx: &mut Context<Self>) {
        self.filters.update(cx, |state, cx| {
            state.change(
                |filter| {
                    let last = card::stats::CURVE_MAX as u32;
                    let v = v as u32;
                    filter.mana_min = Some(v);
                    filter.mana_max = (v < last).then_some(v);
                    if creatures {
                        filter.types = vec!["creature".into()];
                    }
                },
                cx,
            )
        });
        cx.emit(OverviewEvent::OpenCards(CardsFocus::Filter));
    }

    /// The heading: the title, what it's compared with, the legend.
    fn render_heading(&self, comparison: &Comparison, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let note =
            |text: String| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text);
        let side = crate::zoom::scaled(px(24.), cx);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px(side)
            .pt_4()
            .pb_1()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_baseline()
                    .gap_x_3()
                    .child(
                        div()
                            .text_size(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .child(self.kind.title()),
                    )
                    .child(div().text_color(colors.text_muted).child(comparison.heading())),
            )
            .child(charts::legend(&colors))
            .when(!self.has_goals, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(note(
                            "No goals yet, so this compares with a typical set. Pick goals on the set page:".into(),
                        ))
                        .child(
                            Button::new("compare-edit-goals")
                                .label("Edit Goals")
                                .outline()
                                .xsmall()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::EditGoals))),
                        ),
                )
            })
            .when(!comparison.unfiltered.is_empty(), |el| {
                el.child(note(format!(
                    "Only your cards are filtered by {}; the goal's cards can't be.",
                    comparison.unfiltered.join(", ")
                )))
            })
    }

    /// The cards `selection` stands for, under its chart: each name opens
    /// the card.
    pub(crate) fn render_selection(&self, owns: impl Fn(&Selection) -> bool, cx: &mut Context<Self>) -> Option<Div> {
        let selection = self.selection.as_ref().filter(|s| owns(s))?;
        let comparison = self.comparison.as_ref()?;
        let colors = theme::colors(cx);
        let ids = selection.ours(comparison);
        let names = ids.iter().filter_map(|id| self.listed.get(*id)).enumerate().map(|(ix, listed)| {
            let path = listed.path.clone();
            div()
                .id(("compare-card", ix))
                .px_1p5()
                .py_0p5()
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border_variant)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Open(path.clone()))))
                .child(listed.name.clone())
        });
        let title = match ids.len() {
            0 => format!("{}: none of your cards", selection.label()),
            1 => format!("{}: 1 card", selection.label()),
            n => format!("{}: {n} cards", selection.label()),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_muted)
                        .child(title)
                        .child(
                            div()
                                .id("compare-unselect")
                                .cursor_pointer()
                                .text_color(colors.text_placeholder)
                                .hover(|el| el.text_color(colors.text))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.selection = None;
                                    cx.notify();
                                }))
                                .child("✕"),
                        ),
                )
                .child(div().flex().flex_row().flex_wrap().gap_1().children(names)),
        )
    }

    /// The text of an empty page.
    fn render_empty(&self, text: &'static str, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        div().p_6().text_color(colors.text_placeholder).child(text)
    }
}

impl Render for CompareView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let Some(comparison) = self.comparison.clone() else {
            return div().id("compare-view").size_full().bg(colors.editor_background);
        };
        let row = crate::filter_bar::render("compare-filter", &self.filters, self.shown, self.total, cx);
        let body = match self.kind {
            Kind::Creatures => self.render_creatures(&comparison, cx),
            Kind::ManaCosts => self.render_mana_costs(&comparison, cx),
        };
        let side = crate::zoom::scaled(px(24.), cx);
        div()
            .id("compare-view")
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(self.render_heading(&comparison, cx))
            .child(div().id("compare-filter-scroll").max_h(relative(0.55)).min_h_0().overflow_y_scroll().child(row))
            .child(
                div()
                    .id("compare-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().px(side).pt_2().pb_6().child(body)),
            )
    }
}

#[cfg(test)]
mod tests;
