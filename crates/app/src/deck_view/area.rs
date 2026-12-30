//! The deck's three sections: the main deck, the sideboard and the cards
//! of interest, drawn as the draft's deck builder draws its own
//! (`crate::deck_sections`): columns of overlapping cards or (**Free**)
//! cards placed anywhere. Every copy is a card of its own. A section is
//! sorted by mana value or by color, in columns or free, or arranged by
//! dragging; a drag in a sorted section makes it **Custom**, and a drag to another section
//! moves that copy. A card dragged from the
//! collection's card overview (in another pane) lands where it is dropped, one
//! copy more ([`PoolDrag`]), as does a basic land dragged from the main
//! deck's land icons.
//! Where each copy sits is the deck file's `[layout]`
//! (`card::decks::DeckLayout`).
use super::menu::Target;
use super::missing_card::missing_card;
use super::*;
use crate::deck_sections::{self, At, Eyes, Grab, Look, OneCopy, Pointed, Sections, Selecting, Under, eye, ghost};
use card::decks::{self, CardSize, CopyAt, DeckLayout, Drawn, Sort, Spread, To};
use card::steps::Shift;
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
    /// Where the pointer took the first card: filled in as the drag starts.
    pub grab: std::rc::Rc<std::cell::Cell<Grab>>,
}

/// How wide a card dragged from the overview is, in points at 100%, but
/// over a free section, where it is as wide as the cards there.
const POOL_WIDTH: f32 = 120.;

impl PoolDrag {
    fn slots(&self) -> Vec<Slot> {
        self.keys.iter().cloned().map(Slot::Card).collect()
    }
}

impl Render for PoolDrag {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let usual = f32::from(crate::zoom::scaled(px(POOL_WIDTH), cx));
        let (width, shift) = ghost::placed(&self.grab.get(), usual, cx);
        let placed = |el: Div| {
            let el = el.debug_selector(|| "deck-ghost".into()).relative();
            div().child(el.left(shift.x).top(shift.y))
        };
        if self.keys.len() > 1 {
            return placed(ghost::stack(&self.cards, self.keys.len(), px(width), window, cx));
        }
        let Some((card, meta, root)) = self.cards.first() else {
            return div()
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(theme::colors(cx).element_background)
                .children(self.keys.first().cloned());
        };
        let image = crate::card_image::play::view(card, meta, root, px(width), "pool-drag", window, cx);
        placed(div().opacity(0.85).shadow_lg().child(image))
    }
}

/// A card's name's line: what shows of one lying under another. Room for
/// a line of the app's small text at the least, which names a card that
/// can't be drawn ([`missing_card`]).
fn name_line(width: f32, zoom: f32) -> f32 {
    (width * 0.15).floor().max(15. * zoom)
}

fn part_id(part: Part) -> &'static str {
    match part {
        Part::Main => "main",
        Part::Sideboard => "side",
        Part::Interest => "interest",
    }
}

/// Where a drop `at` puts cards, the `held`th of them held as `grab` has
/// it.
fn place_of(at: &At, held: usize, grab: &Grab, drawn: Option<Drawn>, window: &Window) -> To {
    match at {
        At::Cell(cell) => To::Cell(*cell),
        At::Section | At::Slots(_) => To::Own(drawn),
        At::Free(field) => {
            let (x, y) = field.place(grab, window);
            To::Free { x, y, held, drawn }
        }
    }
}

impl DeckView {
    /// Cards of the overview dropped on `to`: one copy more of each, and
    /// those selected.
    pub(crate) fn drop_pool(&mut self, drag: &PoolDrag, to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        self.landing(to, at, |v| v.add_group(&drag.slots(), to, at, cx))
    }

    /// `drag` dropped on `to`: moved there; from another deck, copied, that
    /// one keeping its cards.
    pub(crate) fn drop_on(&mut self, drag: &Drag, to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        self.landing(to, at, |v| v.put_down(drag, to, at, cx))
    }

    /// `drop`s cards on `to`; the view stays with those that lie there, now
    /// and when it is undone.
    fn landing(&mut self, to: Part, at: To, drop: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let To::Cell(cell) = at else { return drop(self) };
        let (columns, rows) = cell.before();
        let shift = Shift { part: to as usize, columns: columns as i32, rows: rows as i32 };
        self.steps.borrow_mut().making(Some(shift));
        let result = drop(self);
        self.steps.borrow_mut().making(None);
        if result.is_ok() {
            self.eyes.landed(to, shift.columns, shift.rows);
        }
        result
    }

