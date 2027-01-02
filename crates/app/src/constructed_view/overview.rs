//! A collection's card overview: every card of every set of the collection (tokens
//! left out), set by set in collector-number order, as the set editor's
//! Cards overview shows a set's: the same grid (`cards_view::grid`'s sizes,
//! drawing only the rows in view), the same card filter and its compact
//! filter bar (`crate::filter_bar`), with a search box. The filter is the
//! collection's, kept in its folder's `.mtg/session.toml`.
//!
//! Cards are selected as a deck's are ([`select`]) and drag onto a deck
//! together: on its row in the sidebar (one copy of each to the main deck)
//! or into a section of its preview in another pane
//! (`deck_view::area::PoolDrag`). Right-click for **Add to Deck** or **Add 4 to Deck** ▸ each
//! deck of the collection (a submenu per folder of them) ▸ Main Deck, Sideboard or Cards of Interest,
//! **Copy**, and **Edit Card**, which a double-click and Enter do too.
use card::decks::Part;
use card::play::Library;
use gpui_kit::component::input::{Copy, InputEvent, InputState, SelectAll};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::cards_view::CARD_WIDTH;
use crate::cards_view::grid::{card_width_for, columns_for, resize_rows};
use crate::deck_view::area::PoolDrag;
use crate::filters::FilterState;
use crate::theme;
use crate::zoom::pt;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use std::rc::Rc;

use super::collection_cards::{CollectionCards, CollectionData};
use super::collection_filter::Shown;
use super::deck_menu;
use crate::compare_view::Kind;
use crate::deck_sections::{self, Grab};

mod imports;
mod select;
use imports::Imports;

/// The list's items before the first row of cards: the heading, the
/// search box and the filter bar.
const FIRST_ROW: usize = 2;
/// The least height of the heading's status row (an import's progress, or
/// the first read's), so the grid stays where it is as the row's words change.
const STATUS_HEIGHT: f32 = 20.;

pub(crate) enum OverviewEvent {
    /// Add one copy of each of the cards `keys` to `part` of the deck `deck`.
    AddTo {
        deck: String,
        keys: Vec<String>,
        part: Part,
    },
    /// A card file to open in an editor of its set (Edit Card).
    Open(PathBuf),
    Compare(Kind),
}

pub struct FormatCards {
    library: Library,
    keys: FocusHandle,
    selection: select::Selection,
    source: Entity<CollectionCards>,
    data: Rc<CollectionData>,
    imports: Option<Imports>,
    path: PathBuf,
    pub(crate) filters: Entity<FilterState>,
    pub(crate) search: Option<Entity<InputState>>,
    /// The cards the filter lets through, by key, in order: the
    /// collection's, shared ([`CollectionCards::overview_shown`]).
    shown: Shown,
    list: ListState,
    columns: usize,
    card_width: Pixels,
    list_width: Pixels,
    /// The list's top item when the cards ahead were last asked for
    /// ([`Self::look_ahead`]).
    ahead_top: Option<(usize, bool)>,
    /// The heading or the filter row may have changed height: measure
    /// them again when next drawn. Not every frame: a scroll draws the
    /// view again, and a measure makes the list lay out every row anew.
    heading_changed: bool,
    /// The heading has a status row, kept once shown ([`STATUS_HEIGHT`]).
    status: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for FormatCards {}

impl Focusable for FormatCards {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

impl FormatCards {
    pub(crate) fn new(library: Library, source: Entity<CollectionCards>, cx: &mut Context<Self>) -> Self {
        let jobs = crate::magic_set::jobs::jobs(cx);
        let filters = source.read(cx).filters.clone();
        let subscriptions = vec![
            cx.observe(&source, |this, _, cx| this.refresh(cx)),
            cx.observe(&jobs, |this, jobs, cx| {
                let imports = Imports::of(&this.data, jobs.read(cx));
                if this.imports != imports {
                    this.status |= imports.is_some();
                    this.imports = imports;
                    this.heading_changed = true;
                    cx.notify();
                }
            }),
            // More filters, its chips, the AI's search: the filter row.
            cx.observe(&filters, |this, _, cx| {
                this.heading_changed = true;
                cx.notify();
            }),
        ];
        let mut view = Self {
            data: source.read(cx).data.clone(),
            imports: None,
            path: source.read(cx).dir().join(crate::cards_view::TAB_FILE),
            filters,
            library,
            keys: cx.focus_handle(),
            selection: Default::default(),
            source,
            search: None,
            shown: Shown::default(),
            list: ListState::new(FIRST_ROW + 1, ListAlignment::Top, crate::cards_view::grid::OVERDRAW),
            columns: 0,
            card_width: CARD_WIDTH,
            list_width: px(0.),
            heading_changed: true,
            status: false,
            ahead_top: None,
            _subscriptions: subscriptions,
        };
        crate::card_image::follow_scrolling(&view.list, cx.entity_id());
        view.refresh(cx);
        view
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn folder(&self) -> &str {
        &self.data.folder
    }

    pub(crate) fn collection_name(&self) -> String {
        self.data.name()
    }

    /// The format's cards, shared.
    pub(crate) fn pool(&self) -> std::sync::Arc<card::play::Pool> {
        self.data.pool.clone()
    }

    /// The keys of the cards shown, in order.
    #[cfg(test)]
    pub(crate) fn shown_keys(&self) -> Vec<String> {
        self.shown.keys().map(str::to_owned).collect()
    }

    /// The collection's cards it shows.
    #[cfg(test)]
    pub(crate) fn source(&self) -> Entity<CollectionCards> {
        self.source.clone()
    }

    /// Scrolls the row of the card at `place` to the top.
    #[cfg(test)]
    pub(crate) fn scroll_to_place(&mut self, place: usize) {
        let item_ix = FIRST_ROW + place / self.columns.max(1);
        self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) });
    }

