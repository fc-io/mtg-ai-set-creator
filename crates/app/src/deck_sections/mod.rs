//! A deck's sections, as both deck builders draw them: Limited's main deck
//! and sideboard (`draft_view::play::builder`) and a constructed deck's
//! main deck, sideboard and cards of interest (`deck_view::area`). Each
//! section is a panel with a top row ([`header`]: its title, count and
//! Sort and Layout dropdowns, the main deck's land icons ([`lands`]) and Suggest
//! Lands), and rows of columns of overlapping cards ([`columns`])
//! (each card's title shows, a copy's too, the last one whole), or
//! (**Free**) cards placed anywhere ([`free`]). Every copy of a card is a
//! card of its own; what the program adds lies in piles
//! (`card::deck_piles`). A card is dragged up or down a column, to
//! another column, under a column's last card, to any of the empty columns
//! that fill a section, anywhere in a free section, or to another section; a double-click
//! moves it across; under the pointer it has − and +; right-click has its
//! menu. Several are selected by clicks and boxes ([`select`]) and dragged,
//! moved and removed together.
//!
//! What a card is, what a drop does and what shows on a card are the
//! builder's: it implements [`Sections`]. Where each copy sits is the builder's layout, on the model of
//! `card::deck_columns`.
use crate::{theme, zoom::pt};
use anyhow::Result;
use card::deck_columns::{Sort, Spread};
use card::deck_rows::Cell as Spot;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

mod columns;
pub(crate) mod expand;
pub(crate) mod eye;
mod free;
pub(crate) mod ghost;
mod grid;
pub(crate) mod header;
pub(crate) mod hover;
mod lands;
pub(crate) mod select;
#[cfg(test)]
pub(crate) mod test_row;
mod tip;
pub(crate) mod under;
pub(crate) use columns::{GAP, columns, columns_needed, fitting};
pub(crate) use eye::Eyes;
pub(crate) use free::Field;
pub(crate) use ghost::{Ghost, Grab};
pub(crate) use header::{Header, header};
use select::Drawn;
pub(crate) use select::Selecting;
pub(crate) use tip::{duplicate_item, menu_open, no_edit, remove_item, tip};
pub(crate) use under::{Pointed, Under};

/// The key contexts of a constructed deck's preview, of Limited's deck
/// area and of a collection's Cards overview.
pub(crate) const DECK_CONTEXT: &str = "DeckView";
pub(crate) const DRAFT_CONTEXT: &str = "DraftView";
pub(crate) const OVERVIEW_CONTEXT: &str = "CollectionCards";

actions!(deck_sections, [DuplicateCards]);

pub(crate) const ADD_TO_FOUR: &str = "Add up to 4 copies";

/// Only the clicked section counts. A card gone since the menu opened
/// must not be put back, nor a fifth copy removed.
pub(crate) fn copies_to_four(held: usize) -> usize {
    match held {
        1..=3 => 4 - held,
        _ => 0,
    }
}

/// The builders' keys, those text fields have: they work where the focus
/// is, a field's in the field.
pub(crate) fn bind_keys(cx: &mut App) {
    use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    for context in ["Constructed", DRAFT_CONTEXT] {
        cx.bind_keys([
            KeyBinding::new("secondary-shift-enter", expand::ExpandDeckArea, Some(context)),
            KeyBinding::new("shift-escape", expand::ExpandDeckArea, Some(context)),
            KeyBinding::new("secondary-1", expand::ZoomDeckAreaOut, Some(context)),
            KeyBinding::new("secondary-2", expand::ZoomDeckAreaIn, Some(context)),
        ]);
    }
    for context in [DECK_CONTEXT, DRAFT_CONTEXT, OVERVIEW_CONTEXT] {
        cx.bind_keys([
            KeyBinding::new("secondary-a", SelectAll, Some(context)),
            KeyBinding::new("secondary-c", Copy, Some(context)),
        ]);
    }
    cx.bind_keys([
        KeyBinding::new("secondary-x", Cut, Some(DECK_CONTEXT)),
        KeyBinding::new("secondary-v", Paste, Some(DECK_CONTEXT)),
    ]);
    for context in [DECK_CONTEXT, DRAFT_CONTEXT] {
        cx.bind_keys([
            KeyBinding::new("secondary-d", DuplicateCards, Some(context)),
            KeyBinding::new("secondary-z", Undo, Some(context)),
            KeyBinding::new("secondary-shift-z", Redo, Some(context)),
        ]);
    }
}