    fn put_down(&mut self, drag: &Drag, to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        let group = drag.group();
        if self.key() != Some(drag.owner.as_str()) {
            let slots: Vec<Slot> = group.into_iter().map(|copy| copy.1).collect();
            return self.add_group(&slots, to, at, cx);
        }
        if group.is_empty() {
            // A land icon: one more.
            self.lands_known()?;
            self.edit(cx, |deck, cards| deck.add_copies(std::slice::from_ref(&drag.slot), to, at, cards).map(drop))?;
            // The next one is another.
            if let Some(index) = self.rolled.iter().position(|slot| *slot == drag.slot) {
                self.roll_land(index);
            }
            return Ok(());
        }
        let was_selected = self.selecting.has(group[0].0, &group[0].1, group[0].2);
        self.move_group(&group, to, at, cx)?;
        if group.len() == 1 && !was_selected {
            self.selecting.clear();
        }
        Ok(())
    }

    /// How `part` was last drawn, for what is added to it and what is to stay
    /// where it shows.
    pub(crate) fn drawn(&self, part: Part) -> Option<Drawn> {
        self.across.get(&part).copied()
    }

    /// [`Self::edit`] by a change that only adds cards to the deck's lists:
    /// they are laid out in piles (`card::deck_piles`).
    pub(super) fn edit_added(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut DeckFile, &BTreeMap<String, card::Card>) -> Result<()>,
    ) -> Result<()> {
        let drawn = Part::ALL.map(|part| self.drawn(part));
        self.edit(cx, |deck, cards| {
            let before = deck.clone();
            change(deck, cards)?;
            deck.lay_added(&before, drawn, cards);
            Ok(())
        })
    }

    /// Sorts `part`, or lays it out on `spread`, as its dropdowns do: what is
    /// `None` stays as it is.
    pub(crate) fn arrange(
        &mut self,
        part: Part,
        sort: Option<Sort>,
        spread: Option<Spread>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // It has the same copies: they stay selected.
        let mut selecting = std::mem::take(&mut self.selecting);
        let drawn = self.drawn(part);
        let mut moved = Vec::new();
        let result = self.edit(cx, |deck, cards| {
            moved = deck.arrange(part, sort, spread, drawn, cards);
            Ok(())
        });
        selecting.recounted(part, &moved);
        self.selecting = selecting;
        result
    }

    /// Cards per row of columns and their width, for both areas alike.
    fn column_width(&self, available: f32, layout: &DeckLayout, cx: &App) -> f32 {
        let z = crate::zoom::get(cx);
        let area = |part| layout.area(part);
        let count = |part| deck_sections::columns_needed(&area(part).columns, area(part).rows.as_ref());
        let n = Part::ALL.into_iter().map(count).max().unwrap_or(0).max(5) as f32;
        let gap = deck_sections::GAP * z;
        let fits = ((available + gap) / (112. * z + gap)).floor().max(1.);
        let per_row = n.min(fits);
        ((available - gap * (per_row - 1.)) / per_row).floor().clamp(84. * z, 165. * z)
    }

    /// Fills the basic lands up to a 60-card deck by the colored mana
    /// symbols of its spells, with the format's own where it has them
    /// (`DeckFile::suggest_lands`).
    pub(crate) fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.lands_known()?;
        let lands = self.basic_lands.clone();
        self.edit_added(cx, |deck, cards| {
            let picks = lands.picks(deck, cards);
            deck.suggest_lands(cards, decks::MIN_MAIN, &picks);
            Ok(())
        })
    }

    /// An error while the format's cards are still being read: which basic
    /// lands it has isn't known yet, and a preset would be the wrong one.
    fn lands_known(&self) -> Result<()> {
        anyhow::ensure!(self.pool_loaded, "The format's cards are still being read: try again in a moment.");
        Ok(())
    }

    /// A section: its top row, its columns or free field.
    fn area(
        &mut self,
        layout: &DeckLayout,
        part: Part,
        (available, width): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let quick = self.quick_field(part, window, cx);
        let Some(open) = &self.open else { return div().into_any_element() };
        let area = layout.area(part);
        let count = open.deck.part_count(part);
        let header = deck_sections::Header {
            title: Sections::title(self, part),
            short_title: format!("{} · {count}", if part == Part::Main { "Main" } else { part.title() }),
            part,
            sort: area.sort,
            choices: &[Sort::Cost, Sort::Color, Sort::Custom],
            spread: Some(area.spread),
            room: available,
            lands: (part == Part::Main).then_some(width),
            quick,
        };
        let header = deck_sections::header(self, header, window, cx);
        let body = if area.is_free() {
            // Arranged by hand they are as large as when they were put there.
            let own = area.card_width.map(|points| (points * crate::zoom::get(cx)).round());
            let (room, sorted) = ((available, own.unwrap_or(width), width), !area.keeps_places());
            deck_sections::free(self, &area.places, part, (room, sorted), window, cx)
        } else {
            let room = (available, width);
            deck_sections::columns(self, &area.columns, area.rows.as_ref(), area.sort, part, room, window, cx)
        };
        deck_sections::section(self, part, header, body, cx)
    }

    /// The three sections, laid out for `available` points across.
    pub(super) fn areas(&mut self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.open else { return div() };
        let mut layout = open.deck.shown_layout(&self.pool.cards);
        for part in Part::ALL {
            let area = layout.area(part);
            let empty = open.deck.part_count(part) == 0;
            self.eyes.laid_out(part, (area.sort, area.spread), empty);
        }
        let z = crate::zoom::get(cx);
        let mut width = self.eyes.card_width((available, z), || self.column_width(available, &layout, cx));
        let expanded = self.eyes.expanded();
        match expanded {
            None => self.card_width = Some(width / z),
            // Cards placed freely lie to each other as they do in the page:
            // as large.
            Some(part) if layout.area(part).keeps_places() => {
                width = self.card_width.map_or(width, |points| (points * z).round())
            }
            Some(_) => {}
        }
        let high = f32::from(crate::card_image::height_for(px(width)));
        let card = CardSize::new(width / z, high / z, name_line(width, z) / z);
        let columns = deck_sections::fitting(available, width, z);
        let across = Drawn { columns, points: (available / z) as u32, card: Some(card) };
        self.across = Part::ALL.into_iter().map(|part| (part, across)).collect();
        for part in Part::ALL {
            layout.lie(part, across);
        }
        if let Some(part) = expanded {
            return stack().flex_1().min_h_0().child(self.area(&layout, part, (available, width), window, cx));
        }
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

    const LOOK: Look = Look { title_size: 15., ghost_scale: 1., ghost_below: false };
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

    fn title(&self, part: Part) -> String {
        let count = self.open.as_ref().map_or(0, |open| open.deck.part_count(part));
        format!("{} · {count}", part.title())
    }

    fn heading(&self, sort: Sort, first: &Slot) -> Option<String> {
        decks::heading(sort, first, &self.pool.cards)
    }

    fn name_line(&self, width: f32, zoom: f32) -> f32 {
        name_line(width, zoom)
    }

    fn eyes(&self) -> &Eyes<Part> {
        &self.eyes
    }

    fn eyes_mut(&mut self) -> &mut Eyes<Part> {
        &mut self.eyes
    }

    fn keys(&self) -> &FocusHandle {
        &self.keys
    }

    fn types_in(&self, part: Part, window: &Window, cx: &App) -> bool {
        self.quick_part(window, cx) == Some(part)
    }

    /// The format overview's cards too.
    fn carries(el: Stateful<Div>, part: Part, frame: eye::Frame, cx: &mut Context<Self>) -> Stateful<Div> {
        eye::carry::<Self, PoolDrag>(eye::carry_cards(el, part, frame, cx), part, frame, cx)
    }

    fn image(
        &self,
        part: Part,
        slot: &Slot,
        (width, zoom): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = Self::slot_key(slot);
        match self.slot_card(slot) {
            Some((card, look)) => crate::card_image::play::view(
                &card,
                &look.meta,
                &look.root,
                px(width),
                format!("deck-{}-{key}", part_id(part)),
                window,
                cx,
            ),
            None => missing_card(&key, &self.why_missing(&key), width, name_line(width, zoom) + 20. * zoom, cx),
        }
    }

    fn marks(&self, _: Part, _: &Slot, _: (f32, f32), _: &mut Context<Self>) -> Vec<AnyElement> {
        Vec::new()
    }

    fn ghost_card(&self, slot: &Slot) -> Option<ghost::Look> {
        self.slot_card(slot).map(|(card, look)| (card.into_owned(), look.meta, look.root))
    }

    fn drop_drag(&mut self, drag: &Drag, to: Part, at: &At, window: &Window, cx: &mut Context<Self>) -> Result<()> {
        if matches!(at, At::Free(_)) {
            self.eyes.dropping(to);
        }
        let at = place_of(at, drag.held(), &drag.grab.get(), self.drawn(to), window);
        self.drop_on(drag, to, at, cx)
    }

    /// The format overview's cards: one copy more where they land.
    fn more_drops<E: InteractiveElement>(el: E, part: Part, at: At, cx: &mut Context<Self>) -> E {
        let c = theme::colors(cx);
        let el = match &at {
            At::Slots(slots) => {
                let lit = slots.lit();
                el.drag_over::<PoolDrag>(move |s, _, _, _| lit(s))
            }
            At::Section => el.drag_over::<PoolDrag>(move |s, _, _, _| s.border_color(c.border_focused)),
            _ => el.drag_over::<PoolDrag>(move |s, _, _, _| s.bg(c.ghost_element_hover)),
        };
        el.on_drop(cx.listener(move |v, drag: &PoolDrag, window, cx| {
            if matches!(at, At::Free(_)) {
                cx.stop_propagation();
                v.eyes.dropping(part);
            }
            let result = at.now(window).and_then(|at| {
                let at = place_of(&at, 0, &drag.grab.get(), v.drawn(part), window);
                v.drop_pool(drag, part, at, cx)
            });
            if let Err(err) = result {
                v.error = Some(format!("{err:#}"));
            }
            cx.notify();
        }))
    }

    /// The copy moves across, to the main deck or the sideboard.
    fn double_clicked(&mut self, part: Part, slot: &Slot, nth: usize, cx: &mut Context<Self>) -> Result<()> {
        let to = super::menu::other(part);
        let (copy, at) = (CopyAt { part, slot: slot.clone(), nth }, To::Own(self.drawn(to)));
        self.edit(cx, |deck, cards| deck.move_copies(&[copy], to, at, cards).map(drop))
    }

    fn counted(&self, _: &Slot) -> bool {
        true
    }

    fn step(&mut self, part: Part, slot: &Slot, nth: usize, more: bool, cx: &mut Context<Self>) -> Result<()> {
        let mut selecting = std::mem::take(&mut self.selecting);
        let free = self.open.as_ref().is_some_and(|open| open.deck.layout.area(part).keeps_places());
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

    fn pointed(&self) -> &Pointed<Part, Slot> {
        &self.pointed
    }

    fn pointed_mut(&mut self) -> &mut Pointed<Part, Slot> {
        &mut self.pointed
    }

    fn pointed_at(&mut self, under: &Under<Part, Slot>) {
        self.hover = Some(Shown::Stack(under.part.unwrap_or(Part::Main), under.slot.clone()));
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

    fn duplicate(&mut self, copies: &[OneCopy<Part, Slot>], cx: &mut Context<Self>) -> Result<()> {
        self.duplicate_group(copies, cx)
    }

    fn sort_section(&mut self, part: Part, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.arrange(part, Some(sort), None, cx)
    }

    fn spread_section(&mut self, part: Part, spread: Spread, cx: &mut Context<Self>) -> Result<()> {
        self.arrange(part, None, Some(spread), cx)
    }

    fn split_column(&mut self, part: Part, column: usize, cx: &mut Context<Self>) -> Result<()> {
        let drawn = self.drawn(part);
        self.edit(cx, |deck, cards| deck.split_piles(part, column, drawn, cards))
    }

    fn land(&self, index: usize) -> Slot {
        self.rolled[index].clone()
    }

    fn added_basics(&self) -> ([String; 5], [usize; 5]) {
        let counts = |open: &Open| open.deck.land_counts(Part::Main, &self.pool.cards);
        let counts = self.open.as_ref().map(counts).unwrap_or_default();
        (std::array::from_fn(|i| decks::basic_name(i).to_owned()), counts.map(|n| n as usize))
    }

    fn add_basics(&mut self, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()> {
        if delta > 0 {
            self.lands_known()?;
            // All of one printing.
            let land = Sections::land(self, index);
            self.edit_added(cx, |deck, _| {
                deck.add_slot(Part::Main, &land, delta);
                Ok(())
            })?;
            self.roll_land(index);
            return Ok(());
        }
        let land = self.picked_lands()[index].clone();
        self.edit_added(cx, |deck, cards| {
            for (slot, count) in deck.lands_taken(Part::Main, index, delta.unsigned_abs(), &land, cards) {
                deck.add_slot(Part::Main, &slot, -(count as i32));
            }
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
}
