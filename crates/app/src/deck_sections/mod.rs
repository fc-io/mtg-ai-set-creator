//! A deck's sections, as both deck builders draw them: Limited's main deck
//! and sideboard (`draft_view::play::builder`) and a constructed deck's
//! main deck, sideboard and cards of interest (`deck_view::area`). Each
//! section is a panel with a top row ([`header`]: its title, count and
//! Sort dropdown, the main deck's land icons ([`lands`]) and Suggest
//! Lands), and a row of columns of overlapping cards
//! (each card's title shows, the last one whole), or (**Free**) cards
//! placed anywhere ([`free`]). Every copy of a card is a card of its own,
//! its copies lying together until one is dragged away; in a tall column
//! copies on copies show less ([`strips`]). A card is dragged up or down a column, to
//! another column, under a column's last card, to the empty column at the
//! end, anywhere in a free section, or to another section; a double-click
//! moves it across; under the pointer it has − and +; right-click has its
//! menu. Several are selected by clicks and boxes ([`select`]) and dragged,
//! moved and removed together.
//!
//! What a card is, what a drop does and what shows on a card are the
//! builder's: it implements [`Sections`]. Where each copy sits is the builder's layout, on the model of
//! `card::deck_columns`.
use crate::{theme, ui::note, zoom::pt};
use anyhow::Result;
use card::deck_columns::{MAX_COLUMNS, Sort};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

mod free;
pub(crate) mod ghost;
mod header;
mod lands;
pub(crate) mod select;
#[cfg(test)]
pub(crate) mod test_row;
pub(crate) use free::FreeBounds;
pub(crate) use ghost::Ghost;
pub(crate) use header::{Header, header};
pub(crate) use select::Selecting;

/// The key contexts of a constructed deck's preview, of Limited's deck
/// area and of a collection's Cards overview.
pub(crate) const DECK_CONTEXT: &str = "DeckView";
pub(crate) const DRAFT_CONTEXT: &str = "DraftView";
pub(crate) const OVERVIEW_CONTEXT: &str = "CollectionCards";

/// The builders' keys, those text fields have: they work where the focus
/// is, a field's in the field.
pub(crate) fn bind_keys(cx: &mut App) {
    use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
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

/// Where a stack was dropped: before position `.1` of column `.0` (past
/// the end: at the bottom; one past the last column: a new one), on the
/// section itself, or anywhere in a free section (the pointer's place,
/// [`Sections::free_point`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum At {
    Column(usize, usize),
    Section,
    Free { width: f32 },
}