/// A card being dragged: copy `nth` of `slot`, from the draft or deck
/// `owner` (the one open when the drag started), the section `from`
/// (`None`: from elsewhere, a land icon: one more).
#[derive(Clone)]
pub(crate) struct Drag<S, P> {
    pub owner: String,
    pub from: Option<P>,
    pub slot: S,
    pub nth: usize,
    /// The cards dragged with it, itself among them, in reading order, when
    /// it is one of several selected: filled in as the drag starts.
    pub with: Rc<RefCell<Vec<OneCopy<P, S>>>>,
    /// Where the pointer took it: filled in as the drag starts.
    pub grab: Rc<Cell<Grab>>,
}

impl<S: Clone + PartialEq, P: Copy + PartialEq> Drag<S, P> {
    /// The card dragged and those with it; none for a land icon.
    pub fn group(&self) -> Vec<OneCopy<P, S>> {
        let with = self.with.borrow();
        match (with.is_empty(), self.from) {
            (false, _) => with.clone(),
            (true, Some(from)) => vec![(from, self.slot.clone(), self.nth)],
            (true, None) => Vec::new(),
        }
    }

    /// Which of [`Self::group`] is under the pointer.
    pub fn held(&self) -> usize {
        let held = |copy: &OneCopy<P, S>| Some(copy.0) == self.from && copy.1 == self.slot && copy.2 == self.nth;
        self.with.borrow().iter().position(held).unwrap_or(0)
    }
}

/// Where a stack was dropped: at a place in the section's rows of columns,
/// one with cards or an empty one, on the section itself, anywhere in a free
/// section ([`Field::place`]), or wherever in the empty places of one in
/// columns the pointer is, which [`At::now`] makes one of the others.
#[derive(Clone)]
pub(crate) enum At {
    Cell(Spot),
    Section,
    Free(Field),
    Slots(grid::Slots),
}

/// How a builder's sections look where the two builders differ.
pub(crate) struct Look {
    /// A section's title, in points.
    pub title_size: f32,
    /// What follows the pointer while dragging: the card at this share of
    /// its width, held where it was grabbed, or below the pointer.
    pub ghost_scale: f32,
    pub ghost_below: bool,
}

/// A deck builder that draws its sections with this module.
pub(crate) trait Sections: Render + Sized {
    /// What a card of a section is: its copies are the same slot, told
    /// apart as the nth, in the order the section shows them.
    type Slot: Clone + Eq + Hash + 'static;
    /// A section: Limited's main deck (`true`) or sideboard, or a part of
    /// a constructed deck.
    type Part: Copy + Eq + Hash + 'static;

    const LOOK: Look;
    /// The sections, top to bottom.
    const PARTS: &'static [Self::Part];

