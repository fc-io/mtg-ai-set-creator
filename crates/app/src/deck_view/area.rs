//! The deck's three sections: the main deck, the sideboard and the cards
//! of interest, drawn as the draft's deck builder draws its own
//! (`crate::deck_sections`): columns of overlapping cards or (**Free**)
//! cards placed anywhere. Every copy is a card of its own. A section is
//! sorted by mana value or by color, or arranged by dragging; a drag in a
//! sorted section makes it **Columns**, and a drag to another section
//! moves that copy. A card dragged from the
//! collection's card overview (in another pane) lands where it is dropped, one
//! copy more ([`PoolDrag`]), as does a basic land dragged from the main
//! deck's land icons.
//! Where each copy sits is the deck file's `[layout]`
//! (`card::decks::DeckLayout`).
use super::menu::Target;
use super::missing_card::missing_card;
use super::*;
use crate::deck_sections::{self, At, FreeBounds, Look, OneCopy, Pointed, Sections, Selecting, ghost};
use card::decks::{self, DeckLayout, Sort, To};
use gpui_kit::component::menu::ContextMenuExt;

/// A card of the deck being dragged: `owner` is the deck's key.
pub(crate) type Drag = deck_sections::Drag<Slot, Part>;

/// Cards of a collection's card overview being dragged (onto a deck in the
/// sidebar, or a section of a deck's preview): one copy more of each where
/// they land.
#[derive(Clone)]
pub(crate) struct PoolDrag {
    /// Their keys, `SWE:shock`, in the overview's order.
    pub keys: std::rc::Rc<[String]>,
    /// What follows the pointer: the card held, then the next of a few.
    pub cards: Vec<ghost::Look>,
    /// How far from the first card's corner the pointer took it.
    pub grabbed: Point<Pixels>,
}

impl PoolDrag {
    fn slots(&self) -> Vec<Slot> {
        self.keys.iter().cloned().map(Slot::Card).collect()
    }
}

impl Render for PoolDrag {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.keys.len() > 1 {
            let shift = ghost::below_right(self.grabbed);
            let stack = ghost::stack(&self.cards, self.keys.len(), window, cx);
            return div().child(stack.relative().left(shift.x).top(shift.y));
        }
        let Some((card, meta, root)) = self.cards.first() else {
            return div()
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(theme::colors(cx).element_background)
                .children(self.keys.first().cloned());
        };
        let image = crate::card_image::view(card, meta, root, px(120.), "pool-drag", window, cx);
        div().opacity(0.85).shadow_lg().child(image)
    }
}

/// A card's name's line: what shows of one lying under another. Room for
/// a line of the app's small text at the least, which names a card that
/// can't be drawn ([`missing_card`]).
fn name_line(width: f32, cx: &App) -> f32 {
    (width * 0.15).floor().max(15. * crate::zoom::get(cx))
}

fn part_id(part: Part) -> &'static str {
    match part {
        Part::Main => "main",
        Part::Sideboard => "side",
        Part::Interest => "interest",
    }
}

impl DeckView {
    /// Cards of the overview dropped on `to`: one copy more of each, and
    /// those selected.
    pub(crate) fn drop_pool(&mut self, drag: &PoolDrag, to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        self.add_group(&drag.slots(), to, at, cx)
    }

    /// `drag` dropped on `to`: moved there; from another deck, copied, that
    /// one keeping its cards.
    pub(crate) fn drop_on(&mut self, drag: &Drag, to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        let group = drag.group();
        if self.key() != Some(drag.owner.as_str()) {
            let slots: Vec<Slot> = group.into_iter().map(|copy| copy.1).collect();
            return self.add_group(&slots, to, at, cx);
        }
        if group.is_empty() {
            // A land icon: one more.
            return self
                .edit(cx, |deck, cards| deck.add_copies(std::slice::from_ref(&drag.slot), to, at, cards).map(drop));
        }
        let was_selected = self.selecting.has(group[0].0, &group[0].1, group[0].2);
        self.move_group(&group, to, at, cx)?;
        if group.len() == 1 && !was_selected {
            self.selecting.clear();
        }
        Ok(())
    }

    pub(crate) fn sort_area(&mut self, part: Part, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        // A section sorted has the same copies: they stay selected.
        let selecting = std::mem::take(&mut self.selecting);
        let result = self.edit(cx, |deck, cards| {
            deck.sort_area(part, sort, cards);
            Ok(())
        });
        self.selecting = selecting;
        result
    }

    /// Where a drop `at` puts cards in `to`, the `held`th of them under the
    /// pointer.
    fn place_of(&self, to: Part, at: At, held: usize, window: &Window, cx: &App) -> To {
        match at {
            At::Column(column, index) => To::Column(column, index),
            At::Section => To::Own,
            At::Free { width } => {
                let (x, y) = self.free_point(to, width, window, cx);
                To::Free { x, y, held }
            }
        }
    }

