//! A collection's card overview: every card of every set of the collection (tokens
//! left out), set by set in collector-number order, as the set editor's
//! Cards overview shows a set's: the same grid (`cards_view::grid`'s sizes,
//! drawing only the rows in view), the same card filter and its compact
//! filter bar (`crate::filter_bar`), with a search box. The filter is the
//! collection's, kept in its folder's `.mtg/session.toml`.
//!
//! A card drags onto a deck: on its row in the sidebar (one copy to the
//! main deck) or into a section of its preview in another pane
//! (`deck_view::area::PoolDrag`). Right-click a card for **Decks** ▸ each
//! deck of the collection (a submenu per folder of them) ▸ Main Deck, Sideboard or Cards of Interest, and
//! **Edit Card**.
use card::decks::Part;
use card::play::{Collection, Library, Sets};
use gpui_kit::component::input::{InputEvent, InputState};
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
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// How often an overview that shows looks for changed cards.
const POLL: Duration = Duration::from_secs(3);
/// The list's items before the first row of cards: the heading, the
/// search box and the filter bar.
const FIRST_ROW: usize = 2;

pub(crate) enum OverviewEvent {
    /// Add one copy of the card `key` to `part` of the deck `deck`.
    AddTo { deck: String, key: String, part: Part },
    /// A card file to open in an editor of its set (Edit Card).
    Open(PathBuf),
}

