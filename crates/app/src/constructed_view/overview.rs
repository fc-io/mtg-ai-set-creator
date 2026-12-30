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
//! (`deck_view::area::PoolDrag`). Right-click for **Add to Deck** ▸ each
//! deck of the collection (a submenu per folder of them) ▸ Main Deck, Sideboard or Cards of Interest,
//! **Copy**, and **Edit Card**, which a double-click and Enter do too.
use card::decks::Part;
use card::play::{Collection, Library, Sets};
use gpui_kit::component::input::{Copy, InputEvent, InputState, SelectAll};
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::cards_view::CARD_WIDTH;
use crate::cards_view::grid::{card_width_for, columns_for, resize_rows};
use crate::deck_view::area::PoolDrag;
use crate::filters::FilterState;
use crate::theme;
use crate::zoom::pt;
use card::play::Pool;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use super::deck_menu;
use crate::deck_sections::{self, Grab};

mod select;

/// How often an overview that shows looks for changed cards.
const POLL: Duration = Duration::from_secs(3);
/// The list's items before the first row of cards: the heading, the
/// search box and the filter bar.
const FIRST_ROW: usize = 2;

pub(crate) enum OverviewEvent {
    /// Add one copy of each of the cards `keys` to `part` of the deck `deck`.
    AddTo { deck: String, keys: Vec<String>, part: Part },
    /// A card file to open in an editor of its set (Edit Card).
    Open(PathBuf),
}