    /// The section in element IDs: "main", "side", "interest".
    fn part_id(part: Self::Part) -> &'static str;
    /// A slot in element IDs, unique in its section.
    fn slot_key(slot: &Self::Slot) -> String;
    /// The draft or deck open now: a drag from another is ignored.
    fn owner(&self) -> Option<String>;
    /// How many copies of a slot the section holds: as many as it draws,
    /// but for a list too long to draw whole.
    fn held(&self, part: Self::Part, slot: &Self::Slot) -> usize;
    /// Every copy the section draws, in reading order.
    fn copies_shown(&self, part: Self::Part) -> Vec<OneCopy<Self::Part, Self::Slot>>;
    /// The cards selected.
    fn selecting(&self) -> &Selecting<Self::Part, Self::Slot>;
    fn selecting_mut(&mut self) -> &mut Selecting<Self::Part, Self::Slot>;
    /// What the section keys act on, even when no individual card is selected.
    fn active_area(&self) -> Self::Part {
        self.eyes().expanded().or(self.selecting().focus).unwrap_or(Self::PARTS[0])
    }
    /// What scrolls the sections.
    fn scrolled(&self) -> &ScrollHandle;
    /// What scrolls where the cards are drawn now: nothing while a section
    /// fills the window.
    fn scroll(&self) -> ScrollHandle {
        match self.eyes().expanded() {
            Some(_) => self.eyes().still.clone(),
            None => self.scrolled().clone(),
        }
    }
    /// A section's name and how many cards it has: "Main Deck · 60".
    fn title(&self, part: Self::Part) -> String;
    /// Each section's pan and zoom.
    fn eyes(&self) -> &Eyes<Self::Part>;
    fn eyes_mut(&mut self) -> &mut Eyes<Self::Part>;
    /// What has the view's keys.
    fn keys(&self) -> &FocusHandle;
    /// Whether a text field of `part` has them.
    fn types_in(&self, _part: Self::Part, _window: &Window, _cx: &App) -> bool {
        false
    }
    /// Moves the section on for a card dragged near its edge
    /// ([`eye::carry`]), of whatever kinds of drags it takes.
    fn carries(el: Stateful<Div>, part: Self::Part, frame: eye::Frame, cx: &mut Context<Self>) -> Stateful<Div> {
        eye::carry_cards(el, part, frame, cx)
    }
    /// A sorted column's heading, from its first stack.
    fn heading(&self, sort: Sort, first: &Self::Slot) -> Option<String>;
    /// How much of a card shows above the next one in its column: its
    /// name's line, drawn at `zoom` (the app's and the section's).
    fn name_line(&self, width: f32, zoom: f32) -> f32;
    /// The card, at its `size`: how wide, and the zoom it is drawn at. Its
    /// copies share one image.
    fn image(
        &self,
        part: Self::Part,
        slot: &Self::Slot,
        size: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    /// What shows on the card, sized as [`Self::image`] is.
    fn marks(&self, part: Self::Part, slot: &Self::Slot, size: (f32, f32), cx: &mut Context<Self>) -> Vec<AnyElement>;
    /// The card a drag of `slot` carries along, with its set's settings
    /// and folder.
    fn ghost_card(&self, slot: &Self::Slot) -> Option<ghost::Look>;
    /// `drag` dropped on the section `to`, at `at`.
    fn drop_drag(
        &mut self,
        drag: &Drag<Self::Slot, Self::Part>,
        to: Self::Part,
        at: &At,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()>;
    /// Drops of other things a target takes as well (a constructed deck
    /// takes the format overview's cards), and how they light it up.
    fn more_drops<E: InteractiveElement>(_el: E, _part: Self::Part, _at: At, _cx: &mut Context<Self>) -> E {
        _el
    }
    /// Copy `nth` of `slot` was double-clicked: it moves across.
    fn double_clicked(&mut self, part: Self::Part, slot: &Self::Slot, nth: usize, cx: &mut Context<Self>)
    -> Result<()>;
    /// Whether the section can take more copies of `slot` and drop some:
    /// the card under the pointer then has − and +.
    fn counted(&self, slot: &Self::Slot) -> bool;
    /// One copy more under copy `nth` (`more`), or that copy less.
    fn step(
        &mut self,
        part: Self::Part,
        slot: &Self::Slot,
        nth: usize,
        more: bool,
        cx: &mut Context<Self>,
    ) -> Result<()>;
    /// The card under the pointer.
    fn pointed(&self) -> &Pointed<Self::Part, Self::Slot>;
    fn pointed_mut(&mut self) -> &mut Pointed<Self::Part, Self::Slot>;
    /// The pointer came to a card: a sidebar shows the last one.
    fn pointed_at(&mut self, under: &Under<Self::Part, Self::Slot>);
    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        part: Self::Part,
        slot: &Self::Slot,
        nth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    /// One copy more of each of `copies`, below it; the new ones are selected
    /// ([`select::duplicate`]).
    fn duplicate(&mut self, copies: &[OneCopy<Self::Part, Self::Slot>], cx: &mut Context<Self>) -> Result<()>;
    fn sort_section(&mut self, part: Self::Part, sort: Sort, cx: &mut Context<Self>) -> Result<()>;
    /// Its Layout dropdown, of a builder whose sections have one
    /// ([`Header::spread`]).
    fn spread_section(&mut self, _part: Self::Part, _spread: Spread, _cx: &mut Context<Self>) -> Result<()> {
        Ok(())
    }
    /// Split into Piles: what column `column` has over a pile of a card goes
    /// in piles of its own.
    fn split_column(&mut self, part: Self::Part, column: usize, cx: &mut Context<Self>) -> Result<()>;
    /// The stack of added basic lands of kind `index`, in WUBRG order.
    fn land(&self, index: usize) -> Self::Slot;
    /// The basic lands' names, and how many of each are added to the main
    /// deck, in WUBRG order.
    fn added_basics(&self) -> ([String; 5], [usize; 5]);
    /// `delta` more (or fewer) basic lands of kind `index` in the main
    /// deck.
    fn add_basics(&mut self, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()>;
    /// Shows what went wrong.
    fn fail(&mut self, err: anyhow::Error);
    /// Fills the main deck's basic lands up, by its spells.
    fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()>;
    /// A button is about to act: clears what the last one said.
    fn acting(&mut self);
}

/// A card of a section: copy `.2` of the slot `.1` in the section `.0`.
pub(crate) type OneCopy<P, S> = (P, S, usize);

/// Reports a failed drop or click, and draws again.
fn done<V: Sections>(v: &mut V, result: Result<()>, cx: &mut Context<V>) {
    if let Err(err) = result {
        v.fail(err);
    }
    cx.notify();
}

/// Where a card is drawn.
pub(crate) struct Place {
    /// What a card dropped on it does.
    pub at: At,
    /// Which copy of its slot it is.
    pub nth: usize,
    /// How much of it shows above the next one; `None`: all of it.
    pub strip: Option<f32>,
    /// The app's zoom and the section's.
    pub zoom: f32,
}

/// A card: its image, what the builder shows on it, a drop line above it
/// and, under the pointer, − and +.
pub(crate) fn tile<V: Sections>(
    v: &V,
    part: V::Part,
    slot: &V::Slot,
    place: Place,
    width: f32,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let c = theme::colors(cx);
    let Place { at, nth, strip, zoom } = place;
    let id = format!("deck-tile-{}-{}", V::part_id(part), V::slot_key(slot));
    let id = SharedString::from(if nth == 0 { id } else { format!("{id}#{}", nth + 1) });
    let this = cx.entity().downgrade();
    let drag = Drag {
        owner: v.owner().unwrap_or_default(),
        from: Some(part),
        slot: slot.clone(),
        nth,
        with: Default::default(),
        grab: Default::default(),
    };
    let selected = v.selecting().has(part, slot, nth);
    let pointed = v.counted(slot) && v.pointed().is_on(part, slot, nth);
    let card = div()
        .w(px(width))
        .overflow_hidden()
        .rounded(px(width * 0.05))
        .when_some(strip, |el, strip| el.h(px(strip)))
        .child(eye::scaled(
            div().relative().size_full().child(v.image(part, slot, (width, zoom), window, cx)).children(v.marks(
                part,
                slot,
                (width, zoom),
                cx,
            )),
            zoom,
            cx,
        ));
    let tile = div()
        .id(id.clone())
        .group(id.clone())
        .relative()
        .w(px(width))
        .flex_none()
        .cursor_pointer()
        .when_some(strip, |el, strip| el.h(px(strip)))
        .child(card)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(3.))
                // GPUI styles a group's drag-over only on an element
                // with a hitbox of its own; a no-op hover gives it one.
                .group_hover(id.clone(), |s| s)
                .group_drag_over::<Drag<V::Slot, V::Part>>(id, |s| s.bg(c.text_accent)),
        )
        .when(selected, |el| el.child(select::outline(px(width * 0.05), strip.is_some(), cx)))
        .when(pointed, |el| el.child(steps(v, part, slot, nth, width, cx)))
        .on_drag(drag, move |drag, offset, _, cx| {
            let mut cards: Vec<_> = Vec::new();
            if let Some(v) = this.upgrade() {
                let v = v.read(cx);
                if selected {
                    drag.with.replace(select::group(v));
                }
                // The one held on top.
                let others = drag.group().into_iter().map(|copy| copy.1).filter(|slot| *slot != drag.slot);
                let shown = std::iter::once(drag.slot.clone()).chain(others).take(ghost::STACK);
                cards.extend(shown.filter_map(|slot| v.ghost_card(&slot)));
            }
            let count = drag.group().len();
            let grab = Grab::card(offset, width);
            drag.grab.set(grab);
            cx.new(|_| Ghost::new::<V>(cards, count, grab))
        })
        .on_drop(cx.listener({
            let at = at.clone();
            move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
                let result = v.drop_drag(drag, part, &at, window, cx);
                done(v, result, cx);
            }
        }))
        // The menu is this card's, not also those it lies on in a free section.
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_click({
            let slot = slot.clone();
            cx.listener(move |v, e: &ClickEvent, _, cx| {
                // Not those it lies on, in a free section.
                cx.stop_propagation();
                let held = e.modifiers();
                if e.click_count() == 2 && !held.shift && !held.secondary() {
                    let result = v.double_clicked(part, &slot, nth, cx);
                    return done(v, result, cx);
                }
                select::click(v, (part, slot.clone(), nth), held, cx);
            })
        });
    let tile = V::more_drops(tile, part, at, cx);
    v.with_menu(tile.test_support(), part, slot, nth, cx)
}