/// How a builder's sections look where the two builders differ.
pub(crate) struct Look {
    /// A section's title, in points.
    pub title_size: f32,
    /// What follows the pointer while dragging: the card at this share of
    /// its width, held where it was grabbed (else by its top left).
    pub ghost_scale: f32,
    pub ghost_at_grab: bool,
    /// An empty section's only column is at least this wide, for its words.
    pub empty_width: f32,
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
    /// What scrolls the sections.
    fn scrolled(&self) -> &ScrollHandle;
    /// A sorted column's heading, from its first stack.
    fn heading(&self, sort: Sort, first: &Self::Slot) -> Option<String>;
    /// How much of a card shows above the next one in its column: its
    /// name's line.
    fn name_line(&self, width: f32, cx: &App) -> f32;
    /// The card, `width` wide. Its copies share one image.
    fn image(
        &self,
        part: Self::Part,
        slot: &Self::Slot,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    /// What shows on the card.
    fn marks(&self, part: Self::Part, slot: &Self::Slot, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement>;
    /// The card a drag of `slot` carries along, with its set's settings
    /// and folder.
    fn ghost_card(&self, slot: &Self::Slot) -> Option<ghost::Look>;
    /// `drag` dropped on the section `to`, at `at`.
    fn drop_drag(
        &mut self,
        drag: &Drag<Self::Slot, Self::Part>,
        to: Self::Part,
        at: At,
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
    fn pointed(&mut self) -> &mut Pointed<Self::Part, Self::Slot>;
    fn pointed_at(&self) -> Option<&OneCopy<Self::Part, Self::Slot>>;
    fn hovered(&mut self, part: Self::Part, slot: &Self::Slot, over: bool, cx: &mut Context<Self>);
    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        part: Self::Part,
        slot: &Self::Slot,
        nth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    fn sort_section(&mut self, part: Self::Part, sort: Sort, cx: &mut Context<Self>) -> Result<()>;
    /// The stack of added basic lands of kind `index`, in WUBRG order.
    fn basic(index: usize) -> Self::Slot;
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
    /// Where each free section was last drawn, for a drop's place: a
    /// builder with free sections keeps it.
    fn free_bounds(&self) -> Option<&FreeBounds> {
        None
    }

    /// Where the pointer is in the free section `part`, in points at
    /// 100%, for a card `width` wide held by its middle top.
    fn free_point(&self, part: Self::Part, width: f32, window: &Window, cx: &App) -> (f32, f32) {
        free::point(self.free_bounds(), Self::part_id(part), width, window, cx)
    }
}

/// A card of a section: copy `.2` of the slot `.1` in the section `.0`.
pub(crate) type OneCopy<P, S> = (P, S, usize);

/// The card the pointer is on: on the card itself, or on its − and +,
/// which hang over the cards below it when little of it shows.
pub(crate) struct Pointed<P, S> {
    card: Option<OneCopy<P, S>>,
    steps: Option<OneCopy<P, S>>,
}

impl<P, S> Default for Pointed<P, S> {
    fn default() -> Self {
        Self { card: None, steps: None }
    }
}

impl<P: PartialEq, S: PartialEq> Pointed<P, S> {
    pub fn at(&self) -> Option<&OneCopy<P, S>> {
        self.steps.as_ref().or(self.card.as_ref())
    }

    /// The pointer entered or left `copy` (or its − and +). Whether that
    /// changes the card it is on.
    pub fn moved(&mut self, copy: OneCopy<P, S>, steps: bool, over: bool) -> bool {
        let was = self.at() == Some(&copy);
        let at = if steps { &mut self.steps } else { &mut self.card };
        if over {
            *at = Some(copy);
            return !was;
        }
        if at.as_ref() == Some(&copy) {
            *at = None;
        }
        was && self.at() != Some(&copy)
    }
}

/// How many columns a section shows: its own and an empty one at the end.
pub(crate) fn columns_shown<S>(columns: &[Vec<S>]) -> usize {
    columns.len() + usize::from(columns.last().is_none_or(|col| !col.is_empty()))
}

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
    let Place { at, nth, strip } = place;
    let id = format!("deck-tile-{}-{}", V::part_id(part), V::slot_key(slot));
    let id = SharedString::from(if nth == 0 { id } else { format!("{id}#{}", nth + 1) });
    let this = cx.entity().downgrade();
    let drag = Drag {
        owner: v.owner().unwrap_or_default(),
        from: Some(part),
        slot: slot.clone(),
        nth,
        with: Default::default(),
    };
    let selected = v.selecting().has(part, slot, nth);
    let pointed = v.counted(slot) && v.pointed_at().is_some_and(|(p, s, n)| (*p, s, *n) == (part, slot, nth));
    let card = div()
        .w(px(width))
        .overflow_hidden()
        .rounded(px(width * 0.05))
        .when_some(strip, |el, strip| el.h(px(strip)))
        .child(v.image(part, slot, width, window, cx))
        .children(v.marks(part, slot, width, cx));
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
        .when(pointed, |el| el.child(steps(part, slot, nth, width, cx)))
        .on_hover({
            let slot = slot.clone();
            cx.listener(move |v, over: &bool, _, cx| {
                if *over && v.selecting().is_boxing() {
                    return;
                }
                v.hovered(part, &slot, *over, cx);
                if v.pointed().moved((part, slot.clone(), nth), false, *over) {
                    cx.notify();
                }
            })
        })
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
            cx.new(|_| Ghost::of_cards::<V>(cards, count, width, offset))
        })
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, at, window, cx);
            done(v, result, cx);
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
fn steps<V: Sections>(part: V::Part, slot: &V::Slot, nth: usize, width: f32, cx: &mut Context<V>) -> Deferred {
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
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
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
        .on_hover(cx.listener(move |v, over: &bool, _, cx| {
            if v.pointed().moved(copy.clone(), true, *over) {
                cx.notify();
            }
        }))
        .child(step("minus", "−", "Remove this copy", false))
        .child(step("plus", "+", "Add a copy", true));
    deferred(steps)
}

