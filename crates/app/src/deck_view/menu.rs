//! The deck preview's right-click menu on a card: Add Copy, Remove This
//! Copy, Remove All Copies, Move to each other section (with several copies, Move One
//! … and Move All …), Edit Card. An added basic has no Edit Card.
//! Edit Card opens the card's file in its set.
use super::*;
use crate::deck_sections;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};

/// The card that was right-clicked: copy `nth` of `slot`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub part: Part,
    pub slot: Slot,
    pub nth: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardAction {
    AddCopy,
    RemoveCopy,
    RemoveAll,
    /// This copy, or all, to another section.
    MoveOne(Part),
    MoveAll(Part),
    Edit,
    /// Find Sets With This Card…, for a card with only a name.
    FindSets,
}

/// Where a double-click sends a copy: from the main deck to the
/// sideboard, from anywhere else to the main deck.
pub(crate) fn other(part: Part) -> Part {
    match part {
        Part::Main => Part::Sideboard,
        Part::Sideboard | Part::Interest => Part::Main,
    }
}

/// "Move to Sideboard", "Move One to Main Deck", "Move All to Cards of
/// Interest".
fn move_label(to: Part, all: Option<bool>) -> &'static str {
    match (to, all) {
        (Part::Main, None) => "Move to Main Deck",
        (Part::Main, Some(false)) => "Move One to Main Deck",
        (Part::Main, Some(true)) => "Move All to Main Deck",
        (Part::Sideboard, None) => "Move to Sideboard",
        (Part::Sideboard, Some(false)) => "Move One to Sideboard",
        (Part::Sideboard, Some(true)) => "Move All to Sideboard",
        (Part::Interest, None) => "Move to Cards of Interest",
        (Part::Interest, Some(false)) => "Move One to Cards of Interest",
        (Part::Interest, Some(true)) => "Move All to Cards of Interest",
    }
}

impl DeckView {
    /// The menu's items for `target`: label and action; `None` for a
    /// separator.
    pub(crate) fn menu_items(&self, target: &Target) -> Vec<Option<(&'static str, CardAction)>> {
        use CardAction::*;
        let Target { part, slot, .. } = target;
        let count = self.open.as_ref().map_or(0, |open| open.counts.stack(*part, slot));
        let mut items = vec![
            Some(("Add Copy", AddCopy)),
            Some(("Remove This Copy", RemoveCopy)),
            Some(("Remove All Copies", RemoveAll)),
        ];
        items.push(None);
        for to in Part::ALL.into_iter().filter(|to| to != part) {
            if count > 1 {
                items.push(Some((move_label(to, Some(false)), MoveOne(to))));
                items.push(Some((move_label(to, Some(true)), MoveAll(to))));
            } else {
                items.push(Some((move_label(to, None), MoveOne(to))));
            }
        }
        if let Slot::Card(key) = slot {
            items.push(None);
            items.push(Some(match card::decks::name_of(key) {
                Some(_) => ("Find Sets With This Card…", FindSets),
                None => ("Edit Card", Edit),
            }));
        }
        items
    }

    /// Carries out a menu item.
    pub(crate) fn act(&mut self, target: &Target, action: CardAction, cx: &mut Context<Self>) -> Result<()> {
        use CardAction::*;
        let Target { part, slot, nth } = target;
        match action {
            Edit => match slot {
                Slot::Card(key) => self.edit_card(key, cx),
                Slot::Basic(_) => Ok(()),
            },
            AddCopy | RemoveCopy => deck_sections::Sections::step(self, *part, slot, *nth, action == AddCopy, cx),
            FindSets => {
                if let Slot::Card(key) = slot
                    && let Some(name) = card::decks::name_of(key)
                {
                    cx.emit(DeckEvent::FindSets(vec![name.to_owned()]));
                }
                Ok(())
            }
            RemoveAll => self.edit(cx, |deck, _| {
                let count = deck.stack_count(*part, slot);
                deck.add_slot(*part, slot, -(count as i32));
                Ok(())
            }),
            MoveOne(to) | MoveAll(to) => self.edit(cx, |deck, cards| {
                let times = if matches!(action, MoveAll(_)) { deck.stack_count(*part, slot) } else { 1 };
                for _ in 0..times {
                    deck.drop_copy(Some(*part), (slot, *nth), to, None, cards)?;
                }
                Ok(())
            }),
        }
    }

    /// `el` with `target`'s right-click menu, its items worked out when it
    /// opens.
    pub(crate) fn with_menu(
        &self,
        el: impl ContextMenuExt + IntoElement + 'static,
        target: Target,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
