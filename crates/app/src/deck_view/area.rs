//! The deck area: the main deck and the sideboard, each a row of columns
//! of overlapping cards (each card's title shows, the last one whole), as
//! the draft's deck builder has them. A card's copies are one stack with
//! its count and − / + on it. Sorted by mana cost or by color, or
//! arranged by dragging: up or down a column, to another column, to an
//! empty one (there is always one at the end) or between the main deck
//! and the sideboard (one copy moves); any drag makes that area custom.
//! Where each stack sits is the deck file's `[layout]`
//! (`card::decks::DeckLayout`).
use super::menu::Target;
use super::*;
use card::decks::{self, DeckLayout, Sort};
use gpui_kit::prelude::FluentBuilder as _;

/// A stack, or a card of the pool, being dragged.
#[derive(Clone)]
pub(crate) struct Drag {
    /// The deck open when the drag started.
    pub stem: String,
    /// The part it comes from; `None` from the pool.
    pub from: Option<Part>,
    pub slot: Slot,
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
    }
}

impl DeckView {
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
        let n = count(Part::Main).max(count(Part::Sideboard)).max(5) as f32;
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
            .on_click({
                let slot = slot.clone();
                cx.listener(move |v, e: &ClickEvent, _, cx| {
                    // A double-click moves one copy across.
                    if e.click_count() == 2 && matches!(slot, Slot::Card(_)) {
                        let to = if part == Part::Main { Part::Sideboard } else { Part::Main };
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
            .drag_over::<Drag>(move |s, drag: &Drag, _, _| {
                if part == Part::Sideboard && matches!(drag.slot, Slot::Basic(_)) {
                    s
                } else {
                    s.bg(c.ghost_element_hover)
                }
            })
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(err) = v.drop_on(drag, part, Some((column, index)), cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
    }

    /// The main deck's added basics: − n Plains + …, and Suggest Lands.
    fn basics_row(&self, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let counts = open.deck.basics.counts();
        let mut lands = row().gap_2().child(note("Basics", cx));
        for (i, count) in counts.into_iter().enumerate() {
            let slot = Slot::Basic(i);
            let step = |label: &'static str, delta: i32, id: (&'static str, usize)| {
                let slot = slot.clone();
                button(cx, id, label, false, move |v, cx| {
                    v.edit(cx, |deck, _| {
                        deck.add_slot(Part::Main, &slot, delta);
                        Ok(())
                    })
                })
                .px_1p5()
            };
            lands = lands.child(
                row()
                    .gap_1()
                    .child(step("−", -1, ("basic-minus", i)))
                    .child(format!("{count} {}", decks::basic_name(i)))
                    .child(step("+", 1, ("basic-plus", i))),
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
        let total = match part {
            Part::Main => open.deck.main_count(),
            Part::Sideboard => open.deck.sideboard_count(),
        };
        let title = match part {
            Part::Main => "Main Deck",
            Part::Sideboard => "Sideboard",
        };
        let mut header = row().child(heading(format!("{title} · {total}"))).child(note("Sort", cx));
        for (i, sort) in [Sort::Cost, Sort::Color].into_iter().enumerate() {
            header = header.child(button(
                cx,
                (if part == Part::Main { "sort-main" } else { "sort-side" }, i),
                sort.label(),
                area.sort == sort,
                move |v, cx| v.sort_area(part, sort, cx),
            ));
        }
        if area.sort == Sort::Custom {
            // Arranged by dragging: a state, not a third choice.
            header = header.child(note("Custom order", cx).italic().ml_2());
        }
        if part == Part::Main {
            header =
                header
                    .child(div().flex_1())
                    .child(button(cx, "suggest-lands", "Suggest Lands", false, |v, cx| v.suggest_lands(cx)));
        }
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
                (if part == Part::Main { "main-end" } else { "side-end" }, ci),
                (part, ci, col.len()),
                strip * 2.,
                cx,
            );
            column = column.child(if col.is_empty() {
                zone.min_h(px(full)).border_1().border_color(c.border_variant)
            } else {
                zone
            });
            columns = columns.child(column);
        }
        if area.columns.last().is_none_or(|col| !col.is_empty()) && n < decks::MAX_COLUMNS {
            let zone = self
                .drop_zone(if part == Part::Main { "main-new" } else { "side-new" }, (part, n, 0), full, cx)
                .border_1()
                .border_color(c.border_variant)
                .flex()
                .items_center()
                .justify_center()
                .child(note(if n == 0 { "Drop cards here" } else { "New column" }, cx));
            columns = columns.child(
                div().flex().flex_col().flex_none().w(px(width)).child(note("", cx).mb_1().min_h(pt(14.))).child(zone),
            );
        }
        let mut panel = panel(cx).id(SharedString::from(format!("{}-area", part_id(part)))).child(header);
        if part == Part::Main {
            panel = panel.child(self.basics_row(cx));
        }
        panel.child(columns).on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
            if let Err(err) = v.drop_on(drag, part, None, cx) {
                v.error = Some(format!("{err:#}"));
            }
            cx.notify();
        }))
    }

    /// Both areas, laid out for `available` points across.
    pub(super) fn areas(&self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let layout = open.deck.shown_layout(&self.pool.cards);
        let width = self.column_width(available, &layout, cx);
        stack()
            .gap_3()
            .child(self.area(&layout, Part::Main, width, window, cx))
            .child(self.area(&layout, Part::Sideboard, width, window, cx))
            .child(note(
                "Drag to rearrange, to an empty column, to the other part (one copy) or to the pool (one copy \
                 out) · Double-click moves one across · Right-click for more",
                cx,
            ))
    }
}