/// − and + at the end of the name's line of the card under the pointer,
/// over the cards below it: that copy less, one more under it.
fn steps<V: Sections>(v: &V, part: V::Part, slot: &V::Slot, nth: usize, width: f32, cx: &mut Context<V>) -> eye::Over {
    let c = theme::colors(cx);
    let step = |id: &'static str, label: &'static str, tip: &'static str, more: bool| {
        let slot = slot.clone();
        div()
            .id(id)
            .size(pt(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(pt(3.))
            .cursor_pointer()
            .hover(|el| el.bg(c.ghost_element_hover))
            .child(label)
            .tooltip(self::tip(tip))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.acting();
                let result = v.step(part, &slot, nth, more, cx);
                done(v, result, cx);
            }))
            .test_support()
    };
    let copy = (part, slot.clone(), nth);
    let steps = div()
        .id("steps")
        .absolute()
        .top(px(1.))
        .right(px(width * 0.03))
        .flex()
        .rounded(pt(4.))
        .bg(c.editor_background)
        .border_1()
        .border_color(c.border)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(c.text)
        .occlude()
        .child(under::steps(v, copy))
        .child(step("minus", "−", "Remove this copy", false))
        .child(step("plus", "+", "Add a copy", true));
    // As large at any zoom of the section, to be hit.
    eye::over(steps)
}

