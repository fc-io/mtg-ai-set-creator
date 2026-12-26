//! The builder's right-click menus, as the draft and the game table have
//! them. A pool card: Add to Main Deck, Add to Sideboard, Edit Card. A
//! stack in the deck area: Add One, Remove One, Remove All, Move to
//! Sideboard (or Main Deck; with several copies, Move One … and Move
//! All …), Edit Card. An added basic's stack: Add One, Remove One,
//! Remove All. Edit Card opens the card's file in its set.
use super::*;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};

/// What was right-clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Pool(String),
    Stack(Part, Slot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardAction {
    AddMain,
    AddSide,
    AddOne,
    RemoveOne,
    RemoveAll,
    MoveOne,
    MoveAll,
    Edit,
}

fn other(part: Part) -> Part {
    match part {
        Part::Main => Part::Sideboard,
        Part::Sideboard | Part::Interest => Part::Main,
    }
}

impl DeckView {
    /// The menu's items for `target`: label and action; `None` for a
    /// separator.
    pub(crate) fn menu_items(&self, target: &Target) -> Vec<Option<(&'static str, CardAction)>> {
        use CardAction::*;
        match target {
            Target::Pool(_) => vec![
                Some(("Add to Main Deck", AddMain)),
                Some(("Add to Sideboard", AddSide)),
                None,
                Some(("Edit Card", Edit)),
            ],
            Target::Stack(part, slot) => {
                let count = self.open.as_ref().map_or(0, |open| open.counts.stack(*part, slot));
                let mut items =
                    vec![Some(("Add One", AddOne)), Some(("Remove One", RemoveOne)), Some(("Remove All", RemoveAll))];
                if let Slot::Card(_) = slot {
                    items.push(None);
                    let moves: &[(&'static str, CardAction)] = match (part, count > 1) {
                        (Part::Main, false) => &[("Move to Sideboard", MoveOne)],
                        (Part::Main, true) => &[("Move One to Sideboard", MoveOne), ("Move All to Sideboard", MoveAll)],
                        (Part::Sideboard | Part::Interest, false) => &[("Move to Main Deck", MoveOne)],
                        (Part::Sideboard | Part::Interest, true) => {
                            &[("Move One to Main Deck", MoveOne), ("Move All to Main Deck", MoveAll)]
                        }
                    };
                    items.extend(moves.iter().copied().map(Some));
                    items.push(None);
                    items.push(Some(("Edit Card", Edit)));
                }
                items
            }
        }
    }

    /// Carries out a menu item.
    pub(crate) fn act(&mut self, target: &Target, action: CardAction, cx: &mut Context<Self>) -> Result<()> {
        use CardAction::*;
        match (target, action) {
            (Target::Pool(key), AddMain | AddSide) => {
                self.add_card(key, if action == AddMain { Part::Main } else { Part::Sideboard }, cx)
            }
            (Target::Pool(key), Edit) => self.edit_card(key, cx),
            (Target::Stack(_, Slot::Card(key)), Edit) => self.edit_card(key, cx),
            (Target::Stack(part, slot), AddOne | RemoveOne) => {
                let delta = if action == AddOne { 1 } else { -1 };
                self.edit(cx, |deck, _| {
                    deck.add_slot(*part, slot, delta);
                    Ok(())
                })
            }
            (Target::Stack(part, slot), RemoveAll) => self.edit(cx, |deck, _| {
                let count = deck.stack_count(*part, slot);
                deck.add_slot(*part, slot, -(count as i32));
                Ok(())
            }),
            (Target::Stack(part, slot), MoveOne | MoveAll) => self.edit(cx, |deck, cards| {
                let times = if action == MoveAll { deck.stack_count(*part, slot) } else { 1 };
                for _ in 0..times {
                    deck.drop_copy(Some(*part), slot, other(*part), None, cards)?;
                }
                Ok(())
            }),
            _ => Ok(()),
        }
    }

    /// `el` with `target`'s right-click menu, its items worked out when it
    /// opens.
    pub(crate) fn with_menu(&self, el: Stateful<Div>, target: Target, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        el.context_menu(move |mut menu, _, cx| {
            let Some(view) = this.upgrade() else { return menu };
            let items = view.read(cx).menu_items(&target);
            for item in items {
                menu = match item {
                    None => menu.item(PopupMenuItem::separator()),
                    Some((label, action)) => {
                        let (view, target) = (view.downgrade(), target.clone());
                        menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                            view.update(cx, |v, cx| {
                                v.error = None;
                                if let Err(err) = v.act(&target, action, cx) {
                                    v.error = Some(format!("{err:#}"));
                                }
                                cx.notify();
                            })
                            .ok();
                        }))
                    }
                };
            }
            menu
        })
        .into_any_element()
    }
}
