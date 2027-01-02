//! A collection's Collection overview: a table with a row per deck, in
//! every folder of its `decks/`, of what the app counts of it
//! ([`DeckFacts`], as the agent is told): the main deck's size against the
//! usual minimum, the sideboard, lands, creatures, the mana curve, the
//! spells by color, and what it doesn't respect. A deck that doesn't read
//! has a row saying why. A click on a row opens the deck; one on a heading
//! sorts by it.
//!
//! The decks are read off the main thread, again whenever the workspace
//! reads the library ([`DecksOverview::reload`]) and when a card of them
//! changed. Their cards are the collection's shared pool's
//! (`crate::shared_pool`), with the other sets they name read here.
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use card::decks::{MAX_SIDEBOARD, MIN_MAIN, base_of, dir_of};
use card::play::{Library, Pool, deck_key};
use card::stats::ColorGroup;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::deck_view::{DeckFacts, deck_codes};
use crate::shared_pool::{self, SharedPool};
use crate::theme;
use crate::ui::{self, note, stack};
use crate::zoom::pt;

/// Its tab's path in the collection's folder: no file, a name only.
pub const TAB_FILE: &str = ".mtg/decks-overview";
/// How often an overview that shows looks for changed cards of the sets
/// its decks name beside the format's (the format's are its shared pool's).
const POLL: Duration = Duration::from_secs(3);
/// The table's width at least: a narrower pane scrolls sideways.
const MIN_WIDTH: f32 = 840.;
/// The tallest bar of a deck's curve.
const BAR: f32 = 20.;
/// The colors [`DeckFacts::colors`] counts, in its order.
const COLORS: [(ColorGroup, &str); 6] = [
    (ColorGroup::White, "W"),
    (ColorGroup::Blue, "U"),
    (ColorGroup::Black, "B"),
    (ColorGroup::Red, "R"),
    (ColorGroup::Green, "G"),
    (ColorGroup::Colorless, "C"),
];

/// What a heading sorts by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Name,
    Main,
    Sideboard,
    Lands,
    Creatures,
    Colors,
}

/// A deck of the table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub key: String,
    pub name: String,
    /// Its folder in `decks/`, `""` for `decks/` itself.
    pub folder: String,
    /// What is counted of it, or why it doesn't read.
    pub facts: Result<DeckFacts, String>,
}

impl Row {
    /// What the deck doesn't respect, in a few words; [`Self::problems`] has
    /// it whole.
    pub(crate) fn checks(&self) -> Vec<String> {
        let Ok(facts) = &self.facts else { return Vec::new() };
        let (short, over) = (facts.main < MIN_MAIN, facts.sideboard > MAX_SIDEBOARD);
        let mut said = Vec::new();
        if short {
            said.push(format!("{} short", ui::count(MIN_MAIN - facts.main, "card", "cards")));
        }
        if over {
            said.push(format!("sideboard {} over", facts.sideboard - MAX_SIDEBOARD));
        }
        if !facts.illegal.is_empty() {
            said.push(format!("{} not legal", facts.illegal.len()));
        }
        // The hints have a line for each size said above.
        let others = facts.hints.len().saturating_sub(usize::from(short) + usize::from(over));
        if others > 0 {
            said.push(format!("{} to check", others));
        }
        said
    }

    fn problems(&self) -> Vec<String> {
        let Ok(facts) = &self.facts else { return Vec::new() };
        facts.illegal.iter().map(|illegal| illegal.message.clone()).chain(facts.hints.iter().cloned()).collect()
    }

    /// Orders two decks that read by `column`.
    fn by(column: Column, a: &DeckFacts, b: &DeckFacts) -> Ordering {
        match column {
            Column::Name => Ordering::Equal,
            Column::Main => a.main.cmp(&b.main),
            Column::Sideboard => a.sideboard.cmp(&b.sideboard),
            Column::Lands => a.lands.cmp(&b.lands),
            Column::Creatures => a.creatures.cmp(&b.creatures),
            Column::Colors => color_order(a).cmp(&color_order(b)),
        }
    }
}

