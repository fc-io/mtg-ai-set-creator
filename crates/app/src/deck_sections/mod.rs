//! A deck's sections, as both deck builders draw them: Limited's main deck
//! and sideboard (`draft_view::play::builder`) and a constructed deck's
//! main deck, sideboard and cards of interest (`deck_view::area`). Each
//! section is a panel with its title, count and sort buttons, its basics'
//! − and + where it has them, and a row of columns of overlapping cards
//! (each card's title shows, the last one whole), or (**Free**) cards
//! placed anywhere ([`free`]). A card is dragged up or down a column, to
//! another column, under a column's last card, to the empty column at the
//! end, anywhere in a free section, or to another section; a double-click
//! moves it across; right-click has its menu.
//!
//! What a stack is, how many cards it stands for, what a drop does and
//! what shows on a card are the builder's: it implements [`Sections`].
//! Where each stack sits is the builder's layout, on the model of
//! `card::deck_columns`.
use crate::{theme, ui::note, zoom::pt};
use anyhow::Result;
use card::deck_columns::{MAX_COLUMNS, Sort};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

mod free;
pub(crate) use free::FreeBounds;

/// A stack being dragged: from the draft or deck `owner` (the one open
/// when the drag started), the section `from` (`None`: from elsewhere).
#[derive(Clone)]
pub(crate) struct Drag<S, P> {
    pub owner: String,
    pub from: Option<P>,
    pub slot: S,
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
    /// The basics row's label, and whether its − and + are narrow.
    pub basics_label: &'static str,
    pub narrow_steps: bool,
    /// A section arranged by hand says so beside its sort buttons.
    pub custom_note: bool,
}

/// A deck builder that draws its sections with this module.
pub(crate) trait Sections: Render + Sized {
    /// A stack of a section.
    type Slot: Clone + PartialEq + 'static;
    /// A section: Limited's main deck (`true`) or sideboard, or a part of
    /// a constructed deck.
    type Part: Copy + PartialEq + 'static;

    const LOOK: Look;

