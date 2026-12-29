//! One card on the table: its image, or a plain back for a card the
//! viewer doesn't know or that lies face down; turned when tapped, with
//! its counters, note and combat marks. Click selects, drag moves,
//! double-click does the obvious thing for where it is, right-click
//! opens its menu (`menus.rs`). Dropping a card on a permanent with ⌥
//! (Alt) held attaches it there.
use super::{pages::*, *};
use card::game::{Object, Place};
use gpui_kit::prelude::FluentBuilder as _;

#[derive(Clone)]
pub(super) struct Drag {
    pub game: String,
    pub ids: Vec<Id>,
    pub name: String,
}

impl Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        panel(cx).py_1().child(self.name.clone())
    }
}

/// Live play, a replay that only looks, or a closed game's table: seen
/// as at play (hidden cards stay hidden) but touching nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Live,
    Replay,
    Closed,
}

pub(super) fn ratio() -> f32 {
    f32::from(crate::card_image::height_for(px(100.))) / 100.
}

/// A card's back: no art of anyone's, just the table's colors.
pub(super) fn back(width: f32, turned: bool, cx: &App) -> Div {
    let c = theme::colors(cx);
    let height = width * ratio();
    let (w, h) = if turned { (height, width) } else { (width, height) };
    let radius = f32::from(crate::card_image::corner_radius(px(width)));
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(radius))
        .bg(rgb(0x39404d))
        .border_1()
        .border_color(c.border)
        .p(px(width * 0.07))
        .child(
            div()
                .size_full()
                .rounded(px(radius * 0.7))
                .border_1()
                .border_color(rgb(0x55607a))
                .bg(rgb(0x2c323d))
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(px(w * 0.34)).h(px(w * 0.34)).rounded_full().border_1().border_color(rgb(0x55607a))),
        )
}

/// A mark on a card: one line, cut with an ellipsis at the card's width
/// (the inspector shows a note whole).
fn chip(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .max_w_full()
        .truncate()
        .px(px(4.))
        .rounded(px(3.))
        .bg(hsla(0., 0., 0., 0.78))
        .text_color(color)
        .text_size(rems(0.62))
        .line_height(rems(0.85))
        .child(text.into())
}

/// Whether an object is a permanent when it resolves.
pub(super) fn is_permanent(card: Option<&card::Card>) -> bool {
    let Some(card) = card else { return false };
    let types = card.type_line.as_deref().unwrap_or_default().to_lowercase();
    ["creature", "artifact", "enchantment", "planeswalker", "battle", "land"].iter().any(|t| types.contains(t))
        && !types.contains("instant")
        && !types.contains("sorcery")
}

pub(super) fn is_land(card: Option<&card::Card>) -> bool {
    card.is_some_and(card::stats::is_land)
}

impl GameView {
    /// Whether an object's marks (its note and counters) show: when the
    /// viewer sees the card, or it lies where both seats see it. A note on
    /// a card back in the other hand would tell what the card is.
    pub(super) fn marks_shown(&self, o: &Object, mode: Mode) -> bool {
        self.sees(o, mode) || o.zone.is_some_and(Zone::public)
    }

