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
use crate::deck_sections::{self, At, FreeBounds, Look, OneCopy, Pointed, Sections};
use card::decks::{self, DeckLayout, Sort};
use gpui_kit::component::menu::ContextMenuExt;

/// A card of the deck being dragged: `owner` is the deck's key.
pub(crate) type Drag = deck_sections::Drag<Slot, Part>;

/// A card of a collection's card overview being dragged (onto a deck in the
/// sidebar, or a section of a deck's preview): one copy more where it
/// lands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PoolDrag {
    /// Its key, `SWE:shock`.
    pub key: String,
    /// The collection whose overview it comes from.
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
        self.edit(cx, |deck, cards| deck.drop_copy(None, (&slot, 0), to, at, cards))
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
        if self.open.as_ref().is_none_or(|open| open.stem != drag.owner) {
            return Ok(());
        }
        self.edit(cx, |deck, cards| deck.drop_copy(drag.from, (&drag.slot, drag.nth), to, at, cards))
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
        deck_sections::section(part, header, body, cx)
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
            "Drag a copy to rearrange, to an empty column, anywhere in a Free section, or to another section · \
             Drag cards in from the collection's card overview · Double-click moves a copy to the main deck or \
             sideboard · − and + on the card under the pointer · Right-click for more",
            cx,
        ))
    }
}

impl Sections for DeckView {
    type Slot = Slot;
    type Part = Part;

    const LOOK: Look = Look { title_size: 15., ghost_scale: 1., ghost_at_grab: false, empty_width: 0. };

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

    fn ghost_card(&self, slot: &Slot) -> Option<(card::Card, card::SetMeta, PathBuf)> {
        self.slot_card(slot).map(|(card, look)| (card.into_owned(), look.meta, look.root))
    }

    fn drop_drag(&mut self, drag: &Drag, to: Part, at: At, window: &Window, cx: &mut Context<Self>) -> Result<()> {
        match at {
            At::Column(column, index) => self.drop_on(drag, to, Some((column, index)), cx),
            At::Section => self.drop_on(drag, to, None, cx),
            At::Free { width } => {
                if self.open.as_ref().is_none_or(|open| open.stem != drag.owner) {
                    return Ok(());
                }
                let at = self.free_point(to, width, window, cx);
                self.edit(cx, |deck, cards| deck.place_free(drag.from, (&drag.slot, drag.nth), to, at, cards))
            }
        }
    }

    /// The format overview's cards: one copy more where they land.
    fn more_drops<E: InteractiveElement>(el: E, part: Part, at: At, cx: &mut Context<Self>) -> E {
        let c = theme::colors(cx);
        let el = match at {
            At::Section => el.drag_over::<PoolDrag>(move |s, _, _, _| s.border_color(c.border_focused)),
            _ => el.drag_over::<PoolDrag>(move |s, _, _, _| s.bg(c.ghost_element_hover)),
        };
        el.on_drop(cx.listener(move |v, drag: &PoolDrag, window, cx| {
            let result = match at {
                At::Column(column, index) => v.drop_pool(drag, part, Some((column, index)), cx),
                At::Section => v.drop_pool(drag, part, None, cx),
                At::Free { width } => {
                    let at = v.free_point(part, width, window, cx);
                    let slot = Slot::Card(drag.key.clone());
                    cx.stop_propagation();
                    v.edit(cx, |deck, cards| deck.place_free(None, (&slot, 0), part, at, cards))
                }
            };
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
        self.edit(cx, |deck, cards| {
            if more {
                deck.add_copy(part, slot, nth, cards);
            } else {
                deck.remove_copy(part, slot, nth, cards);
            }
            Ok(())
        })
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
