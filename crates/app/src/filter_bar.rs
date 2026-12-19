//! The compact filter bar: every part of the card filter the Filters tab
//! has, for any view to embed. Its first row has Type ▾, the colour
//! toggles (with L for Land) with their match
//! mode and costs, and the rarities. "More filters ▾" opens a section with a row of its own per
//! other part ([`Place`]), its title on the left, drawn from the same criteria as the Filters tab
//! ([`crate::filters::criteria`]), so a new one shows here too. Closed
//! while a part only it shows filters, the toggle says so ("More filters
//! · 2 active") and lists them on hover. Then Clear and "n of N cards".
//!
//! Labels only: what a criterion or choice means is the Filters tab's
//! to say (`Criterion::help`, `Choice::tip`), never the bar's. The bar
//! changes the shared [`FilterState`], so every other view follows it;
//! whether More filters is open is kept there too, for every bar.

use card::filter::CardFilter;
use gpui_kit::component::button::Button;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(crate) mod row;
use crate::filters::FilterState;
use crate::filters::criteria::{Criterion, MAX_STEPS, MIN_STEPS};
use crate::theme;
use crate::zoom::pt;

/// Where the bar shows a criterion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the first row, whole.
    Row,
    /// In the first row, with the rest in More filters: every type word
    /// (Type ▾ picks one).
    RowAndMore,
    /// In More filters only.
    More,
}

pub fn place(criterion: Criterion) -> Place {
    match criterion {
        Criterion::Colour | Criterion::Rarity | Criterion::Costs => Place::Row,
        Criterion::CardType => Place::RowAndMore,
        Criterion::ManaValue | Criterion::RulesText | Criterion::Lints | Criterion::Art | Criterion::Review => {
            Place::More
        }
    }
}

/// What a control of More filters changes.
#[derive(Clone, Debug)]
pub enum Pick {
    Change(fn(&mut CardFilter)),
    /// Turns a type word on or off.
    Type(String),
}

impl Pick {
    fn apply(&self, filter: &mut CardFilter) {
        match self {
            Pick::Change(change) => change(filter),
            Pick::Type(word) => match filter.types.iter().position(|t| t == word) {
                Some(ix) => {
                    filter.types.remove(ix);
                }
                None => filter.types.push(word.to_string()),
            },
        }
    }
}

/// A control of More filters.
#[derive(Clone, Debug)]
pub enum Item {
    Chip {
        label: String,
        on: bool,
        pick: Pick,
    },
    /// A word or a value between controls: "from", "3", "any".
    Text(String),
    /// A − or + of the mana value range.
    Step {
        label: &'static str,
        enabled: bool,
        pick: Pick,
    },
}

/// A row of More filters: a criterion's title and its controls.
#[derive(Clone, Debug)]
pub struct Group {
    pub criterion: Criterion,
    pub items: Vec<Item>,
}

/// More filters' rows: every criterion not wholly in the first row.
/// `words` are the type words the set offers.
pub fn more_groups(filter: &CardFilter, words: &[&str]) -> Vec<Group> {
    Criterion::ALL
        .into_iter()
        .filter(|c| place(*c) != Place::Row)
        .map(|criterion| {
            let items = match criterion {
                // All in the row (`Place::Row`, left out above).
                Criterion::Colour => Vec::new(),
                Criterion::CardType => words
                    .iter()
                    .map(|&word| Item::Chip {
                        label: crate::filters::type_label(word),
                        on: filter.types.iter().any(|t| t == word),
                        pick: Pick::Type(word.to_owned()),
                    })
                    .collect(),
                Criterion::ManaValue => {
                    let step = |s: &crate::filters::criteria::Step| Item::Step {
                        label: s.label,
                        enabled: (s.can)(filter),
                        pick: Pick::Change(s.step),
                    };
                    vec![
                        step(&MIN_STEPS[0]),
                        Item::Text(filter.mana_min.unwrap_or(0).to_string()),
                        step(&MIN_STEPS[1]),
                        Item::Text("to".into()),
                        step(&MAX_STEPS[0]),
                        Item::Text(filter.mana_max.map_or("any".into(), |n| n.to_string())),
                        step(&MAX_STEPS[1]),
                    ]
                }
                Criterion::Rarity
                | Criterion::Costs
                | Criterion::RulesText
                | Criterion::Lints
                | Criterion::Art
                | Criterion::Review => criterion
                    .choices()
                    .iter()
                    .map(|c| Item::Chip { label: c.short.into(), on: (c.on)(filter), pick: Pick::Change(c.pick) })
                    .collect(),
            };
            Group { criterion, items }
        })
        .collect()
}

