//! The compact filter bar: every part of the card filter the Filters tab
//! has, for any view to embed. Its first row has Type ▾, a deck
//! collection's Set ▾ ([`sets`]), the color
//! toggles (with L for Land) with their match
//! mode and costs, and the rarities. "More filters ▾" opens a section with a row of its own per
//! other part ([`Place`]), its title on the left, drawn from the same criteria as the Filters tab
//! ([`crate::filters::criteria`]), so a new one shows here too. Closed
//! while a part only it shows filters, the toggle says so ("More filters
//! · 2 active") and lists them on hover. Then Clear and "n of N cards".
//!
//! Labels only: what a criterion or choice means is the Filters tab's
//! to say (`Criterion::help`, `Choice::tip`), never the bar's; only the
//! color match mode explains itself on hover (Exactly, the default). The bar
//! changes the shared [`FilterState`], so every other view follows it;
//! whether More filters is open is kept there too, for every bar.

use card::filter::CardFilter;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(crate) mod row;
mod sets;
use crate::filters::FilterState;
use crate::filters::criteria::{self, Criterion, MANA_CHOICES};
use crate::zoom::pt;
use crate::{dropdown, theme};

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
        Criterion::Colour | Criterion::Rarity | Criterion::Set | Criterion::Costs => Place::Row,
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
    /// Sets the mana value range's low end ([`criteria::set_mana_min`]).
    ManaMin(Option<u32>),
    /// Sets its high end ([`criteria::set_mana_max`]).
    ManaMax(Option<u32>),
}

impl Pick {
    fn apply(&self, filter: &mut CardFilter) {
        match self {
            Pick::Change(change) => change(filter),
            Pick::Type(word) => filter.toggle_type(word),
            Pick::ManaMin(min) => criteria::set_mana_min(filter, *min),
            Pick::ManaMax(max) => criteria::set_mana_max(filter, *max),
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
    /// A word between controls: "to".
    Text(String),
    /// A dropdown showing the current value (an end of the mana value
    /// range): its choices' labels, which is ticked, and what each does.
    Select {
        label: String,
        choices: Vec<(String, bool, Pick)>,
    },
}

/// A mana value select's choices, as `(label, value)`: 0 to 6, where the
/// low end's 0 is no bound, and Any for the high end. A value beyond 6
/// (from a saved filter) is listed too, so it shows as itself.
pub fn mana_choices(low: bool, current: Option<u32>) -> Vec<(String, Option<u32>)> {
    let mut choices: Vec<_> = MANA_CHOICES.map(|n| (n.to_string(), Some(n).filter(|&n| n > 0 || !low))).collect();
    let at = choices.len();
    if !low {
        choices.push(("Any".into(), None));
    }
    if let Some(n) = current.filter(|n| !MANA_CHOICES.contains(n)) {
        choices.insert(at, (n.to_string(), Some(n)));
    }
    choices
}

/// The select for one end of the mana value range, on `current`.
fn mana_select(low: bool, current: Option<u32>) -> Item {
    // A saved low end of 0 is no bound.
    let current = if low { current.filter(|&n| n > 0) } else { current };
    let choices = mana_choices(low, current);
    let label = choices.iter().find(|(_, v)| *v == current).map_or_else(String::new, |(l, _)| l.clone());
    let choices = choices
        .into_iter()
        .map(|(l, v)| (l, v == current, if low { Pick::ManaMin(v) } else { Pick::ManaMax(v) }))
        .collect();
    Item::Select { label, choices }
}

/// The mana value range's controls, "[0 ▾] to [Any ▾]": the bar's, and the
/// Filters tab's.
pub(crate) fn mana_range(filter: &CardFilter) -> [Item; 3] {
    [mana_select(true, filter.mana_min), Item::Text("to".into()), mana_select(false, filter.mana_max)]
}

/// A click that makes `pick` on `filters`.
fn picks(filters: &Entity<FilterState>, pick: Pick) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let filters = filters.clone();
    move |_, _, cx| filters.update(cx, |state, cx| state.change(|f| pick.apply(f), cx))
}

/// An [`Item::Select`] drawn: the Filters tab's size, or with `small` the
/// bar's. Its debug selector is `selector`, its choices' `{selector}-{n}`.
pub(crate) fn select(
    id: impl Into<ElementId>,
    selector: String,
    label: String,
    choices: Vec<(String, bool, Pick)>,
    small: bool,
    filters: &Entity<FilterState>,
) -> AnyElement {
    let filters = filters.clone();
    let button = Button::new(id).label(label).outline().dropdown_caret(true);
    let button = if small { button.xsmall() } else { button.small() };
    button
        .debug_selector({
            let selector = selector.clone();
            move || selector
        })
        .dropdown_menu(move |mut menu, _, _| {
            for (n, (label, on, pick)) in choices.iter().enumerate() {
                let selector = selector.clone();
                menu = menu.item(
                    dropdown::tagged_choice(label.clone(), *on, move || format!("{selector}-{n}"))
                        .on_click(picks(&filters, pick.clone())),
                );
            }
            menu
        })
        .into_any_element()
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
                Criterion::Colour | Criterion::Set => Vec::new(),
                Criterion::CardType => words
                    .iter()
                    .map(|&word| Item::Chip {
                        label: crate::filters::type_label(word),
                        on: filter.types.iter().any(|t| t == word),
                        pick: Pick::Type(word.to_owned()),
                    })
                    .collect(),
                Criterion::ManaValue => mana_range(filter).into(),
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

/// What the bar's count says: "`shown` of `total` cards", and, where a
/// card has several printings (a collection's Cards overview showing one
/// of each), "· `printings`" of them shown, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub shown: usize,
    pub total: usize,
    pub printings: Option<(usize, usize)>,
}

impl Count {
    /// "812 of 31,204 cards · 3,110 printings"; with every card shown,
    /// "31,204 cards · 92,110 printings".
    pub fn text(&self) -> String {
        let cards = format!("{} of {} cards", grouped(self.shown), grouped(self.total));
        match self.printings {
            None => cards,
            Some((shown, total)) if shown == total && self.shown == self.total => {
                format!("{} · {}", counted(self.total, "card"), counted(total, "printing"))
            }
            Some((shown, _)) => format!("{cards} · {}", counted(shown, "printing")),
        }
    }
}

/// "1 printing", "3,110 printings".
fn counted(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        n => format!("{} {what}s", grouped(n)),
    }
}