/// One color, then two, …, each in WUBRG order; colorless and no spells last.
fn color_order(facts: &DeckFacts) -> (usize, Vec<usize>) {
    let held: Vec<usize> = (0..5).filter(|&i| facts.colors[i] > 0).collect();
    match (held.len(), facts.colors[5]) {
        (0, 0) => (7, held),
        (0, _) => (6, held),
        (n, _) => (n, held),
    }
}

/// `rows` by `sort` (its column, and whether from the largest): decks that
/// don't read last, except by name; ties as they were.
pub(crate) fn sorted(rows: &mut [Row], sort: Option<(Column, bool)>) {
    let Some((column, down)) = sort else { return };
    let turned = |order: Ordering| if down { order.reverse() } else { order };
    rows.sort_by(|a, b| match (column, &a.facts, &b.facts) {
        (Column::Name, ..) => turned(a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        (_, Ok(a), Ok(b)) => turned(Row::by(column, a, b)),
        (_, a, b) => a.is_err().cmp(&b.is_err()),
    });
}

/// A collection's decks as read from its files.
struct Read {
    name: String,
    error: Option<String>,
    rows: Vec<Row>,
    extras: Arc<Pool>,
    /// The codes of the sets the decks name.
    named: Vec<String>,
}

/// Reads the collection in `folder`, its decks summed up against `base`
/// (its format's cards, shared) and the other sets they name: those of
/// `had` as they are, the rest read.
fn read(library: &Library, folder: &str, base: Arc<Pool>, had: Arc<Pool>) -> Read {
    let (sets, _) = library.sets();
    let collection = library.collection(folder).ok();
    let sets = sets.for_format(collection.as_ref().map(|c| &c.format));
    let decks: Vec<_> = card::decks::stems(&library.collection_dir(folder))
        .into_iter()
        .map(|stem| {
            let key = deck_key(folder, &stem);
            let deck = library.deck(&key).map_err(|err| format!("{err:#}"));
            (stem, key, deck)
        })
        .collect();
    // As a deck's own tab: the format's sets and those the decks name.
    let mut named: Vec<String> =
        decks.iter().filter_map(|(_, _, deck)| deck.as_ref().ok()).flat_map(deck_codes).collect();
    named.sort();
    named.dedup();
    let format = collection.as_ref().map(|collection| collection.format.sets.as_slice()).unwrap_or_default();
    let codes: Vec<String> = named.iter().filter(|code| !format.contains(code)).cloned().collect();
    let extras = match had.codes() == codes && !had.is_stale(&sets) {
        true => had,
        false => Arc::new(had.reload(&sets, &codes)),
    };
    let pool = if codes.is_empty() { base } else { Arc::new(base.with(&extras)) };
    let rows = decks.into_iter().map(|(stem, key, deck)| {
        let name = deck.as_ref().map(|deck| deck.name.trim().to_owned()).unwrap_or_default();
        Row {
            name: if name.is_empty() { base_of(&stem).to_owned() } else { name },
            folder: dir_of(&stem).to_owned(),
            facts: deck.map(|deck| DeckFacts::of(&key, &deck, &sets, &pool, collection.as_ref())),
            key,
        }
    });
    Read {
        rows: rows.collect(),
        name: collection.as_ref().map_or_else(|| folder.to_owned(), |collection| collection.name.clone()),
        error: collection.as_ref().and_then(|collection| collection.problem().map(str::to_owned)),
        extras,
        named,
    }
}

/// Open the deck with this key.
pub(crate) struct OpenDeck(pub(crate) String);

pub struct DecksOverview {
    library: Library,
    folder: String,
    path: PathBuf,
    name: String,
    error: Option<String>,
    /// In the sidebar's order.
    rows: Vec<Row>,
    /// The collection's cards, and the pool they were last summed up
    /// against (the whole one).
    shared: Entity<SharedPool>,
    base: Option<Arc<Pool>>,
    /// The other sets the decks name, read here.
    extras: Arc<Pool>,
    /// The codes of the sets its decks name, as last read.
    named: Vec<String>,
    /// It waits for the collection's pool to be read, or read again.
    waiting: bool,
    sort: Option<(Column, bool)>,
    loaded: bool,
    loading: Option<Task<()>>,
    polling: Option<Task<()>>,
    drawn: Option<std::time::Instant>,
    _shared: Subscription,
    /// Tests only: how many times it read its decks.
    #[cfg(test)]
    pub(crate) reloads: usize,
}

impl EventEmitter<OpenDeck> for DecksOverview {}

impl DecksOverview {
    pub(crate) fn new(library: Library, folder: &str, cx: &mut Context<Self>) -> Self {
        let shared = shared_pool::of(&library, folder, cx);
        let mut view = Self {
            path: library.collection_dir(folder).join(TAB_FILE),
            name: library.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name),
            library,
            folder: folder.to_owned(),
            error: None,
            rows: Vec::new(),
            _shared: Self::observe(&shared, cx),
            shared,
            base: None,
            extras: Arc::new(Pool::default()),
            named: Vec::new(),
            waiting: false,
            sort: None,
            loaded: false,
            loading: None,
            polling: None,
            drawn: None,
            #[cfg(test)]
            reloads: 0,
        };
        view.reload(cx);
        view
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The collection's cards its decks were last summed up against.
    #[cfg(test)]
    pub(crate) fn pool(&self) -> Option<Arc<Pool>> {
        self.base.clone()
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    pub(crate) fn collection_name(&self) -> &str {
        &self.name
    }

    /// Reads the decks again once the shared pool it waits for is read,
    /// or when it has new cards of a set they name.
    fn observe(shared: &Entity<SharedPool>, cx: &mut Context<Self>) -> Subscription {
        cx.observe(shared, |this, shared, cx| {
            let shared = shared.read(cx);
            let Some(pool) = shared.complete().filter(|_| !shared.busy()).cloned() else { return };
            let named = |base: &Arc<Pool>| {
                let mut changed = pool.read_since(base).into_iter().chain(base.read_since(&pool));
                changed.any(|code| this.named.contains(&code))
            };
            match &this.base {
                _ if this.waiting => this.reload(cx),
                Some(base) if Arc::ptr_eq(base, &pool) => {}
                Some(base) if !named(base) => this.base = Some(pool),
                _ => this.reload(cx),
            }
        })
    }

    /// The collection's folder is `new` now.
    pub(crate) fn refolder(&mut self, new: &str, cx: &mut Context<Self>) {
        self.folder = new.to_owned();
        if self.shared.read(cx).folder() != new {
            self.shared = shared_pool::of(&self.library, new, cx);
            self._shared = Self::observe(&self.shared, cx);
        }
        self.path = self.library.collection_dir(new).join(TAB_FILE);
        self.name = self.library.collection(new).map_or_else(|_| new.to_owned(), |collection| collection.name);
        self.reload(cx);
        cx.notify();
    }

    /// Reads the decks again, off the main thread, once the collection's
    /// cards are read.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        let shared = self.shared.read(cx);
        // What a read under way brings is newer: the decks are read after it.
        self.waiting = shared.busy() || shared.complete().is_none();
        let Some(base) = shared.complete().cloned().filter(|_| !self.waiting) else { return };
        #[cfg(test)]
        {
            self.reloads += 1;
        }
        self.base = Some(base.clone());
        let (library, folder, extras) = (self.library.clone(), self.folder.clone(), self.extras.clone());
        let task = cx.background_spawn(async move { read(&library, &folder, base, extras) });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = task.await;
            this.update(cx, |this, cx| {
                (this.name, this.error, this.rows, this.extras) = (read.name, read.error, read.rows, read.extras);
                this.named = read.named;
                (this.loaded, this.loading) = (true, None);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Looks for changed cards while it shows.
    fn start_polling(&mut self, cx: &mut Context<Self>) {
        if self.polling.is_some() {
            return;
        }
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(check) = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let showing = this.drawn.is_some_and(|drawn| now.saturating_duration_since(drawn) < POLL * 2);
                    let named = !this.extras.codes().is_empty();
                    (showing && named && this.loading.is_none()).then(|| (this.extras.clone(), this.library.clone()))
                }) else {
                    break;
                };
                let Some((pool, library)) = check else { continue };
                let stale = cx.background_spawn(async move { pool.is_stale(&library.sets().0) }).await;
                if stale {
                    this.update(cx, |this, cx| this.reload(cx)).ok();
                }
            }
        }));
    }

    /// The decks in the order shown.
    pub(crate) fn shown(&self) -> Vec<Row> {
        let mut rows = self.rows.clone();
        sorted(&mut rows, self.sort);
        rows
    }

    /// A click on `column`'s heading: by it (a name from A, a number from the
    /// largest), then the other way, then as the sidebar has them.
    pub(crate) fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        let first = !matches!(column, Column::Name | Column::Colors);
        self.sort = match self.sort {
            Some((by, down)) if by == column => (down == first).then_some((column, !first)),
            _ => Some((column, first)),
        };
        cx.notify();
    }

    /// "3 decks · 1 under 60 cards · 1 can't be read".
    pub(crate) fn summary(&self) -> String {
        let of = |is: &dyn Fn(&Row) -> bool| self.rows.iter().filter(|row| is(row)).count();
        let small = of(&|row| row.facts.as_ref().is_ok_and(|facts| facts.main < MIN_MAIN));
        let broken = of(&|row| row.facts.is_err());
        let mut said = vec![ui::count(self.rows.len(), "deck", "decks")];
        if small > 0 {
            said.push(format!("{small} under {MIN_MAIN} cards"));
        }
        if broken > 0 {
            said.push(format!("{broken} can't be read"));
        }
        said.join(" · ")
    }

    fn heading(&self, label: &'static str, column: Option<Column>, cx: &Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let mark = match self.sort {
            Some((by, down)) if Some(by) == column => Some(if down { "▼" } else { "▲" }),
            _ => None,
        };
        let el = div()
            .id(label)
            .debug_selector(move || format!("decks-heading {label}"))
            .flex()
            .items_center()
            .gap_1()
            .whitespace_nowrap()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(if mark.is_some() { c.text } else { c.text_muted })
            .child(label)
            .children(mark);
        match column {
            Some(column) => el
                .cursor_pointer()
                .hover(|el| el.text_color(c.text))
                .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx))),
            None => el,
        }
    }

    fn headings(&self, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        line()
            .flex_none()
            .py_1p5()
            .border_b_1()
            .border_color(c.border)
            .child(name_cell().child(self.heading("Deck", Some(Column::Name), cx)))
            .child(number_cell(MAIN).child(self.heading("Main deck", Some(Column::Main), cx)))
            .child(number_cell(COUNT).child(self.heading("Sideboard", Some(Column::Sideboard), cx)))
            .child(number_cell(COUNT).child(self.heading("Lands", Some(Column::Lands), cx)))
            .child(number_cell(COUNT).child(self.heading("Creatures", Some(Column::Creatures), cx)))
            .child(cell(CURVE).child(self.heading("Mana curve", None, cx)))
            .child(cell(SPELLS).child(self.heading("Spells by color", Some(Column::Colors), cx)))
            .child(checks_cell().child(self.heading("Checks", None, cx)))
    }

    fn row(&self, ix: usize, row: Row, cx: &Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let (key, selector) = (row.key.clone(), row.key.clone());
        let name = name_cell()
            .child(div().w_full().truncate().child(row.name.clone()))
            .when(!row.folder.is_empty(), |el| el.child(note(row.folder.clone(), cx).w_full().truncate()));
        let el = line()
            .id(("overview-deck", ix))
            .debug_selector(move || format!("overview-deck {selector}"))
            .min_h(pt(44.))
            .py_1()
            .border_b_1()
            .border_color(c.border_variant)
            .cursor_pointer()
            .hover(|el| el.bg(c.ghost_element_hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenDeck(key.clone()))))
            .child(name);
        let facts = match &row.facts {
            Ok(facts) => facts,
            Err(why) => {
                // As wide as the counts and Checks together, so that the name
                // is as wide as the other rows'.
                let (short, whole) = (format!("Can't be read: {}", brief(why)), why.clone());
                let why = div().id(("overview-why", ix)).flex_grow(1.).flex_basis(pt(COUNTS));
                let why = why.min_w(pt(COUNTS + CHECKS)).text_size(theme::TEXT_UI_SM_SIZE);
                return el.child(
                    why.text_color(c.error)
                        .child(short)
                        .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx)),
                );
            }
        };
        let count = |n: usize| {
            number_cell(COUNT).child(div().when(n == 0, |el| el.text_color(c.text_placeholder)).child(n.to_string()))
        };
        // Under the minimum: of how many. Over it is allowed, and said.
        let main = div().flex().items_baseline().gap_1().child(match facts.main < MIN_MAIN {
            true => div().text_color(warning()).child(format!("{} / {MIN_MAIN}", facts.main)),
            false => div().child(facts.main.to_string()),
        });
        let main = main.when(facts.main > MIN_MAIN, |el| el.child(note(format!("+{}", facts.main - MIN_MAIN), cx)));
        let (checks, problems) = (row.checks(), row.problems());
        let checks_color = if facts.illegal.is_empty() { warning() } else { c.error };
        let checks = checks_cell()
            .id(("overview-checks", ix))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .map(|el| match checks.is_empty() {
                true => el.text_color(c.text_placeholder).child("✓"),
                false => el.text_color(checks_color).child(format!("⚠ {}", checks.join(" · "))),
            })
            .when(!problems.is_empty(), |el| {
                el.tooltip(move |window, cx| {
                    let lines = problems.clone();
                    let list = move |_: &mut Window, _: &mut App| {
                        let list = div().flex().flex_col().gap_1().max_w(pt(420.));
                        list.children(lines.iter().take(12).cloned())
                    };
                    Tooltip::element(list).build(window, cx)
                })
            });
        el.child(number_cell(MAIN).child(main))
            .child(count(facts.sideboard))
            .child(count(facts.lands))
            .child(count(facts.creatures))
            .child(cell(CURVE).child(curve(&facts.curve, cx)))
            .child(cell(SPELLS).child(spells(&facts.colors, cx)))
            .child(checks)
    }
}

