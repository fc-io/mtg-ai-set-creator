//! Pick order: the set's cards as its drafts rank them
//! (`card::draft::ranking`), as a table that sorts by its headings or as a
//! grid of cards, with the card views' filter bar and a search. A card
//! keeps the set's rank however the page is sorted or filtered. The filter
//! is this page's own: the editor's isn't touched, and Limited's workspace
//! remembers it beside its tabs ([`DraftView::keep_order_filter`]).
//!
//! The rankings are worked out once for the history as it is
//! ([`PickOrder::ranks`]), and only the rows in view are drawn.
use super::review::{rank_figures, rank_score, shown_filter, tie_breaks};
use super::{pages::*, *};
use crate::cards_view::grid::{card_width_for, columns_for, resize_rows};
use crate::filters::{FilterState, Kept};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use ranking::Row;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

/// What the star means, and what isn't counted.
pub(super) const SAMPLE: &str =
    "* Small sample. Forced picks and closed or excluded drafts don’t count. Revisions are scored separately.";

/// What a heading sorts by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Rank,
    Card,
    Score,
    Picks,
    Average,
    First,
    Main,
}

impl Column {
    /// Whether the first click sorts from the largest. The best rank first
    /// is the page's own order, so that heading starts with the worst.
    fn down(self) -> bool {
        !matches!(self, Column::Card | Column::Average)
    }

    /// What `r` is sorted by; `None` where the table has a dash, and for
    /// [`Column::Card`], by name.
    fn value(self, r: &Row, place: usize, filter: Filter) -> Option<f64> {
        match self {
            Column::Card => None,
            Column::Rank => Some(place as f64),
            // The pick order's own precision: closer scores are level.
            Column::Score => (filter != Filter::Both || r.human > 0).then(|| (r.score * 1e9).round()),
            Column::Picks => Some(r.picked as f64),
            Column::Average => (r.picked > 0).then_some(r.average),
            Column::First => Some(r.first as f64),
            Column::Main => (r.built > 0).then(|| r.played as f64 / r.built as f64),
        }
    }
}

