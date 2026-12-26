//! The deck's three sections: the main deck, the sideboard and the cards
//! of interest, each a row of columns of overlapping cards (each card's
//! title shows, the last one whole), as the draft's deck builder has them,
//! or (**Free**) cards placed anywhere. A card's copies are one stack with
//! its count and − / + on it. A section is sorted by mana value or by
//! color, or arranged by dragging: up or down a column, to another column,
//! to an empty one (there is always one at the end), anywhere in a free
//! section, or to another section (one copy moves); a drag in a sorted
//! section makes it **Columns**. A card dragged from the format's card
//! overview (in another pane) lands where it is dropped, one copy more
//! ([`PoolDrag`]). The main deck and the sideboard add and remove
//! ordinary basic lands.
//! Where each stack sits is the deck file's `[layout]`
//! (`card::decks::DeckLayout`).
use super::menu::Target;
use super::*;
use card::decks::{self, DeckLayout, Sort};
use gpui_kit::prelude::FluentBuilder as _;

/// A stack of the deck being dragged.
#[derive(Clone)]
pub(crate) struct Drag {
    /// The deck open when the drag started.
    pub stem: String,
    /// The part it comes from; `None` from the pool.
    pub from: Option<Part>,
    pub slot: Slot,
}

/// A card of a format's card overview being dragged (onto a deck in the
/// sidebar, or a section of a deck's preview): one copy more where it
/// lands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PoolDrag {
    /// Its key, `SWE:shock`.
    pub key: String,
    /// The format whose overview it comes from.
    pub folder: String,
    /// What follows the pointer: the card, as the overview drew it.
    pub card: Option<std::sync::Arc<card::Card>>,
    pub look: Option<(PathBuf, card::SetMeta)>,
}

impl Render for PoolDrag {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (Some(card), Some((root, meta))) = (&self.card, &self.look) else {
            return div()
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(theme::colors(cx).element_background)
                .child(self.key.clone());
        };
        let image = crate::card_image::view(card, meta, root, px(120.), "pool-drag", window, cx);
        div().opacity(0.85).shadow_lg().child(image)
    }
}

/// What follows the pointer while dragging: the card itself.
pub(crate) struct Ghost {
    card: Option<(card::Card, Look)>,
    width: f32,
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((card, look)) = &self.card else { return div() };
        let image = crate::card_image::view(card, &look.meta, &look.root, px(self.width), "deck-drag", window, cx);
        div().opacity(0.85).shadow_lg().child(image)
    }
}

pub(crate) fn ghost(this: &WeakEntity<DeckView>, drag: &Drag, width: f32, cx: &mut App) -> Entity<Ghost> {
    let card = this.upgrade().and_then(|view| {
        let view = view.read(cx);
        view.slot_card(&drag.slot).map(|(card, look)| (card.into_owned(), look))
    });
    cx.new(|_| Ghost { card, width })
}

/// How much of a stack shows above the next one in its column: its title
/// bar, then a band of its art holding its count and − / +, so they never
/// cover the card's name.
fn strip(width: f32, cx: &App) -> (f32, f32) {
    let title = (width * 0.15).floor();
    (title, (title + 20. * crate::zoom::get(cx)).max(21.))
}

fn part_id(part: Part) -> &'static str {
    match part {
        Part::Main => "main",
        Part::Sideboard => "side",
        Part::Interest => "interest",
    }
}

impl DeckView {
    /// A card of the overview dropped on `to`, at a column and position
    /// or (`None`) where the section puts it: one copy more.
    pub(crate) fn drop_pool(
        &mut self,
        drag: &PoolDrag,
        to: Part,
        at: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let slot = Slot::Card(drag.key.clone());
        self.edit(cx, |deck, cards| deck.drop_copy(None, &slot, to, at, cards))
    }

    /// Where the pointer is in the free section `part`, in points at 100%,
    /// for a card held by its middle top.
    fn free_point(&self, part: Part, width: f32, window: &Window, cx: &App) -> (f32, f32) {
        let z = crate::zoom::get(cx);
        let bounds = self.free_bounds.borrow().get(&part).copied().unwrap_or_default();
        let at = window.mouse_position() - bounds.origin;
        ((f32::from(at.x) - width / 2.) / z, (f32::from(at.y) - 12. * z) / z)
    }

    /// `drag` dropped on `to`, at a column and position or (`None`) where
    /// the area puts it.
    pub(crate) fn drop_on(
        &mut self,
        drag: &Drag,
        to: Part,
        at: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.open.as_ref().is_none_or(|open| open.stem != drag.stem) {
            return Ok(());
        }
        self.edit(cx, |deck, cards| deck.drop_copy(drag.from, &drag.slot, to, at, cards))
    }

