//! The pool: every card of the sets used for constructed (tokens left
//! out), as a grid of card images laid out a row at a time, only the rows
//! in view drawn, so a thousand cards scroll as fast as ten. Above it a
//! search (name, type line, rules text) and filters (set, color, type,
//! rarity, mana value, by `card::filter::CardFilter`) and a sort. Each
//! card shows how many copies the deck holds. Double-click adds one to
//! the main deck; drag it into a column of the deck area; right-click
//! for Add to Main Deck, Add to Sideboard and Edit Card. A card dragged
//! out of the deck and dropped here is one copy fewer.
use super::area::{Drag, ghost};
use super::menu::Target;
use super::*;
use card::filter::{CardFilter, Facts};
use card::stats::ColorGroup;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

/// The narrowest a pool card gets before a row holds one fewer.
const MIN_CARD: f32 = 104.;
const GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PoolSort {
    #[default]
    Name,
    ManaValue,
    Color,
    Set,
}

impl PoolSort {
    const ALL: [PoolSort; 4] = [PoolSort::Name, PoolSort::ManaValue, PoolSort::Color, PoolSort::Set];

    fn label(self) -> &'static str {
        match self {
            PoolSort::Name => "Name",
            PoolSort::ManaValue => "Mana value",
            PoolSort::Color => "Color",
            PoolSort::Set => "Set",
        }
    }
}

/// What the pool shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct PoolFilter {
    /// The search box's words.
    pub text: String,
    /// Set codes; none: every set.
    pub sets: Vec<String>,
    /// Color, type, rarity and mana value.
    pub cards: CardFilter,
    pub sort: PoolSort,
    /// The type, rarity and set filters show (More Filters).
    pub more: bool,
}

impl PoolFilter {
    fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.sets.is_empty() && self.cards.is_empty()
    }

    /// The filters More Filters folds away that are on.
    fn hidden(&self) -> usize {
        self.cards.types.len() + self.cards.rarities.len() + self.sets.len()
    }
}

const TYPES: [(&str, &str); 7] = [
    ("creature", "Creature"),
    ("instant", "Instant"),
    ("sorcery", "Sorcery"),
    ("enchantment", "Enchantment"),
    ("artifact", "Artifact"),
    ("planeswalker", "Planeswalker"),
    ("land", "Land"),
];
const RARITIES: [(&str, &str); 4] =
    [("common", "Common"), ("uncommon", "Uncommon"), ("rare", "Rare"), ("mythic", "Mythic")];

fn color_rank(card: &card::Card) -> usize {
    let group = ColorGroup::of(card);
    ColorGroup::ALL.iter().position(|g| *g == group).unwrap_or(0)
}

/// A small toggle in the filter bar.
fn chip(
    cx: &Context<DeckView>,
    id: impl Into<ElementId>,
    label: impl IntoElement,
    on: bool,
    action: impl Fn(&mut PoolFilter) + 'static,
) -> Stateful<Div> {
    let c = theme::colors(cx);
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap_1()
        .px_1p5()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .cursor_pointer()
        .map(|el| {
            if on {
                el.border_color(c.border_focused).bg(c.ghost_element_selected).text_color(c.text_accent)
            } else {
                el.border_color(c.border_variant).text_color(c.text_muted).hover(|h| h.bg(c.ghost_element_hover))
            }
        })
        .child(label)
        .on_click(cx.listener(move |v, _, _, cx| {
            action(&mut v.filter);
            v.refilter();
            v.pool_scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }))
}