/// A column's covered cards take up to this many names' lines before
/// copies of the card above start to show less.
const FULL_LINES: f32 = 10.;
/// The least a copy under another of the same card shows, in points at
/// 100%: a column taller than that makes just grows.
const LEAST_STRIP: f32 = 6.;

/// How much each of a column's covered cards shows (all but the last,
/// which shows whole): `line`, its name's line, and in a tall column less
/// of a card lying on another copy of it. A name is never cut.
fn strips<S: PartialEq>(column: &[S], line: f32, zoom: f32) -> Vec<f32> {
    let covered = column.len().saturating_sub(1);
    let again = |i: usize| i > 0 && column[i] == column[i - 1];
    let copies = (0..covered).filter(|&i| again(i)).count();
    let room = FULL_LINES * line - (covered - copies) as f32 * line;
    let copy = (room / copies.max(1) as f32).clamp((LEAST_STRIP * zoom).min(line), line);
    (0..covered).map(|i| if again(i) { copy } else { line }).collect()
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

/// The space under a column's last card, and an empty column: drop
/// targets that light up while a card is over them.
fn drop_zone<V: Sections>(
    id: impl Into<ElementId>,
    (part, column, index): (V::Part, usize, usize),
    height: f32,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let c = theme::colors(cx);
    let zone = div()
        .id(id)
        .flex_1()
        .min_h(px(height))
        .rounded(pt(5.))
        .border_1()
        .border_color(transparent_black())
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| s.bg(c.ghost_element_hover).border_color(c.text_accent))
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Column(column, index), window, cx);
            done(v, result, cx);
        }));
    V::more_drops(zone, part, At::Column(column, index), cx)
}

/// A column's heading and count; right-click has Select Column, `place`
/// being its first copy among the section's and how many it has.
fn column_label<V: Sections>(
    id: SharedString,
    (part, column, place): (V::Part, usize, (usize, usize)),
    label: String,
    cx: &mut Context<V>,
) -> AnyElement {
    let this = cx.entity().downgrade();
    let heading = div().id((id, column)).child(note(label, cx).mb_1()).test_support();
    let heading = heading.context_menu(move |menu, _, _| {
        let choose = select::act(&this, move |v, cx| {
            select::select_column(v, part, place, cx);
            Ok(())
        });
        menu.item(PopupMenuItem::new("Select Column").disabled(place.1 == 0).on_click(choose))
    });
    heading.into_any_element()
}