    /// Cards per row of columns and their width, for both areas alike.
    fn column_width(&self, available: f32, layout: &DeckLayout, cx: &App) -> f32 {
        let z = crate::zoom::get(cx);
        let count = |part| deck_sections::columns_shown(&layout.area(part).columns);
        let n = Part::ALL.into_iter().map(count).max().unwrap_or(0).max(5) as f32;
        let gap = 8. * z;
        let fits = ((available + gap) / (112. * z + gap)).floor().max(1.);
        let per_row = n.min(fits);
        ((available - gap * (per_row - 1.)) / per_row).floor().clamp(84. * z, 165. * z)
    }

    /// Fills the added basics up to a 60-card deck by the colored mana
    /// symbols of its spells (`card::decks::suggest_basics`).
    pub(crate) fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.edit(cx, |deck, cards| {
            deck.basics = decks::suggest_basics(deck, cards, decks::MIN_MAIN);
            Ok(())
        })
    }

    /// A section: its top row, its columns or free field.
    fn area(
        &self,
        layout: &DeckLayout,
        part: Part,
        (available, width): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(open) = &self.open else { return div().into_any_element() };
        let area = layout.area(part);
        let count = open.deck.part_count(part);
        let header = deck_sections::Header {
            title: format!("{} · {count}", part.title()),
            short_title: format!("{} · {count}", if part == Part::Main { "Main" } else { part.title() }),
            part,
            sort: area.sort,
            choices: &[Sort::Cost, Sort::Color, Sort::Custom, Sort::Free],
            room: available,
            lands: (part == Part::Main).then_some(width),
        };
        let header = deck_sections::header(self, header, window, cx);
        let body = if area.sort == Sort::Free {
            deck_sections::free(self, &area.places, part, width, window, cx)
        } else {
            deck_sections::columns(self, &area.columns, area.sort, part, width, window, cx).into_any_element()
        };
        deck_sections::section(self, part, header, body, cx)
    }

    /// The three sections, laid out for `available` points across.
    pub(super) fn areas(&self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let layout = open.deck.shown_layout(&self.pool.cards);
        let width = self.column_width(available, &layout, cx);
        let mut all = stack().gap_3();
        for part in Part::ALL {
            all = all.child(self.area(&layout, part, (available, width), window, cx));
        }
        all.child(note(
            format!(
                "{} · Drag them to rearrange, to an empty column, anywhere in a Free section, or to another \
                 section · Drag cards in from the collection's card overview · Double-click moves a copy to the \
                 main deck or sideboard · − and + on the card under the pointer · Right-click for more",
                deck_sections::select::hint()
            ),
            cx,
        ))
    }
}

impl Sections for DeckView {
    type Slot = Slot;
    type Part = Part;

    const LOOK: Look = Look { title_size: 15., ghost_scale: 1., ghost_at_grab: false, empty_width: 0. };
    const PARTS: &'static [Part] = &Part::ALL;

