//! A pane: a row of tabs over the active one, as Zed's `workspace::Pane`.
//! The workspace has one or more ([`super::pane_group`]); this is the
//! model, generic over what a tab holds so its rules are tested without a
//! window. Pinned tabs come first; Close Others, Left, Right, Clean and
//! All leave them open, as Zed's do (`close_pinned: false`).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{Pixels, ScrollHandle, px};

/// A pane's id, stable while the set is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub usize);

pub struct Tab<T> {
    pub item: T,
    pub pinned: bool,
}

/// Which tabs a close from the tab's menu (or its keys) closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseKind {
    /// Every unpinned tab but this one.
    Others,
    /// The unpinned tabs left of this one.
    Left,
    /// The unpinned tabs right of this one.
    Right,
    /// The unpinned tabs with nothing pending: no write waiting or failed,
    /// no parse error, file not deleted (everything saves itself, so that
    /// is all "clean" can mean).
    Clean,
    /// Every unpinned tab.
    All,
}

pub struct Pane<T> {
    pub id: PaneId,
    pub tabs: Vec<Tab<T>>,
    pub active: usize,
    /// Chrome's tab widths ([`TabWidths`]).
    pub widths: TabWidths,
    pub scroll: ScrollHandle,
    /// The room the unpinned tabs had in the last frame.
    pub bar_width: Rc<Cell<Pixels>>,
}

impl<T> Pane<T> {
    pub fn new(id: PaneId) -> Self {
        Self {
            id,
            tabs: Vec::new(),
            active: 0,
            widths: TabWidths::default(),
            scroll: ScrollHandle::new(),
            bar_width: Rc::new(Cell::new(px(0.))),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_item(&self) -> Option<&T> {
        self.tabs.get(self.active).map(|tab| &tab.item)
    }

    pub fn items(&self) -> impl Iterator<Item = &T> {
        self.tabs.iter().map(|tab| &tab.item)
    }

    pub fn position(&self, pred: impl Fn(&T) -> bool) -> Option<usize> {
        self.tabs.iter().position(|tab| pred(&tab.item))
    }

    pub fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|tab| tab.pinned).count()
    }

    /// Adds a tab after the active one (never among the pinned ones) and
    /// returns where it went; it isn't activated.
    pub fn insert(&mut self, item: T) -> usize {
        self.insert_after(self.active, item)
    }

    /// Adds a tab right after tab `ix` (never among the pinned ones) and
    /// returns where it went; it isn't activated, and the active tab stays
    /// active.
    pub fn insert_after(&mut self, ix: usize, item: T) -> usize {
        let at = if self.tabs.is_empty() { 0 } else { (ix + 1).max(self.pinned_count()) };
        let at = at.min(self.tabs.len());
        self.tabs.insert(at, Tab { item, pinned: false });
        if at <= self.active && self.tabs.len() > 1 {
            self.active += 1;
        }
        at
    }

    /// Puts a tab back at `at` (a reopened one): among the pinned ones if
    /// `pinned`, else after them. Returns where it went; it isn't
    /// activated, and the active tab stays active.
    pub fn insert_at(&mut self, at: usize, item: T, pinned: bool) -> usize {
        let pinned_count = self.pinned_count();
        let at = if pinned { at.min(pinned_count) } else { at.clamp(pinned_count, self.tabs.len()) };
        self.tabs.insert(at, Tab { item, pinned });
        if at <= self.active && self.tabs.len() > 1 {
            self.active += 1;
        }
        at
    }

    /// Takes out the tab at `ix`. Closing the active tab activates the one
    /// that takes its place, or the one before when it was the last.
    pub fn remove(&mut self, ix: usize) -> Option<Tab<T>> {
        if ix >= self.tabs.len() {
            return None;
        }
        let tab = self.tabs.remove(ix);
        if ix < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        Some(tab)
    }

