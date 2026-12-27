//! Undo and redo in a deck builder ([`Steps`]): each step keeps the cards
//! as they were (`decks::DeckCards`, `draft::layout::Arranged`), never the
//! file around them, so a deck renamed or flagged meanwhile stays so. The
//! steps only fit the cards they led to: changed by anyone else (another
//! window, the agent, a sync, its TOML), they are forgotten, so that no
//! undo brings back what was there before someone else's change.

/// The most steps kept: the oldest go.
const MOST: usize = 200;

/// The steps of one deck, `S` being its cards at one moment.
#[derive(Clone, Debug)]
pub struct Steps<S> {
    /// The cards before each step, the last one's last.
    undo: Vec<S>,
    /// The cards after each step taken back, the last one's last.
    redo: Vec<S>,
    /// The cards the last step, or its undo, led to.
    now: Option<S>,
}

impl<S> Default for Steps<S> {
    fn default() -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), now: None }
    }
}

impl<S: PartialEq + Clone> Steps<S> {
    /// A step from the cards `before` to `after`; none when they are alike.
    pub fn did(&mut self, before: S, after: S) {
        if before == after {
            return;
        }
        self.follow(&before);
        self.redo.clear();
        self.undo.push(before);
        if self.undo.len() > MOST {
            self.undo.remove(0);
        }
        self.now = Some(after);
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
        let back = self.undo.pop()?;
        self.redo.push(now.clone());
        self.now = Some(back.clone());
        Some(back)
    }

    /// Does the last step taken back again: the cards after it.
    pub fn redo(&mut self, now: &S) -> Option<S> {
        self.follow(now);
        let again = self.redo.pop()?;
        self.undo.push(now.clone());
        self.now = Some(again.clone());
        Some(again)
    }

    /// The cards became `now` by what no step may take back (a card
    /// drafted): `change` makes it in the cards of every step.
    pub fn rebase(&mut self, now: S, change: impl Fn(&mut S)) {
        self.undo.iter_mut().chain(&mut self.redo).for_each(change);
        self.now = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST, Steps};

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