pub struct FormatCards {
    library: Library,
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
    search: Option<Entity<InputState>>,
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
        self.sets = sets.clone();
        let codes = self.collection.as_ref().map(|collection| collection.format.sets.clone()).unwrap_or_default();
        let task = cx.background_spawn(async move {
            let pool = Pool::load(&sets, &codes);
            let looks: HashMap<String, (PathBuf, card::SetMeta)> = sets
                .roots_of(&codes)
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, (root, meta))
                })
                .collect();
            (pool, looks)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, looks) = task.await;
            this.update(cx, |this, cx| {
                this.pool = Arc::new(pool);
                this.looks = looks;
                this.loaded = true;
                this.loading = None;
                this.refilter(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Works out the cards shown: the filter's, set by set in the
    /// collection's order, then by collector number.
    pub(crate) fn refilter(&mut self, cx: &App) {
        let filter = self.filters.read(cx).with_search();
        let order = |code: &str| {
            self.collection.as_ref().and_then(|f| f.format.sets.iter().position(|c| c == code)).unwrap_or(usize::MAX)
        };
        let mut shown: Vec<(usize, (u32, String, String), String)> = self
            .pool
            .iter()
            .filter(|card| !card.is_token() && filter.matches(card.card, card::filter::Facts::default()))
            .map(|card| (order(card.set), card::stats::collector_key(card.card), card.key.to_owned()))
            .collect();
        shown.sort();
        self.shown = shown.into_iter().map(|(_, _, key)| key).collect();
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

    /// The decks of the collection, by key, with their names: the Decks menu's
    /// rows, each opening Main Deck, Sideboard and Cards of Interest.
    pub(crate) fn menu_decks(&self) -> Vec<(String, String)> {
        card::decks::stems(&self.library.collection_dir(&self.folder))
            .into_iter()
            .map(|stem| {
                let key = card::play::deck_key(&self.folder, &stem);
                let name = self.library.deck(&key).ok().map(|d| d.name).filter(|n| !n.trim().is_empty());
                let name = name.unwrap_or_else(|| card::decks::base_of(&stem).to_owned());
                (key, name)
            })
            .collect()
    }

    /// Decks ▸ a deck ▸ a section: one copy of the card `key` there.
    pub(crate) fn choose_deck(&mut self, deck: &str, key: &str, part: Part, cx: &mut Context<Self>) {
        cx.emit(OverviewEvent::AddTo { deck: deck.to_owned(), key: key.to_owned(), part });
    }

    /// A card's file in its set, for Edit Card.
    fn card_file(&self, key: &str) -> Option<PathBuf> {
        let (code, id) = key.split_once(':')?;
        card::card_ids::card_path(&self.sets.get(code)?.path, id)
    }

    fn render_heading(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let (shown, total) = self.counts();
        let sets = self.collection.as_ref().map(|f| f.format.sets.join(", ")).unwrap_or_default();
        let mut heading = div().px_6().pt_5().pb_2().flex().flex_col().gap_1().child(
            div()
                .text_size(pt(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} · Cards overview", self.collection_name())),
        );
        heading = heading.child(div().text_color(c.text_muted).child(if sets.is_empty() {
            "This collection has no sets yet: right-click it in the sidebar for Edit Format's Sets…, or pick them in its format.toml.".to_owned()
        } else {
            format!("{shown} of {total} cards · sets {sets} · drag a card onto a deck, or right-click it for Decks")
        }));
        if let Some(search) = &self.search {
            heading = heading.child(div().pt_2().max_w(pt(420.)).child(Input::new(search).small()));
        }
        heading
    }

    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = self.list_width;
        let full = |el: Div| if width > px(0.) { el.w(width) } else { el.w_full() };
        if ix == 0 {
            return full(self.render_heading(cx)).into_any_element();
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
            let message = if !self.loaded {
                "Reading cards…"
            } else if self.pool.cards.is_empty() {
                "No cards: this format's sets have none, or their folders are missing."
            } else {
                "No card matches the filter."
            };
            return div().px_6().py_4().text_color(colors.text_placeholder).child(message).into_any_element();
        }
        let card_width = self.card_width;
        let this = cx.entity().downgrade();
        let decks = Rc::new(self.menu_decks());
        let mut cards = Vec::new();
        for card_ix in start..end {
            let key = self.shown[card_ix].clone();
            let Some(card) = self.pool.get(&key).cloned() else { continue };
            let code = key.split_once(':').map_or("", |(code, _)| code);
            let (root, meta) = self.looks.get(code).cloned().unwrap_or_default();
            let image =
                crate::card_image::view(&card, &meta, &root, card_width, format!("format-cards:{key}"), window, cx);
            let card = Arc::new(card);
            let drag = PoolDrag {
                key: key.clone(),
                folder: self.folder.clone(),
                card: Some(card.clone()),
                look: Some((root, meta)),
            };
            let (this, decks, menu_key) = (this.clone(), decks.clone(), key.clone());
            let file = self.card_file(&key);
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
                .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                .child(image)
                .context_menu(move |menu, window, cx| {
                    let (edit_this, file) = (this.clone(), file.clone());
                    let (this, decks, key) = (this.clone(), decks.clone(), menu_key.clone());
                    let menu = menu.submenu("Decks", window, cx, move |menu, window, cx| {
                        if decks.is_empty() {
                            return menu.item(PopupMenuItem::new("No decks in this collection yet").disabled(true));
                        }
                        decks_menu(menu, &decks, "", &this, &key, window, cx)
                    });
                    menu.item(PopupMenuItem::separator()).item(
                        PopupMenuItem::new("Edit Card").disabled(file.is_none()).on_click(move |_, _, cx| {
                            if let Some(file) = file.clone() {
                                edit_this.update(cx, |_, cx| cx.emit(OverviewEvent::Open(file))).ok();
                            }
                        }),
                    )
                });
            cards.push(el.into_any_element());
        }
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
            .into_any_element()
    }
}

/// The folders directly in the folder `dir` that hold a deck of `decks` (by
/// key), at any depth, and the decks directly in it: the Decks menu's rows.
pub(crate) fn menu_rows(decks: &[(String, String)], dir: &str) -> (Vec<String>, Vec<(String, String)>) {
    let (mut folders, mut here) = (Vec::new(), Vec::new());
    for (key, name) in decks {
        let own = card::play::split_key(key).map_or("", |(_, stem)| card::decks::dir_of(stem));
        if own == dir {
            here.push((key.clone(), name.clone()));
            continue;
        }
        let inside = if dir.is_empty() { Some(own) } else { own.strip_prefix(dir).and_then(|r| r.strip_prefix('/')) };
        if let Some(next) = inside.and_then(|rest| rest.split('/').next()) {
            let folder = card::decks::in_dir(dir, next);
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    (folders, here)
}

/// Decks ▸ a submenu per folder, then a deck ▸ its sections, each adding a
/// copy of the card `card` there.
fn decks_menu(
    mut menu: PopupMenu,
    decks: &Rc<Vec<(String, String)>>,
    dir: &str,
    this: &WeakEntity<FormatCards>,
    card: &str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let (folders, here) = menu_rows(decks, dir);
    for folder in folders {
        let (this, card, decks) = (this.clone(), card.to_owned(), decks.clone());
        let label = format!("{}/", card::decks::base_of(&folder));
        menu = menu.submenu(label, window, cx, move |menu, window, cx| {
            decks_menu(menu, &decks, &folder, &this, &card, window, cx)
        });
    }
    for (deck, name) in here {
        let (this, card) = (this.clone(), card.to_owned());
        menu = menu.submenu(name, window, cx, move |mut menu, _, _| {
            for part in Part::ALL {
                let (this, card, deck) = (this.clone(), card.clone(), deck.clone());
                menu = menu.item(PopupMenuItem::new(part.title()).on_click(move |_, _, cx| {
                    this.update(cx, |o, cx| o.choose_deck(&deck, &card, part, cx)).ok();
                }));
            }
            menu
        });
    }
    menu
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
        div().id("format-cards").size_full().bg(colors.editor_background).child(
            list(self.list.clone(), cx.processor(|this, ix, window, cx| this.render_item(ix, window, cx))).size_full(),
        )
    }
}
