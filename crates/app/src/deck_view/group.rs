//! What is done to several of a deck's cards at once, those selected
//! (`crate::deck_sections::select`): moved, added, removed, copied and
//! pasted ([`clipboard`]), each one step to undo. Moved cards stay
//! selected, added, duplicated and pasted ones are.
use super::*;
use card::decks::{CopyAt, Drawn, To};
use clipboard::{Pasted, read};
use deck_sections::OneCopy;

type Copies = Vec<OneCopy<Part, Slot>>;

fn copies_at(group: &[OneCopy<Part, Slot>]) -> Vec<CopyAt> {
    group.iter().cloned().map(|(part, slot, nth)| CopyAt { part, slot, nth }).collect()
}

impl DeckView {
    /// Edits the deck; the copies `change` returns are selected after.
    fn edit_group(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut DeckFile, &BTreeMap<String, card::Card>) -> Result<Vec<CopyAt>>,
    ) -> Result<()> {
        let mut now = Vec::new();
        self.edit(cx, |deck, cards| {
            now = change(deck, cards)?;
            Ok(())
        })?;
        self.selecting.set(now.into_iter().map(|copy| (copy.part, copy.slot, copy.nth)).collect());
        // Cards of a set the deck didn't name before.
        if self.pool_loaded && self.wanted_codes() != self.pool.codes() {
            self.load_pool(cx);
        }
        Ok(())
    }

    /// Moves `group` to `to`, together.
    pub(crate) fn move_group(
        &mut self,
        group: &[OneCopy<Part, Slot>],
        to: Part,
        at: To,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let copies = copies_at(group);
        self.edit_group(cx, |deck, cards| deck.move_copies(&copies, to, at, cards))
    }

    /// Adds a copy of each of `slots` to `to`, together.
    pub(crate) fn add_group(&mut self, slots: &[Slot], to: Part, at: To, cx: &mut Context<Self>) -> Result<()> {
        self.edit_group(cx, |deck, cards| deck.add_copies(slots, to, at, cards))
    }

    /// Adds `cards`, one copy each, each to its section.
    pub(crate) fn add_cards(&mut self, cards: &[(Part, Slot)], cx: &mut Context<Self>) -> Result<()> {
        let drawn = Part::ALL.map(|part| self.drawn(part));
        self.edit_group(cx, |deck, pool| add_each(deck, cards, drawn, pool))
    }

    /// One copy more of each of `group`, in its section.
    pub(crate) fn duplicate_group(&mut self, group: &[OneCopy<Part, Slot>], cx: &mut Context<Self>) -> Result<()> {
        let copies = copies_at(group);
        self.edit_group(cx, |deck, cards| deck.duplicate_copies(&copies, cards))
    }

    /// The selected copies, in reading order.
    pub(crate) fn group(&self) -> Copies {
        select::group(self)
    }

    /// Delete: the selected copies go.
    pub(crate) fn remove_group(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let copies = copies_at(&self.group());
        self.edit(cx, |deck, cards| deck.remove_copies(&copies, cards))
    }

    /// `⌘C`, or (`cut`) `⌘X`: the selected cards on the clipboard, to paste
    /// into another deck, or as a deck list anywhere else.
    pub(crate) fn copy_group(&mut self, cut: bool, cx: &mut Context<Self>) {
        let cards: Vec<(Part, Slot)> = self.group().into_iter().map(|(part, slot, _)| (part, slot)).collect();
        if cards.is_empty() {
            return;
        }
        let metas = self.looks.iter().map(|(code, look)| (code.clone(), look.meta.clone())).collect();
        cx.write_to_clipboard(clipboard::item(&cards, &self.pool.cards, &metas));
        if cut && let Err(err) = self.remove_group(cx) {
            self.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }

    /// `⌘V`: the cards copied in a deck or an overview, or a deck list from
    /// another program.
    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        let result = read(cx.read_from_clipboard(), &self.catalog, &self.picked_lands())
            .and_then(|pasted| self.paste_cards(pasted, cx));
        if let Err(err) = result {
            self.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }

    fn paste_cards(&mut self, Pasted { mut cards, notes }: Pasted, cx: &mut Context<Self>) -> Result<()> {
        // Cards from one section go to the section in focus, those of
        // several each to its own.
        let one_part = cards.windows(2).all(|two| two[0].0 == two[1].0);
        if let Some(focus) = self.selecting.focus.filter(|_| one_part) {
            cards.iter_mut().for_each(|(part, _)| *part = focus);
        }
        self.add_cards(&cards, cx)?;
        if !notes.is_empty() {
            self.say(notes.join(" "));
        }
        Ok(())
    }
}

/// Adds a copy of each of `cards` to its section of `deck`, each drawn as
/// `drawn` says; where they are then.
pub(crate) fn add_each(
    deck: &mut DeckFile,
    cards: &[(Part, Slot)],
    drawn: [Option<Drawn>; 3],
    pool: &BTreeMap<String, card::Card>,
) -> Result<Vec<CopyAt>> {
    let mut now = Vec::new();
    for part in Part::ALL {
        let slots: Vec<Slot> = cards.iter().filter(|(to, _)| *to == part).map(|(_, slot)| slot.clone()).collect();
        if !slots.is_empty() {
            now.extend(deck.add_copies(&slots, part, To::Own(drawn[part as usize]), pool)?);
        }
    }
    Ok(now)
}