impl DeckView {
    /// The pool's cards the filter lets through, sorted: [`DeckView::shown`].
    pub(crate) fn refilter(&mut self) {
        let filter = CardFilter { text: self.filter.text.clone(), ..self.filter.cards.clone() };
        let sets = &self.filter.sets;
        let mut cards: Vec<card::play::PoolCard> = self
            .pool
            .iter()
            .filter(|c| !c.is_token())
            .filter(|c| sets.is_empty() || sets.iter().any(|code| code == c.set))
            .filter(|c| filter.matches(c.card, Facts::default()))
            .collect();
        let name = |c: &card::play::PoolCard| c.card.name.to_lowercase();
        match self.filter.sort {
            PoolSort::Name => cards.sort_by_cached_key(|c| (name(c), c.key.to_owned())),
            PoolSort::ManaValue => cards.sort_by_cached_key(|c| {
                (card::stats::is_land(c.card), c.card.mana_value(), color_rank(c.card), name(c))
            }),
            PoolSort::Color => {
                cards.sort_by_cached_key(|c| (color_rank(c.card), c.card.mana_value(), name(c), c.key.to_owned()))
            }
            PoolSort::Set => cards.sort_by_cached_key(|c| (c.set.to_owned(), name(c), c.key.to_owned())),
        }
        self.shown = cards.into_iter().map(|c| c.key.to_owned()).collect();
    }

    /// One copy of a pool card more in `part`, where the area's sort (or a
    /// custom area's arrangement) puts it.
    pub(crate) fn add_card(&mut self, key: &str, part: Part, cx: &mut Context<Self>) -> Result<()> {
        let slot = Slot::Card(key.to_owned());
        self.edit(cx, |deck, cards| deck.drop_copy(None, &slot, part, None, cards))
    }

    /// The pool's width, and the card width and cards per row in it.
    pub(super) fn pool_width(&self, window: &Window, cx: &App) -> f32 {
        let width = f32::from(window.viewport_size().width);
        let z = crate::zoom::get(cx);
        (width * 0.28).clamp(260. * z, 430. * z)
    }

    fn pool_grid(&self, width: f32, cx: &App) -> (usize, f32) {
        let z = crate::zoom::get(cx);
        let inner = width - 24. * z - 2.;
        let gap = GAP * z;
        let columns = (((inner + gap) / (MIN_CARD * z + gap)).floor() as usize).max(1);
        let card = ((inner - gap * (columns - 1) as f32) / columns as f32).floor().max(48.);
        (columns, card)
    }