/// Which copy of its slot each card of a section is, asked in the
/// section's order; and how many the section doesn't draw.
struct Nth<S>(HashMap<S, usize>);

impl<S: Eq + Hash + Clone> Nth<S> {
    fn next(&mut self, slot: &S) -> usize {
        let n = self.0.entry(slot.clone()).or_default();
        *n += 1;
        *n - 1
    }
}

/// A section's panel: `header`, `body`; a card dropped on it anywhere else
/// goes where the section puts it.
pub(crate) fn section<V: Sections>(
    v: &V,
    part: V::Part,
    header: AnyElement,
    body: AnyElement,
    cx: &mut Context<V>,
) -> AnyElement {
    let pid = V::part_id(part);
    let whole = v.eyes().filling(part).is_some();
    let body = if whole { expand::body(v, part, body, cx) } else { body };
    let active = v.active_area() == part;
    let panel = select::note_section(v, crate::ui::panel(cx), part)
        .when(active, |el| el.border_color(theme::colors(cx).border_focused))
        .when(whole, |el| el.flex_1().min_h_0())
        // Whatever is pressed in it, it is the section in focus.
        .capture_any_mouse_down(cx.listener(move |v, _, _, cx| {
            if v.selecting_mut().focus.replace(part) != Some(part) {
                cx.notify();
            }
        }))
        .id(SharedString::from(format!("{pid}-area")))
        .debug_selector(move || format!("deck-area {pid}"))
        .child(header)
        .child(body)
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, &At::Section, window, cx);
            done(v, result, cx);
        }));
    V::more_drops(panel, part, At::Section, cx).test_support().into_any_element()
}

pub(crate) use free::free;