/// `n` with a comma between thousands: "92,110".
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The bar on `filters`, saying "`shown` of `total` cards"; `id` keeps a
/// page's elements apart (and names the debug selectors: `{id}-more`,
/// `{id}-more-{criterion}`, `{id}-more-{criterion}-{n}`, a select's
/// choices `{id}-more-{criterion}-{n}-{choice}`, and the row's).
pub fn render<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    shown: usize,
    total: usize,
    cx: &mut Context<V>,
) -> Div {
    bar(id, filters, Count { shown, total, printings: None }, None, Layout::Page, cx)
}

/// [`render`] saying `count`, with `extra` (a page's own toggle) before it.
pub fn render_with<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    count: Count,
    extra: Option<AnyElement>,
    cx: &mut Context<V>,
) -> Div {
    bar(id, filters, count, extra, Layout::Page, cx)
}

/// Inside a panel or dialog that already has padding.
pub fn inset<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    (shown, total): (usize, usize),
    cx: &mut Context<V>,
) -> Div {
    bar(id, filters, Count { shown, total, printings: None }, None, Layout::Inset, cx)
}

enum Layout {
    Page,
    Inset,
    Sidebar,
}

/// The same controls in the narrow project dock, with labels above the choices.
pub fn sidebar<V: 'static>(filters: &Entity<FilterState>, cx: &mut Context<V>) -> Div {
    let (shown, total) = filters.read(cx).counts();
    bar("tree-filter", filters, Count { shown, total, printings: None }, None, Layout::Sidebar, cx)
}