    /// The card first in view.
    #[cfg(test)]
    pub(crate) fn top_key(&self) -> Option<String> {
        self.top_card().map(|(place, _)| self.shown.key(place).to_owned())
    }

    /// How many cards a row has.
    #[cfg(test)]
    pub(crate) fn columns_drawn(&self) -> usize {
        self.columns
    }

    /// The cards selected, in order.
    #[cfg(test)]
    pub(crate) fn selected(&self) -> Vec<String> {
        self.selection.in_order().to_vec()
    }

    /// Whether its cards have been read.
    #[cfg(test)]
    pub(crate) fn loaded(&self) -> bool {
        self.data.loaded
    }

    #[cfg(test)]
    pub(crate) fn collection_changed(&mut self, cx: &mut Context<Self>) {
        self.source.update(cx, |source, cx| source.collection_changed(self.folder(), cx));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let source = self.source.read(cx);
        self.data = source.data.clone();
        self.path = source.dir().join(crate::cards_view::TAB_FILE);
        let top = self.top_card();
        let before = std::mem::replace(&mut self.shown, source.overview_shown().clone());
        self.imports = Imports::of(&self.data, crate::magic_set::jobs::jobs(cx).read(cx));
        self.status |= self.imports.is_some() || self.data.progress.is_some();
        if self.data.loaded {
            self.selection.keep(&self.shown);
        }
        self.heading_changed = true;
        cx.notify();
        resize_rows(&self.list, self.list_len());
        self.keep_in_view(top, &before);
    }

    /// The list's items: the heading, the filter row, then the rows (or
    /// one for "no cards").
    fn list_len(&self) -> usize {
        FIRST_ROW + self.shown.len().div_ceil(self.columns.max(1)).max(1)
    }

    /// The card first in the rows in view, and how far the view is into
    /// its row.
    fn top_card(&self) -> Option<(usize, Pixels)> {
        let top = self.list.logical_scroll_top();
        let place = top.item_ix.checked_sub(FIRST_ROW)? * self.columns.max(1);
        (place < self.shown.len()).then_some((place, top.offset_in_item))
    }