/// What filters that the first row doesn't show: "Rules text: Vanilla",
/// "Mana value: 2+".
pub fn hidden(filter: &CardFilter) -> Vec<String> {
    Criterion::ALL
        .into_iter()
        .filter_map(|criterion| match place(criterion) {
            Place::Row => None,
            Place::More => criterion.summary(filter),
            // Type ▾ names the types it filters by, any of them.
            Place::RowAndMore => None,
        })
        .collect()
}

/// The toggle's label: "More filters ▾", "More filters · 2 active ▾",
/// "Fewer filters ▴".
pub fn toggle_label(open: bool, hidden: usize) -> String {
    match (open, hidden) {
        (true, _) => "Fewer filters ▴".into(),
        (false, 0) => "More filters ▾".into(),
        (false, n) => format!("More filters · {n} active ▾"),
    }
}

/// The bar on `filters`, saying "`shown` of `total` cards"; `id` keeps a
/// page's elements apart (and names the debug selectors: `{id}-more`,
/// `{id}-more-{criterion}`, `{id}-more-{criterion}-{n}`, and the row's).
pub fn render<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    shown: usize,
    total: usize,
    cx: &mut Context<V>,
) -> Div {
    bar(id, filters, (shown, total), Layout::Page, cx)
}

/// Inside a panel or dialog that already has padding.
pub fn inset<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    counts: (usize, usize),
    cx: &mut Context<V>,
) -> Div {
    bar(id, filters, counts, Layout::Inset, cx)
}

enum Layout {
    Page,
    Inset,
    Sidebar,
}

/// The same controls in the narrow project dock, with labels above the choices.
pub fn sidebar<V: 'static>(filters: &Entity<FilterState>, cx: &mut Context<V>) -> Div {
    bar("tree-filter", filters, filters.read(cx).counts(), Layout::Sidebar, cx)
}