    fn filter_bar(&self, cx: &Context<Self>) -> Div {
        let f = &self.filter;
        let mut colors = row().gap_1();
        for (i, (letter, group)) in "WUBRG".chars().zip(&ColorGroup::ALL[..5]).enumerate() {
            let on = f.cards.colors.contains(letter);
            let label = row().gap_1().child(crate::set_overview::group_dot(*group)).child(letter.to_string());
            colors = colors.child(chip(cx, ("pool-color", i), label, on, move |f| {
                let mut chosen: String = f.cards.colors.chars().filter(|c| *c != letter).collect();
                if !on {
                    chosen.push(letter);
                }
                f.cards.colors = "WUBRG".chars().filter(|c| chosen.contains(*c)).collect();
            }));
        }
        colors = colors
            .child(chip(cx, "pool-multi", "Multicolor", f.cards.multicolor, |f| {
                f.cards.multicolor = !f.cards.multicolor
            }))
            .child(chip(cx, "pool-colorless", "Colorless", f.cards.colorless, |f| {
                f.cards.colorless = !f.cards.colorless
            }));
        let mut mana = row().gap_1().child(note("Mana value", cx));
        for value in 0..=6u32 {
            let top = value == 6;
            let on = f.cards.mana_min == Some(value) && f.cards.mana_max == if top { None } else { Some(value) };
            let label = if top { "6+".to_owned() } else { value.to_string() };
            mana = mana.child(chip(cx, ("pool-mana", value as usize), label, on, move |f| {
                (f.cards.mana_min, f.cards.mana_max) = match on {
                    true => (None, None),
                    false => (Some(value), if top { None } else { Some(value) }),
                };
            }));
        }
        let mut types = row().gap_1();
        for (i, (word, label)) in TYPES.into_iter().enumerate() {
            let on = f.cards.types.iter().any(|t| t == word);
            types = types.child(chip(cx, ("pool-type", i), label, on, move |f| f.cards.toggle_type(word)));
        }
        let mut more = row().gap_1();
        for (i, (word, label)) in RARITIES.into_iter().enumerate() {
            let on = f.cards.rarities.iter().any(|r| r == word);
            more = more.child(chip(cx, ("pool-rarity", i), label, on, move |f| {
                if on {
                    f.cards.rarities.retain(|r| r != word);
                } else {
                    f.cards.rarities.push(word.to_owned());
                }
            }));
        }
        let pool_sets = self.sets.pool_sets();
        if pool_sets.len() > 1 {
            for (i, (code, _)) in pool_sets.into_iter().enumerate() {
                let on = f.sets.contains(&code);
                more = more.child(chip(cx, ("pool-set", i), code.clone(), on, move |f| {
                    if on {
                        f.sets.retain(|c| *c != code);
                    } else {
                        f.sets.push(code.clone());
                    }
                }));
            }
        }
        let hidden = f.hidden();
        let toggle = match (f.more, hidden) {
            (true, _) => "Fewer Filters".to_owned(),
            (false, 0) => "More Filters".to_owned(),
            (false, n) => format!("More Filters ({n})"),
        };
        let mut sort = row().gap_1().child(chip(cx, "pool-more", toggle, hidden > 0 && !f.more, |f| f.more = !f.more));
        sort = sort.child(note("Sort", cx));
        for (i, by) in PoolSort::ALL.into_iter().enumerate() {
            sort = sort.child(chip(cx, ("pool-sort", i), by.label(), f.sort == by, move |f| f.sort = by));
        }
        if !f.is_empty() {
            sort = sort.child(button(cx, "pool-clear", "Clear Filters", false, |v, cx| {
                v.filter = PoolFilter { sort: v.filter.sort, more: v.filter.more, ..PoolFilter::default() };
                v.search_value = Some(String::new());
                v.refilter();
                cx.notify();
                Ok(())
            }));
        }
        let bar = stack().gap_1().child(colors).child(mana);
        let bar = if f.more { bar.child(types).child(more) } else { bar };
        bar.child(sort)
    }