    /// Scrolls to the card that was first in view, `top` in `before`, or
    /// the next still shown: cards added or taken away above it, or the
    /// row length, don't move the view. A row number stays when neither
    /// is shown.
    fn keep_in_view(&mut self, top: Option<(usize, Pixels)>, before: &Shown) {
        /// How far on to look for a card still shown.
        const LOOK: usize = 2_000;
        let Some((place, offset)) = top else { return };
        let found = (place..before.len()).take(LOOK).find_map(|place| self.shown.place(before.key(place)));
        let Some(now) = found else { return };
        let item_ix = FIRST_ROW + now / self.columns.max(1);
        if item_ix != self.list.logical_scroll_top().item_ix {
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: offset });
        }
    }

    fn ensure_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search names, type lines and rules text"));
        let filters = self.filters.clone();
        self._subscriptions.push(cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let words = input.read(cx).value().to_string();
                this.source.update(cx, |source, _| source.typed());
                filters.update(cx, |filters, cx| filters.set_search(words, false, cx));
            }
        }));
        self.search = Some(input);
    }

    /// The decks of the collection, by key, with their names.
    #[cfg(test)]
    pub(crate) fn menu_decks(&self) -> Vec<(String, String)> {
        deck_menu::decks_of(&self.library, self.folder())
    }

    /// One edit, including when adding a playset of each selected card.
    pub(crate) fn choose_deck(&mut self, deck: &str, part: Part, copies: usize, cx: &mut Context<Self>) {
        let keys = self.selection.in_order().iter().flat_map(|key| std::iter::repeat_n(key.clone(), copies)).collect();
        cx.emit(OverviewEvent::AddTo { deck: deck.to_owned(), keys, part });
    }

    /// A card's file in its set, for Edit Card.
    fn card_file(&self, key: &str) -> Option<PathBuf> {
        self.data.card_file(key)
    }

    fn render_heading(&self, cx: &mut Context<Self>) -> Div {
        let title = format!("{} · Cards overview", self.collection_name());
        let title = div().text_size(pt(20.)).font_weight(FontWeight::SEMIBOLD).child(title);
        let links = [("format-creatures", Kind::Creatures), ("format-mana-costs", Kind::ManaCosts)].into_iter().map(
            |(id, kind)| {
                Button::new(id)
                    .label(kind.title())
                    .outline()
                    .xsmall()
                    .debug_selector(move || id.into())
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Compare(kind))))
            },
        );
        let row = div().flex().flex_wrap().items_center().gap_2().child(title).children(links);
        let mut heading = div().px_6().pt_5().pb_2().flex().flex_col().gap_1().child(row);
        // One row for an import's progress, or the first read's, kept once
        // shown: what it says changes, not where the cards are.
        let status = match (&self.imports, self.data.progress) {
            (Some(imports), _) => Some(imports.render(&self.collection_name(), cx)),
            (None, Some(progress)) => Some(reading(progress, cx)),
            (None, None) if self.status => Some(read_all(self.data.pool.set_count(), cx)),
            (None, None) => None,
        };
        if let Some(status) = status {
            heading = heading.child(div().min_h(pt(STATUS_HEIGHT)).flex().items_center().child(status));
        }
        if let Some(search) = &self.search {
            heading = heading.child(div().pt_2().max_w(pt(420.)).child(Input::new(search).small()));
        }
        heading
    }

    /// Once the grid scrolled to another row: makes the cards of the rows
    /// past those the list draws, in the way it scrolled, as the set
    /// editor's grid does (`cards_view::grid::rows_ahead`).
    fn look_ahead(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let columns = self.columns.max(1);
        let rows = (FIRST_ROW, self.shown.len().div_ceil(columns));
        let Some(ahead) =
            crate::cards_view::grid::rows_ahead(&self.list, &mut self.ahead_top, rows, self.card_width, cx)
        else {
            return;
        };
        // The pool's cards aren't shared: a copy of the few made ahead.
        let cards = ahead.flat_map(|row| row * columns..((row + 1) * columns).min(self.shown.len())).filter_map(|ix| {
            let key = self.shown.key(ix);
            let (root, meta) = self.data.looks.get(key.split_once(':')?.0)?;
            Some((std::sync::Arc::new(self.data.pool.get(key)?.clone()), meta.clone(), root.clone()))
        });
        crate::card_image::ahead(cards.collect(), self.card_width, window.scale_factor(), cx);
    }

    /// "One printing per card", before the count: each card once, or
    /// every printing of it.
    fn one_printing_toggle(&self, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let source = self.source.clone();
        let tip = "Each card once, in the newest of its printings the filter lets through (your own sets first). \
                   Off: every printing.";
        crate::filters::chip("format-one-printing", "One printing per card", on, true, &colors)
            .debug_selector(|| "format-one-printing".into())
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(move |_, _, cx| source.update(cx, |source, cx| source.set_one_printing(!on, cx)))
    }

    /// What stands where the cards would when none show.
    pub(crate) fn nothing_shown(&self) -> &'static str {
        if !self.data.loaded {
            "Reading cards…"
        } else if self.data.collection.as_ref().is_some_and(|collection| collection.format.sets.is_empty()) {
            "This collection has no sets yet: right-click it in the sidebar for Edit Format's Sets…, or pick them in \
             its format.toml."
        } else if self.data.pool.cards.is_empty() {
            self.imports
                .as_ref()
                .map(Imports::empty_message)
                .unwrap_or("No cards: this format's sets have none, or their folders are missing.")
        } else {
            "No card matches the filter."
        }
    }

    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = self.list_width;
        let full = |el: Div| if width > px(0.) { el.w(width) } else { el.w_full() };
        if ix == 0 {
            return full(self.render_heading(cx)).into_any_element();
        }
        if ix == FIRST_ROW - 1 {
            let (count, on) = {
                let source = self.source.read(cx);
                (source.overview_counts(), source.one_printing())
            };
            let toggle = self.one_printing_toggle(on, cx).into_any_element();
            return full(crate::filter_bar::render_with("format-cards-filter", &self.filters, count, Some(toggle), cx))
                .into_any_element();
        }
        let columns = self.columns.max(1);
        let start = (ix - FIRST_ROW) * columns;
        let end = (start + columns).min(self.shown.len());
        if start >= end {
            let message = self.nothing_shown();
            return div().px_6().py_4().text_color(colors.text_placeholder).child(message).into_any_element();
        }
        let card_width = self.card_width;
        let this = cx.entity().downgrade();
        let selected = self.selection.in_order();
        // The row's cards and sets are borrowed from the shared pool, never
        // copied.
        let (data, shown) = (self.data.clone(), self.shown.clone());
        let preset = data.collection.as_ref().and_then(|c| c.format.preset());
        let no_set = (PathBuf::new(), std::sync::Arc::default());
        let mut cards = Vec::new();
        for card_ix in start..end {
            let key = shown.key(card_ix).to_owned();
            let Some(card) = data.pool.get(&key) else { continue };
            let code = key.split_once(':').map_or("", |(code, _)| code);
            let (root, meta) = data.looks.get(code).unwrap_or(&no_set);
            let image = crate::card_image::play::grid_view(
                card,
                meta,
                root,
                card_width,
                format!("format-cards:{key}"),
                window,
                cx,
            );
            let is_selected = self.selection.has(&key);
            let status = preset.and_then(|p| p.status(&card.name));
            let drag = PoolDrag {
                keys: if is_selected { selected.clone() } else { Rc::new([key.clone()]) },
                cards: Vec::new(),
                grab: Default::default(),
            };
            let (drag_this, drag_key) = (this.clone(), key.clone());
            let (this, menu_key, click_key) = (this.clone(), key.clone(), key.clone());
            let el = div()
                .id(("format-card", card_ix))
                .debug_selector({
                    let key = key.clone();
                    move || format!("format-card {key}")
                })
                .relative()
                .p_1()
                .rounded(pt(10.))
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_grab()
                .on_drag(drag, move |drag, grabbed, _, cx| {
                    let cards = drag_this.upgrade().map(|this| this.read(cx).drag_looks(&drag_key, &drag.keys));
                    let cards = cards.unwrap_or_default();
                    // The card lies inside the tile's padding.
                    let pad = crate::zoom::scaled(px(4.), cx);
                    let at = grabbed - point(pad, pad);
                    drag.grab.set(Grab { offset: grabbed, at, width: f32::from(card_width) });
                    cx.new(|_| PoolDrag { cards, ..drag.clone() })
                })
                .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                    let held = e.modifiers();
                    match e.click_count() == 2 && !held.shift && !held.secondary() {
                        true => this.open_card(&click_key, cx),
                        false => this.click(&click_key, held, cx),
                    }
                }))
                .child(image)
                .when_some(status, |el, status| {
                    let label = status.label();
                    el.child(
                        div()
                            .absolute()
                            .bottom(pt(12.))
                            .left(pt(9.))
                            .rounded(pt(4.))
                            .px_2()
                            .py_1()
                            .debug_selector(move || format!("format-status {label}"))
                            .bg(colors.panel_background)
                            .border_1()
                            .border_color(colors.error)
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.error)
                            .child(label),
                    )
                })
                .children(
                    is_selected.then(|| deck_sections::select::outline(crate::zoom::scaled(px(10.), cx), false, cx)),
                )
                .context_menu(move |menu, window, cx| {
                    let Some(view) = this.upgrade() else { return menu };
                    view.update(cx, |view, cx| view.select_for_menu(&menu_key, cx));
                    // Read as the menu opens: a deck may be new.
                    let (count, decks, file) = {
                        let view = view.read(cx);
                        let decks = deck_menu::decks_of(&view.library, view.folder());
                        (view.selection.len(), decks, view.card_file(&menu_key))
                    };
                    let labels = if count > 1 {
                        [format!("Add {count} Cards to Deck"), format!("Add 4 of Each to Deck ({count} Cards)")]
                    } else {
                        ["Add to Deck".into(), "Add 4 to Deck".into()]
                    };
                    let mut menu = menu;
                    for (label, copies) in labels.into_iter().zip([1, 4]) {
                        let add_this = this.clone();
                        let choose = Rc::new(move |deck: &str, part, cx: &mut App| {
                            add_this.update(cx, |view, cx| view.choose_deck(deck, part, copies, cx)).ok();
                        });
                        let decks = decks.clone();
                        menu = menu.submenu(label, window, cx, move |menu, window, cx| {
                            deck_menu::of_sections(menu, decks.clone(), choose.clone(), window, cx)
                        });
                    }
                    let copy_this = this.clone();
                    let menu = menu.item(PopupMenuItem::new("Copy").on_click(move |_, _, cx| {
                        copy_this.update(cx, |view, cx| view.copy_selected(cx)).ok();
                    }));
                    if count > 1 {
                        return menu;
                    }
                    let edit_this = this.clone();
                    let label =
                        if view.read(cx).data.sets.original_card(&menu_key) { "View Card" } else { "Edit Card" };
                    menu.item(PopupMenuItem::separator()).item(
                        PopupMenuItem::new(label).disabled(file.is_none()).on_click(move |_, _, cx| {
                            if let Some(file) = file.clone() {
                                edit_this.update(cx, |_, cx| cx.emit(OverviewEvent::Open(file))).ok();
                            }
                        }),
                    )
                });
            cards.push(el.into_any_element());
        }
        // Where the columns are, for a box: a full row says.
        let edges = self.selection.columns.clone();
        let gap = crate::zoom::scaled(px(12.), cx);
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(gap)
            .px(crate::zoom::scaled(px(24.), cx))
            .pt(if ix == FIRST_ROW { gap } else { px(0.) })
            .pb(gap)
            .children(cards)
            .on_children_prepainted(move |bounds, _, _| {
                let mut edges = edges.borrow_mut();
                if ix == FIRST_ROW || bounds.len() >= edges.len() {
                    *edges = bounds.into_iter().map(|b| (b.left(), b.right())).collect();
                }
            })
            .into_any_element()
    }
}

