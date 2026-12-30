//! The table's zones: each seat's battlefield (lands in one row,
//! everything else in the other, attachments tucked under their host),
//! hand, library, graveyard and exile piles, the shared stack and the
//! overlay that shows a whole pile. Every zone takes dropped cards.
use super::object::{Drag, Mode, is_land, ratio};
use super::table::Dims;
use super::{pages::*, *};
use gpui_kit::prelude::FluentBuilder as _;
use std::collections::HashSet;

/// An empty battlefield row's height, in points.
pub(super) const EMPTY_ROW: f32 = 34.;

/// Lay out cards of the given widths in a row that fits `avail`,
/// overlapping them evenly when they don't.
pub(super) fn fan(items: Vec<(AnyElement, f32)>, avail: f32, gap: f32) -> Div {
    let n = items.len();
    let total: f32 = items.iter().map(|(_, w)| w + gap).sum::<f32>() - gap;
    let overlap = if n > 1 && total > avail { (total - avail) / (n - 1) as f32 } else { 0. };
    let mut row = div().flex().flex_row().items_center().min_w_0();
    for (i, (item, _)) in items.into_iter().enumerate() {
        let cell = div().flex_none().child(item);
        row = row.child(if i == 0 { cell } else { cell.ml(px(gap - overlap)) });
    }
    row
}

fn zone_name(zone: Zone) -> &'static str {
    match zone {
        Zone::Library => "Library",
        Zone::Hand => "Hand",
        Zone::Battlefield => "Battlefield",
        Zone::Graveyard => "Graveyard",
        Zone::Exile => "Exile",
        Zone::Stack => "Stack",
    }
}

impl GameView {
    fn drop_zone(&self, el: Stateful<Div>, seat: usize, zone: Zone, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        el.drag_over::<Drag>(move |style, _, _, _| style.bg(c.ghost_element_hover)).on_drop(cx.listener(
            move |v, drag: &Drag, window, cx| {
                let bottom = zone == Zone::Library && window.modifiers().shift;
                v.drop_on(drag, seat, zone, bottom, cx);
            },
        ))
    }