    fn part_id(part: Part) -> &'static str {
        part_id(part)
    }

    fn slot_key(slot: &Slot) -> String {
        match slot {
            Slot::Card(key) => key.clone(),
            Slot::Basic(index) => format!("~basic/{index}"),
        }
    }

    fn owner(&self) -> Option<String> {
        self.open.as_ref().map(|open| open.stem.clone())
    }

    fn held(&self, part: Part, slot: &Slot) -> usize {
        self.open.as_ref().map_or(0, |open| open.counts.stack(part, slot) as usize)
    }

    fn copies_shown(&self, part: Part) -> Vec<OneCopy<Part, Slot>> {
        let Some(open) = &self.open else { return Vec::new() };
        let copies = open.deck.copies_shown(part, &self.pool.cards).into_iter();
        copies.map(|copy| (copy.part, copy.slot, copy.nth)).collect()
    }

    fn selecting(&self) -> &Selecting<Part, Slot> {
        &self.selecting
    }

    fn selecting_mut(&mut self) -> &mut Selecting<Part, Slot> {
        &mut self.selecting
    }

    fn scrolled(&self) -> &ScrollHandle {
        &self.deck_scroll
    }

    fn heading(&self, sort: Sort, first: &Slot) -> Option<String> {
        decks::heading(sort, first, &self.pool.cards)
    }

    fn name_line(&self, width: f32, cx: &App) -> f32 {
        name_line(width, cx)
    }

    fn image(&self, part: Part, slot: &Slot, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let key = Self::slot_key(slot);
        match self.slot_card(slot) {
            Some((card, look)) => crate::card_image::view(
                &card,
                &look.meta,
                &look.root,
                px(width),
                format!("deck-{}-{key}", part_id(part)),
                window,
                cx,
            ),
            None => missing_card(
                &key,
                &self.why_missing(&key),
                width,
                name_line(width, cx) + 20. * crate::zoom::get(cx),
                cx,
            ),
        }
    }

    /// The set's code, muted, under the card's name, when the pool has
    /// several sets.
    fn marks(&self, _: Part, slot: &Slot, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme::colors(cx);
        let tag = self.set_tag(slot).map(|code| {
            div()
                .absolute()
                .top(px(name_line(width, cx) + 1.))
                .left(px(width * 0.03))
                .px_1()
                .rounded(pt(4.))
                .bg(c.editor_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(c.text_muted)
                .child(code.to_owned())
                .into_any_element()
        });
        tag.into_iter().collect()
    }

    fn ghost_card(&self, slot: &Slot) -> Option<ghost::Look> {
        self.slot_card(slot).map(|(card, look)| (card.into_owned(), look.meta, look.root))
    }

    fn drop_drag(&mut self, drag: &Drag, to: Part, at: At, window: &Window, cx: &mut Context<Self>) -> Result<()> {
        let at = self.place_of(to, at, drag.held(), window, cx);
        self.drop_on(drag, to, at, cx)
    }

    /// The format overview's cards: one copy more where they land.
    fn more_drops<E: InteractiveElement>(el: E, part: Part, at: At, cx: &mut Context<Self>) -> E {
        let c = theme::colors(cx);
        let el = match at {
            At::Section => el.drag_over::<PoolDrag>(move |s, _, _, _| s.border_color(c.border_focused)),
            _ => el.drag_over::<PoolDrag>(move |s, _, _, _| s.bg(c.ghost_element_hover)),
        };
        el.on_drop(cx.listener(move |v, drag: &PoolDrag, window, cx| {
            if matches!(at, At::Free { .. }) {
                cx.stop_propagation();
            }
            let at = v.place_of(part, at, 0, window, cx);
            let result = v.drop_pool(drag, part, at, cx);
            if let Err(err) = result {
                v.error = Some(format!("{err:#}"));
            }
            cx.notify();
        }))
    }

    /// The copy moves across, to the main deck or the sideboard.
    fn double_clicked(&mut self, part: Part, slot: &Slot, nth: usize, cx: &mut Context<Self>) -> Result<()> {
        let to = super::menu::other(part);
        self.edit(cx, |deck, cards| deck.drop_copy(Some(part), (slot, nth), to, None, cards))
    }

    fn counted(&self, _: &Slot) -> bool {
        true
    }

    fn step(&mut self, part: Part, slot: &Slot, nth: usize, more: bool, cx: &mut Context<Self>) -> Result<()> {
        let mut selecting = std::mem::take(&mut self.selecting);
        let free = self.open.as_ref().is_some_and(|open| open.deck.layout.area(part).sort == Sort::Free);
        // In a free section a new copy is the last one.
        if !(more && free) {
            selecting.stepped(part, slot, nth, more);
        }
        let result = self.edit(cx, |deck, cards| {
            if more {
                deck.add_copy(part, slot, nth, cards);
            } else {
                deck.remove_copy(part, slot, nth, cards);
            }
            Ok(())
        });
        self.selecting = selecting;
        result
    }

    fn pointed(&mut self) -> &mut Pointed<Part, Slot> {
        &mut self.pointed
    }

    fn pointed_at(&self) -> Option<&OneCopy<Part, Slot>> {
        self.pointed.at()
    }

    fn hovered(&mut self, part: Part, slot: &Slot, over: bool, cx: &mut Context<Self>) {
        DeckView::hovered(self, Shown::Stack(part, slot.clone()), over, cx);
    }

    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        part: Part,
        slot: &Slot,
        nth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        DeckView::with_menu(self, tile, Target { part, slot: slot.clone(), nth }, cx)
    }

    fn sort_section(&mut self, part: Part, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.sort_area(part, sort, cx)
    }

    fn basic(index: usize) -> Slot {
        Slot::Basic(index)
    }

    fn added_basics(&self) -> ([String; 5], [usize; 5]) {
        let counts = self.open.as_ref().map(|open| open.deck.basics.counts()).unwrap_or_default();
        (std::array::from_fn(|i| decks::basic_name(i).to_owned()), counts.map(|n| n as usize))
    }

    fn add_basics(&mut self, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()> {
        self.edit(cx, |deck, _| {
            deck.add_slot(Part::Main, &Slot::Basic(index), delta);
            Ok(())
        })
    }

    fn fail(&mut self, err: anyhow::Error) {
        self.error = Some(format!("{err:#}"));
    }

    fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()> {
        DeckView::suggest_lands(self, cx)
    }

    fn acting(&mut self) {
        self.error = None;
    }

    fn free_bounds(&self) -> Option<&FreeBounds> {
        Some(&self.free_bounds)
    }
}