fn bar<V: 'static>(
    id: &'static str,
    filters: &Entity<FilterState>,
    count: Count,
    extra: Option<AnyElement>,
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
    let mut groups = more_groups(&filter, &words.iter().map(String::as_str).collect::<Vec<_>>());
    groups.retain(|group| state.offers(group.criterion));
    let choose_sets = !state.sets().is_empty();
    // Set and collection bars can replay searches; saved draft pools can't.
    let has_history = state.agent.is_some();
    let hidden = hidden(&filter);
    let filtered = !filter.is_empty() || state.ai.is_some();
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
        .when(choose_sets, |el| el.child(sets::SetSelect { id, filters: filters.clone() }))
        .child(colours)
        .child(rarities)
        .child(toggle)
        .when(has_history, |el| {
            el.child(div().id((id, 41usize)).child(crate::filters::recent_filters(filters, narrow)))
        })
        .when(filtered, |el| el.child(row::clear_button(id, filters)))
        .child(row::count(count, extra, filters, cx));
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
                .children(groups.into_iter().map(|group| render_group(id, group, filters, &colors, narrow))),
        )
    });
    div()
        .flex()
        .flex_col()
        .bg(colors.editor_background)
        .child(first)
        .children(crate::filters::search_bar(id, filters, side, narrow, cx))
        .children(more)
}