    /// The section in element IDs: "main", "side", "interest".
    fn part_id(part: Self::Part) -> &'static str;
    /// A stack in element IDs, unique in its section.
    fn slot_key(slot: &Self::Slot) -> String;
    /// The draft or deck open now: a drag from another is ignored.
    fn owner(&self) -> Option<String>;
    /// How many cards a stack stands for.
    fn stack_count(&self, part: Self::Part, slot: &Self::Slot) -> usize;
    /// A sorted column's heading, from its first stack.
    fn heading(&self, sort: Sort, first: &Self::Slot) -> Option<String>;
    /// How much of a stack shows above the next one in its column.
    fn strip(&self, width: f32, cx: &App) -> f32;
    /// The stack's card, `width` wide.
    fn image(
        &self,
        part: Self::Part,
        slot: &Self::Slot,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    /// What shows on a stack's card: its count, marks, buttons.
    fn marks(&self, part: Self::Part, slot: &Self::Slot, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement>;
    /// The card a drag of `slot` carries along, with its set's settings
    /// and folder.
    fn ghost_card(&self, slot: &Self::Slot) -> Option<(card::Card, card::SetMeta, PathBuf)>;
    /// Whether a stack may be dropped on the section `to`.
    fn takes(_slot: &Self::Slot, _to: Self::Part) -> bool {
        true
    }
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
    fn double_clicked(&mut self, part: Self::Part, slot: &Self::Slot, cx: &mut Context<Self>) -> Result<()>;
    fn hovered(&mut self, part: Self::Part, slot: &Self::Slot, over: bool, cx: &mut Context<Self>);
    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        part: Self::Part,
        slot: &Self::Slot,
        cx: &mut Context<Self>,
    ) -> AnyElement;
    fn sort_section(&mut self, part: Self::Part, sort: Sort, cx: &mut Context<Self>) -> Result<()>;
    /// One more (`delta` 1) or one fewer (-1) basic land of kind `index`.
    fn step_basic(&mut self, part: Self::Part, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()>;
    /// Shows what went wrong.
    fn fail(&mut self, err: anyhow::Error);
    /// The builder's small button.
    fn button(
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        active: bool,
        action: impl Fn(&mut Self, &mut Context<Self>) -> Result<()> + 'static,
    ) -> Stateful<Div>;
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

/// What follows the pointer while dragging: the card itself.
pub(crate) struct Ghost {
    card: Option<(card::Card, card::SetMeta, PathBuf)>,
    width: f32,
    /// Where the card was grabbed: it shows a little below the pointer's
    /// right, so the line or column it would land in stays in sight.
    offset: Option<Point<Pixels>>,
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((card, meta, root)) = &self.card else { return div() };
        let image = crate::card_image::view(card, meta, root, px(self.width), "deck-drag", window, cx);
        let card = div().opacity(0.85).shadow_lg().child(image);
        match self.offset {
            Some(offset) => div().pl(offset.x + px(14.)).pt(offset.y + px(14.)).child(card),
            None => card,
        }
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

/// A stack: its card, what the builder shows on it, a drop line above it.
pub(crate) fn tile<V: Sections>(
    v: &V,
    part: V::Part,
    slot: &V::Slot,
    (column, index, last): (usize, usize, bool),
    width: f32,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let c = theme::colors(cx);
    let id = SharedString::from(format!("deck-tile-{}-{}", V::part_id(part), V::slot_key(slot)));
    let strip = v.strip(width, cx);
    let this = cx.entity().downgrade();
    let drag = Drag { owner: v.owner().unwrap_or_default(), from: Some(part), slot: slot.clone() };
    let look = V::LOOK;
    let tile = div()
        .id(id.clone())
        .group(id.clone())
        .relative()
        .w(px(width))
        .flex_none()
        .overflow_hidden()
        .rounded(px(width * 0.05))
        .cursor_pointer()
        .when(!last, |el| el.h(px(strip)))
        .child(v.image(part, slot, width, window, cx))
        .children(v.marks(part, slot, width, cx))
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
        .on_hover({
            let slot = slot.clone();
            cx.listener(move |v, over: &bool, _, cx| v.hovered(part, &slot, *over, cx))
        })
        .on_drag(drag, move |drag, offset, _, cx| {
            let card = this.upgrade().and_then(|v| v.read(cx).ghost_card(&drag.slot));
            let offset = look.ghost_at_grab.then_some(offset);
            cx.new(|_| Ghost { card, width: width * look.ghost_scale, offset })
        })
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Column(column, index), window, cx);
            done(v, result, cx);
        }))
        .on_click({
            let slot = slot.clone();
            cx.listener(move |v, e: &ClickEvent, _, cx| {
                let result = if e.click_count() == 2 { v.double_clicked(part, &slot, cx) } else { Ok(()) };
                done(v, result, cx);
            })
        });
    let tile = V::more_drops(tile, part, At::Column(column, index), cx);
    v.with_menu(tile.test_support(), part, slot, cx)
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
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, drag, _, _| {
            if V::takes(&drag.slot, part) { s.bg(c.ghost_element_hover).border_color(c.text_accent) } else { s }
        })
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Column(column, index), window, cx);
            done(v, result, cx);
        }));
    V::more_drops(zone, part, At::Column(column, index), cx)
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
    let strip = v.strip(width, cx);
    let full = f32::from(crate::card_image::height_for(px(width)));
    let mut row = div().flex().flex_row().flex_wrap().gap(px(8. * crate::zoom::get(cx))).items_stretch();
    let n = columns.len();
    for (ci, col) in columns.iter().enumerate() {
        let count: usize = col.iter().map(|slot| v.stack_count(part, slot)).sum();
        let label = match col.first().and_then(|slot| v.heading(sort, slot)) {
            Some(name) => format!("{name}  ·  {count}"),
            None if col.is_empty() => "Empty".into(),
            None => count.to_string(),
        };
        let mut column = div().flex().flex_col().flex_none().w(px(width)).child(note(label, cx).mb_1());
        for (index, slot) in col.iter().enumerate() {
            column = column.child(tile(v, part, slot, (ci, index, index + 1 == col.len()), width, window, cx));
        }
        let zone =
            drop_zone::<V>((SharedString::from(format!("{pid}-end")), ci), (part, ci, col.len()), strip * 2., cx);
        let zone = if col.is_empty() { zone.min_h(px(full)).border_color(c.border_variant) } else { zone };
        column = column.child(zone.test_support());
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

/// A section's title line: its name and count, the sort buttons
/// (`choices`, each with its label) and, from the builder, `extra`.
pub(crate) fn header<V: Sections>(
    title: String,
    part: V::Part,
    sort: Sort,
    choices: &[(&'static str, Sort)],
    cx: &mut Context<V>,
) -> Div {
    let title = div().text_size(pt(V::LOOK.title_size)).font_weight(FontWeight::SEMIBOLD).child(title);
    let mut header = crate::ui::row().child(title).child(note("Sort", cx));
    for (i, &(label, choice)) in choices.iter().enumerate() {
        let id = (SharedString::from(format!("sort-{}", V::part_id(part))), i);
        let button = V::button(cx, id, label, sort == choice, move |v, cx| v.sort_section(part, choice, cx));
        header = header.child(button.px_2().test_support());
    }
    if V::LOOK.custom_note && sort == Sort::Custom {
        // Arranged by dragging: a state, not another choice.
        header = header.child(note("Custom order", cx).italic().ml_2());
    }
    header
}

/// A section's basic lands, `names` and `counts` in WUBRG order: − n
/// Plains + … .
pub(crate) fn basics_row<V: Sections>(part: V::Part, names: &[String], counts: [usize; 5], cx: &mut Context<V>) -> Div {
    let pid = V::part_id(part);
    let mut lands = crate::ui::row().child(note(V::LOOK.basics_label, cx));
    for (i, count) in counts.into_iter().enumerate() {
        let step = |label: &'static str, delta: i32, id: &str| {
            let button = V::button(cx, (SharedString::from(format!("{id}-{pid}")), i), label, false, move |v, cx| {
                v.step_basic(part, i, delta, cx)
            });
            if V::LOOK.narrow_steps { button.px_1p5() } else { button }.test_support()
        };
        lands = lands.child(
            crate::ui::row()
                .gap_1()
                .child(step("−", -1, "basic-minus"))
                .child(format!("{count} {}", names[i]))
                .child(step("+", 1, "basic-plus")),
        );
    }
    lands
}

/// A section's panel: `header`, its basics, `body`; a card dropped on it
/// anywhere else goes where the section puts it.
pub(crate) fn section<V: Sections>(
    part: V::Part,
    header: Div,
    basics: Option<Div>,
    body: AnyElement,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let pid = V::part_id(part);
    let panel = crate::ui::panel(cx)
        .id(SharedString::from(format!("{pid}-area")))
        .debug_selector(move || format!("deck-area {pid}"))
        .child(header)
        .children(basics)
        .child(body)
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Section, window, cx);
            done(v, result, cx);
        }));
    V::more_drops(panel, part, At::Section, cx)
}

pub(crate) use free::free;