    /// A permanent with whatever is attached to it, title strips first.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &self,
        game: &Game,
        state: &State,
        host: Id,
        attached: &[Id],
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, f32) {
        let tapped = state.objects[host].tapped;
        let width = if tapped { d.w * ratio() } else { d.w };
        let mut col = div().flex().flex_col().items_center().flex_none();
        for &id in attached {
            let strip = (d.w * 0.16).max(16.);
            col = col.child(
                div()
                    .h(px(strip))
                    .overflow_hidden()
                    .flex_none()
                    .child(self.object(game, state, id, d.w, "bf", mode, window, cx)),
            );
        }
        col = col.child(self.object(game, state, host, d.w, "bf", mode, window, cx));
        (col.into_any_element(), width + 4.)
    }

    /// `seat`'s battlefield: two rows, lands toward its player.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn battlefield(
        &self,
        game: &Game,
        state: &State,
        seat: usize,
        top: bool,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let on_field = |id: Id| state.objects.get(id).is_some_and(|o| o.zone == Some(Zone::Battlefield));
        let hosted: HashSet<Id> = (0..state.objects.len())
            .filter(|&id| on_field(id) && state.objects[id].attached.is_some_and(on_field))
            .collect();
        let (mut lands, mut others) = (vec![], vec![]);
        for &host in state.sides[seat].battlefield.iter().filter(|id| !hosted.contains(id)) {
            let attached: Vec<Id> =
                hosted.iter().copied().filter(|&id| state.objects[id].attached == Some(host)).collect();
            let card = state.card(game, host);
            let land = is_land(card) && !card.is_some_and(card::stats::is_creature);
            let item = self.group(game, state, host, &attached, d, mode, window, cx);
            if land { lands.push(item) } else { others.push(item) }
        }
        let row = |items: Vec<(AnyElement, f32)>, name: &str, cx: &mut Context<Self>| {
            let empty = items.is_empty();
            let el = div()
                .id(SharedString::from(format!("bf-{seat}-{name}")))
                .flex()
                .flex_row()
                .items_center()
                // An empty row is a strip to drop on, so the hand below
                // keeps whole cards on a sparse board.
                .min_h(px(if empty { EMPTY_ROW } else { d.h + 4. }))
                .px_1()
                .rounded(pt(5.))
                .child(fan(items, d.table, 4.))
                .when(empty, |el| {
                    el.child(note(if name == "lands" { "Lands" } else { "Battlefield" }, cx).opacity(0.5))
                });
            if mode == Mode::Live { self.drop_zone(el, seat, Zone::Battlefield, cx) } else { el }
        };
        let lands = row(lands, "lands", cx);
        let others = row(others, "others", cx);
        if top { vec![lands, others] } else { vec![others, lands] }
    }

    /// A hand: the viewer's cards face up, another's as backs unless known.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn hand(
        &self,
        game: &Game,
        state: &State,
        seat: usize,
        width: f32,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ids = &state.sides[seat].hand;
        let items = ids
            .iter()
            .map(|&id| (self.object(game, state, id, width, "hand", mode, window, cx).into_any_element(), width + 4.))
            .collect::<Vec<_>>();
        let el = div()
            .id(("hand", seat))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .min_h(px(width * ratio() + 4.))
            .px_1()
            .rounded(pt(5.))
            .child(fan(items, d.table, 4.))
            .when(ids.is_empty(), |el| el.child(note("Empty hand", cx).opacity(0.5)));
        if mode == Mode::Live { self.drop_zone(el, seat, Zone::Hand, cx) } else { el }
    }

    /// A library, graveyard or exile pile with its count. Click opens it;
    /// right-click shows its menu.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pile(
        &self,
        game: &Game,
        state: &State,
        seat: usize,
        zone: Zone,
        width: f32,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme::colors(cx);
        let ids = state.zone(seat, zone);
        let top = ids.last().copied();
        let face = match (zone, top) {
            (Zone::Library, Some(_)) => super::object::back(width, false, cx).into_any_element(),
            (_, Some(id)) => self.pile_top(game, state, id, width, mode, window, cx),
            (_, None) => div()
                .w(px(width))
                .h(px(width * ratio()))
                .rounded(px(width * 0.05))
                .border_1()
                .border_dashed()
                .border_color(c.border)
                .into_any_element(),
        };
        let count = div().absolute().bottom(px(3.)).left_0().right_0().flex().justify_center().child(
            div()
                .px(px(5.))
                .rounded(px(3.))
                .bg(hsla(0., 0., 0., 0.78))
                .text_size(rems(0.7))
                .font_weight(FontWeight::SEMIBOLD)
                .child(ids.len().to_string()),
        );
        let mut el = div()
            .id(SharedString::from(format!("pile-{seat}-{}", zone.label())))
            .flex()
            .flex_col()
            .items_center()
            .gap_0p5()
            .w(px(width + 6.))
            .flex_none()
            .rounded(pt(4.))
            .child(div().relative().child(face).child(count))
            .child(div().text_size(rems(0.58)).text_color(c.text_muted).child(zone_name(zone)))
            .cursor_pointer();
        if zone != Zone::Library
            && mode == Mode::Live
            && let Some(id) = top
        {
            let drag = Drag { game: game.id.clone(), ids: vec![id], name: "A card".into() };
            el = el.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()));
        }
        el = el.on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if zone == Zone::Library && e.click_count() >= 2 && v.page == Page::Table {
                v.run(cx, |v, cx| v.draw_from(seat, cx));
                return;
            }
            v.browse = if v.browse == Some((seat, zone)) { None } else { Some((seat, zone)) };
            cx.notify();
        }));
        if mode == Mode::Live {
            let el = self.drop_zone(el, seat, zone, cx);
            self.with_menu(el, super::menus::Target::Pile(seat, zone), cx)
        } else {
            el.into_any_element()
        }
    }

    /// A graveyard's or exile's top card, drawn small; the pile's own
    /// click and menu are its.
    #[allow(clippy::too_many_arguments)]
    fn pile_top(
        &self,
        game: &Game,
        state: &State,
        id: Id,
        width: f32,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(o) = state.objects.get(id) else { return div().into_any_element() };
        let card = self.shown_card(game, state, id);
        let image = match card {
            Some(card) if self.sees(o, mode) && !o.face_down => crate::card_image::play::view_side(
                card,
                self.card_set_of(&o.card),
                self.card_root_of(&o.card),
                px(width),
                o.side.min(card.sides().saturating_sub(1)),
                format!("game-pile-{id}"),
                window,
                cx,
            ),
            _ => super::object::back(width, false, cx).into_any_element(),
        };
        div()
            .id(("pile-top", id))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hover_card(id, *over, cx)))
            .child(image)
            .into_any_element()
    }

    /// The stack, top first: the top card whole, the rest as title strips.
    pub(super) fn stack_column(
        &self,
        game: &Game,
        state: &State,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        let width = d.stack - 12.;
        let mut col = div()
            .id("stack")
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .w(px(d.stack))
            .flex_none()
            .h_full()
            .py_2()
            .border_l_1()
            .border_color(c.border_variant)
            .child(note(format!("Stack {}", state.stack.len()), cx));
        for (i, &id) in state.stack.iter().rev().enumerate() {
            let card = self.object(game, state, id, width, "stack", mode, window, cx);
            let owner = state.objects.get(id).map_or(0, |o| o.controller);
            let who = game.players.get(owner).map_or("", |p| p.name.as_str()).to_owned();
            col = if i == 0 {
                col.child(card).child(note(who, cx))
            } else {
                col.child(div().h(px((width * 0.16).max(16.))).overflow_hidden().flex_none().child(card))
            };
        }
        if state.stack.is_empty() {
            col = col.child(note("Drop a spell here", cx).opacity(0.6).text_center());
        }
        if mode == Mode::Live { self.drop_zone(col, self.viewer, Zone::Stack, cx) } else { col }
    }

    /// A whole pile, top first, over the upper half of the table. A
    /// library shows only the cards the viewer knows.
    pub(super) fn browser(
        &self,
        game: &Game,
        state: &State,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (seat, zone) = self.browse?;
        let c = theme::colors(cx);
        let ids = state.zone(seat, zone);
        let whose = game.players.get(seat).map_or("?", |p| p.name.as_str());
        let mut cards = row().gap_1().items_start();
        let mut shown = 0;
        for (depth, &id) in ids.iter().rev().enumerate() {
            let o = &state.objects[id];
            if zone == Zone::Library && !self.sees(o, mode) {
                continue;
            }
            shown += 1;
            let mut tile =
                stack().gap_0p5().items_center().child(self.object(game, state, id, d.w, "browse", mode, window, cx));
            if zone == Zone::Library {
                tile = tile.child(note(format!("{} from the top", depth + 1), cx));
            }
            cards = cards.child(tile);
        }
        let title = format!("{whose}’s {} · {}", zone_name(zone).to_lowercase(), ids.len());
        let mut box_ = panel(cx)
            .id("browser")
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .max_h(px(d.h * 2.6 + 80.))
            .overflow_y_scroll()
            .occlude()
            .shadow_lg()
            .bg(c.panel_background)
            .child(
                row().child(heading(title)).child(note("Drag cards out, or select them and use the keys.", cx)).child(
                    button(cx, "close-browser", "Close · Esc", false, |v, _| {
                        v.browse = None;
                        Ok(())
                    }),
                ),
            );
        if shown == 0 {
            box_ = box_.child(note(
                if zone == Zone::Library {
                    "You don’t know any of these cards. Look at the top first."
                } else {
                    "Empty."
                },
                cx,
            ));
        }
        Some(box_.child(cards))
    }
}