/// A sorted or arranged section: its columns, each with its heading and
/// count and a drop zone under it, and an empty column at the end.
pub(crate) fn columns<V: Sections>(
    v: &V,
    columns: &[Vec<V::Slot>],
    sort: Sort,
    part: V::Part,
    width: f32,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Div {
    let c = theme::colors(cx);
    let pid = V::part_id(part);
    let line = v.name_line(width, cx);
    let zoom = crate::zoom::get(cx);
    let mut nth = Nth(HashMap::new());
    // How many copies of each card are drawn: of a list too long to draw
    // whole its last one stands for the rest.
    let mut drawn: HashMap<&V::Slot, usize> = HashMap::new();
    columns.iter().flatten().for_each(|slot| *drawn.entry(slot).or_default() += 1);
    let full = f32::from(crate::card_image::height_for(px(width)));
    let mut row = div().flex().flex_row().flex_wrap().gap(px(8. * crate::zoom::get(cx))).items_stretch();
    let n = columns.len();
    for (ci, col) in columns.iter().enumerate() {
        let nths: Vec<usize> = col.iter().map(|slot| nth.next(slot)).collect();
        let left = |i: usize| match drawn[&col[i]] {
            all if nths[i] + 1 == all => v.held(part, &col[i]).saturating_sub(all),
            _ => 0,
        };
        let count: usize = (0..col.len()).map(|i| 1 + left(i)).sum();
        let label = match col.first().and_then(|slot| v.heading(sort, slot)) {
            Some(name) => format!("{name}  ·  {count}"),
            None if col.is_empty() => "Empty".into(),
            None => count.to_string(),
        };
        let place = (columns[..ci].iter().map(Vec::len).sum(), col.len());
        let label = column_label(SharedString::from(format!("{pid}-heading")), (part, ci, place), label, cx);
        let mut column = div().flex().flex_col().flex_none().w(px(width)).child(label);
        // What each child is, to know where the cards are drawn.
        let mut copies = vec![None];
        let strips = strips(col, line, zoom);
        for (index, slot) in col.iter().enumerate() {
            let place = Place { at: At::Column(ci, index), nth: nths[index], strip: strips.get(index).copied() };
            column = column.child(tile(v, part, slot, place, width, window, cx));
            copies.push(Some((part, slot.clone(), nths[index])));
            if left(index) > 0 {
                column = column.child(note(format!("and {} more", left(index)), cx));
                copies.push(None);
            }
        }
        let zone =
            drop_zone::<V>((SharedString::from(format!("{pid}-end")), ci), (part, ci, col.len()), line * 0.75, cx);
        let zone = if col.is_empty() { zone.min_h(px(full)).border_color(c.border_variant) } else { zone };
        column = select::note_tiles(v, column.child(zone.test_support()), copies);
        row = row.child(column);
    }
    if columns.last().is_none_or(|col| !col.is_empty()) && n < MAX_COLUMNS {
        let zone = drop_zone::<V>(SharedString::from(format!("{pid}-new")), (part, n, 0), full, cx)
            .border_color(c.border_variant)
            .flex()
            .items_center()
            .justify_center()
            .child(note(if n == 0 { "Drop cards here" } else { "New column" }, cx).text_center().px_1())
            .test_support();
        // An empty section's only column is wide enough for its words.
        let wide = if n == 0 { width.max(V::LOOK.empty_width) } else { width };
        row = row.child(
            div().flex().flex_col().flex_none().w(px(wide)).child(note("", cx).mb_1().min_h(pt(14.))).child(zone),
        );
    }
    row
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
    let panel = select::note_section(v, crate::ui::panel(cx), part)
        .id(SharedString::from(format!("{pid}-area")))
        .debug_selector(move || format!("deck-area {pid}"))
        .child(header)
        .child(body)
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Section, window, cx);
            done(v, result, cx);
        }));
    V::more_drops(panel, part, At::Section, cx).test_support().into_any_element()
}

pub(crate) use free::free;

#[cfg(test)]
mod tests {
    use super::strips;

    #[test]
    fn copies_show_less_in_a_tall_column_and_names_never_do() {
        // Three playsets: a little less of the copies.
        let small = strips(&[1, 1, 1, 1, 2, 2], 20., 1.);
        assert_eq!(small, [20.; 5]);
        // 14 Islands on 10 Mountains.
        let lands: Vec<i32> = [vec![1; 14], vec![2; 10]].concat();
        let shown = strips(&lands, 20., 1.);
        assert_eq!((shown.len(), shown[0], shown[14]), (23, 20., 20.), "both names whole");
        assert!(shown[1] >= 7. && shown[1] < 9., "{shown:?}");
        assert!((shown.iter().sum::<f32>() - 200.).abs() < 1., "ten names' lines in all");
        // No less than the least, however many: the column grows.
        assert_eq!(strips(&[1; 100], 20., 1.)[1..], [6.; 98]);
        // Cards of different names all show theirs.
        assert_eq!(strips(&(0..30).collect::<Vec<_>>(), 20., 1.), [20.; 29]);
        assert!(strips::<i32>(&[], 20., 1.).is_empty());
    }
}
