//! The deck preview's right-click menu on a card: Edit Card, Add Copy, Add up to 4 copies,
//! Remove This Copy, Remove All Copies, Move to each other section (with
//! several copies, Move One … and Move All …), Select All Copies, Copy, Cut
//! and Copy to Deck ▸.
//! Edit Card opens the card's file in its set; on a land added with the
//! icons it is grayed out. On one of several cards selected the menu is
//! theirs ([`DeckView::group_items`]), but for Edit Card.
use super::*;
use crate::constructed_view::deck_menu;
use crate::deck_sections;
use card::decks::{CopyAt, To};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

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
    AddToFour,
    RemoveCopy,
    RemoveAll,
    /// This copy, or all, to another section.
    MoveOne(Part),
    MoveAll(Part),
    Edit,
    /// Find Sets With This Card…, for a card with only a name.
    FindSets,
    SelectCopies,
    /// The selected cards, on the clipboard.
    Copy,
    Cut,
}

/// What the menu does to the cards selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupAction {
    Move(Part),
    Duplicate,
    Copy,
    Cut,
    Remove,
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

/// Edit Card, or for a card with only a name where to find it.
fn edit_item(slot: &Slot, sets: &card::play::Sets) -> (&'static str, CardAction) {
    match slot {
        Slot::Card(key) if card::decks::name_of(key).is_some() => ("Find Sets With This Card…", CardAction::FindSets),
        Slot::Card(key) if sets.original_card(key) => ("View Card", CardAction::Edit),
        _ => ("Edit Card", CardAction::Edit),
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
            Some(edit_item(slot, &self.sets)),
            None,
            Some(("Add Copy", AddCopy)),
            Some((deck_sections::ADD_TO_FOUR, AddToFour)),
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
        items.push(None);
        items.push(Some(("Select All Copies", SelectCopies)));
        items.push(Some(("Copy", Copy)));
        items.push(Some(("Cut", Cut)));
        items
    }

    /// The menu's items for the cards selected, when there are several:
    /// Move … to each section some aren't in, then (after Copy to Deck ▸)
    /// Duplicate, Copy, Cut and Remove.
    pub(crate) fn group_items(&self) -> [Vec<(String, GroupAction)>; 2] {
        let group = self.group();
        let cards = format!("{} Cards", group.len());
        let away = Part::ALL.into_iter().filter(|to| group.iter().any(|copy| copy.0 != *to));
        let moves = away.map(|to| (format!("Move {cards} to {}", to.title()), GroupAction::Move(to)));
        let rest = [("Copy", GroupAction::Copy), ("Cut", GroupAction::Cut)].map(|(label, act)| (label.to_owned(), act));
        let duplicate = (format!("Duplicate {cards}"), GroupAction::Duplicate);
        let remove = (format!("Remove {cards}"), GroupAction::Remove);
        [moves.collect(), [duplicate].into_iter().chain(rest).chain([remove]).collect()]
    }

    /// Carries out an item for the cards selected.
    pub(crate) fn act_on_group(&mut self, action: GroupAction, cx: &mut Context<Self>) -> Result<()> {
        match action {
            GroupAction::Move(to) => self.move_group(&self.group(), to, To::Own(self.drawn(to)), cx),
            GroupAction::Duplicate => self.duplicate_group(&self.group(), cx),
            GroupAction::Copy | GroupAction::Cut => {
                self.copy_group(action == GroupAction::Cut, cx);
                Ok(())
            }
            GroupAction::Remove => self.remove_group(cx),
        }
    }

    /// Copy to Deck ▸: the collection's other decks, each taking a copy of
    /// the cards selected.
    fn copy_to_menu(
        this: &WeakEntity<Self>,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(view) = this.upgrade() else { return menu };
        let (key, library) = (view.read(cx).key().unwrap_or_default().to_owned(), view.read(cx).library.clone());
        let folder = card::play::split_key(&key).map_or("", |(folder, _)| folder).to_owned();
        let this = this.clone();
        menu.submenu("Copy to Deck", window, cx, move |menu, window, cx| {
            let decks = deck_menu::decks_of(&library, &folder).into_iter().filter(|(deck, _)| *deck != key).collect();
            let this = this.clone();
            let choose = move |deck: &str, (): (), cx: &mut App| {
                this.update(cx, |v, cx| {
                    let cards = v.group().into_iter().map(|(part, slot, _)| (part, slot)).collect();
                    cx.emit(DeckEvent::CopyTo(deck.to_owned(), cards));
                })
                .ok();
            };
            deck_menu::of_decks(menu, decks, std::rc::Rc::new(choose), window, cx)
        })
    }

    fn missing_to_four(&self, target: &Target) -> usize {
        deck_sections::copies_to_four(deck_sections::Sections::held(self, target.part, &target.slot))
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
            // Gone since the menu opened: one goes where the section puts it.
            AddCopy if deck_sections::Sections::held(self, *part, slot) == 0 => {
                deck_sections::Sections::step(self, *part, slot, *nth, true, cx)
            }
            // As its key: the new copy is selected.
            AddCopy => self.duplicate_group(&[(*part, slot.clone(), *nth)], cx),
            AddToFour => {
                let n = self.missing_to_four(target);
                if n == 0 {
                    return Ok(());
                }
                self.add_group(&vec![slot.clone(); n], *part, To::Own(self.drawn(*part)), cx)
            }
            RemoveCopy => deck_sections::Sections::step(self, *part, slot, *nth, false, cx),
            FindSets => {
                if let Slot::Card(key) = slot
                    && let Some(name) = card::decks::name_of(key)
                {
                    cx.emit(DeckEvent::FindSets(vec![name.to_owned()]));
                }
                Ok(())
            }
            SelectCopies => {
                deck_sections::select::select_copies(self, *part, slot, cx);
                Ok(())
            }
            Copy | Cut => {
                self.copy_group(action == Cut, cx);
                Ok(())
            }
            RemoveAll => self.edit(cx, |deck, _| {
                let count = deck.stack_count(*part, slot);
                deck.add_slot(*part, slot, -(count as i32));
                Ok(())
            }),
            MoveOne(to) => {
                let (copy, at) = (CopyAt { part: *part, slot: slot.clone(), nth: *nth }, To::Own(self.drawn(to)));
                self.edit(cx, |deck, cards| deck.move_copies(&[copy], to, at, cards).map(drop))
            }
            // By the lists: a section too long to draw whole has more.
            MoveAll(to) => self.edit_added(cx, |deck, _| {
                let count = deck.stack_count(*part, slot) as i32;
                deck.add_slot(*part, slot, -count);
                deck.add_slot(to, slot, count);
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
        let keys = self.keys.clone();
        el.context_menu(move |menu, window, cx| {
            let mut menu = menu.action_context(keys.clone());
            let Some(view) = this.upgrade() else { return menu };
            let Target { part, slot, nth } = target.clone();
            view.update(cx, |v, cx| select::for_menu(v, (part, slot, nth), cx));
            let full = view.read(cx).missing_to_four(&target) == 0;
            let of_target = |(label, action): (&'static str, CardAction)| {
                if action == CardAction::Edit && matches!(target.slot, Slot::Basic(_)) {
                    return deck_sections::no_edit();
                }
                let target = target.clone();
                let item = match action {
                    CardAction::AddCopy => deck_sections::duplicate_item(label),
                    CardAction::AddToFour => PopupMenuItem::new(label).disabled(full),
                    CardAction::Copy => PopupMenuItem::new(label).action(Box::new(Copy)),
                    CardAction::Cut => PopupMenuItem::new(label).action(Box::new(Cut)),
                    CardAction::RemoveCopy => deck_sections::remove_item(label),
                    _ => PopupMenuItem::new(label),
                };
                item.on_click(select::act(&this, move |v, cx| v.act(&target, action, cx)))
            };
            let (group, moves, rest) = {
                let v = view.read(cx);
                let [moves, rest] = v.group_items();
                (v.selecting.len() > 1, moves, rest)
            };
            if group {
                let item = |(label, action): (String, GroupAction)| {
                    let item = match action {
                        GroupAction::Duplicate => deck_sections::duplicate_item(label),
                        GroupAction::Copy => PopupMenuItem::new(label).action(Box::new(Copy)),
                        GroupAction::Cut => PopupMenuItem::new(label).action(Box::new(Cut)),
                        GroupAction::Remove => deck_sections::remove_item(label),
                        _ => PopupMenuItem::new(label),
                    };
                    item.on_click(select::act(&this, move |v, cx| v.act_on_group(action, cx)))
                };
                // The card right-clicked's.
                menu = menu
                    .item(of_target(edit_item(&target.slot, &view.read(cx).sets)))
                    .item(of_target((deck_sections::ADD_TO_FOUR, CardAction::AddToFour)))
                    .item(PopupMenuItem::separator());
                menu = moves.into_iter().map(item).fold(menu, PopupMenu::item).item(PopupMenuItem::separator());
                menu = DeckView::copy_to_menu(&this, menu, window, cx);
                return rest.into_iter().map(item).fold(menu, PopupMenu::item);
            }
            let items = view.read(cx).menu_items(&target);
            for item in items {
                menu = menu.item(item.map_or_else(PopupMenuItem::separator, of_target));
            }
            DeckView::copy_to_menu(&this, menu, window, cx)
        })
        .into_any_element()
    }
}
