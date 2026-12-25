//! Right-click menus at the table: every card action (each item shows
//! its key, where it has one), the piles' (library: Draw, Shuffle, Look
//! at Top…, Reveal Top Card; graveyard and exile: Browse, then their top
//! card's own menu, as returning it is the common case) and a log
//! entry's (Take Back to Here, Ask Judge, Replay from Here). Each item is
//! the same entry a key or a drag records. The items are worked out when
//! the menu opens, as in the draft's (`draft_view/play/menu.rs`).
use super::object::Mode;
use super::*;
use card::game::Place;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;

/// What was right-clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Card(Id),
    /// A seat's library, graveyard or exile.
    Pile(usize, Zone),
    /// A log entry, by index.
    Line(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Tap,
    Untap,
    /// To the top of a zone (a library's top).
    To(Zone),
    ToBottom,
    GiveControl(usize),
    AttachTo,
    Unattach,
    PlusOne,
    MinusOne,
    OtherCounter,
    FaceDown,
    FaceUp,
    TurnOver,
    Note,
    Reveal,
    Attack,
    Block,
    Copy,
    Edit,
    Draw,
    Shuffle,
    LookAtTop,
    RevealTop,
    Browse,
    TakeBack,
    AskJudge,
    ReplayFrom,
}

/// A menu row: its label, its key as the platform writes it, and what it
/// does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub label: String,
    pub key: Option<String>,
    pub act: Act,
}

fn item(label: impl Into<String>, key: Option<&str>, act: Act) -> Option<Item> {
    Some(Item { label: label.into(), key: key.map(crate::keys::label), act })
}

fn zone_item(zone: Zone) -> Option<Item> {
    let (label, key) = match zone {
        Zone::Battlefield => ("To Battlefield", "b"),
        Zone::Stack => ("To Stack", "s"),
        Zone::Hand => ("To Hand", "h"),
        Zone::Graveyard => ("To Graveyard", "g"),
        Zone::Exile => ("To Exile", "x"),
        Zone::Library => ("To Top of Library", "l"),
    };
    item(label, Some(key), Act::To(zone))
}

/// Whether a card's stem is one of the set's files (not an added basic
/// or a made-up token).
pub(super) fn editable(stem: &str) -> bool {
    !stem.starts_with(card::game::SYNTHETIC)
}

impl GameView {
    /// The cards a card's menu acts on: the selection if it's part of it.
    fn menu_ids(&self, id: Id) -> Vec<Id> {
        if self.selected.contains(&id) { self.selected.clone() } else { vec![id] }
    }

    /// The menu's items for `target`; `None` for a separator.
    pub(crate) fn menu_items(&self, target: Target) -> Vec<Option<Item>> {
        let Some(game) = &self.game else { return vec![] };
        if game.closed {
            // A closed game's table only looks.
            let replay = matches!(target, Target::Line(_));
            return if replay { vec![item("Replay from Here", None, Act::ReplayFrom)] } else { vec![] };
        }
        match target {
            Target::Card(id) => self.card_items(game, id),
            Target::Pile(seat, Zone::Library) => {
                let mut items = vec![item("Draw", (seat == self.viewer).then_some("d"), Act::Draw)];
                if seat == self.viewer {
                    items.push(item("Shuffle", None, Act::Shuffle));
                }
                items.push(item("Look at Top…", None, Act::LookAtTop));
                items.push(item("Reveal Top Card", None, Act::RevealTop));
                items.push(None);
                items.push(item("Browse", None, Act::Browse));
                items
            }
            Target::Pile(seat, zone) => {
                let mut items = vec![item("Browse", None, Act::Browse)];
                if let Some(&top) = self.state.zone(seat, zone).last() {
                    items.push(None);
                    items.extend(self.card_items(game, top));
                }
                items
            }
            Target::Line(index) => {
                let mut items = vec![];
                if index >= game.setup_len() && game::live(&game.log)[index] {
                    items.push(item("Take Back to Here", None, Act::TakeBack));
                }
                if self.assistant_model().is_some() {
                    items.push(item("Ask Judge (1 request)", None, Act::AskJudge));
                }
                items.push(item("Replay from Here", None, Act::ReplayFrom));
                items
            }
        }
    }