fn bar<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    (shown, total): (usize, usize),
    layout: Layout,
    cx: &mut Context<V>,
) -> Div {
    let narrow = matches!(layout, Layout::Sidebar);
    let side = crate::zoom::scaled(px(if matches!(layout, Layout::Page) { 24. } else { 8. }), cx);
    let colors = theme::colors(cx);
    let state = filters.read(cx);
    let filter = state.filter().clone();
    let open = state.more_open();
    let words = state.type_words().to_vec();
    let hidden = hidden(&filter);
    let filtered = !filter.is_empty();
    let marked = !open && !hidden.is_empty();
    let toggle = div()
        .id((id, 40usize))
        .debug_selector(move || format!("{id}-more"))
        .h(pt(20.))
        .px_1p5()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(pt(4.))
        .border_1()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .cursor_pointer()
        .when(marked, |el| {
            el.bg(Hsla { a: 0.18, ..colors.text_accent })
                .border_color(colors.text_accent)
                .text_color(colors.text)
                .child(div().size(pt(6.)).rounded_full().bg(colors.text_accent))
        })
        .when(!marked, |el| {
            el.border_color(colors.border_variant)
                .text_color(colors.text_muted)
                .hover(|el| el.bg(colors.ghost_element_hover))
        })
        .child(toggle_label(open, hidden.len()))
        // The one hover: which hidden filters are on.
        .when(marked, |el| {
            let list = hidden.join(", ");
            el.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(list.clone()).build(window, cx))
        })
        .on_click({
            let filters = filters.clone();
            move |_, _, cx| filters.update(cx, |state, cx| state.set_more_open(!open, cx))
        });
    // The filter row's controls without Mana value ▾: the range is in More
    // filters.
    let [types, colours, rarities] = row::controls(id, filters, cx);
    let first = row::row(side)
        .child(types)
        .child(colours)
        .child(rarities)
        .child(toggle)
        .when(filtered, |el| el.child(row::clear_button(id, filters)))
        .child(row::count(shown, total, filters, cx));
    // A row per criterion, on an inset panel as the Filters tab's sections
    // are (smaller, tighter).
    let more = open.then(|| {
        div().px(side).pb_1p5().child(
            div()
                .debug_selector(move || format!("{id}-more-panel"))
                .flex()
                .flex_col()
                .gap_1()
                .px_2()
                .py_1p5()
                .rounded(pt(6.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.panel_background)
                .children(
                    more_groups(&filter, &words.iter().map(String::as_str).collect::<Vec<_>>())
                        .into_iter()
                        .map(|group| render_group(id, group, filters, &colors, narrow)),
                ),
        )
    });
    div().flex().flex_col().bg(colors.editor_background).child(first).children(more)
}

fn render_group(
    id: &'static str,
    group: Group,
    filters: &Entity<FilterState>,
    colors: &theme::ThemeColors,
    narrow: bool,
) -> Div {
    let key = group.criterion.id();
    let change = {
        let filters = filters.clone();
        move |pick: Pick| {
            let filters = filters.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                filters.update(cx, |state, cx| state.change(|f| pick.apply(f), cx))
            }
        }
    };
    let name = SharedString::from(format!("{id}-more-{key}"));
    let items = group.items.into_iter().enumerate().map(|(ix, item)| match item {
        Item::Chip { label, on, pick } => crate::filters::chip((name.clone(), ix), label, on, true, colors)
            .debug_selector(move || format!("{id}-more-{key}-{ix}"))
            .on_click(change(pick))
            .into_any_element(),
        Item::Text(text) => div()
            .min_w(pt(16.))
            .flex()
            .justify_center()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .child(text)
            .into_any_element(),
        Item::Step { label, enabled, pick } => Button::new((name.clone(), ix))
            .label(label)
            .outline()
            .xsmall()
            .disabled(!enabled)
            .debug_selector(move || format!("{id}-more-{key}-{ix}"))
            .on_click(change(pick))
            .into_any_element(),
    });
    // Its title on the left; its controls wrap within the row (every type
    // word).
    div()
        .flex()
        .map(|el| if narrow { el.flex_col().gap_0p5() } else { el.flex_row().items_start().gap_2() })
        .debug_selector(move || format!("{id}-more-{key}"))
        .child(
            div()
                .flex_none()
                .w(pt(76.))
                .h(pt(20.))
                .flex()
                .items_center()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .child(group.criterion.title()),
        )
        .child(
            div()
                .when(!narrow, |el| el.flex_1())
                .min_w_0()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .children(items),
        )
}

#[cfg(test)]
mod tests {
    use super::{CardFilter, Criterion, Item, Place, hidden, more_groups, place, row, toggle_label};
    use card::filter::{ArtFilter, RulesFilter};