impl Render for FormatCards {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_search(window, cx);
        self.source.update(cx, |source, cx| source.drawn(cx));
        let colors = theme::colors(cx);
        let mut width = self.list.viewport_bounds().size.width;
        if width <= px(0.) {
            width = window.viewport_size().width * 0.55;
        }
        let zoom = crate::zoom::get(cx);
        let columns = columns_for(width / zoom);
        if self.list.viewport_bounds().size.width != self.list_width {
            self.heading_changed = true;
        }
        self.list_width = self.list.viewport_bounds().size.width;
        let card_width = card_width_for(self.list.viewport_bounds().size.width / zoom) * zoom;
        if card_width != self.card_width {
            self.card_width = card_width;
            self.list.remeasure();
        }
        if columns != self.columns {
            // The same card first in view, whatever the row length.
            let top = self.top_card();
            self.columns = columns;
            resize_rows(&self.list, self.list_len());
            if let Some((place, offset_in_item)) = top {
                self.list.scroll_to(ListOffset { item_ix: FIRST_ROW + place / columns.max(1), offset_in_item });
            }
        }
        // They change height as they wrap, or as More filters opens.
        if std::mem::take(&mut self.heading_changed) {
            self.list.remeasure_items(0..FIRST_ROW);
        }
        self.look_ahead(window, cx);
        let cards = div()
            .id("format-cards")
            .key_context(deck_sections::OVERVIEW_CONTEXT)
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy_selected(cx)))
            .relative()
            .size_full()
            // A box begun in rows scrolled away ends at the view's edge.
            .overflow_hidden()
            .bg(colors.editor_background)
            .child(
                list(self.list.clone(), cx.processor(|this, ix, window, cx| this.render_item(ix, window, cx)))
                    .size_full(),
            );
        self.boxed(cards, cx).children(deck_sections::select::line(self.selection.len(), cx))
    }
}

/// While a big pool is first read, a part at a time: how far it is, and a
/// bar. Its cards show as they come, set by set in the format's order.
fn reading((read, of): (usize, usize), cx: &App) -> Div {
    let colors = theme::colors(cx);
    let count = format!("Reading cards… ({read} of {})", crate::ui::count(of, "set", "sets"));
    let bar = crate::art_progress::bar(read as f32 / of.max(1) as f32, &colors);
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .debug_selector(move || format!("format-reading-{read}-of-{of}"))
        .child(div().text_color(colors.text_muted).child(count))
        .child(bar)
}

/// The status row once the pool is read: how many sets it has.
fn read_all(sets: usize, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let said = format!("{} read", crate::ui::count(sets, "set", "sets"));
    div()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_muted)
        .debug_selector(|| "format-read-all".into())
        .child(said)
}
