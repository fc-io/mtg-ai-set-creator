//! Undo and redo in a deck's preview: every change of its cards made here
//! is a step (`card::steps`), a change of several cards one. The steps are
//! the deck's, not its view's ([`DeckSteps`], kept by the workspace), so
//! they are there when its tab is opened again, and so is a card added to
//! the deck while it had none. A change made by anyone else ends them: the
//! agent's, a sync's, another window's, or one typed in its TOML, whose
//! editor has its own undo.
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A deck's steps, shared by the workspace and the deck's preview.
pub(crate) type DeckSteps = Rc<RefCell<card::steps::Steps<DeckCards>>>;

impl DeckView {
    /// The deck's steps from before this view of it.
    pub(crate) fn share_steps(&mut self, steps: DeckSteps) {
        self.steps = steps;
    }

    /// Undo, or (`redo`) Redo: the cards as they were before the last step,
    /// or after the last one taken back.
    pub(crate) fn step_back(&mut self, redo: bool, cx: &mut Context<Self>) {
        // Someone else's change not taken in yet ends the steps first.
        let root = self.library.root().to_path_buf();
        if self.open.as_ref().is_some_and(|open| !open.dirty && modified(&deck_path(&root, &open.stem)) != open.stamp) {
            self.reread(cx);
        }
        let Some(open) = self.open.as_mut() else { return };
        let now = open.deck.cards();
        let cards = match redo {
            false => self.steps.borrow_mut().undo(&now),
            true => self.steps.borrow_mut().redo(&now),
        };
        let Some(cards) = cards else { return };
        let moved = self.steps.borrow().moved();
        let was = open.deck.clone();
        open.deck.set_cards(cards);
        if was.main != open.deck.main || was.basics != open.deck.basics {
            self.hand.clear();
        }
        open.counts = Counts::of(&open.deck);
        open.dirty = true;
        self.selecting.clear();
        if let Some(shift) = moved {
            self.eyes.landed(Part::ALL[shift.part], shift.columns, shift.rows);
        }
        self.error = self.save_error.is_some().then(|| self.error.take()).flatten();
        self.schedule_save(cx);
        cx.notify();
    }

    /// The deck as typed in its TOML: no step, and the end of those before
    /// it if the cards are others.
    pub(crate) fn typed(&mut self, file: DeckFile, cx: &mut Context<Self>) -> Result<()> {
        let steps = std::mem::take(&mut self.steps);
        let result = self.edit(cx, |deck, _| {
            *deck = file;
            Ok(())
        });
        self.steps = steps;
        if let Some(open) = &self.open {
            self.steps.borrow_mut().follow(&open.deck.cards());
        }
        result
    }
}
