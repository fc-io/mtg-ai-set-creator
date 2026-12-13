//! Reopen Closed Tab (`⌘⇧T`), as Zed's `pane::ReopenClosedItem`: the
//! window remembers the tabs closed last, newest on top, and each press
//! opens the newest again in its pane at its place. Tabs the app closes
//! itself (a file archived, deleted or moved, the tree's preview tab
//! replaced) aren't remembered; a file gone since is skipped.

use super::pane::PaneId;
use super::*;
use crate::card_tab::CardView;

/// How many closed tabs a window remembers.
const MAX_CLOSED: usize = 20;

/// A closed tab, as reopening needs it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ClosedTab {
    /// Its path as `session.toml` names it, from the set's folder.
    pub rel: String,
    pub pane: PaneId,
    pub index: usize,
    pub pinned: bool,
    /// A card tab's view, its lock and the version its History showed.
    pub view: Option<CardView>,
    pub read_only: bool,
    pub version: Option<String>,
}

/// The window's closed tabs, the last closed last.
#[derive(Default)]
pub(super) struct ClosedTabs {
    entries: Vec<ClosedTab>,
}

impl ClosedTabs {
    /// Remembers `tab`, forgetting the oldest past [`MAX_CLOSED`].
    pub fn push(&mut self, tab: ClosedTab) {
        self.entries.push(tab);
        if self.entries.len() > MAX_CLOSED {
            self.entries.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<ClosedTab> {
        self.entries.pop()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Workspace {
    /// Remembers the tabs at `indices` of `pane`, which are closing: the
    /// rightmost first, so reopening puts them back left to right, each
    /// at its place.
    pub(super) fn remember_closed(&mut self, pane: PaneId, indices: &[usize], cx: &App) {
        let Some(p) = self.pane_by_id(pane) else { return };
        let root = self.root(cx);
        let mut indices: Vec<usize> = indices.iter().copied().filter(|&ix| ix < p.len()).collect();
        indices.sort_unstable();
        indices.dedup();
        let closed: Vec<ClosedTab> = indices
            .iter()
            .rev()
            .map(|&ix| {
                let tab = &p.tabs[ix];
                let (view, read_only, version) = match &tab.item {
                    TabItem::Card(card) => {
                        let card = card.read(cx);
                        (Some(card.view()), card.is_read_only(), card.selected_version().map(str::to_string))
                    }
                    _ => (None, false, None),
                };
                let rel = self.session_name(&tab.item, &root, cx);
                ClosedTab { rel, pane, index: ix, pinned: tab.pinned, view, read_only, version }
            })
            .collect();
        for tab in closed {
            self.closed_tabs.push(tab);
        }
    }

    /// Opens the tab closed last again, in its pane at its place (or in the
    /// active pane if its pane closed), and shows it. A tab whose file is
    /// gone is skipped for the one before; one open again already is
    /// shown instead.
    pub(super) fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        while let Some(closed) = self.closed_tabs.pop() {
            let path = root.join(&closed.rel);
            if self.show_existing(|tab, cx| tab.path(cx) == path, window, cx) {
                return;
            }
            let Some(item) = self.restore_item(&closed.rel, window, cx) else { continue };
            let pane = if self.pane_ix(closed.pane).is_some() { closed.pane } else { self.active_pane };
            let Some(pane_ix) = self.pane_ix(pane) else { return };
            let card = match &item {
                TabItem::Card(tab) => Some(tab.clone()),
                _ => None,
            };
            if matches!(item, TabItem::Timeline(_)) {
                cx.defer_in(window, |this, _, cx| this.load_timeline(cx));
            }
            let p = &mut self.panes[pane_ix];
            let at = p.insert_at(closed.index, item, closed.pinned);
            p.widths.release();
            if let Some(tab) = &card {
                self.sync_art_jobs(cx);
                self.sync_history(cx);
                tab.update(cx, |tab, cx| {
                    tab.set_read_only(closed.read_only, cx);
                    match (closed.view, closed.version) {
                        (Some(CardView::History), Some(id)) => tab.show_version(id, window, cx),
                        (Some(view), _) => tab.set_view(view, window, cx),
                        (None, _) => {}
                    }
                });
            }
            self.activate_in(pane, at, window, cx);
            return;
        }
        self.notice = Some("No closed tabs to reopen".into());
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{ClosedTab, ClosedTabs, MAX_CLOSED, PaneId};

    fn closed(ix: usize) -> ClosedTab {
        ClosedTab {
            rel: format!("card/{ix}.toml"),
            pane: PaneId(0),
            index: ix,
            pinned: false,
            view: None,
            read_only: false,
            version: None,
        }
    }

    #[test]
    fn keeps_the_last_twenty_newest_on_top() {
        let mut tabs = ClosedTabs::default();
        for ix in 0..25 {
            tabs.push(closed(ix));
        }
        assert_eq!(tabs.len(), MAX_CLOSED);
        assert_eq!(tabs.pop(), Some(closed(24)));
        let rest: Vec<usize> = std::iter::from_fn(|| tabs.pop()).map(|tab| tab.index).collect();
        assert_eq!(rest, (5..24).rev().collect::<Vec<_>>());
    }
}
