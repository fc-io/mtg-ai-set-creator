//! A card's right-click menu in the draft: what the preview's buttons
//! used to offer. An offered card: Pick to Main Deck, Pick to Sideboard,
//! Watch This Copy (Booster), Edit Card; a card in the deck area: Edit
//! Card, Move to Sideboard or Main Deck; an added basic: Edit Card (grayed
//! out: it is no card of the set), Add Copy, Remove This Copy, Remove All
//! Copies; a card in Replay: Follow This Copy (Booster), Edit Card.
//! Edit Card opens the card's current file and never changes the draft.
use super::*;
use crate::deck_sections::{
    ADD_TO_FOUR, OneCopy, Sections, copies_to_four, duplicate_item, no_edit, remove_item, select,
};
use card::draft::layout::Slot;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

/// What was right-clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Card(Id),
    /// An added basic land in the main deck (`true`) or the sideboard, by
    /// its index in `deck::BASICS`, and which of them.
    Basic(bool, usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardAction {
    PickMain,
    PickSide,
    Watch,
    StopWatching,
    ToSideboard,
    ToMain,
    Follow,
    Edit,
    AddBasic,
    AddToFour,
    RemoveBasic,
    RemoveBasics,
}

impl DraftView {
    /// The menu's items for `target` on the page shown: label and action;
    /// `None` for a separator.
    pub(crate) fn menu_items(&self, d: &Draft, target: Target) -> Vec<Option<(&'static str, CardAction)>> {
        let id = match target {
            Target::Basic(..) => {
                return vec![
                    Some(("Edit Card", CardAction::Edit)),
                    None,
                    Some(("Add Copy", CardAction::AddBasic)),
                    Some((ADD_TO_FOUR, CardAction::AddToFour)),
                    Some(("Remove This Copy", CardAction::RemoveBasic)),
                    Some(("Remove All Copies", CardAction::RemoveBasics)),
                ];
            }
            Target::Card(id) => id,
        };
        let mut items = Vec::new();
        if self.page == Page::Table && d.turn(0).is_some_and(|t| t.offered.contains(&id)) {
            items.push(Some(("Pick to Main Deck", CardAction::PickMain)));
            items.push(Some(("Pick to Sideboard", CardAction::PickSide)));
            if d.deal.format == Format::Booster {
                items.push(None);
                items.push(Some(if d.watched.contains(&id) {
                    ("Stop Watching", CardAction::StopWatching)
                } else {
                    ("Watch This Copy", CardAction::Watch)
                }));
            }
            items.push(None);
        } else if self.page == Page::Table && d.pool(0).contains(&id) {
            items.push(Some(("Edit Card", CardAction::Edit)));
            items.push(None);
            items.push(Some(if d.working.main.contains(&id) {
                ("Move to Sideboard", CardAction::ToSideboard)
            } else {
                ("Move to Main Deck", CardAction::ToMain)
            }));
            return items;
        } else if self.page == Page::Replay && d.deal.format == Format::Booster {
            items.push(Some(("Follow This Copy", CardAction::Follow)));
            items.push(None);
        }
        items.push(Some(("Edit Card", CardAction::Edit)));
        items
    }

    /// Carry out a menu item.
    pub(crate) fn act(&mut self, target: Target, action: CardAction, cx: &mut Context<Self>) -> Result<()> {
        use CardAction::*;
        let d = self.current.as_ref().ok_or_else(|| anyhow::anyhow!("Open a draft first."))?;
        match (target, action) {
            (Target::Card(id), PickMain | PickSide) => self.choose(id, action == PickMain, cx),
            (Target::Card(id), Watch | StopWatching) => self.change(cx, |d| {
                d.watched.retain(|&i| i != id);
                if action == Watch {
                    d.watched.push(id);
                }
                Ok(())
            }),
            (Target::Card(id), ToSideboard | ToMain) => self.move_card(id, action == ToMain, cx),
            (Target::Card(id), Follow) => {
                self.follow(id);
                Ok(())
            }
            (Target::Card(id), Edit) => {
                let stem = d.deal.copies.get(id).ok_or_else(|| anyhow::anyhow!("No such card in this draft."))?;
                let path = card::card_ids::card_path(&self.root, stem)
                    .ok_or_else(|| anyhow::anyhow!("Card no longer in this set."))?;
                cx.emit(DraftEvent::Open(path));
                Ok(())
            }
            // Gone since the menu opened: one goes where the area puts it.
            (Target::Basic(main, i, nth), AddBasic) if d.working.basics_in(main)[i] == 0 => {
                Sections::step(self, main, &Slot::Basic(i), nth, true, cx)
            }
            // As its key: the new one is selected.
            (Target::Basic(main, i, nth), AddBasic) => Sections::duplicate(self, &[(main, Slot::Basic(i), nth)], cx),
            (Target::Basic(main, i, _), AddToFour) => {
                let n = copies_to_four(d.working.basics_in(main)[i]);
                if n == 0 {
                    return Ok(());
                }
                self.edit_deck(cx, |b| b.add_basics(main, i, n as i32))
            }
            (Target::Basic(main, i, nth), RemoveBasic) => Sections::step(self, main, &Slot::Basic(i), nth, false, cx),
            (Target::Basic(main, i, _), RemoveBasics) => {
                self.edit_deck(cx, |b| b.add_basics(main, i, -(b.basics_in(main)[i] as i32)))
            }
            _ => Ok(()),
        }
    }

    /// The deck area's menu on `copy`: `target`'s, with Select All Copies
    /// for an added basic and Copy; on one of several cards selected, theirs.
    /// The pool's cards can't be cut or removed: they go to the sideboard.
    pub(crate) fn with_area_menu(
        &self,
        el: impl ContextMenuExt + IntoElement + 'static,
        target: Target,
        copy: OneCopy<bool, Slot>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let keys = self.keys.clone();
        el.context_menu(move |menu, _, cx| {
            let menu = menu.action_context(keys.clone());
            let Some(view) = this.upgrade() else { return menu };
            view.update(cx, |v, cx| select::for_menu(v, copy, cx));
            let group = select::group(view.read(cx));
            let item = |label: String, act: fn(&mut DraftView, &mut Context<DraftView>) -> Result<()>| {
                PopupMenuItem::new(label).on_click(select::act(&this, act))
            };
            let copy_item = item("Copy".into(), |v, cx| {
                v.copy_group(cx);
                Ok(())
            })
            .action(Box::new(gpui_kit::component::input::Copy));
            if group.len() < 2 {
                let mut menu = DraftView::target_menu(menu, &this, target, cx).item(PopupMenuItem::separator());
                if let Slot::Basic(_) = copy.1 {
                    let all = select::act(&this, move |v, cx| {
                        select::select_copies(v, copy.0, &copy.1, cx);
                        Ok(())
                    });
                    menu = menu.item(PopupMenuItem::new("Select All Copies").on_click(all));
                }
                return menu.item(copy_item);
            }
            let cards = format!("{} Cards", group.len());
            // The card right-clicked's.
            let mut menu = menu.item(target_item(&this, target, ("Edit Card", CardAction::Edit), cx));
            if matches!(target, Target::Basic(..)) {
                menu = menu.item(target_item(&this, target, (ADD_TO_FOUR, CardAction::AddToFour), cx));
            }
            menu = menu.item(PopupMenuItem::separator());
            if group.iter().any(|copy| !copy.0) {
                menu = menu.item(item(format!("Move {cards} to Main Deck"), |v, cx| {
                    v.move_group(&select::group(v), true, None, cx)
                }));
            }
            if group.iter().any(|copy| copy.0) {
                menu = menu.item(item(format!("Move {cards} to Sideboard"), |v, cx| {
                    v.move_group(&select::group(v), false, None, cx)
                }));
            }
            menu = menu.item(PopupMenuItem::separator()).item(copy_item);
            if group.iter().all(|copy| matches!(copy.1, Slot::Basic(_))) {
                let duplicate = select::act(&this, |v: &mut DraftView, cx| {
                    let group = select::group(v);
                    Sections::duplicate(v, &group, cx)
                });
                menu = menu.item(duplicate_item(format!("Duplicate {cards}")).on_click(duplicate));
                menu = menu.item(
                    remove_item(format!("Remove {cards}")).on_click(select::act(&this, |v, cx| v.remove_group(cx))),
                );
            }
            menu
        })
        .into_any_element()
    }

    /// `el` with `target`'s right-click menu, its items worked out when
    /// it opens.
    pub(crate) fn with_menu(
        &self,
        el: impl ContextMenuExt + IntoElement + 'static,
        target: Target,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        el.context_menu(move |menu, _, cx| DraftView::target_menu(menu, &this, target, cx)).into_any_element()
    }

    /// `target`'s items in `menu`.
    fn target_menu(
        mut menu: PopupMenu,
        this: &WeakEntity<Self>,
        target: Target,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(view) = this.upgrade() else { return menu };
        let items = {
            let v = view.read(cx);
            v.current.as_ref().map(|d| v.menu_items(d, target)).unwrap_or_default()
        };
        for item in items {
            menu = menu.item(item.map_or_else(PopupMenuItem::separator, |item| target_item(this, target, item, cx)));
        }
        menu
    }
}

/// An item of `target`'s menu, its label and what it does.
fn target_item(
    this: &WeakEntity<DraftView>,
    target: Target,
    (label, action): (&'static str, CardAction),
    cx: &App,
) -> PopupMenuItem {
    if action == CardAction::Edit && matches!(target, Target::Basic(..)) {
        return no_edit();
    }
    let view = this.clone();
    let item = match action {
        CardAction::AddBasic => duplicate_item(label),
        CardAction::RemoveBasic => remove_item(label),
        CardAction::AddToFour => {
            let Target::Basic(main, i, _) = target else { unreachable!() };
            let n = this.upgrade().map_or(0, |v| v.read(cx).held(main, &Slot::Basic(i)));
            PopupMenuItem::new(label).disabled(copies_to_four(n) == 0)
        }
        _ => PopupMenuItem::new(label),
    };
    item.on_click(move |_, _, cx| {
        view.update(cx, |v, cx| {
            v.notice.clear();
            if let Err(e) = v.act(target, action, cx) {
                v.error = Some(format!("{e:#}"));
            }
            cx.notify();
        })
        .ok();
    })
}