fn render_group(
    id: &'static str,
    group: Group,
    filters: &Entity<FilterState>,
    colors: &theme::ThemeColors,
    narrow: bool,
) -> Div {
    let key = group.criterion.id();
    let name = SharedString::from(format!("{id}-more-{key}"));
    let items = group.items.into_iter().enumerate().map(|(ix, item)| match item {
        Item::Chip { label, on, pick } => crate::filters::chip((name.clone(), ix), label, on, true, colors)
            .debug_selector(move || format!("{id}-more-{key}-{ix}"))
            .on_click(picks(filters, pick))
            .into_any_element(),
        Item::Text(text) => div()
            .min_w(pt(16.))
            .flex()
            .justify_center()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .child(text)
            .into_any_element(),
        Item::Select { label, choices } => {
            select((name.clone(), ix), format!("{id}-more-{key}-{ix}"), label, choices, true, filters)
        }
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
    use super::{
        CardFilter, Count, Criterion, Item, Pick, Place, grouped, hidden, mana_choices, more_groups, place, row,
        toggle_label,
    };
    use card::filter::{ArtFilter, RulesFilter};

    #[test]
    fn the_count_says_cards_and_printings_in_thousands() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(92_110), "92,110");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(Count { shown: 5, total: 7, printings: None }.text(), "5 of 7 cards");
        assert_eq!(Count { shown: 92_110, total: 92_110, printings: None }.text(), "92,110 of 92,110 cards");
        let all = Count { shown: 31_204, total: 31_204, printings: Some((92_110, 92_110)) };
        assert_eq!(all.text(), "31,204 cards · 92,110 printings");
        let some = Count { shown: 812, total: 31_204, printings: Some((3_110, 92_110)) };
        assert_eq!(some.text(), "812 of 31,204 cards · 3,110 printings");
        let one = Count { shown: 1, total: 3, printings: Some((1, 5)) };
        assert_eq!(one.text(), "1 of 3 cards · 1 printing");
        assert_eq!(Count { shown: 1, total: 1, printings: Some((1, 1)) }.text(), "1 card · 1 printing");
    }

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
                Item::Chip { pick, .. } => pick.clone(),
                _ => panic!("not a chip"),
            }
        };
        pick(&filter, Criterion::CardType, 1).apply(&mut filter);
        pick(&filter, Criterion::CardType, 0).apply(&mut filter);
        assert_eq!(filter.types, ["token", "creature"]);
        Pick::ManaMin(Some(2)).apply(&mut filter);
        Pick::ManaMax(Some(4)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(2), Some(4)));
        // Land is the row's L pip.
        assert!(more_groups(&filter, &[]).iter().all(|g| g.criterion != Criterion::Colour));
        row::toggle_colour(&mut filter, 'L');
        assert!(filter.land && row::colour_on(&filter, 'L'));
    }

    /// The mana value selects: what each shows and offers, and what a pick
    /// does to the other end.
    fn selects(filter: &CardFilter) -> [(String, Vec<String>, Option<usize>); 2] {
        let group = more_groups(filter, &[]).into_iter().find(|g| g.criterion == Criterion::ManaValue).unwrap();
        assert!(matches!(&group.items[1], Item::Text(t) if t == "to"), "{:?}", group.items);
        [0, 2].map(|ix| match &group.items[ix] {
            Item::Select { label, choices } => (
                label.clone(),
                choices.iter().map(|(l, ..)| l.clone()).collect(),
                choices.iter().position(|(_, on, _)| *on),
            ),
            other => panic!("not a select: {other:?}"),
        })
    }

    #[test]
    fn mana_value_ends_are_selects_from_0_to_6_and_any() {
        let mut filter = CardFilter::default();
        let [(min, min_choices, min_on), (max, max_choices, max_on)] = selects(&filter);
        assert_eq!((min.as_str(), max.as_str()), ("0", "Any"));
        assert_eq!(min_choices, ["0", "1", "2", "3", "4", "5", "6"]);
        assert_eq!(max_choices, ["0", "1", "2", "3", "4", "5", "6", "Any"]);
        assert_eq!((min_on, max_on), (Some(0), Some(7)), "0 and Any are ticked");
        // Picking each end.
        Pick::ManaMin(Some(2)).apply(&mut filter);
        Pick::ManaMax(Some(5)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(2), Some(5)));
        let [(min, _, min_on), (max, _, max_on)] = selects(&filter);
        assert_eq!((min.as_str(), max.as_str(), min_on, max_on), ("2", "5", Some(2), Some(5)));
        assert_eq!(hidden(&filter), ["Mana value: 2–5"]);
        // Any and 0 are no bound.
        Pick::ManaMax(None).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(2), None));
        Pick::ManaMin(None).apply(&mut filter);
        assert!(filter.is_empty());
        Pick::ManaMax(Some(0)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (None, Some(0)), "0 is a real high end");
        assert_eq!(hidden(&filter), ["Mana value: 0–0"]);
    }

    #[test]
    fn a_mana_value_end_past_the_other_takes_it_along() {
        let mut filter = CardFilter { mana_min: Some(2), mana_max: Some(3), ..Default::default() };
        Pick::ManaMin(Some(5)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(5), Some(5)));
        Pick::ManaMax(Some(1)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(1), Some(1)));
        Pick::ManaMax(Some(0)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (None, Some(0)), "a low end of 0 is none");
        // Within the range, the other end stays.
        let mut filter = CardFilter { mana_min: Some(2), mana_max: Some(6), ..Default::default() };
        Pick::ManaMin(Some(4)).apply(&mut filter);
        Pick::ManaMax(Some(4)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(4), Some(4)));
    }

    #[test]
    fn a_mana_value_beyond_6_shows_as_itself() {
        // From a saved filter: listed after 6, and ticked.
        let filter = CardFilter { mana_min: Some(8), mana_max: Some(11), ..Default::default() };
        let [(min, min_choices, min_on), (max, max_choices, max_on)] = selects(&filter);
        assert_eq!((min.as_str(), max.as_str()), ("8", "11"));
        assert_eq!(min_choices.last().map(String::as_str), Some("8"));
        assert_eq!(max_choices[6..], ["6", "11", "Any"]);
        assert_eq!((min_on, max_on), (Some(7), Some(7)));
        assert_eq!(mana_choices(true, Some(3)).len(), 7, "nothing added within 0–6");
        // A pick from 0–6 below it moves the low end down with it.
        let mut filter = filter;
        Pick::ManaMax(Some(4)).apply(&mut filter);
        assert_eq!((filter.mana_min, filter.mana_max), (Some(4), Some(4)));
        // A saved low end of 0 shows as 0, not as a value of its own.
        let zero = CardFilter { mana_min: Some(0), ..Default::default() };
        let [(min, min_choices, min_on), _] = selects(&zero);
        assert_eq!((min.as_str(), min_choices.len(), min_on), ("0", 7, Some(0)));
    }

    /// Labels only: no criterion's help and no choice's tooltip (the color
    /// match mode's own is `row::color_mode_tip`).
    #[test]
    fn the_bar_shows_no_help_text() {
        let mut filter = CardFilter { land: true, rules_text: RulesFilter::Vanilla, ..Default::default() };
        filter.types = vec!["creature".into()];
        let mut texts: Vec<String> = Vec::new();
        for group in more_groups(&filter, card::filter::MAIN_TYPES.as_slice()) {
            texts.push(group.criterion.title().into());
            for item in group.items {
                match item {
                    Item::Chip { label, .. } | Item::Text(label) => texts.push(label),
                    Item::Select { label, choices } => {
                        texts.push(label);
                        texts.extend(choices.into_iter().map(|(l, ..)| l));
                    }
                }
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