/// The columns' widths.
const MAIN: f32 = 76.;
const COUNT: f32 = 68.;
const CURVE: f32 = 124.;
const SPELLS: f32 = 124.;
const CHECKS: f32 = 120.;
/// Between two columns.
const GAP: f32 = 10.;
/// The columns between the name and Checks, with the gaps between them.
const COUNTS: f32 = MAIN + 3. * COUNT + CURVE + SPELLS + 6. * GAP;

/// A parser's error in a line: where, and what, without the excerpt of the
/// file between them.
fn brief(why: &str) -> String {
    let mut lines = why.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    // Which file is the row's to say.
    let first = first.find("TOML parse error").map_or(first, |at| &first[at..]);
    match lines.next_back() {
        Some(last) => format!("{first}: {last}"),
        None => first.to_owned(),
    }
}

fn warning() -> Hsla {
    rgb(0xdec184).into()
}

fn line() -> Div {
    div().w_full().flex().flex_row().items_center().gap(pt(GAP)).px_6()
}

fn cell(width: f32) -> Div {
    div().flex_none().w(pt(width))
}

fn number_cell(width: f32) -> Div {
    cell(width).flex().justify_end()
}

fn name_cell() -> Div {
    div().flex_1().min_w(pt(140.)).flex().flex_col()
}