    fn card_items(&self, game: &Game, id: Id) -> Vec<Option<Item>> {
        let Some(o) = self.state.objects.get(id) else { return vec![] };
        let Some(zone) = o.zone else { return vec![] };
        let card = self.state.card(game, id);
        let seen = self.sees(o, Mode::Live);
        let field = zone == Zone::Battlefield;
        let mut items = vec![];
        if field {
            items.push(if o.tapped { item("Untap", Some("t"), Act::Untap) } else { item("Tap", Some("t"), Act::Tap) });
            items.push(None);
        }
        for to in [Zone::Battlefield, Zone::Stack, Zone::Hand, Zone::Graveyard, Zone::Exile] {
            if to != zone {
                items.push(zone_item(to));
            }
        }
        items.push(zone_item(Zone::Library));
        items.push(item("To Bottom of Library", Some("shift-l"), Act::ToBottom));
        if matches!(zone, Zone::Battlefield | Zone::Stack) {
            let other = Game::opponent(o.controller);
            let name = game.players.get(other).map_or("?", |p| p.name.as_str());
            items.push(None);
            items.push(item(format!("Give Control to {name}"), None, Act::GiveControl(other)));
        }
        if field {
            items.push(item("Attach To…", None, Act::AttachTo));
            if o.attached.is_some() {
                items.push(item("Unattach", None, Act::Unattach));
            }
            items.push(None);
            items.push(item("+1/+1 Counter", Some("+"), Act::PlusOne));
            items.push(item("−1/−1 Counter", Some("alt-+"), Act::MinusOne));
            items.push(item("Other Counter…", None, Act::OtherCounter));
        }
        items.push(None);
        let sides = card.map_or(1, card::Card::sides);
        if sides > 1 && !o.face_down {
            items.push(item("Turn Over", Some("f"), Act::TurnOver));
        }
        if matches!(zone, Zone::Battlefield | Zone::Stack | Zone::Exile) {
            items.push(if o.face_down {
                item("Turn Face Up", (sides == 1).then_some("f"), Act::FaceUp)
            } else {
                item("Turn Face Down", (sides == 1).then_some("f"), Act::FaceDown)
            });
        }
        if self.marks_shown(o, Mode::Live) {
            items.push(item("Note…", Some("n"), Act::Note));
        }
        if !zone.public() && seen {
            items.push(item("Reveal", Some("r"), Act::Reveal));
        }
        if field && o.controller == self.viewer {
            if !o.attacking {
                items.push(item("Declare as Attacker", Some("a"), Act::Attack));
            }
            if self.state.objects.iter().any(|a| a.attacking && a.controller != self.viewer) {
                items.push(item("Block…", Some("k"), Act::Block));
            }
        }
        if field && seen && game.cards.contains_key(&o.card) {
            items.push(item("Create a Copy", None, Act::Copy));
        }
        if seen && editable(&o.card) {
            items.push(None);
            items.push(item("Edit Card", None, Act::Edit));
        }
        items
    }

    /// Carry out a menu item: the same entries its key records.
    pub(crate) fn menu_act(&mut self, target: Target, act: Act, cx: &mut Context<Self>) -> Result<()> {
        match target {
            Target::Card(id) => self.card_act(id, act, cx),
            Target::Pile(seat, zone) if zone != Zone::Library && act != Act::Browse => {
                let top = *self.state.zone(seat, zone).last().context("That pile is empty.")?;
                self.card_act(top, act, cx)
            }
            Target::Pile(seat, zone) => self.pile_act(seat, zone, act, cx),
            Target::Line(index) => match act {
                Act::TakeBack => self.take_back(index, cx),
                Act::AskJudge => self.ask_judge(index, cx),
                Act::ReplayFrom => {
                    self.show_replay(Some(index + 1));
                    Ok(())
                }
                _ => Ok(()),
            },
        }
    }