    #[test]
    fn every_criterion_is_in_the_row_or_more_filters() {
        let groups = more_groups(&CardFilter::default(), card::filter::MAIN_TYPES.as_slice());
        for criterion in Criterion::ALL {
            let in_more = groups.iter().any(|g| g.criterion == criterion);
            assert_eq!(in_more, place(criterion) != Place::Row, "{criterion:?}");
        }
        // Every plain criterion's choices, by their short labels.
        let rules = groups.iter().find(|g| g.criterion == Criterion::RulesText).unwrap();
        let labels: Vec<_> = rules
            .items
            .iter()
            .map(|i| match i {
                Item::Chip { label, .. } => label.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(labels, ["Any", "Has rules text", "Vanilla", "French vanilla"]);
    }

    #[test]
    fn hidden_filters_are_counted_and_listed() {
        let mut filter = CardFilter { colors: "U".into(), rarities: vec!["rare".into()], ..Default::default() };
        assert!(hidden(&filter).is_empty(), "the row shows these");
        assert_eq!(toggle_label(false, 0), "More filters ▾");
        filter.rules_text = RulesFilter::Vanilla;
        assert_eq!(hidden(&filter), ["Rules text: Vanilla"]);
        assert_eq!(toggle_label(false, 1), "More filters · 1 active ▾");
        filter.art = ArtFilter::Missing;
        filter.land = true;
        assert_eq!(hidden(&filter), ["Rules text: Vanilla", "Art: Missing art"], "Land is the row's L pip");
        // Mana value is in More filters only.
        let mv = CardFilter { mana_min: Some(3), mana_max: Some(3), ..Default::default() };
        assert_eq!(hidden(&mv), ["Mana value: 3–3"]);
        assert_eq!(toggle_label(true, 3), "Fewer filters ▴");
    }

    #[test]
    fn more_filters_change_the_filter_as_the_filters_tab_does() {
        let mut filter = CardFilter::default();
        let pick = |filter: &CardFilter, criterion: Criterion, ix: usize| {
            let group = more_groups(filter, &["creature", "token"]).into_iter().find(|g| g.criterion == criterion);
            match &group.unwrap().items[ix] {
                Item::Chip { pick, .. } | Item::Step { pick, .. } => pick.clone(),
                Item::Text(_) => panic!("text"),
            }
        };
        pick(&filter, Criterion::CardType, 1).apply(&mut filter);
        pick(&filter, Criterion::CardType, 0).apply(&mut filter);
        assert_eq!(filter.types, ["token", "creature"]);
        pick(&filter, Criterion::ManaValue, 2).apply(&mut filter);
        pick(&filter, Criterion::ManaValue, 2).apply(&mut filter);
        pick(&filter, Criterion::ManaValue, 4).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(2), Some(15)));
        // Land is the row's L pip.
        assert!(more_groups(&filter, &[]).iter().all(|g| g.criterion != Criterion::Colour));
        row::toggle_colour(&mut filter, 'L');
        assert!(filter.land && row::colour_on(&filter, 'L'));
    }

    /// Labels only: no criterion's help, no choice's tooltip, and the row's
    /// pills without their explanations.
    #[test]
    fn the_bar_shows_no_help_text() {
        let mut filter = CardFilter { land: true, rules_text: RulesFilter::Vanilla, ..Default::default() };
        filter.types = vec!["creature".into()];
        let mut texts: Vec<String> = Vec::new();
        for group in more_groups(&filter, card::filter::MAIN_TYPES.as_slice()) {
            texts.push(group.criterion.title().into());
            for item in group.items {
                texts.push(match item {
                    Item::Chip { label, .. } | Item::Text(label) => label,
                    Item::Step { label, .. } => label.into(),
                });
            }
        }
        texts.extend(hidden(&filter));
        texts.push(toggle_label(false, 2));
        let helps: Vec<String> = Criterion::ALL
            .into_iter()
            .map(Criterion::help)
            .chain(Criterion::ALL.iter().flat_map(|c| c.choices()).filter_map(|c| c.tip.map(String::from)))
            .collect();
        for text in &texts {
            assert!(text.len() <= 40, "more than a label: {text}");
            assert!(!helps.contains(text), "help: {text}");
            assert!(!text.contains(". ") && !text.ends_with('.'), "a sentence: {text}");
        }
    }
}
