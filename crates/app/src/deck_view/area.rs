//! The deck's three sections: the main deck, the sideboard and the cards
//! of interest, drawn as the draft's deck builder draws its own
//! (`crate::deck_sections`): columns of overlapping cards or (**Free**)
//! cards placed anywhere. A card's copies are one stack with its count and
//! − / + on it. A section is sorted by mana value or by color, or arranged
//! by dragging; a drag in a sorted section makes it **Columns**, and a
//! drag to another section moves one copy. A card dragged from the
//! format's card overview (in another pane) lands where it is dropped, one
//! copy more ([`PoolDrag`]). The main deck and the sideboard add and
//! remove ordinary basic lands.
//! Where each stack sits is the deck file's `[layout]`
//! (`card::decks::DeckLayout`).
use super::menu::Target;
use super::*;
use crate::deck_sections::{self, At, FreeBounds, Look, Sections};
use card::decks::{self, DeckLayout, Sort};
use gpui_kit::component::menu::ContextMenuExt;

/// A stack of the deck being dragged: `owner` is the deck's key.
pub(crate) type Drag = deck_sections::Drag<Slot, Part>;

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

    /// A stack's count with − and +, on the band under its title.
    fn pill(&self, part: Part, slot: &Slot, count: u32, width: f32, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let (title, _) = strip(width, cx);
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
                .test_support()
        };
        div()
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
            .child(step("plus", "+", 1))
    }

    /// A section: its header (with Suggest Lands on the main deck), its
    /// basics (none for the cards of interest, kept in mind, not played),
    /// its columns or free field.
    fn area(
        &self,
        layout: &DeckLayout,
        part: Part,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(open) = &self.open else { return div().id("no-area") };
        let area = layout.area(part);
        let choices =
            [("Mana value", Sort::Cost), ("Color", Sort::Color), ("Columns", Sort::Custom), ("Free", Sort::Free)];
        let title = format!("{} · {}", part.title(), open.deck.part_count(part));
        let mut header = deck_sections::header::<Self>(title, part, area.sort, &choices, cx);
        if part == Part::Main {
            let suggest = button(cx, "suggest-lands", "Suggest Lands", false, |v, cx| v.suggest_lands(cx));
            header = header.child(div().flex_1()).child(suggest.test_support());
        }
        let basics = (part != Part::Interest).then(|| {
            let counts = open.deck.basics_of(part).counts().map(|n| n as usize);
            let names =
                (0..card::draft::deck::BASICS.len()).map(|i| decks::basic_name(i).to_owned()).collect::<Vec<_>>();
            deck_sections::basics_row::<Self>(part, &names, counts, cx)
        });
        let body = if area.sort == Sort::Free {
            deck_sections::free(self, &area.places, part, width, window, cx)
        } else {
            deck_sections::columns(self, &area.columns, area.sort, part, width, window, cx).into_any_element()
        };
        deck_sections::section(part, header, basics, body, cx)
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

impl Sections for DeckView {
    type Slot = Slot;
    type Part = Part;

    const LOOK: Look = Look {
        title_size: 15.,
        ghost_scale: 1.,
        ghost_at_grab: false,
        empty_width: 0.,
        basics_label: "Basics",
        narrow_steps: true,
        custom_note: false,
    };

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

    fn stack_count(&self, part: Part, slot: &Slot) -> usize {
        self.open.as_ref().map_or(0, |open| open.counts.stack(part, slot) as usize)
    }

    fn heading(&self, sort: Sort, first: &Slot) -> Option<String> {
        decks::heading(sort, first, &self.pool.cards)
    }

    fn strip(&self, width: f32, cx: &App) -> f32 {
        strip(width, cx).1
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
            None => {
                let c = theme::colors(cx);
                let height = f32::from(crate::card_image::height_for(px(width)));
                div()
                    .w(px(width))
                    .h(px(height))
                    .p_1()
                    .rounded(px(width * 0.05))
                    .border_1()
                    .border_color(c.error)
                    .bg(c.element_background)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(key)
                    .child(note("Not in the pool", cx))
                    .into_any_element()
            }
        }
    }

    /// The count with − and +; the set's code, muted, on the band left of
    /// the count, when the pool has several sets and the card is wide
    /// enough for both.
    fn marks(&self, part: Part, slot: &Slot, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let count = self.open.as_ref().map_or(0, |open| open.counts.stack(part, slot));
        let c = theme::colors(cx);
        let (title, _) = strip(width, cx);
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
                .into_any_element()
        });
        tag.into_iter().chain([self.pill(part, slot, count, width, cx).into_any_element()]).collect()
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
                self.edit(cx, |deck, cards| deck.place_free(drag.from, &drag.slot, to, at, cards))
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
                    v.edit(cx, |deck, cards| deck.place_free(None, &slot, part, at, cards))
                }
            };
            if let Err(err) = result {
                v.error = Some(format!("{err:#}"));
            }
            cx.notify();
        }))
    }

    /// One copy moves across, to the main deck or the sideboard.
    fn double_clicked(&mut self, part: Part, slot: &Slot, cx: &mut Context<Self>) -> Result<()> {
        if !matches!(slot, Slot::Card(_)) {
            return Ok(());
        }
        let to = super::menu::other(part);
        self.edit(cx, |deck, cards| deck.drop_copy(Some(part), slot, to, None, cards))
    }

    fn hovered(&mut self, part: Part, slot: &Slot, over: bool, cx: &mut Context<Self>) {
        DeckView::hovered(self, Shown::Stack(part, slot.clone()), over, cx);
    }

    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        part: Part,
        slot: &Slot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        DeckView::with_menu(self, tile, Target::Stack(part, slot.clone()), cx)
    }

    fn sort_section(&mut self, part: Part, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.sort_area(part, sort, cx)
    }

    fn step_basic(&mut self, part: Part, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()> {
        self.edit(cx, |deck, _| {
            deck.add_slot(part, &Slot::Basic(index), delta);
            Ok(())
        })
    }

    fn fail(&mut self, err: anyhow::Error) {
        self.error = Some(format!("{err:#}"));
    }

    fn button(
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        active: bool,
        action: impl Fn(&mut Self, &mut Context<Self>) -> Result<()> + 'static,
    ) -> Stateful<Div> {
        button(cx, id, label, active, action)
    }

    fn free_bounds(&self) -> Option<&FreeBounds> {
        Some(&self.free_bounds)
    }
}