    fn card_act(&mut self, id: Id, act: Act, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.clone().context("Open a game first.")?;
        let o = self.state.object(id)?.clone();
        let ids = self.menu_ids(id);
        let move_to = |to: Zone, place: Place, controller: Option<usize>| Action::Move {
            ids: ids.clone(),
            to,
            place,
            face_down: false,
            controller,
        };
        match act {
            Act::Tap => self.act(Action::Tap { ids }, cx),
            Act::Untap => self.act(Action::Untap { ids }, cx),
            Act::To(to) => {
                let controller = match to {
                    Zone::Battlefield | Zone::Stack if matches!(o.zone, Some(Zone::Battlefield | Zone::Stack)) => None,
                    Zone::Battlefield | Zone::Stack => Some(o.owner),
                    _ => None,
                };
                self.act(move_to(to, Place::Top, controller), cx)?;
                self.selected.clear();
                Ok(())
            }
            Act::ToBottom => {
                self.act(move_to(Zone::Library, Place::Bottom, None), cx)?;
                self.selected.clear();
                Ok(())
            }
            Act::GiveControl(seat) => {
                let zone = o.zone.unwrap_or(Zone::Battlefield);
                self.act(move_to(zone, Place::Top, Some(seat)), cx)
            }
            Act::AttachTo => {
                self.attaching = Some(ids);
                self.notice = "Click the permanent to attach it to · Esc cancels".into();
                Ok(())
            }
            Act::Unattach => self.record(ids.into_iter().map(|id| Action::Attach { id, to: None }).collect(), cx),
            Act::PlusOne | Act::MinusOne => {
                let kind = if act == Act::PlusOne { "+1/+1" } else { "-1/-1" };
                self.record(ids.into_iter().map(|id| Action::Counter { id, kind: kind.into(), delta: 1 }).collect(), cx)
            }
            Act::OtherCounter => {
                self.ask(Prompt::Counter(ids), "+1/+1", "Kind, and a number if not 1: loyalty 3");
                Ok(())
            }
            Act::FaceDown | Act::FaceUp => {
                let down = act == Act::FaceDown;
                let actions =
                    ids.into_iter().map(|id| Action::Face { id, down, side: self.state.objects[id].side }).collect();
                self.record(actions, cx)
            }
            Act::TurnOver => {
                let mut actions = vec![];
                for id in ids {
                    let sides = self.state.card(&game, id).map_or(1, card::Card::sides);
                    let side = (self.state.objects[id].side + 1) % sides.max(1);
                    actions.push(Action::Face { id, down: false, side });
                }
                self.record(actions, cx)
            }
            Act::Note => {
                let note = self.note_to_edit(id)?;
                self.ask(Prompt::Note(id), &note, "A note on the card: +2/+2 until end of turn");
                Ok(())
            }
            Act::Reveal => self.act(Action::Reveal { ids }, cx),
            Act::Attack => {
                self.selected = ids;
                self.attack(true, cx)
            }
            Act::Block => {
                self.selected = vec![id];
                self.start_block()
            }
            Act::Copy => self.act(Action::Token { stem: Some(o.card.clone()), card: None, count: 1 }, cx),
            Act::Edit => {
                ensure!(editable(&o.card), "That card isn’t one of the set’s files.");
                let path = card::card_ids::card_path(&self.root, &o.card)
                    .ok_or_else(|| anyhow!("That card is no longer in this set."))?;
                cx.emit(GameEvent::Open(path));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn pile_act(&mut self, seat: usize, zone: Zone, act: Act, cx: &mut Context<Self>) -> Result<()> {
        match act {
            Act::Draw => self.draw_from(seat, cx),
            Act::Shuffle => self.act(Action::Shuffle, cx),
            Act::LookAtTop => {
                self.ask(Prompt::Look(seat), "3", "How many cards");
                Ok(())
            }
            Act::RevealTop => {
                let top = *self.state.zone(seat, zone).last().context("That library is empty.")?;
                self.act(Action::Reveal { ids: vec![top] }, cx)
            }
            Act::Browse => {
                self.browse = Some((seat, zone));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// `el` with `target`'s right-click menu.
    pub(crate) fn with_menu(&self, el: Stateful<Div>, target: Target, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        el.context_menu(move |mut menu, _, cx| {
            let Some(view) = this.upgrade() else { return menu };
            let items = view.read(cx).menu_items(target);
            for row in items {
                menu = match row {
                    None => menu.item(PopupMenuItem::separator()),
                    Some(Item { label, key, act }) => {
                        let view = view.downgrade();
                        menu.item(
                            PopupMenuItem::element(move |_, cx| {
                                div()
                                    .flex()
                                    .flex_1()
                                    .items_center()
                                    .justify_between()
                                    .gap_4()
                                    .child(label.clone())
                                    .when_some(key.clone(), |el, key| {
                                        el.child(
                                            div()
                                                .text_size(theme::TEXT_UI_SM_SIZE)
                                                .text_color(theme::colors(cx).text_muted)
                                                .child(key),
                                        )
                                    })
                            })
                            .on_click(move |_, _, cx| {
                                view.update(cx, |v, cx| v.run(cx, |v, cx| v.menu_act(target, act, cx))).ok();
                            }),
                        )
                    }
                };
            }
            menu
        })
        .into_any_element()
    }
}