    /// Takes out the tabs at `indices`. The active tab stays active if it
    /// stays; else `prefer` (an index before the removal) if it stays;
    /// else as [`Self::remove`] leaves it.
    pub fn remove_many(&mut self, indices: &[usize], prefer: usize) -> Vec<Tab<T>> {
        let mut indices: Vec<usize> = indices.iter().copied().filter(|&ix| ix < self.tabs.len()).collect();
        indices.sort_unstable();
        indices.dedup();
        let keep = if !indices.contains(&self.active) {
            Some(self.active)
        } else if prefer < self.tabs.len() && !indices.contains(&prefer) {
            Some(prefer)
        } else {
            None
        };
        if let Some(keep) = keep {
            self.active = keep;
        }
        let mut removed = Vec::new();
        for &ix in indices.iter().rev() {
            if let Some(tab) = self.remove(ix) {
                removed.push(tab);
            }
        }
        if let Some(keep) = keep {
            self.active = keep - indices.iter().filter(|&&ix| ix < keep).count();
        }
        removed.reverse();
        removed
    }

    /// The tabs a [`CloseKind`] from the tab at `target` closes; `clean`
    /// says whether a tab has nothing pending.
    pub fn close_targets(&self, kind: CloseKind, target: usize, clean: impl Fn(&T) -> bool) -> Vec<usize> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(ix, tab)| {
                !tab.pinned
                    && match kind {
                        CloseKind::Others => *ix != target,
                        CloseKind::Left => *ix < target,
                        CloseKind::Right => *ix > target,
                        CloseKind::Clean => clean(&tab.item),
                        CloseKind::All => true,
                    }
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Pins or unpins the tab at `ix`: a pinned tab goes to the end of the
    /// pinned ones, an unpinned one to the start of the others, as in
    /// Zed. Returns where it went; the active tab stays active.
    pub fn set_pinned(&mut self, ix: usize, pinned: bool) -> usize {
        if ix >= self.tabs.len() || self.tabs[ix].pinned == pinned {
            return ix;
        }
        let pinned_count = self.pinned_count();
        let to = if pinned { pinned_count } else { pinned_count - 1 };
        self.tabs[ix].pinned = pinned;
        self.move_tab(ix, to)
    }

    /// Moves the tab at `from` to `to`, keeping the active tab active.
    /// Returns where it went: an unpinned tab can't go among the pinned
    /// ones, nor a pinned one after them.
    pub fn move_tab(&mut self, from: usize, to: usize) -> usize {
        if from >= self.tabs.len() {
            return from;
        }
        let pinned = self.tabs[from].pinned;
        let tab = self.tabs.remove(from);
        let pinned_count = self.pinned_count();
        let to = if pinned { to.min(pinned_count) } else { to.clamp(pinned_count, self.tabs.len()) };
        self.tabs.insert(to, tab);
        self.active = match self.active {
            active if active == from => to,
            active if from < active && to >= active => active - 1,
            active if from > active && to <= active => active + 1,
            active => active,
        };
        to
    }
}

/// The widest a tab is: Chrome's tabs, a fixed width each, title cut short.
pub const TAB_MAX_WIDTH: Pixels = px(180.);
/// The narrowest: with more tabs than fit at this, the tab bar scrolls.
pub const TAB_MIN_WIDTH: Pixels = px(96.);
/// A pinned tab's width: an icon and a few letters.
pub const PINNED_TAB_WIDTH: Pixels = px(64.);

/// The width of each unpinned tab, as Chrome sizes them: all the same,
/// [`TAB_MAX_WIDTH`] while they fit, narrower to fit `available`, down to
/// [`TAB_MIN_WIDTH`]. While the mouse stays over the tab bar after a tab
/// was closed with it, the width stays as it was, so the next tab's close
/// button comes under the mouse; the tabs fit again when it leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabWidths {
    frozen: Option<Pixels>,
}