/// `places` in `rows` by `sort` (its column, and whether from the largest):
/// a dash last either way, ties in the pick order.
fn sorted(
    places: &mut [usize],
    rows: &[Row],
    filter: Filter,
    (column, down): (Column, bool),
    name: impl Fn(&Row) -> String,
) {
    let turned = |order: Ordering| if down { order.reverse() } else { order };
    if column == Column::Card {
        let names: Vec<String> = rows.iter().map(|r| name(r).to_lowercase()).collect();
        return places.sort_by(|&a, &b| turned(names[a].cmp(&names[b])));
    }
    let value = |place: usize| column.value(&rows[place], place, filter);
    places.sort_by(|&a, &b| match (value(a), value(b)) {
        (Some(a), Some(b)) => turned(a.total_cmp(&b)),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
}

pub(super) struct PickOrder {
    /// The heading sorted by, and whether from the largest; `None`: the
    /// pick order.
    sort: Option<(Column, bool)>,
    /// Cards, not the table.
    cards: bool,
    filters: Option<Entity<FilterState>>,
    /// Where the filter is remembered; `None`: nowhere.
    kept: Option<Kept>,
    search: Option<Entity<InputState>>,
    /// The rankings worked out since the history was read.
    ranks: RefCell<Vec<(Filter, Rc<Vec<Row>>)>>,
    /// The places in the ranking shown, in order; `None`: to work out.
    shown: Option<Rc<Vec<usize>>>,
    /// Show the next from its top: they are others, or in another order.
    top: bool,
    list: ListState,
    columns: usize,
    card_width: Pixels,
    _subscriptions: Vec<Subscription>,
}

impl Default for PickOrder {
    fn default() -> Self {
        Self {
            sort: None,
            cards: false,
            filters: None,
            kept: None,
            search: None,
            ranks: Default::default(),
            shown: None,
            top: true,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            columns: 1,
            card_width: crate::cards_view::CARD_WIDTH,
            _subscriptions: vec![],
        }
    }
}

impl PickOrder {
    /// The cards or their names may be others: what shows is worked out
    /// again, where it was scrolled to.
    pub(super) fn forget(&mut self) {
        self.shown = None;
    }

    /// The history was read again.
    pub(super) fn forget_ranks(&mut self) {
        self.ranks.borrow_mut().clear();
        self.forget();
    }

    /// Another order or other cards: from the top.
    pub(super) fn show_top(&mut self) {
        self.top = true;
        self.forget();
    }

    pub(super) fn ranks(&self, filter: Filter, rank: impl FnOnce() -> Vec<Row>) -> Rc<Vec<Row>> {
        if let Some((_, rows)) = self.ranks.borrow().iter().find(|(f, _)| *f == filter) {
            return rows.clone();
        }
        let rows = Rc::new(rank());
        self.ranks.borrow_mut().push((filter, rows.clone()));
        rows
    }

    /// A click on `column`'s heading: by it, then the other way, then the
    /// pick order again.
    pub(super) fn sort_by(&mut self, column: Column) {
        let first = column.down();
        self.sort = match self.sort {
            // The other way is the pick order.
            Some((Column::Rank, _)) if column == Column::Rank => None,
            Some((by, down)) if by == column => (down == first).then_some((column, !first)),
            _ => Some((column, first)),
        };
        self.show_top();
    }
}

/// The columns' widths.
const RANK: f32 = 48.;
const NUMBER: f32 = 80.;
const REVISION: f32 = 64.;
const TIES: f32 = 230.;
const NAME: f32 = 190.;
const COLUMN_GAP: f32 = 10.;

fn line() -> Div {
    div().w_full().flex().flex_row().items_center().gap(pt(COLUMN_GAP)).px_6()
}
fn number(width: f32) -> Div {
    div().flex_none().w(pt(width)).flex().justify_end().whitespace_nowrap()
}
fn name_cell() -> Div {
    div().flex_1().min_w(pt(NAME))
}
fn ties_cell() -> Div {
    div().flex_1().min_w(pt(TIES)).text_size(theme::TEXT_UI_SM_SIZE)
}

impl DraftView {
    /// The places in the ranking shown, in order: worked out if need be.
    pub(super) fn order_shown(&mut self, cx: &mut Context<Self>) -> Rc<Vec<usize>> {
        if let Some(shown) = &self.order.shown {
            return shown.clone();
        }
        let source = shown_filter(self.filter);
        let rows = self.ranked(source);
        let filter = self.order.filters.as_ref().map(|state| state.read(cx).with_search()).unwrap_or_default();
        let facts = card::filter::Facts::default();
        let mut places: Vec<usize> =
            (0..rows.len()).filter(|&place| filter.matches(self.row_card(&rows[place]), facts)).collect();
        if let Some(sort) = self.order.sort {
            sorted(&mut places, &rows, source, sort, |r| self.row_name(r));
        }
        let shown = Rc::new(places);
        self.order.shown = Some(shown.clone());
        shown
    }

    /// Remembers the page's filter in `kept`, and begins with the one there:
    /// before the page first draws.
    pub(crate) fn keep_order_filter(&mut self, kept: Kept) {
        self.order.kept = Some(kept);
    }

    /// The page's filter, once it has drawn.
    #[cfg(test)]
    pub(crate) fn order_filter(&self) -> Option<Entity<FilterState>> {
        self.order.filters.clone()
    }

    /// The filter and the search box, made as the page first draws, and the
    /// types the ranked cards have to choose from.
    fn order_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<FilterState> {
        let filters = match &self.order.filters {
            Some(filters) => filters.clone(),
            None => {
                let kept = self.order.kept.clone();
                let filters = cx.new(|_| FilterState::of_drafts(kept));
                let input =
                    cx.new(|cx| InputState::new(window, cx).placeholder("Search names, type lines and rules text"));
                let follow = cx.observe(&filters, |v, _, cx| {
                    v.order.show_top();
                    cx.notify();
                });
                let typed = cx.subscribe(&input, |v, input, event: &InputEvent, cx| {
                    if let (InputEvent::Change, Some(filters)) = (event, v.order.filters.clone()) {
                        let words = input.read(cx).value().to_string();
                        filters.update(cx, |filters, cx| filters.set_search(words, false, cx));
                    }
                });
                self.order._subscriptions = vec![follow, typed];
                self.order.search = Some(input);
                self.order.filters = Some(filters.clone());
                filters
            }
        };
        if self.order.shown.is_none() {
            let rows = self.ranked(shown_filter(self.filter));
            let words = card::filter::type_words(rows.iter().map(|r| self.row_card(r)));
            let words: Vec<String> = words.into_iter().map(str::to_owned).collect();
            filters.update(cx, |state, cx| {
                let counts = state.counts();
                state.set_facts(&words, counts, cx);
            });
        }
        filters
    }

    /// Tells the list what it has now, at the page's width.
    fn order_laid_out(&mut self, count: usize, again: bool, window: &Window, cx: &App) {
        let zoom = crate::zoom::get(cx);
        let width = self.room(window).width / zoom;
        let columns = if self.order.cards { columns_for(width) } else { 1 };
        let card_width = card_width_for(width) * zoom;
        let len = count.div_ceil(columns);
        let order = &mut self.order;
        if std::mem::take(&mut order.top) {
            order.list.reset(len);
        } else if again || order.columns != columns || order.card_width != card_width {
            resize_rows(&order.list, len);
            order.list.remeasure();
        }
        (order.columns, order.card_width) = (columns, card_width);
    }

    pub(super) fn pick_order_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let filters = self.order_filters(window, cx);
        let again = self.order.shown.is_none();
        let shown = self.order_shown(cx);
        self.order_laid_out(shown.len(), again, window, cx);
        let colors = theme::colors(cx);
        let total = self.ranked(shown_filter(self.filter)).len();
        let ranks = self.unread.is_none() && total > 0;

        let mut head = stack().px_6().pt_4().pb_2();
        if let Some(error) = &self.error {
            head = head.child(div().text_color(colors.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            head = head.child(div().text_color(colors.text_accent).child(self.notice.clone()));
        }
        head = head.child(ui::page_heading("Pick order", self.set.name.clone(), cx));
        head = match self.unread_panel(cx) {
            Some(unread) => head.child(unread),
            None => head.child(self.order_controls(ranks, cx)),
        };
        if self.unread.is_none() && !ranks {
            let none = "No picks to compare for this group yet. Picks count as soon as they’re saved.";
            head = head.child(note(none, cx));
        }
        if ranks {
            head = head.children(
                self.order.search.as_ref().map(|input| div().max_w(pt(420.)).child(Input::new(input).small())),
            );
        }
        // Never so tall, with More filters open, that no card shows.
        let tallest = self.room(window).height * 0.6;
        let head = div().id("order-top").flex_none().max_h(tallest).overflow_y_scroll().child(head);
        let head = head
            .when(ranks, |el| el.child(crate::filter_bar::render("order-filter", &filters, shown.len(), total, cx)));
        let page = div().flex_1().min_w_0().min_h_0().h_full().flex().flex_col().child(head);
        if !ranks {
            return page;
        }
        if shown.is_empty() {
            let none = "No card matches the filter.";
            return page.child(div().px_6().py_4().text_color(colors.text_placeholder).child(none));
        }
        let rows = list(self.order.list.clone(), cx.processor(|v, ix, window, cx| v.order_item(ix, window, cx)));
        let rows = div().flex_1().min_h_0().w_full().child(rows.size_full());
        if self.order.cards {
            return page.child(rows);
        }
        let narrowest = self.table_width();
        let table = div().h_full().w_full().min_w(pt(narrowest)).flex().flex_col();
        let table = table.child(self.order_headings(cx)).child(rows);
        // A narrower pane scrolls sideways.
        page.child(div().id("order-wide").flex_1().min_h_0().w_full().overflow_x_scroll().child(table))
    }

    /// Whose picks, how it is shown, the copy and what the order means.
    fn order_controls(&self, ranks: bool, cx: &Context<Self>) -> Div {
        let filter = shown_filter(self.filter);
        let controls = stack().child(self.source_switch(cx));
        if !ranks {
            return controls;
        }
        let shape = |id: &'static str, label: &'static str, cards: bool| {
            button(cx, id, label, self.order.cards == cards, move |v, _| {
                if v.order.cards != cards {
                    v.order.cards = cards;
                    v.order.top = true;
                }
                Ok(())
            })
            .test_support()
        };
        let copy = button(cx, "copy-rank", "Copy pick order", false, |v, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(v.order_text()));
            v.notice = "Ranking copied.".into();
            Ok(())
        });
        let meaning = if filter == Filter::Both {
            "Completed human drafts come first. Ties go to unfinished human drafts, then completed LLM drafts, then \
             unfinished LLM drafts."
        } else {
            "This view combines finished and unfinished picks for one group. Early picks count more."
        };
        controls
            .child(
                row()
                    .child(shape("order-table", "Table", false))
                    .child(shape("order-cards", "Cards", true))
                    .child(copy.test_support())
                    .child(note("New Booster drafts use the combined order by default.", cx)),
            )
            .child(note(meaning, cx))
            .child(note(format!("{SAMPLE} Double-click a card to edit it."), cx))
    }

    /// The whole pick order as text, whatever is filtered or sorted by.
    fn order_text(&self) -> String {
        let filter = shown_filter(self.filter);
        let rows = self.ranked(filter);
        let line =
            |(i, r): (usize, &Row)| format!("{}\t{}\t{}\t{}", i + 1, r.name, rank_score(r, filter, 1), r.revision);
        rows.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
    }

    /// Whether the table has a column for what breaks ties.
    fn ties_shown(&self) -> bool {
        shown_filter(self.filter) == Filter::Both
    }

    fn table_width(&self) -> f32 {
        let ties = if self.ties_shown() { TIES + COLUMN_GAP } else { 0. };
        // The numbers, the gaps between the columns, and the sides.
        RANK + NAME + 5. * NUMBER + REVISION + 7. * COLUMN_GAP + ties + 48.
    }

    fn order_heading(&self, label: &'static str, column: Option<Column>, cx: &Context<Self>) -> AnyElement {
        let c = theme::colors(cx);
        let mark = match self.order.sort {
            Some((by, down)) if Some(by) == column => Some(if down { "▼" } else { "▲" }),
            _ => None,
        };
        let el = div()
            .id(SharedString::from(format!("order-by-{label}")))
            .flex()
            .items_center()
            .gap_1()
            .whitespace_nowrap()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(if mark.is_some() { c.text } else { c.text_muted })
            .child(label)
            .children(mark);
        match column {
            Some(column) => {
                el.cursor_pointer().hover(|el| el.text_color(c.text)).on_click(cx.listener(move |v, _, _, cx| {
                    v.order.sort_by(column);
                    cx.notify();
                }))
            }
            None => el,
        }
        .test_support()
        .into_any_element()
    }

    fn order_headings(&self, cx: &Context<Self>) -> Div {
        let heading = |label, column| self.order_heading(label, column, cx);
        // Picks, of the offers with a real choice.
        let picks = heading("Picks/offers", Some(Column::Picks));
        line()
            .flex_none()
            .py_1p5()
            .border_b_1()
            .border_color(theme::colors(cx).border)
            .child(number(RANK).child(heading("Rank", Some(Column::Rank))))
            .child(name_cell().child(heading("Card", Some(Column::Card))))
            .child(number(NUMBER).child(heading("Score", Some(Column::Score))))
            .child(number(NUMBER).child(picks))
            .child(number(NUMBER).child(heading("Avg. pick", Some(Column::Average))))
            .child(number(NUMBER).child(heading("First picks", Some(Column::First))))
            .child(number(NUMBER).child(heading("Main deck", Some(Column::Main))))
            .when(self.ties_shown(), |el| el.child(ties_cell().child(heading("Ties broken by", None))))
            .child(number(REVISION).child(heading("Revision", None)))
    }

    fn order_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.ranked(shown_filter(self.filter));
        let Some(shown) = self.order.shown.clone() else { return div().into_any_element() };
        if !self.order.cards {
            let Some(&place) = shown.get(ix) else { return div().into_any_element() };
            return self.order_row(&rows[place], place, cx);
        }
        let first = ix * self.order.columns;
        let places = shown.get(first..(first + self.order.columns).min(shown.len())).unwrap_or_default();
        let gap = crate::zoom::scaled(px(12.), cx);
        let line = div().flex().flex_row().items_start().gap(gap).px(crate::zoom::scaled(px(24.), cx)).pb(gap);
        let cards: Vec<_> = places.iter().map(|&place| self.order_card(&rows[place], place, window, cx)).collect();
        line.children(cards).into_any_element()
    }

    /// `el`, drawn for the ranked card `stem`: a double-click opens it, as
    /// its menu does.
    fn opens(&self, el: Stateful<Div>, stem: &str, cx: &Context<Self>) -> AnyElement {
        let open = |v: &mut Self, stem: &str, cx: &mut Context<Self>| {
            v.error = v.open_card(stem, cx).err().map(|e| format!("{e:#}"));
            cx.notify();
        };
        let (clicked, chosen, this) = (stem.to_owned(), stem.to_owned(), cx.entity().downgrade());
        el.cursor_pointer()
            .hover(|el| el.bg(theme::colors(cx).ghost_element_hover))
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    open(v, &clicked, cx);
                }
            }))
            .test_support()
            .context_menu(move |menu, _, _| {
                let (this, stem) = (this.clone(), chosen.clone());
                menu.item(PopupMenuItem::new("Edit Card").on_click(move |_, _, cx| {
                    this.update(cx, |v, cx| open(v, &stem, cx)).ok();
                }))
            })
            .into_any_element()
    }

    fn order_row(&self, r: &Row, place: usize, cx: &Context<Self>) -> AnyElement {
        let c = theme::colors(cx);
        let filter = shown_filter(self.filter);
        let dash = |some: bool, text: String| match some {
            true => div().child(text),
            false => div().text_color(c.text_placeholder).child("—"),
        };
        let ties = tie_breaks(r, filter).join(" · ");
        let el = line()
            .id(("order-row", place))
            .min_h(pt(30.))
            .border_b_1()
            .border_color(c.border_variant)
            .child(number(RANK).text_color(c.text_muted).child((place + 1).to_string()))
            .child(name_cell().truncate().child(format!(
                "{}{}",
                self.row_name(r),
                if r.provisional { " *" } else { "" }
            )))
            .child(number(NUMBER).child(dash(filter != Filter::Both || r.human > 0, rank_score(r, filter, 0))))
            .child(number(NUMBER).child(format!("{} / {}", r.picked, r.offered)))
            .child(number(NUMBER).child(dash(r.picked > 0, format!("{:.1}", r.average))))
            .child(number(NUMBER).child(dash(r.first > 0, r.first.to_string())))
            .child(number(NUMBER).child(dash(r.built > 0, format!("{} / {}", r.played, r.built))))
            .when(self.ties_shown(), |el| {
                let cell = ties_cell().id(("order-ties", place)).truncate().text_color(c.text_muted);
                let whole = ties.clone();
                let cell = cell.when(!ties.is_empty(), |el| {
                    el.tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
                });
                el.child(cell.child(ties))
            })
            .child(number(REVISION).child(note(r.revision[..r.revision.len().min(6)].to_owned(), cx)));
        self.opens(el, &r.stem, cx)
    }

    fn order_card(&self, r: &Row, place: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let filter = shown_filter(self.filter);
        let slot = self.image_slot(format!("order:{}:{}", r.stem, r.revision));
        let width = self.order.card_width;
        let image = crate::card_image::play::view(self.row_card(r), &self.set, &self.root, width, slot, window, cx);
        let figures = rank_figures(r, filter);
        let rank = format!("{}{}", place + 1, if r.provisional { " *" } else { "" });
        let el = div()
            .id(("order-card", place))
            .p_1()
            .rounded(pt(10.))
            .child(image)
            .child(
                div()
                    .pt_1()
                    .flex()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(rank))
                    .child(note(format!("{} · {}/{}", rank_score(r, filter, 0), r.picked, r.offered), cx)),
            )
            .tooltip(move |window, cx| Tooltip::new(figures.clone()).build(window, cx));
        self.opens(el, &r.stem, cx)
    }
}

#[cfg(test)]
#[path = "pick_order_tests.rs"]
mod tests;