pub struct FormatCards {
    library: Library,
    keys: FocusHandle,
    selection: select::Selection,
    folder: String,
    /// Its tab's path: no file, a name only (`collections/<folder>/.mtg/cards`).
    path: PathBuf,
    collection: Option<Collection>,
    sets: Sets,
    pool: Arc<Pool>,
    /// Each set's folder and settings, by code, to draw its cards with.
    looks: HashMap<String, (PathBuf, card::SetMeta)>,
    loaded: bool,
    pub(crate) filters: Entity<FilterState>,
    pub(crate) search: Option<Entity<InputState>>,
    /// The cards the filter lets through, by key, in order.
    pub(crate) shown: Vec<String>,
    list: ListState,
    columns: usize,
    card_width: Pixels,
    list_width: Pixels,
    loading: Option<Task<()>>,
    polling: Option<Task<()>>,
    drawn: Option<std::time::Instant>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for FormatCards {}

impl Focusable for FormatCards {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

impl FormatCards {
    /// The cards of the collection in `folder`, through `filters` (the
    /// collection's, shared by its overviews).
    pub(crate) fn new(library: Library, folder: &str, filters: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.observe(&filters, |this, _, cx| {
            this.refilter(cx);
            cx.notify();
        })];
        let mut view = Self {
            collection: library.collection(folder).ok(),
            sets: library.sets().0,
            path: library.collection_dir(folder).join(crate::cards_view::TAB_FILE),
            library,
            keys: cx.focus_handle(),
            selection: Default::default(),
            folder: folder.to_owned(),
            pool: Arc::new(Pool::default()),
            looks: HashMap::new(),
            loaded: false,
            filters,
            search: None,
            shown: Vec::new(),
            list: ListState::new(FIRST_ROW + 1, ListAlignment::Top, px(600.)),
            columns: 0,
            card_width: CARD_WIDTH,
            list_width: px(0.),
            loading: None,
            polling: None,
            drawn: None,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    pub(crate) fn collection_name(&self) -> String {
        self.collection.as_ref().map_or_else(|| self.folder.clone(), |collection| collection.name.clone())
    }

    /// The format's cards, by key.
    pub(crate) fn cards(&self) -> std::collections::BTreeMap<String, card::Card> {
        self.pool.cards.clone()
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
        self.loaded
    }

    /// The collection's folder is `new` now.
    pub(crate) fn refolder(&mut self, new: &str, cx: &mut Context<Self>) {
        self.folder = new.to_owned();
        self.path = self.library.collection_dir(new).join(crate::cards_view::TAB_FILE);
        self.collection_changed(cx);
    }

    /// The collection changed (its sets, its name): its cards are read again.
    pub(crate) fn collection_changed(&mut self, cx: &mut Context<Self>) {
        self.collection = self.library.collection(&self.folder).ok();
        self.load(cx);
        cx.notify();
    }

    /// Reads the format's cards, off the main thread.
    fn load(&mut self, cx: &mut Context<Self>) {
        let (sets, _) = self.library.sets();
        let format = self.collection.as_ref().map(|collection| collection.format.clone());
        let codes = self.collection.as_ref().map(|collection| collection.format.sets.clone()).unwrap_or_default();
        let task = cx.background_spawn(async move {
            let sets = sets.for_format(format.as_ref());
            let pool = Pool::load(&sets, &codes);
            let looks: HashMap<String, (PathBuf, card::SetMeta)> = sets
                .roots_of(&codes)
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, (root, meta))
                })
                .collect();
            (pool, looks, sets)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, looks, sets) = task.await;
            this.update(cx, |this, cx| {
                this.sets = sets;
                this.pool = Arc::new(pool);
                this.looks = looks;
                this.loaded = true;
                let codes = this.collection.as_ref().map(|c| c.format.sets.as_slice()).unwrap_or_default();
                this.filters.update(cx, |state, cx| {
                    state.collection_sources(codes, &this.sets, cx);
                    state.validate(cx);
                });
                this.loading = None;
                this.refilter(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Works out the cards shown: the filter's, set by set in the
    /// collection's order, then by collector number.
    pub(crate) fn refilter(&mut self, cx: &mut Context<Self>) {
        let filter = self.filters.read(cx).with_search();
        let order = |code: &str| {
            self.collection.as_ref().and_then(|f| f.format.sets.iter().position(|c| c == code)).unwrap_or(usize::MAX)
        };
        let mut shown: Vec<(usize, (u32, String, String), String)> = self
            .pool
            .iter()
            .filter(|card| !card.is_token() && filter.in_set(card.set))
            .filter(|card| {
                self.filters.read(cx).ai.as_ref().is_none_or(|ai| ai.paths.contains_key(Path::new(card.key)))
            })
            .filter(|card| filter.matches(card.card, card::filter::Facts::default()))
            .map(|card| (order(card.set), card::stats::collector_key(card.card), card.key.to_owned()))
            .collect();
        shown.sort();
        self.shown = shown.into_iter().map(|(_, _, key)| key).collect();
        self.selection.keep(&self.shown);
        if self.loaded {
            let counts = self.counts();
            self.filters.update(cx, |filters, cx| filters.set_counts(counts, cx));
        }
        let len = FIRST_ROW + self.shown.len().div_ceil(self.columns.max(1)).max(1);
        resize_rows(&self.list, len);
    }

    /// How many cards are shown, of how many.
    fn counts(&self) -> (usize, usize) {
        (self.shown.len(), self.pool.iter().filter(|card| !card.is_token()).count())
    }

    fn ensure_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search names, type lines and rules text"));
        let filters = self.filters.clone();
        self._subscriptions.push(cx.subscribe(&input, move |_, input, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let words = input.read(cx).value().to_string();
                filters.update(cx, |filters, cx| filters.set_search(words, false, cx));
            }
        }));
        self.search = Some(input);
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
                    (showing && this.loaded && this.loading.is_none())
                        .then(|| (this.pool.clone(), this.library.clone()))
                }) else {
                    break;
                };
                let Some((pool, library)) = check else { continue };
                let stale = cx.background_spawn(async move { pool.is_stale(&library.sets().0) }).await;
                if stale {
                    this.update(cx, |this, cx| this.load(cx)).ok();
                }
            }
        }));
    }

    /// The decks of the collection, by key, with their names.
    #[cfg(test)]
    pub(crate) fn menu_decks(&self) -> Vec<(String, String)> {
        deck_menu::decks_of(&self.library, &self.folder)
    }

    /// Add to Deck ▸ a deck ▸ a section: one copy there of each card
    /// selected.
    pub(crate) fn choose_deck(&mut self, deck: &str, part: Part, cx: &mut Context<Self>) {
        let keys = self.selection.in_order().to_vec();
        cx.emit(OverviewEvent::AddTo { deck: deck.to_owned(), keys, part });
    }

    /// A card's file in its set, for Edit Card.
    fn card_file(&self, key: &str) -> Option<PathBuf> {
        let (code, id) = key.split_once(':')?;
        card::card_ids::card_path(&self.sets.get(code)?.path, id)
    }

    fn render_heading(&self) -> Div {
        let title = format!("{} · Cards overview", self.collection_name());
        let title = div().text_size(pt(20.)).font_weight(FontWeight::SEMIBOLD).child(title);
        let mut heading = div().px_6().pt_5().pb_2().flex().flex_col().gap_1().child(title);
        if let Some(search) = &self.search {
            heading = heading.child(div().pt_2().max_w(pt(420.)).child(Input::new(search).small()));
        }
        heading
    }

    /// What stands where the cards would when none show.
    pub(crate) fn nothing_shown(&self) -> &'static str {
        if !self.loaded {
            "Reading cards…"
        } else if self.collection.as_ref().is_some_and(|collection| collection.format.sets.is_empty()) {
            "This collection has no sets yet: right-click it in the sidebar for Edit Format's Sets…, or pick them in \
             its format.toml."
        } else if self.pool.cards.is_empty() {
            "No cards: this format's sets have none, or their folders are missing."
        } else {
            "No card matches the filter."
        }
    }

    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = self.list_width;
        let full = |el: Div| if width > px(0.) { el.w(width) } else { el.w_full() };
        if ix == 0 {
            return full(self.render_heading()).into_any_element();
        }
        if ix == FIRST_ROW - 1 {
            let (shown, total) = self.counts();
            return full(crate::filter_bar::render("format-cards-filter", &self.filters, shown, total, cx))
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
        let mut cards = Vec::new();
        for card_ix in start..end {
            let key = self.shown[card_ix].clone();
            let Some(card) = self.pool.get(&key).cloned() else { continue };
            let code = key.split_once(':').map_or("", |(code, _)| code);
            let (root, meta) = self.looks.get(code).cloned().unwrap_or_default();
            let image = crate::card_image::play::view(
                &card,
                &meta,
                &root,
                card_width,
                format!("format-cards:{key}"),
                window,
                cx,
            );
            let is_selected = self.selection.has(&key);
            let status = self.collection.as_ref().and_then(|c| c.format.preset()).and_then(|p| p.status(&card.name));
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
                        let decks = deck_menu::decks_of(&view.library, &view.folder);
                        (view.selection.len(), decks, view.card_file(&menu_key))
                    };
                    let label = if count > 1 { format!("Add {count} Cards to Deck") } else { "Add to Deck".into() };
                    let add_this = this.clone();
                    let choose = move |deck: &str, part, cx: &mut App| {
                        add_this.update(cx, |view, cx| view.choose_deck(deck, part, cx)).ok();
                    };
                    let choose = Rc::new(choose);
                    let menu = menu.submenu(label, window, cx, move |menu, window, cx| {
                        deck_menu::of_sections(menu, decks.clone(), choose.clone(), window, cx)
                    });
                    let copy_this = this.clone();
                    let menu = menu.item(PopupMenuItem::new("Copy").on_click(move |_, _, cx| {
                        copy_this.update(cx, |view, cx| view.copy_selected(cx)).ok();
                    }));
                    if count > 1 {
                        return menu;
                    }
                    let edit_this = this.clone();
                    let label = if view.read(cx).sets.original_card(&menu_key) { "View Card" } else { "Edit Card" };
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
        self.drawn = Some(cx.background_executor().now());
        self.start_polling(cx);
        let colors = theme::colors(cx);
        let mut width = self.list.viewport_bounds().size.width;
        if width <= px(0.) {
            width = window.viewport_size().width * 0.55;
        }
        let zoom = crate::zoom::get(cx);
        let columns = columns_for(width / zoom);
        self.list_width = self.list.viewport_bounds().size.width;
        let card_width = card_width_for(self.list.viewport_bounds().size.width / zoom) * zoom;
        if card_width != self.card_width {
            self.card_width = card_width;
            self.list.remeasure();
        }
        if columns != self.columns {
            self.columns = columns;
            resize_rows(&self.list, FIRST_ROW + self.shown.len().div_ceil(columns.max(1)).max(1));
        }
        self.list.remeasure_items(0..FIRST_ROW);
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