    pub(crate) fn sort_area(&mut self, part: Part, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.edit(cx, |deck, cards| {
            deck.sort_area(part, sort, cards);
            Ok(())
        })
    }

    /// Cards per row of columns and their width, for both areas alike.
    fn column_width(&self, available: f32, layout: &DeckLayout, cx: &App) -> f32 {
        let z = crate::zoom::get(cx);
        let count = |part| {
            let columns = &layout.area(part).columns;
            columns.len() + usize::from(columns.last().is_none_or(|col: &Vec<Slot>| !col.is_empty()))
        };
        let n = Part::ALL.into_iter().map(count).max().unwrap_or(0).max(5) as f32;
        let gap = 8. * z;
        let fits = ((available + gap) / (112. * z + gap)).floor().max(1.);
        let per_row = n.min(fits);
        ((available - gap * (per_row - 1.)) / per_row).floor().clamp(84. * z, 165. * z)
    }

    /// A stack: its card, its count with − and +, a drop line above it.
    fn tile(
        &self,
        part: Part,
        slot: &Slot,
        (column, index, last): (usize, usize, bool),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme::colors(cx);
        let Some(open) = &self.open else { return div().into_any_element() };
        let count = open.counts.stack(part, slot);
        let height = f32::from(crate::card_image::height_for(px(width)));
        let key = match slot {
            Slot::Card(key) => key.clone(),
            Slot::Basic(index) => format!("~basic/{index}"),
        };
        let image = match self.slot_card(slot) {
            Some((card, look)) => crate::card_image::view(
                &card,
                &look.meta,
                &look.root,
                px(width),
                format!("deck-{}-{key}", part_id(part)),
                window,
                cx,
            ),
            None => div()
                .w(px(width))
                .h(px(height))
                .p_1()
                .rounded(px(width * 0.05))
                .border_1()
                .border_color(c.error)
                .bg(c.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(key.clone())
                .child(note("Not in the pool", cx))
                .into_any_element(),
        };
        let (title, strip) = strip(width, cx);
        let group = SharedString::from(format!("deck-tile-{}-{key}", part_id(part)));
        let this = cx.entity().downgrade();
        let drag = Drag { stem: open.stem.clone(), from: Some(part), slot: slot.clone() };
        let step = |id: &'static str, label: &'static str, delta: i32| {
            let slot = slot.clone();
            div()
                .id(id)
                .test_support()
                .px_1()
                .rounded(pt(3.))
                .cursor_pointer()
                .hover(|el| el.bg(c.ghost_element_hover))
                .child(label)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    if let Err(err) = v.edit(cx, |deck, _| {
                        deck.add_slot(part, &slot, delta);
                        Ok(())
                    }) {
                        v.error = Some(format!("{err:#}"));
                    }
                    cx.notify();
                }))
        };
        let pill = div()
            .absolute()
            .top(px(title + 1.))
            .right(px(width * 0.03))
            .flex()
            .items_center()
            .gap_0p5()
            .px_0p5()
            .rounded(pt(4.))
            .bg(c.editor_background)
            .border_1()
            .border_color(c.border)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(c.text)
            .child(step("minus", "−", -1))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("×{count}")))
            .child(step("plus", "+", 1));
        // The set's code, muted, on the band left of the count, when the
        // pool has several sets and the card is wide enough for both.
        let tag = self.set_tag(slot).filter(|_| width >= 110. * crate::zoom::get(cx)).map(|code| {
            div()
                .absolute()
                .top(px(title + 1.))
                .left(px(width * 0.03))
                .px_1()
                .rounded(pt(4.))
                .bg(c.editor_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(c.text_muted)
                .child(code.to_owned())
        });
        let shown = Shown::Stack(part, slot.clone());
        let tile = div()
            .id(SharedString::from(format!("deck-tile-{}-{key}", part_id(part))))
            .test_support()
            .group(group.clone())
            .relative()
            .w(px(width))
            .flex_none()
            .overflow_hidden()
            .rounded(px(width * 0.05))
            .cursor_pointer()
            .when(!last, |el| el.h(px(strip)))
            .child(image)
            .children(tag)
            .child(pill)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(3.))
                    .group_drag_over::<Drag>(group, |s| s.bg(c.text_accent)),
            )
            .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hovered(shown.clone(), *over, cx)))
            .on_drag(drag, move |drag, _, _, cx| ghost(&this, drag, width, cx))
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(err) = v.drop_on(drag, part, Some((column, index)), cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
            .on_drop(cx.listener(move |v, drag: &PoolDrag, _, cx| {
                if let Err(err) = v.drop_pool(drag, part, Some((column, index)), cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
            .on_click({
                let slot = slot.clone();
                cx.listener(move |v, e: &ClickEvent, _, cx| {
                    // A double-click moves one copy across.
                    if e.click_count() == 2 && matches!(slot, Slot::Card(_)) {
                        let to = super::menu::other(part);
                        if let Err(err) = v.edit(cx, |deck, cards| deck.drop_copy(Some(part), &slot, to, None, cards)) {
                            v.error = Some(format!("{err:#}"));
                        }
                    }
                    cx.notify();
                })
            });
        self.with_menu(tile, Target::Stack(part, slot.clone()), cx)
    }

    /// The space under a column's last card, and an empty column: drop
    /// targets that light up while a card is over them.
    fn drop_zone(
        &self,
        id: impl Into<ElementId>,
        (part, column, index): (Part, usize, usize),
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        div()
            .id(id)
            .flex_1()
            .min_h(px(height))
            .rounded(pt(5.))
            .drag_over::<Drag>(move |s, _, _, _| s.bg(c.ghost_element_hover))
            .drag_over::<PoolDrag>(move |s, _, _, _| s.bg(c.ghost_element_hover))
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(err) = v.drop_on(drag, part, Some((column, index)), cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
            .on_drop(cx.listener(move |v, drag: &PoolDrag, _, cx| {
                if let Err(err) = v.drop_pool(drag, part, Some((column, index)), cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
    }

    /// A section's added basics: − n Plains + … (the main deck's are what
    /// a game shuffles up).
    fn basics_row(&self, part: Part, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let counts = open.deck.basics_of(part).counts();
        let mut lands = row().gap_2().child(note("Basics", cx));
        for (i, count) in counts.into_iter().enumerate() {
            let slot = Slot::Basic(i);
            let step = |label: &'static str, delta: i32, id: &'static str| {
                let slot = slot.clone();
                button(cx, (SharedString::from(format!("{id}-{}", part_id(part))), i), label, false, move |v, cx| {
                    v.edit(cx, |deck, _| {
                        deck.add_slot(part, &slot, delta);
                        Ok(())
                    })
                })
                .px_1p5()
                .test_support()
            };
            lands = lands.child(
                row()
                    .gap_1()
                    .child(step("−", -1, "basic-minus"))
                    .child(format!("{count} {}", decks::basic_name(i)))
                    .child(step("+", 1, "basic-plus")),
            );
        }
        lands
    }

    /// Fills the added basics up to a 60-card deck by the colored mana
    /// symbols of its spells (`card::decks::suggest_basics`).
    pub(crate) fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.edit(cx, |deck, cards| {
            deck.basics = decks::suggest_basics(deck, cards, decks::MIN_MAIN);
            Ok(())
        })
    }

    /// A section's header: its title and count, how it is laid out.
    fn area_header(&self, part: Part, sort: Sort, total: usize, cx: &mut Context<Self>) -> Div {
        let mut header = row().child(heading(format!("{} · {total}", part.title()))).child(note("Sort", cx));
        for (i, (label, choice)) in
            [("Mana value", Sort::Cost), ("Color", Sort::Color), ("Columns", Sort::Custom), ("Free", Sort::Free)]
                .into_iter()
                .enumerate()
        {
            let id = (SharedString::from(format!("sort-{}", part_id(part))), i);
            header = header.child(
                button(cx, id, label, sort == choice, move |v, cx| v.sort_area(part, choice, cx)).test_support(),
            );
        }
        if part == Part::Main {
            header = header
                .child(div().flex_1())
                .child(button(cx, "suggest-lands", "Suggest Lands", false, |v, cx| v.suggest_lands(cx)).test_support());
        }
        header
    }

    fn area(
        &self,
        layout: &DeckLayout,
        part: Part,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(open) = &self.open else { return div().id("no-area") };
        let c = theme::colors(cx);
        let area = layout.area(part);
        let header = self.area_header(part, area.sort, open.deck.part_count(part), cx);
        let body = if area.sort == Sort::Free {
            self.free_area(area, part, width, window, cx).test_support().into_any_element()
        } else {
            self.columns(area, part, width, window, cx).into_any_element()
        };
        panel(cx)
            .id(SharedString::from(format!("{}-area", part_id(part))))
            .debug_selector(move || format!("deck-area {}", part_id(part)))
            .child(header)
            // The cards of interest are kept in mind, not played: no basics row.
            .when(part != Part::Interest, |el| el.child(self.basics_row(part, cx)))
            .child(body)
            .drag_over::<PoolDrag>(move |s, _, _, _| s.border_color(c.border_focused))
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(err) = v.drop_on(drag, part, None, cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
            .on_drop(cx.listener(move |v, drag: &PoolDrag, _, cx| {
                if let Err(err) = v.drop_pool(drag, part, None, cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
    }

    /// A sorted or arranged section: its columns, a drop zone under each,
    /// and an empty column at the end.
    fn columns(
        &self,
        area: &card::decks::Area,
        part: Part,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(open) = &self.open else { return div() };
        let c = theme::colors(cx);
        let (_, strip) = strip(width, cx);
        let full = f32::from(crate::card_image::height_for(px(width)));
        let mut columns = div().flex().flex_row().flex_wrap().gap(px(8. * crate::zoom::get(cx))).items_stretch();
        let n = area.columns.len();
        for (ci, col) in area.columns.iter().enumerate() {
            let count: u32 = col.iter().map(|slot| open.counts.stack(part, slot)).sum();
            let label = match col.first().and_then(|slot| decks::heading(area.sort, slot, &self.pool.cards)) {
                Some(name) => format!("{name}  ·  {count}"),
                None if col.is_empty() => "Empty".into(),
                None => count.to_string(),
            };
            let mut column = div().flex().flex_col().flex_none().w(px(width)).child(note(label, cx).mb_1());
            for (index, slot) in col.iter().enumerate() {
                column = column.child(self.tile(part, slot, (ci, index, index + 1 == col.len()), width, window, cx));
            }
            let zone = self.drop_zone(
                (SharedString::from(format!("{}-end", part_id(part))), ci),
                (part, ci, col.len()),
                strip * 2.,
                cx,
            );
            column = column.child(
                if col.is_empty() { zone.min_h(px(full)).border_1().border_color(c.border_variant) } else { zone }
                    .test_support(),
            );
            columns = columns.child(column);
        }
        if area.columns.last().is_none_or(|col| !col.is_empty()) && n < decks::MAX_COLUMNS {
            let zone = self
                .drop_zone(SharedString::from(format!("{}-new", part_id(part))), (part, n, 0), full, cx)
                .border_1()
                .border_color(c.border_variant)
                .flex()
                .items_center()
                .justify_center()
                .child(note(if n == 0 { "Drop cards here" } else { "New column" }, cx))
                .test_support();
            columns = columns.child(
                div().flex().flex_col().flex_none().w(px(width)).child(note("", cx).mb_1().min_h(pt(14.))).child(zone),
            );
        }
        columns
    }

    /// A free section: each stack where it was put, whole; a card dropped
    /// anywhere on it lands there.
    fn free_area(
        &self,
        area: &card::decks::Area,
        part: Part,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        let z = crate::zoom::get(cx);
        let full = f32::from(crate::card_image::height_for(px(width)));
        let bottom = area.places.iter().map(|(_, _, y)| y * z + full).fold(full, f32::max);
        let mut field = div()
            .id(SharedString::from(format!("{}-free", part_id(part))))
            .relative()
            .w_full()
            .h(px(bottom + 24. * z))
            .rounded(pt(5.))
            .border_1()
            .border_color(c.border_variant)
            .drag_over::<Drag>(move |s, _, _, _| s.bg(c.ghost_element_hover))
            .drag_over::<PoolDrag>(move |s, _, _, _| s.bg(c.ghost_element_hover));
        let bounds = self.free_bounds.clone();
        field = field.child(
            canvas(
                move |b, _, _| {
                    bounds.borrow_mut().insert(part, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
        if area.places.is_empty() {
            field = field.child(div().p_3().child(note("Drop cards anywhere here", cx)));
        }
        for (i, (slot, x, y)) in area.places.iter().enumerate() {
            let tile = self.tile(part, slot, (0, i, true), width, window, cx);
            field = field.child(div().absolute().left(px(x * z)).top(px(y * z)).child(tile));
        }
        field
            .on_drop(cx.listener(move |v, drag: &Drag, window, cx| {
                let at = v.free_point(part, width, window, cx);
                if v.open.as_ref().is_some_and(|open| open.stem == drag.stem)
                    && let Err(err) = v.edit(cx, |deck, cards| deck.place_free(drag.from, &drag.slot, part, at, cards))
                {
                    v.error = Some(format!("{err:#}"));
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_drop(cx.listener(move |v, drag: &PoolDrag, window, cx| {
                let at = v.free_point(part, width, window, cx);
                let slot = Slot::Card(drag.key.clone());
                if let Err(err) = v.edit(cx, |deck, cards| deck.place_free(None, &slot, part, at, cards)) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }

    /// The three sections, laid out for `available` points across.
    pub(super) fn areas(&self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let layout = open.deck.shown_layout(&self.pool.cards);
        let width = self.column_width(available, &layout, cx);
        let mut all = stack().gap_3();
        for part in Part::ALL {
            all = all.child(self.area(&layout, part, width, window, cx));
        }
        all.child(note(
            "Drag to rearrange, to an empty column, anywhere in a Free section, or to another section (one copy) · \
             Drag cards in from the format's card overview · Double-click moves one to the main deck or sideboard · \
             Right-click for more",
            cx,
        ))
    }
}