impl TabWidths {
    /// The width that fits `count` tabs in `available` (zero before the
    /// bar was laid out: the widest).
    pub fn fit(available: Pixels, count: usize) -> Pixels {
        if count == 0 || available <= px(0.) {
            return TAB_MAX_WIDTH;
        }
        let width = (f32::from(available) / count as f32).floor();
        px(width.clamp(f32::from(TAB_MIN_WIDTH), f32::from(TAB_MAX_WIDTH)))
    }

    pub fn width(&self, available: Pixels, count: usize) -> Pixels {
        self.frozen.unwrap_or_else(|| Self::fit(available, count))
    }

    #[cfg(test)]
    pub fn is_frozen(&self) -> bool {
        self.frozen.is_some()
    }

    /// A tab was closed with the mouse (its × or a middle click), which is
    /// over the bar: keep the width the tabs had.
    pub fn closed_with_mouse(&mut self, available: Pixels, count_before: usize) {
        let width = self.width(available, count_before);
        self.frozen = Some(width);
    }

    /// The mouse left the tab bar, or a tab opened: fit again. Returns
    /// whether anything changed.
    pub fn release(&mut self) -> bool {
        self.frozen.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(names: &[&'static str], pinned: usize, active: usize) -> Pane<&'static str> {
        let mut pane = Pane::new(PaneId(0));
        pane.tabs = names.iter().enumerate().map(|(ix, item)| Tab { item: *item, pinned: ix < pinned }).collect();
        pane.active = active;
        pane
    }

    fn names(pane: &Pane<&'static str>) -> Vec<&'static str> {
        pane.items().copied().collect()
    }

    #[test]
    fn closes_leave_pinned_tabs() {
        // P1 P2 | a b c d, from c.
        let pane = pane(&["P1", "P2", "a", "b", "c", "d"], 2, 4);
        let clean = |item: &&str| *item != "b";
        assert_eq!(pane.close_targets(CloseKind::Others, 4, clean), [2, 3, 5]);
        assert_eq!(pane.close_targets(CloseKind::Left, 4, clean), [2, 3]);
        assert_eq!(pane.close_targets(CloseKind::Right, 4, clean), [5]);
        assert_eq!(pane.close_targets(CloseKind::Clean, 4, clean), [2, 4, 5]);
        assert_eq!(pane.close_targets(CloseKind::All, 4, clean), [2, 3, 4, 5]);
        // From a pinned tab: Others and Right still spare the pinned.
        assert_eq!(pane.close_targets(CloseKind::Others, 0, clean), [2, 3, 4, 5]);
        assert_eq!(pane.close_targets(CloseKind::Left, 1, clean), Vec::<usize>::new());
    }

    #[test]
    fn closing_keeps_the_active_tab_or_the_target() {
        let mut p = pane(&["P", "a", "b", "c", "d"], 1, 3);
        // Close Others from b (2), c active: c goes, b becomes active.
        let targets = p.close_targets(CloseKind::Others, 2, |_| true);
        p.remove_many(&targets, 2);
        assert_eq!(names(&p), ["P", "b"]);
        assert_eq!(p.active, 1);
        // Close Left from d with b active: b stays active.
        let mut p = pane(&["a", "b", "c", "d"], 0, 1);
        p.remove_many(&[0], 3);
        assert_eq!((names(&p), p.active), (vec!["b", "c", "d"], 0));
        // Close All: only the pinned is left, and active.
        let mut p = pane(&["P", "a", "b"], 1, 2);
        let targets = p.close_targets(CloseKind::All, 2, |_| true);
        p.remove_many(&targets, 2);
        assert_eq!((names(&p), p.active), (vec!["P"], 0));
    }

    #[test]
    fn closing_the_active_tab_activates_the_next() {
        let mut p = pane(&["a", "b", "c"], 0, 1);
        p.remove(1);
        assert_eq!((names(&p), p.active), (vec!["a", "c"], 1));
        p.remove(1);
        assert_eq!((names(&p), p.active), (vec!["a"], 0));
        p.remove(0);
        assert!(p.is_empty());
        assert_eq!(p.active, 0);
    }

    #[test]
    fn new_tabs_go_after_the_active_one_and_the_pinned() {
        let mut p = pane(&["P1", "P2", "a"], 2, 0);
        assert_eq!(p.insert("new"), 2);
        assert_eq!(names(&p), ["P1", "P2", "new", "a"]);
        assert_eq!(p.active, 0);
        p.active = 3;
        assert_eq!(p.insert("z"), 4);
    }

    #[test]
    fn tabs_inserted_after_the_last_keep_their_order_and_the_active_tab() {
        // Open in New Tab three times from O: each after the one before.
        let mut p = pane(&["P", "O", "x"], 1, 1);
        let mut last = p.active;
        for name in ["a", "b", "c"] {
            last = p.insert_after(last, name);
        }
        assert_eq!(names(&p), ["P", "O", "a", "b", "c", "x"]);
        assert_eq!(p.active, 1);
        // Never among the pinned; before the active tab, it moves along.
        assert_eq!(p.insert_after(0, "d"), 1);
        assert_eq!((names(&p)[1], p.active), ("d", 2));
        let mut empty = pane(&[], 0, 0);
        assert_eq!(empty.insert_after(5, "e"), 0);
    }

    #[test]
    fn reopened_tabs_go_back_to_their_place() {
        let mut p = pane(&["P", "a", "c"], 1, 2);
        assert_eq!(p.insert_at(2, "b", false), 2);
        assert_eq!((names(&p), p.active), (vec!["P", "a", "b", "c"], 3));
        // Past the end goes last; an unpinned tab never among the pinned.
        assert_eq!(p.insert_at(9, "d", false), 4);
        assert_eq!(p.insert_at(0, "x", false), 1);
        // A pinned one goes back among the pinned.
        assert_eq!(p.insert_at(5, "Q", true), 1);
        assert_eq!(names(&p), ["P", "Q", "x", "a", "b", "c", "d"]);
        assert_eq!(p.pinned_count(), 2);
    }

    #[test]
    fn pinning_moves_tabs_and_keeps_the_active_one() {
        let mut p = pane(&["P", "a", "b", "c"], 1, 3);
        assert_eq!(p.set_pinned(3, true), 1);
        assert_eq!(names(&p), ["P", "c", "a", "b"]);
        assert_eq!((p.pinned_count(), p.active), (2, 1));
        assert_eq!(p.set_pinned(0, false), 1);
        assert_eq!(names(&p), ["c", "P", "a", "b"]);
        assert_eq!((p.pinned_count(), p.active), (1, 0));
        // An unpinned tab can't be dragged among the pinned.
        assert_eq!(p.move_tab(3, 0), 1);
        assert_eq!(names(&p), ["c", "b", "P", "a"]);
    }

    #[test]
    fn tab_widths_freeze_while_the_mouse_stays() {
        let mut widths = TabWidths::default();
        // Ten tabs in 1000 points: 100 each; nine would get 111.
        assert_eq!(widths.width(px(1000.), 10), px(100.));
        assert_eq!(TabWidths::fit(px(1000.), 9), px(111.));
        widths.closed_with_mouse(px(1000.), 10);
        assert!(widths.is_frozen());
        assert_eq!(widths.width(px(1000.), 9), px(100.));
        // Closing another keeps the same width.
        widths.closed_with_mouse(px(1000.), 9);
        assert_eq!(widths.width(px(1000.), 8), px(100.));
        assert!(widths.release());
        assert_eq!(widths.width(px(1000.), 8), px(125.));
        assert!(!widths.release());
        // Few tabs are the widest; many scroll at the narrowest.
        assert_eq!(TabWidths::fit(px(1000.), 2), TAB_MAX_WIDTH);
        assert_eq!(TabWidths::fit(px(1000.), 40), TAB_MIN_WIDTH);
        assert_eq!(TabWidths::fit(px(0.), 3), TAB_MAX_WIDTH);
    }
}