fn checks_cell() -> Div {
    div().flex_1().min_w(pt(CHECKS))
}

/// The spells by mana value, a bar each from 0 to 6+, the count over it.
fn curve(curve: &[usize; 7], cx: &App) -> Div {
    let c = theme::colors(cx);
    let max = curve.iter().copied().max().unwrap_or(0).max(1) as f32;
    let small = |text: String| div().text_size(pt(9.)).line_height(pt(10.)).text_color(c.text_muted).child(text);
    let bars = curve.iter().enumerate().map(|(value, &n)| {
        let bar = div().w_full().h(pt((BAR * n as f32 / max).max(1.))).rounded(pt(1.));
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .child(small(if n == 0 { String::new() } else { n.to_string() }))
            .child(bar.bg(if n == 0 { c.border } else { c.text_accent }))
            .child(small(if value == 6 { "6+".into() } else { value.to_string() }))
    });
    div().flex().items_end().gap(pt(3.)).children(bars)
}

/// The spells of each color, a multicolor one in each of its.
fn spells(colors: &[usize; 6], cx: &App) -> Div {
    let held = COLORS.iter().zip(colors).filter(|(_, n)| **n > 0).map(|((group, letter), n)| {
        let count = note(format!("{letter} {n}"), cx);
        div().flex().items_center().gap_1().child(crate::set_overview::group_dot(*group)).child(count)
    });
    let list = div().flex().flex_wrap().gap_x_2().children(held);
    list.when(colors.iter().all(|&n| n == 0), |el| el.child(note("No spells yet", cx)))
}

