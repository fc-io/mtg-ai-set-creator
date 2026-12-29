//! Undo and redo in a deck builder ([`Steps`]): each step keeps the cards
//! as they were (`decks::DeckCards`, `draft::layout::Arranged`), never the
//! file around them, so a deck renamed or flagged meanwhile stays so. The
//! steps only fit the cards they led to: changed by anyone else (another
//! window, the agent, a sync, its TOML), they are forgotten, so that no
//! undo brings back what was there before someone else's change.

/// The most steps kept: the oldest go.
const MOST: usize = 200;

/// How a step moved the section `part` (which of the deck's) on in its rows
/// and columns: a card dropped left of or above all others puts so many
/// before them. The view follows, there and back, so nothing else moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    pub part: usize,
    pub columns: i32,
    pub rows: i32,
}

impl Shift {
    fn back(self) -> Self {
        Self { columns: -self.columns, rows: -self.rows, ..self }
    }
}

/// The steps of one deck, `S` being its cards at one moment.
#[derive(Clone, Debug)]
pub struct Steps<S> {
    /// The cards before each step, the last one's last.
    undo: Vec<(S, Option<Shift>)>,
    /// The cards after each step taken back, the last one's last.
    redo: Vec<(S, Option<Shift>)>,
    /// The cards the last step, or its undo, led to.
    now: Option<S>,
    /// What the step being made moves.
    making: Option<Shift>,
    /// What the last undo or redo moved.
    moved: Option<Shift>,
}

impl<S> Default for Steps<S> {
    fn default() -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), now: None, making: None, moved: None }
    }
}

impl<S: PartialEq + Clone> Steps<S> {
    /// A step from the cards `before` to `after`; none when they are alike.
    pub fn did(&mut self, before: S, after: S) {
        let making = self.making.take();
        if before == after {
            return;
        }
        self.follow(&before);
        self.redo.clear();
        self.undo.push((before, making));
        if self.undo.len() > MOST {
            self.undo.remove(0);
        }
        self.now = Some(after);
    }

    /// The next step, a drop, moves this; `None` once it is made.
    pub fn making(&mut self, shift: Option<Shift>) {
        self.making = shift;
    }

    /// What the last undo or redo moved, if it was of a drop in a section's
    /// columns.
    pub fn moved(&self) -> Option<Shift> {
        self.moved
    }

    /// The cards are `now`: steps that led to others are forgotten.
    pub fn follow(&mut self, now: &S) {
        if self.now.as_ref().is_some_and(|known| known != now) {
            *self = Self::default();
        }
    }

    /// Takes the last step back: the cards before it, `now` being those
    /// shown.
    pub fn undo(&mut self, now: &S) -> Option<S> {
        self.follow(now);
        let (back, shift) = self.undo.pop()?;
        self.redo.push((now.clone(), shift));
        self.moved = shift.map(Shift::back);
        self.now = Some(back.clone());
        Some(back)
    }

    /// Does the last step taken back again: the cards after it.
    pub fn redo(&mut self, now: &S) -> Option<S> {
        self.follow(now);
        let (again, shift) = self.redo.pop()?;
        self.undo.push((now.clone(), shift));
        self.moved = shift;
        self.now = Some(again.clone());
        Some(again)
    }

    /// The cards became `now` by what no step may take back (a card
    /// drafted): `change` makes it in the cards of every step.
    pub fn rebase(&mut self, now: S, change: impl Fn(&mut S)) {
        self.undo.iter_mut().chain(&mut self.redo).for_each(|(cards, _)| change(cards));
        self.now = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST, Shift, Steps};

    #[test]
    fn steps_go_back_and_forth() {
        let mut steps = Steps::default();
        steps.did(1, 2);
        steps.did(2, 2);
        steps.did(2, 3);
        assert_eq!(steps.undo(&3), Some(2));
        assert_eq!(steps.undo(&2), Some(1));
        assert_eq!(steps.undo(&1), None);
        assert_eq!((steps.redo(&1), steps.redo(&2), steps.redo(&3)), (Some(2), Some(3), None));
        // A new step after an undo: what was undone is gone.
        assert_eq!(steps.undo(&3), Some(2));
        steps.did(2, 9);
        assert_eq!(steps.redo(&9), None);
        assert_eq!(steps.undo(&9), Some(2));
    }

    #[test]
    fn a_drops_shift_goes_there_and_back() {
        let mut steps = Steps::default();
        let shift = Shift { part: 1, columns: 3, rows: 1 };
        steps.making(Some(shift));
        steps.did(1, 2);
        steps.did(2, 3);
        assert_eq!((steps.undo(&3), steps.moved()), (Some(2), None), "no drop");
        assert_eq!((steps.undo(&2), steps.moved()), (Some(1), Some(Shift { part: 1, columns: -3, rows: -1 })));
        assert_eq!((steps.redo(&1), steps.moved()), (Some(2), Some(shift)));
        // One that changed nothing leaves its shift to no other.
        steps.making(Some(shift));
        steps.did(2, 2);
        steps.did(2, 5);
        assert_eq!((steps.undo(&5), steps.moved()), (Some(2), None));
    }

    #[test]
    fn someone_elses_change_ends_them() {
        let mut steps = Steps::default();
        steps.did(1, 2);
        steps.follow(&2);
        assert_eq!(steps.clone().undo(&2), Some(1));
        assert_eq!(steps.clone().undo(&7), None, "never over a change it doesn't know");
        let _ = steps.undo(&2);
        assert_eq!(steps.clone().redo(&7), None);
        steps.follow(&7);
        assert_eq!(steps.redo(&1), None);
        // Steps from there on work.
        steps.did(7, 8);
        assert_eq!((steps.undo(&8), steps.undo(&7)), (Some(7), None));
    }

    #[test]
    fn the_oldest_go_and_a_rebase_changes_all_alike() {
        let mut steps = Steps::default();
        (0..MOST + 5).for_each(|n| steps.did(n, n + 1));
        let mut now = MOST + 1005;
        steps.rebase(now, |n| *n += 1000);
        let mut back = 0;
        while let Some(before) = steps.undo(&now) {
            (now, back) = (before, back + 1);
        }
        assert_eq!((back, now), (MOST, 1005));
    }
}