    /// The note drawn on an object at the table, if it shows.
    pub(super) fn note_shown<'a>(&self, o: &'a Object, mode: Mode) -> Option<&'a str> {
        (!o.note.is_empty() && self.marks_shown(o, mode)).then_some(o.note.as_str())
    }

    /// The note the viewer may edit on `id`, for its prompt: only where
    /// its marks show to them ([`Self::marks_shown`]). A card they can't
    /// see, such as a back in the other seat's hand, takes no note from
    /// them: the prompt would show its holder's note, and saving would
    /// replace it unseen.
    pub(super) fn note_to_edit(&self, id: Id) -> Result<String> {
        let o = self.state.object(id)?;
        ensure!(self.marks_shown(o, Mode::Live), "Only a player who can see that card can note it.");
        Ok(o.note.clone())
    }

    /// Whether the viewer may see this card's face, wherever it is: in a
    /// finished game's replay, every card.
    pub(super) fn sees(&self, o: &Object, mode: Mode) -> bool {
        (mode == Mode::Replay && self.full_replay())
            || o.known[self.viewer]
            || (self.show_both && self.two_humans() && o.known[Game::opponent(self.viewer)])
    }

    /// What a drag of `id` carries: the whole selection if it's part of it.
    fn drag_of(&self, game: &Game, state: &State, id: Id, mode: Mode) -> Drag {
        let ids = if self.selected.contains(&id) { self.selected.clone() } else { vec![id] };
        let name = match ids.as_slice() {
            [one] => state
                .objects
                .get(*one)
                .filter(|o| self.sees(o, mode) && !o.face_down)
                .and_then(|_| state.card(game, *one))
                .map_or_else(|| "A card".to_owned(), |c| self.name(c)),
            many => format!("{} cards", many.len()),
        };
        Drag { game: game.id.clone(), ids, name }
    }

    /// One object `width` wide (upright), placed at `slot` ("bf", "hand"…).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn object(
        &self,
        game: &Game,
        state: &State,
        id: Id,
        width: f32,
        slot: &str,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme::colors(cx);
        let Some(o) = state.objects.get(id) else { return div().id(("object", id)).into_any_element() };
        let card = self.shown_card(game, state, id);
        let on_field = o.zone == Some(Zone::Battlefield);
        let turned = o.tapped && on_field;
        let face_up = self.sees(o, mode) && !o.face_down;
        let image = match card {
            Some(card) if face_up => crate::card_image::view_side_turned(
                card,
                self.card_set_of(&o.card),
                self.card_root_of(&o.card),
                px(width),
                o.side.min(card.sides().saturating_sub(1)),
                u8::from(turned),
                format!("game-{slot}-{id}"),
                window,
                cx,
            ),
            _ => back(width, turned, cx).into_any_element(),
        };
        let selected = self.selected.contains(&id);
        let picking = self.attaching.as_ref().is_some_and(|ids| ids.contains(&id));
        let ring = if selected || picking || self.blocker == Some(id) {
            c.text_accent
        } else if o.attacking {
            c.error
        } else {
            hsla(0., 0., 0., 0.)
        };
        let mut marks = div().absolute().top(px(3.)).left(px(3.)).right(px(3.)).flex().flex_wrap().gap(px(2.));
        if o.attacking {
            marks = marks.child(chip("Attacking", c.error));
        }
        if let Some(attacker) = o.blocking {
            let name = state.card(game, attacker).map_or_else(|| "a card".to_owned(), |c| self.name(c));
            marks = marks.child(chip(format!("Blocks {name}"), c.text_accent));
        }
        if o.face_down {
            marks = marks.child(chip("Face down", c.text_muted));
        }
        if let Some(note) = self.note_shown(o, mode) {
            marks = marks.child(chip(note.to_owned(), rgb(0xe5c07b).into()));
        }
        let mut counters = div().absolute().bottom(px(3.)).left(px(3.)).right(px(3.)).flex().flex_wrap().gap(px(2.));
        for (kind, n) in o.counters.iter().filter(|_| self.marks_shown(o, mode)) {
            counters = counters.child(chip(format!("{kind} × {n}"), rgb(0x98c379).into()));
        }
        let mut el = div()
            .id(SharedString::from(format!("object-{slot}-{id}")))
            .relative()
            .flex_none()
            .rounded(px(5.))
            .border_2()
            .border_color(ring)
            .child(image)
            .children(face_up.then(|| self.basic_mark(game, state, id, width, turned)).flatten())
            .child(marks)
            .child(counters);
        if mode != Mode::Live {
            return el
                .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hover_card(id, *over, cx)))
                .into_any_element();
        }
        let drag = self.drag_of(game, state, id, mode);
        el = el
            .cursor_pointer()
            .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hover_card(id, *over, cx)))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                v.click(id, e.click_count(), e.modifiers(), cx);
            }));
        if on_field {
            // A card dropped here goes to this battlefield, or with ⌥
            // (Alt) held is attached to this permanent.
            let seat = o.controller;
            el = el.drag_over::<Drag>(move |style, _, _, _| style.bg(c.ghost_element_hover)).on_drop(cx.listener(
                move |v, drag: &Drag, window, cx| {
                    if window.modifiers().alt {
                        v.attach_drop(drag, id, cx);
                    } else {
                        v.drop_on(drag, seat, Zone::Battlefield, false, cx);
                    }
                },
            ));
        }
        self.with_menu(el.when(selected, |el| el.shadow_md()), super::menus::Target::Card(id), cx)
    }

    /// The card an object shows: an added basic land as the set's own
    /// basic of that name when the game has one.
    pub(super) fn shown_card<'a>(&self, game: &'a Game, state: &'a State, id: Id) -> Option<&'a card::Card> {
        let card = state.card(game, id)?;
        let stem = &state.objects.get(id)?.card;
        if !stem.starts_with("~basic/") {
            return Some(card);
        }
        let own = game.cards.iter().find(|(s, c)| {
            super::menus::editable(s) && c.name == card.name && card::stats::is_land(c) && c.faces.is_empty()
        });
        Some(own.map_or(card, |(_, c)| c))
    }

    /// An added basic land without a card of the set's own to show: its
    /// mana symbol, large, over the empty art box, so it reads as that
    /// land at table size.
    fn basic_mark(&self, game: &Game, state: &State, id: Id, width: f32, turned: bool) -> Option<Div> {
        let o = state.objects.get(id)?;
        let card = self.shown_card(game, state, id)?;
        // The set's own basic is drawn instead when it has one: dealt, or
        // what the added one is.
        let index = card::decks::basic_index(card)?;
        if *card != card::game::setup::basic(index).1 {
            return None;
        }
        if !o.card.starts_with("~basic/") || state.card(game, id).is_none_or(|c| !std::ptr::eq(c, card)) {
            return None;
        }
        let symbol = match card.name.as_str() {
            "Plains" => "{W}",
            "Island" => "{U}",
            "Swamp" => "{B}",
            "Mountain" => "{R}",
            "Forest" => "{G}",
            _ => "{C}",
        };
        let image = crate::agent::mana_text::symbol_img(symbol)?;
        let height = width * ratio();
        let size = width * 0.46;
        let mark = div().flex().items_center().justify_center().child(img(image).size(px(size)));
        Some(if turned {
            mark.absolute().inset_0()
        } else {
            mark.absolute().top(px(height * 0.115)).left(px(width * 0.08)).w(px(width * 0.84)).h(px(height * 0.44))
        })
    }

    /// The inspector keeps the last card the pointer was over.
    pub(super) fn hover_card(&mut self, id: Id, over: bool, cx: &mut Context<Self>) {
        if over && self.hover != Some(id) {
            self.hover = Some(id);
            cx.notify();
        }
    }

    /// Attach the dragged cards to `host`, putting them onto the
    /// battlefield first if they aren't there.
    pub(super) fn attach_drop(&mut self, drag: &Drag, host: Id, cx: &mut Context<Self>) {
        if self.game.as_ref().is_none_or(|g| g.id != drag.game) {
            return;
        }
        let ids: Vec<Id> = drag.ids.iter().copied().filter(|&id| id != host).collect();
        self.run(cx, |v, cx| v.attach(ids, host, cx));
    }

    /// Attach `ids` to the permanent `host`.
    pub(crate) fn attach(&mut self, ids: Vec<Id>, host: Id, cx: &mut Context<Self>) -> Result<()> {
        let ids: Vec<Id> = ids.into_iter().filter(|&id| id != host).collect();
        ensure!(!ids.is_empty(), "Pick a card to attach.");
        ensure!(
            self.state.object(host)?.zone == Some(Zone::Battlefield),
            "Attach it to a permanent on the battlefield."
        );
        let host_controller = self.state.objects[host].controller;
        let mut actions = vec![];
        let off: Vec<Id> =
            ids.iter().copied().filter(|&id| self.state.objects[id].zone != Some(Zone::Battlefield)).collect();
        if !off.is_empty() {
            let owner = self.state.objects[off[0]].owner;
            let controller = Some(if owner == self.viewer { owner } else { host_controller });
            actions.push(Action::Move {
                ids: off,
                to: Zone::Battlefield,
                place: Place::Top,
                face_down: false,
                controller,
            });
        }
        actions.extend(ids.into_iter().map(|id| Action::Attach { id, to: Some(host) }));
        self.attaching = None;
        self.selected.clear();
        self.notice.clear();
        self.record(actions, cx)
    }

    pub(crate) fn click(&mut self, id: Id, count: usize, m: Modifiers, cx: &mut Context<Self>) {
        if let Some(ids) = self.attaching.clone() {
            if !ids.contains(&id) {
                self.run(cx, |v, cx| v.attach(ids, id, cx));
            }
            return;
        }
        if count >= 2 {
            self.run(cx, |v, cx| v.double(id, cx));
            return;
        }
        if let Some(blocker) = self.blocker
            && blocker != id
        {
            self.blocker = None;
            self.run(cx, |v, cx| v.act(Action::Block { id: blocker, attacker: id }, cx));
            return;
        }
        if m.shift || m.platform || m.control {
            if let Some(at) = self.selected.iter().position(|&x| x == id) {
                self.selected.remove(at);
            } else {
                self.selected.push(id);
            }
        } else {
            self.selected = vec![id];
        }
        self.focus = Some(id);
        cx.notify();
    }

    /// A hand's land to the battlefield, anything else to the stack; the
    /// stack's top to where it resolves; a permanent taps or untaps.
    pub(crate) fn double(&mut self, id: Id, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("Open a game first.")?;
        let o = self.state.object(id)?.clone();
        let card = self.state.card(game, id);
        let to = |zone: Zone, controller: Option<usize>| Action::Move {
            ids: vec![id],
            to: zone,
            place: Place::Top,
            face_down: false,
            controller,
        };
        let action = match o.zone {
            Some(Zone::Hand) if is_land(card) => to(Zone::Battlefield, Some(o.owner)),
            Some(Zone::Hand) => to(Zone::Stack, Some(o.owner)),
            Some(Zone::Stack) if is_permanent(card) => to(Zone::Battlefield, None),
            Some(Zone::Stack) => to(Zone::Graveyard, None),
            Some(Zone::Battlefield) if o.tapped => Action::Untap { ids: vec![id] },
            Some(Zone::Battlefield) => Action::Tap { ids: vec![id] },
            Some(Zone::Library) => return self.draw_from(o.owner, cx),
            _ => return Ok(()),
        };
        self.act(action, cx)
    }

    /// One card from the top of `seat`'s library into its hand.
    pub(crate) fn draw_from(&mut self, seat: usize, cx: &mut Context<Self>) -> Result<()> {
        if seat == self.viewer {
            return self.act(Action::Draw { count: 1 }, cx);
        }
        let top = *self.state.sides[seat].library.last().context("That library is empty.")?;
        self.act(
            Action::Move { ids: vec![top], to: Zone::Hand, place: Place::Top, face_down: false, controller: None },
            cx,
        )
    }

    /// Cards dropped on a zone: `seat`'s, for a battlefield (control) or
    /// a library (Shift: the bottom).
    pub(super) fn drop_on(&mut self, drag: &Drag, seat: usize, zone: Zone, bottom: bool, cx: &mut Context<Self>) {
        if self.game.as_ref().is_none_or(|g| g.id != drag.game) {
            return;
        }
        let state = &self.state;
        let ids: Vec<Id> = drag
            .ids
            .iter()
            .copied()
            .filter(|&id| {
                state.object(id).is_ok_and(|o| match zone {
                    Zone::Battlefield => o.zone != Some(Zone::Battlefield) || o.controller != seat,
                    Zone::Library => true,
                    _ => o.zone != Some(zone),
                })
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let controller = match zone {
            Zone::Battlefield => Some(seat),
            Zone::Stack => {
                let o = &state.objects[ids[0]];
                Some(if matches!(o.zone, Some(Zone::Battlefield | Zone::Stack)) { o.controller } else { o.owner })
            }
            _ => None,
        };
        let place = if bottom { Place::Bottom } else { Place::Top };
        self.run(cx, |v, cx| {
            v.act(Action::Move { ids, to: zone, place, face_down: false, controller }, cx)?;
            v.selected.clear();
            Ok(())
        });
    }
}