    /// The rows `range` of the grid.
    fn pool_rows(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (columns, width) = (self.pool_columns.max(1), self.pool_card);
        let height = f32::from(crate::card_image::height_for(px(width)));
        let gap = GAP * crate::zoom::get(cx);
        let c = theme::colors(cx);
        let mut rows = Vec::new();
        for row_ix in range {
            let mut cards = div().flex().flex_row().gap(px(gap)).h(px(height + gap)).px(px(12. * crate::zoom::get(cx)));
            for ix in row_ix * columns..((row_ix + 1) * columns).min(self.shown.len()) {
                let key = self.shown[ix].clone();
                let Some((card, look)) = self.slot_card(&Slot::Card(key.clone())) else { continue };
                let image = crate::card_image::view(
                    &card,
                    &look.meta,
                    &look.root,
                    px(width),
                    format!("deck-pool-{key}"),
                    window,
                    cx,
                );
                let (main, side) = self
                    .open
                    .as_ref()
                    .map_or((0, 0), |open| (open.counts.get(Part::Main, &key), open.counts.get(Part::Sideboard, &key)));
                let held = match (main, side) {
                    (0, 0) => None,
                    (m, 0) => Some(format!("×{m}")),
                    (0, s) => Some(format!("SB {s}")),
                    (m, s) => Some(format!("×{m} · SB {s}")),
                };
                // The set's code, muted, when the pool has several sets.
                let tag = self.set_tag(&Slot::Card(key.clone())).map(str::to_owned);
                let badge = (held.is_some() || tag.is_some()).then(|| {
                    div()
                        .absolute()
                        .top(px(height * 0.12))
                        .right(px(width * 0.08))
                        .flex()
                        .gap_1()
                        .px_1()
                        .rounded(pt(4.))
                        .bg(c.editor_background)
                        .border_1()
                        .border_color(if held.is_some() { c.text_accent } else { c.border })
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .children(tag.map(|code| div().text_color(c.text_muted).child(code)))
                        .children(held.map(|text| div().text_color(c.text_accent).child(text)))
                });
                let shown = Shown::Pool(key.clone());
                let drag = Drag {
                    stem: self.open.as_ref().map(|o| o.stem.clone()).unwrap_or_default(),
                    from: None,
                    slot: Slot::Card(key.clone()),
                };
                let this = cx.entity().downgrade();
                let tile = div()
                    .id(("pool-card", ix))
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .flex_none()
                    .rounded(px(width * 0.05))
                    .cursor_pointer()
                    .child(image)
                    .children(badge)
                    .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hovered(shown.clone(), *over, cx)))
                    .on_click(cx.listener({
                        let key = key.clone();
                        move |v, e: &ClickEvent, _, cx| {
                            if e.click_count() == 2
                                && let Err(err) = v.add_card(&key, Part::Main, cx)
                            {
                                v.error = Some(format!("{err:#}"));
                            }
                            cx.notify();
                        }
                    }))
                    .on_drag(drag, move |drag, _, _, cx| ghost(&this, drag, width, cx));
                cards = cards.child(self.with_menu(tile, Target::Pool(key), cx));
            }
            rows.push(cards.into_any_element());
        }
        rows
    }

    /// The pool column: its heading, search, filters and grid.
    pub(super) fn pool_column(&mut self, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let (columns, card) = self.pool_grid(width, cx);
        if (columns, card) != (self.pool_columns, self.pool_card) {
            self.pool_columns = columns;
            self.pool_card = card;
        }
        let total = self.pool.iter().filter(|c| !c.is_token()).count();
        let mut head = stack().gap_2().px_3().pt_3().child(row().justify_between().child(heading("Pool")).child(note(
            if self.shown.len() == total {
                ui::count(total, "card", "cards")
            } else {
                format!("{} of {total}", self.shown.len())
            },
            cx,
        )));
        if let Some(inputs) = &self.inputs {
            head = head.child(Input::new(&inputs.search).small());
        }
        head = head.child(self.filter_bar(cx));
        let rows = self.shown.len().div_ceil(columns);
        let body = if !self.pool_loaded {
            div().p_3().child(note("Reading the cards…", cx)).into_any_element()
        } else if self.sets.pool_sets().is_empty() {
            div()
                .p_3()
                .child(note(
                    "No set is used for constructed yet. Pick the sets to build from under Constructed on Play \
                     Mode's Home page: their cards show here.",
                    cx,
                ))
                .into_any_element()
        } else if total == 0 {
            div()
                .p_3()
                .child(note(
                    "The sets used for constructed have no cards yet. Make some in the editor, or pick other \
                     sets under Constructed on Play Mode's Home page.",
                    cx,
                ))
                .into_any_element()
        } else if rows == 0 {
            div().p_3().child(note("No card matches the filters.", cx)).into_any_element()
        } else {
            let list = uniform_list(
                "deck-pool",
                rows,
                cx.processor(|this, range, window, cx| this.pool_rows(range, window, cx)),
            )
            .track_scroll(&self.pool_scroll)
            .size_full();
            div().flex_1().min_h_0().pt_2().child(list).into_any_element()
        };
        div()
            .id("deck-pool-column")
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .min_h_0()
            .border_r_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .child(head.pb_2())
            .child(body)
            .drag_over::<Drag>(
                move |s, drag: &Drag, _, _| if drag.from.is_some() { s.bg(c.ghost_element_hover) } else { s },
            )
            .on_drop(cx.listener(|v, drag: &Drag, _, cx| {
                if let Some(from) = drag.from
                    && let Err(err) = v.edit(cx, |deck, _| {
                        deck.add_slot(from, &drag.slot, -1);
                        Ok(())
                    })
                {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
    }
}