impl Render for DecksOverview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = Some(cx.background_executor().now());
        self.start_polling(cx);
        self.shared.update(cx, |shared, cx| shared.drawn(cx));
        let c = theme::colors(cx);
        let title = div().text_size(pt(20.)).font_weight(FontWeight::SEMIBOLD);
        let title = title.child(format!("{} · Collection overview", self.name));
        let head = stack().flex_none().gap_1().px_6().pt_5().pb_3().child(title);
        let head = head.when(self.loaded, |el| el.child(div().text_color(c.text_muted).child(self.summary())));
        let head = head.children(self.error.clone().map(|error| div().text_color(c.error).child(error)));
        let page = div().size_full().flex().flex_col().bg(c.editor_background).text_color(c.text);
        let page = page.text_size(theme::TEXT_UI_SIZE).child(head);
        if self.rows.is_empty() {
            let text = match self.loaded {
                true => {
                    "No decks yet: right-click the collection in the sidebar for New Deck…, Paste Deck List… or \
                     Import Deck…."
                }
                false => "Reading decks…",
            };
            return page.child(div().px_6().text_color(c.text_placeholder).child(text));
        }
        let rows: Vec<_> = self.shown().into_iter().enumerate().map(|(ix, row)| self.row(ix, row, cx)).collect();
        let rows = div().id("decks-overview").flex_1().min_h_0().overflow_y_scroll().children(rows).pb_6();
        let table = div().h_full().w_full().min_w(pt(MIN_WIDTH)).flex().flex_col();
        let table = table.child(self.headings(cx)).child(rows);
        page.child(div().id("decks-overview-wide").flex_1().min_h_0().w_full().overflow_x_scroll().child(table))
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, DeckFacts, Row, brief, sorted};

    fn row(name: &str, main: usize, colors: [usize; 6]) -> Row {
        let facts = Ok(DeckFacts { main, colors, ..Default::default() });
        Row { key: format!("A/{name}"), name: name.into(), folder: String::new(), facts }
    }

    #[test]
    fn a_parse_error_is_said_in_a_line() {
        let why =
            "Can't read a.toml: TOML parse error at line 4, column 13\n  |\n4 | <<<< ours\n  |   ^\nunclosed array\n";
        assert_eq!(brief(why), "TOML parse error at line 4, column 13: unclosed array");
        assert_eq!(brief("Can't read a.toml: denied"), "Can't read a.toml: denied");
    }

    #[test]
    fn decks_sort_by_a_column_with_the_unreadable_last() {
        let mut rows = vec![
            row("white-blue", 60, [4, 4, 0, 0, 0, 0]),
            Row { facts: Err("no".into()), ..row("Broken", 0, [0; 6]) },
            row("Empty", 0, [0; 6]),
            row("Artifacts", 75, [0, 0, 0, 0, 0, 9]),
            row("Green", 40, [0, 0, 0, 0, 9, 0]),
        ];
        let mut by = |sort| {
            sorted(&mut rows, sort);
            rows.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(by(Some((Column::Name, false))), ["Artifacts", "Broken", "Empty", "Green", "white-blue"]);
        assert_eq!(by(Some((Column::Main, true))), ["Artifacts", "white-blue", "Green", "Empty", "Broken"]);
        assert_eq!(by(Some((Column::Main, false))), ["Empty", "Green", "white-blue", "Artifacts", "Broken"]);
        assert_eq!(by(Some((Column::Colors, false))), ["Green", "white-blue", "Artifacts", "Empty", "Broken"]);
    }
}
