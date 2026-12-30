//! The workspace's panes and their tabs, as Zed's: open, show and close
//! tabs; the tab menu's closes ([`CloseKind`]), pinning and read-only
//! tabs; splitting, closing and focusing panes and moving tabs between
//! them ([`pane_render`] draws them). A split opens the active tab again in
//! the new pane: a card file then has two editors, each writing what is
//! typed in it and showing the other's edits at once
//! ([`Workspace::mirror_card_text`]).

use std::path::Path;

use super::pane::{CloseKind, Pane, PaneId};
use super::pane_group::{PaneGroup, SplitDirection};
use super::*;
use crate::card_tab::SaveState;

actions!(
    workspace,
    [
        CloseOtherTabs,
        CloseTabsToTheLeft,
        CloseTabsToTheRight,
        CloseCleanTabs,
        CloseAllTabs,
        CloseAllTabsAndPanes,
        /// Zed's Reopen Closed Item ([`super::closed_tabs`]).
        ReopenClosedTab,
        TogglePinTab,
        ToggleReadOnlyTab,
        SplitLeft,
        SplitRight,
        SplitUp,
        SplitDown,
        ClosePane,
        ActivatePaneLeft,
        ActivatePaneRight,
        ActivatePaneUp,
        ActivatePaneDown,
        MoveTabToNextPane,
        /// Keeps the card sidebar's width (after its handle reset it).
        SaveWidths,
    ]
);

/// The panes' keys, Zed's where they don't clash with the app's.
pub fn bind_pane_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("alt-secondary-t", CloseOtherTabs, None),
        KeyBinding::new("secondary-k e", CloseTabsToTheLeft, None),
        KeyBinding::new("secondary-k t", CloseTabsToTheRight, None),
        KeyBinding::new("secondary-k u", CloseCleanTabs, None),
        KeyBinding::new("secondary-k w", CloseAllTabs, None),
        KeyBinding::new("secondary-k secondary-w", CloseAllTabsAndPanes, None),
        // ⌘⇧T, Ctrl+Shift+T on Windows and Linux, as Zed's and browsers'.
        KeyBinding::new("secondary-shift-t", ReopenClosedTab, None),
        KeyBinding::new("secondary-k shift-enter", TogglePinTab, None),
        KeyBinding::new("secondary-\\", SplitRight, None),
        KeyBinding::new("secondary-k left", SplitLeft, None),
        KeyBinding::new("secondary-k right", SplitRight, None),
        KeyBinding::new("secondary-k up", SplitUp, None),
        KeyBinding::new("secondary-k down", SplitDown, None),
        KeyBinding::new("secondary-k secondary-left", ActivatePaneLeft, None),
        KeyBinding::new("secondary-k secondary-right", ActivatePaneRight, None),
        KeyBinding::new("secondary-k secondary-up", ActivatePaneUp, None),
        KeyBinding::new("secondary-k secondary-down", ActivatePaneDown, None),
    ]);
}

impl Workspace {
    /// The active pane.
    pub(super) fn pane(&self) -> &Pane<TabItem> {
        let ix = self.pane_ix(self.active_pane).unwrap_or(0);
        &self.panes[ix]
    }

    pub(super) fn pane_mut(&mut self) -> &mut Pane<TabItem> {
        let ix = self.pane_ix(self.active_pane).unwrap_or(0);
        &mut self.panes[ix]
    }

    pub(super) fn pane_ix(&self, id: PaneId) -> Option<usize> {
        self.panes.iter().position(|pane| pane.id == id)
    }

    pub(super) fn pane_by_id(&self, id: PaneId) -> Option<&Pane<TabItem>> {
        self.panes.iter().find(|pane| pane.id == id)
    }

    fn pane_by_id_mut(&mut self, id: PaneId) -> Option<&mut Pane<TabItem>> {
        self.panes.iter_mut().find(|pane| pane.id == id)
    }

    /// Every tab of every pane.
    pub(super) fn all_items(&self) -> impl Iterator<Item = &TabItem> {
        self.panes.iter().flat_map(|pane| pane.items())
    }

    pub(super) fn active_item(&self) -> Option<&TabItem> {
        self.pane().active_item()
    }

    pub(super) fn active_card_tab(&self) -> Option<&Entity<CardTab>> {
        match self.active_item()? {
            TabItem::Card(tab) => Some(tab),
            _ => None,
        }
    }

    /// The active tab's file, for tests outside the workspace.
    #[cfg(test)]
    pub(crate) fn active_path(&self, cx: &App) -> Option<PathBuf> {
        self.active_item().map(|tab| tab.path(cx).to_path_buf())
    }

    /// The tab on `path`, the active pane's first.
    pub(super) fn card_tab_for(&self, path: &Path, cx: &App) -> Option<Entity<CardTab>> {
        self.card_tabs_for(path, cx).into_iter().next()
    }

    /// Every tab on `path` (more than one after a split), the active
    /// pane's first.
    pub(super) fn card_tabs_for(&self, path: &Path, cx: &App) -> Vec<Entity<CardTab>> {
        let mut panes: Vec<&Pane<TabItem>> = self.panes.iter().collect();
        panes.sort_by_key(|pane| pane.id != self.active_pane);
        panes
            .into_iter()
            .flat_map(|pane| pane.items())
            .filter_map(|tab| match tab {
                TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
                _ => None,
            })
            .collect()
    }

    /// One empty pane, as a set opens.
    pub(super) fn reset_panes(&mut self) {
        let id = PaneId(self.next_pane_id);
        self.next_pane_id += 1;
        self.panes = vec![Pane::new(id)];
        self.center = PaneGroup::new(id);
        self.active_pane = id;
    }

    pub(super) fn new_pane(&mut self) -> PaneId {
        let id = PaneId(self.next_pane_id);
        self.next_pane_id += 1;
        self.panes.push(Pane::new(id));
        id
    }

    /// Shows the tab `pick` picks, in the active pane or else another
    /// (which becomes active). False if there is none.
    pub(super) fn show_existing(
        &mut self,
        pick: impl Fn(&TabItem, &App) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut panes: Vec<PaneId> = self.center.panes();
        panes.sort_by_key(|id| *id != self.active_pane);
        for id in panes {
            let Some(pane) = self.pane_by_id(id) else { continue };
            if let Some(ix) = pane.position(|tab| pick(tab, cx)) {
                self.activate_in(id, ix, window, cx);
                return true;
            }
        }
        false
    }

    /// Adds `item` after the active tab of the active pane and shows it.
    pub(super) fn add_tab(&mut self, item: TabItem, window: &mut Window, cx: &mut Context<Self>) {
        let is_card = matches!(item, TabItem::Card(_));
        let pane = self.pane_mut();
        let at = pane.insert(item);
        pane.widths.release();
        if is_card {
            self.sync_art_jobs(cx);
            self.sync_history(cx);
        }
        self.activate(at, window, cx);
    }

    /// Adds `item` to `pane` without showing it, as a browser's background
    /// tab: the active tab stays active, with the keys. It goes after the
    /// tab added this way last while no tab was shown since (so several
    /// keep the order they were opened in), else after the active tab.
    pub(super) fn add_background_tab(&mut self, pane: PaneId, item: TabItem, cx: &mut Context<Self>) {
        let Some(pane_ix) = self.pane_ix(pane) else { return };
        let path = item.path(cx).to_path_buf();
        let is_card = matches!(item, TabItem::Card(_));
        let p = &self.panes[pane_ix];
        let after = self
            .background_run
            .as_ref()
            .filter(|(run_pane, _)| *run_pane == pane)
            .and_then(|(_, last)| p.position(|tab| tab.path(cx) == last))
            .filter(|&last| last > p.active)
            .unwrap_or(p.active);
        let p = &mut self.panes[pane_ix];
        p.insert_after(after, item);
        p.widths.release();
        self.background_run = Some((pane, path));
        if is_card {
            self.sync_art_jobs(cx);
            self.sync_history(cx);
        }
        self.save_session(cx);
        cx.notify();
    }

    /// Shows tab `ix` of the active pane.
    pub(super) fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.activate_in(self.active_pane, ix, window, cx);
    }

    /// Makes `pane` the active pane and shows its tab `ix`, focusing its
    /// editor when it shows TOML. The tab it leaves writes its edits.
    pub(super) fn activate_in(&mut self, pane: PaneId, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane_ix) = self.pane_ix(pane) else { return };
        if let Some(TabItem::Card(previous)) = self.active_item()
            && (self.active_pane != pane || self.pane().active != ix)
        {
            previous.update(cx, |tab, cx| tab.write_now(cx));
        }
        self.active_pane = pane;
        self.background_run = None;
        let pane = &mut self.panes[pane_ix];
        pane.active = ix.min(pane.len().saturating_sub(1));
        pane.scroll.scroll_to_item(pane.active.saturating_sub(pane.pinned_count()));
        if let Some(tab) = self.active_card_tab() {
            tab.update(cx, |tab, cx| tab.follow_comparison(cx));
        }
        self.focus_active_tab(window, cx);
        self.save_session(cx);
        cx.notify();
    }

    /// Gives the keys to the active tab: its editor in the TOML view, else
    /// the workspace's.
    pub(super) fn focus_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_item() {
            Some(TabItem::Card(tab)) if tab.read(cx).view() == crate::card_tab::CardView::Toml => {
                tab.read(cx).focus_handle(cx).focus(window, cx);
            }
            // A deck's own keys (H, Escape), the workspace's around them.
            Some(TabItem::Card(tab)) if tab.read(cx).deck().is_some() => {
                let deck = tab.read(cx).deck().cloned();
                if let Some(deck) = deck {
                    deck.focus_handle(cx).focus(window, cx);
                }
            }
            Some(TabItem::Games(view)) => view.focus_handle(cx).focus(window, cx),
            Some(TabItem::Limited(page)) => page.focus_handle(cx).focus(window, cx),
            Some(TabItem::FormatCards(view)) => view.focus_handle(cx).focus(window, cx),
            _ => self.focus_handle.focus(window, cx),
        }
        cx.notify();
    }

    /// Makes `pane` active, as a click in it does, leaving focus to the
    /// click.
    pub(super) fn focus_pane(&mut self, pane: PaneId, cx: &mut Context<Self>) {
        if self.active_pane != pane && self.pane_ix(pane).is_some() {
            if let Some(TabItem::Card(previous)) = self.active_item() {
                previous.update(cx, |tab, cx| tab.write_now(cx));
            }
            self.active_pane = pane;
            self.save_session(cx);
            cx.notify();
        }
    }

    /// Closes tab `ix` of the active pane.
    pub(super) fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_closed(self.active_pane, &[ix], cx);
        self.close_tabs_in(self.active_pane, vec![ix], ix, window, cx);
    }

    /// Closes tab `ix` of `pane` with the mouse (its × or a middle
    /// click): the tabs keep their width while the mouse stays over the
    /// bar, as Chrome's do ([`super::pane::TabWidths`]).
    pub(super) fn close_tab_by_mouse(&mut self, pane: PaneId, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.pane_by_id_mut(pane)
            && ix < p.len()
            && !p.tabs[ix].pinned
        {
            let count = p.len() - p.pinned_count();
            p.widths.closed_with_mouse(p.bar_width.get(), count);
        }
        self.remember_closed(pane, &[ix], cx);
        self.close_tabs_in(pane, vec![ix], ix, window, cx);
    }

    /// Closes the tabs at `indices` of `pane`, writing their edits first;
    /// see [`Pane::remove_many`] for which tab is then active. An empty
    /// pane closes too, unless it is the only one.
    pub(super) fn close_tabs_in(
        &mut self,
        pane: PaneId,
        indices: Vec<usize>,
        prefer: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let indices = self.closable(pane, indices, cx);
        let Some(pane_ix) = self.pane_ix(pane).filter(|_| self.is_set_editor() || !indices.is_empty()) else {
            return;
        };
        for &ix in &indices {
            if let Some(TabItem::Card(tab)) = self.panes[pane_ix].tabs.get(ix).map(|tab| &tab.item) {
                let tab = tab.clone();
                self.keep_unsaved_of_deleted(&tab, cx);
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
        }
        let was_active = self.active_pane == pane;
        self.panes[pane_ix].remove_many(&indices, prefer);
        if self.panes[pane_ix].is_empty() && self.panes.len() > 1 {
            self.remove_pane(pane, window, cx);
            return;
        }
        if was_active {
            let active = self.panes[pane_ix].active;
            self.activate_in(pane, active, window, cx);
        } else {
            self.save_session(cx);
            cx.notify();
        }
    }

    /// Takes `pane` out of the layout (its tabs gone already or dropped
    /// now); the pane that took its room, or the first, becomes active.
    fn remove_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.len() < 2 {
            return;
        }
        let next = [SplitDirection::Left, SplitDirection::Up, SplitDirection::Right, SplitDirection::Down]
            .into_iter()
            .find_map(|direction| self.center.neighbour(pane, direction));
        self.center.remove(pane);
        if let Some(ix) = self.pane_ix(pane) {
            let tabs: Vec<_> = self.panes[ix]
                .tabs
                .iter()
                .filter_map(|tab| match &tab.item {
                    TabItem::Card(tab) => Some(tab.clone()),
                    _ => None,
                })
                .collect();
            for tab in tabs {
                // A deleted file's unwritten text is kept, as closing the tab does.
                self.keep_unsaved_of_deleted(&tab, cx);
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
            self.panes.remove(ix);
        }
        let next = next.filter(|id| self.pane_ix(*id).is_some()).unwrap_or_else(|| self.center.first_pane());
        let active = self.pane_by_id(next).map_or(0, |pane| pane.active);
        self.activate_in(next, active, window, cx);
    }

    /// Closes every tab on `path`, in every pane (a file archived or gone).
    pub(super) fn close_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        for id in self.center.panes() {
            let Some(pane) = self.pane_by_id(id) else { continue };
            let indices: Vec<usize> =
                pane.tabs.iter().enumerate().filter(|(_, tab)| tab.item.path(cx) == path).map(|(ix, _)| ix).collect();
            if !indices.is_empty() {
                let prefer = pane.active;
                self.close_tabs_in(id, indices, prefer, window, cx);
            }
        }
    }

    /// Whether a tab has nothing pending: no write waiting or failed, no
    /// parse error and its file there.
    pub(super) fn is_clean(item: &TabItem, cx: &App) -> bool {
        match item {
            TabItem::Card(tab) => {
                let tab = tab.read(cx);
                *tab.save_state() == SaveState::Saved && tab.parse_error().is_none() && !tab.is_deleted()
            }
            _ => true,
        }
    }

    /// The tab menu's closes, from tab `target` of `pane`.
    pub(super) fn close_kind(
        &mut self,
        pane: PaneId,
        kind: CloseKind,
        target: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.pane_by_id(pane) else { return };
        let targets = p.close_targets(kind, target, |item| Self::is_clean(item, cx));
        if targets.is_empty() {
            return;
        }
        self.remember_closed(pane, &targets, cx);
        self.close_tabs_in(pane, targets, target, window, cx);
    }

    fn close_kind_active(&mut self, kind: CloseKind, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.pane().active;
        self.close_kind(self.active_pane, kind, target, window, cx);
    }

    /// Zed's "Close All Items and Panes": every unpinned tab, and the
    /// panes left empty.
    fn close_all_tabs_and_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in self.center.panes() {
            let Some(target) = self.pane_by_id(id).map(|pane| pane.active) else { continue };
            self.close_kind(id, CloseKind::All, target, window, cx);
        }
    }

    pub(super) fn toggle_pin(&mut self, pane: PaneId, ix: usize, cx: &mut Context<Self>) {
        let Some(p) = self.pane_by_id_mut(pane) else { return };
        let Some(pinned) = p.tabs.get(ix).map(|tab| tab.pinned) else { return };
        p.set_pinned(ix, !pinned);
        p.widths.release();
        self.save_session(cx);
        cx.notify();
    }

    pub(super) fn toggle_read_only(&mut self, pane: PaneId, ix: usize, cx: &mut Context<Self>) {
        let Some(TabItem::Card(tab)) = self.pane_by_id(pane).and_then(|p| p.tabs.get(ix)).map(|tab| &tab.item) else {
            return;
        };
        let tab = tab.clone();
        tab.update(cx, |tab, cx| {
            let read_only = !tab.is_read_only();
            tab.set_read_only(read_only, cx)
        });
        self.save_session(cx);
        cx.notify();
    }

    /// A new tab showing what `item` shows, for the pane a split makes;
    /// a card tab writes its edits first, so the new one reads them.
    fn duplicate_item(&mut self, item: &TabItem, window: &mut Window, cx: &mut Context<Self>) -> Option<TabItem> {
        Some(match item {
            TabItem::Card(tab) => {
                tab.update(cx, |tab, cx| tab.write_now(cx));
                let (path, view) = (tab.read(cx).path().to_path_buf(), tab.read(cx).view());
                let new = self.new_file_item(path, window, cx)?;
                if let TabItem::Card(new) = &new {
                    new.update(cx, |new, cx| new.set_view(view, window, cx));
                }
                new
            }
            TabItem::Image(path) => TabItem::Image(path.clone()),
            TabItem::Overview(_) => self.new_overview(window, cx),
            TabItem::Cards(_) => self.new_cards_view(window, cx),
            TabItem::Issues(_) => self.new_issues_view(window, cx),
            TabItem::Compare(view) => {
                let path = view.read(cx).path().to_owned();
                self.new_virtual_item(&path, window, cx)?
            }
            TabItem::Archive(_) => self.new_archive(window, cx),
            TabItem::News(_) => self.new_news(window, cx),
            TabItem::SetSymbol(_) => self.new_set_symbol(window, cx),
            TabItem::Timeline(_) => {
                let item = self.new_timeline(window, cx);
                cx.defer_in(window, |this, _, cx| this.load_timeline(cx));
                item
            }
            TabItem::Settings(_) => self.new_settings(window, cx),
            TabItem::Filters(view) => match self.collection_of_filters(view.read(cx).path()) {
                Some(folder) => self.new_collection_filters(&folder, cx)?,
                None => self.new_filters(cx),
            },
            TabItem::Resolve(view) => {
                let root = view.read(cx).root().to_path_buf();
                self.new_resolve(&root, window, cx)
            }
            TabItem::AiPrompts(_) => self.new_ai_prompts(cx),
            TabItem::Licenses(_) => self.new_licenses(cx),
            TabItem::ArtStyles(_) => self.new_art_styles(window, cx),
            TabItem::Keywords(_) => self.new_keywords(None, window, cx),
            TabItem::Print(_) => self.new_print_page(self.last_run.clone(), window, cx),
            TabItem::Setup(view) => {
                let page = view.read(cx).page();
                self.new_setup(page, window, cx)
            }
            TabItem::FormatCards(view) => {
                let folder = view.read(cx).folder().to_owned();
                self.new_format_cards(&folder, window, cx)?
            }
            TabItem::Games(view) => self.split_games(view, window, cx)?,
            TabItem::Limited(page) => {
                let path = page.read(cx).path().to_path_buf();
                self.new_limited_page(&path, window, cx)?
            }
            TabItem::Decks(view) => {
                let folder = view.read(cx).folder().to_owned();
                self.new_decks_overview(&folder, window, cx)?
            }
        })
    }

    /// Zed's split: a new pane beside the active one in `direction`, with
    /// the active tab opened again in it, and active.
    pub(super) fn split(&mut self, direction: SplitDirection, window: &mut Window, cx: &mut Context<Self>) {
        let item = match self.active_item().cloned() {
            Some(item) => self.duplicate_item(&item, window, cx),
            None => None,
        };
        let old = self.active_pane;
        let new = self.new_pane();
        self.center.split(old, new, direction);
        self.active_pane = new;
        if let Some(item) = item {
            self.add_tab(item, window, cx);
        } else {
            self.focus_handle.focus(window, cx);
            self.save_session(cx);
            cx.notify();
        }
    }

    /// Opens `path` in a new pane right of the active one (Go to File's
    /// ⌘↵), or as [`Self::open_path`] does if it can't show it.
    pub(super) fn open_path_in_split(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (path, build) = self.limited_target(path);
        let Some(item) = self.new_file_item(path.clone(), window, cx) else {
            return self.open_path(path, window, cx);
        };
        self.project.update(cx, |project, _| project.touch_file(&path));
        let new = self.new_pane();
        self.center.split(self.active_pane, new, SplitDirection::Right);
        self.active_pane = new;
        self.add_tab(item, window, cx);
        self.show_build(build, cx);
    }

    /// Closes the active pane and its tabs (all of them, pinned too, as
    /// Zed's); the only pane just loses its tabs.
    pub(super) fn close_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.active_pane;
        let all: Vec<usize> = (0..self.pane().len()).collect();
        self.remember_closed(pane, &all, cx);
        if self.closable(pane, all.clone(), cx).len() < all.len() {
            return;
        }
        if self.panes.len() > 1 {
            self.remove_pane(pane, window, cx);
        } else {
            self.close_tabs_in(pane, all, 0, window, cx);
        }
    }

    fn activate_pane_in(&mut self, direction: SplitDirection, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.center.neighbour(self.active_pane, direction) {
            let active = self.pane_by_id(next).map_or(0, |pane| pane.active);
            self.activate_in(next, active, window, cx);
        }
    }

    /// Moves tab `ix` of `from` to `to` at `at` (a drag, or "Move Tab to
    /// Next Pane"). A tab on a file `to` already shows is dropped, and that
    /// one shown; `from` closes if left empty.
    pub(super) fn move_tab(
        &mut self,
        from: PaneId,
        ix: usize,
        to: PaneId,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from == to {
            let Some(pane) = self.pane_by_id_mut(from) else { return };
            let to_ix = pane.move_tab(ix, at.min(pane.len().saturating_sub(1)));
            self.activate_in(from, to_ix, window, cx);
            return;
        }
        let (Some(from_ix), Some(_)) = (self.pane_ix(from), self.pane_ix(to)) else { return };
        let path = match self.panes[from_ix].tabs.get(ix) {
            Some(tab) => tab.item.path(cx).to_path_buf(),
            None => return,
        };
        if let Some(existing) = self.pane_by_id(to).and_then(|pane| pane.position(|tab| tab.path(cx) == path)) {
            self.close_tabs_in(from, vec![ix], ix, window, cx);
            self.activate_in(to, existing, window, cx);
            return;
        }
        let Some(tab) = self.panes[from_ix].remove(ix) else { return };
        let Some(target) = self.pane_by_id_mut(to) else { return };
        let at = at.clamp(target.pinned_count(), target.len());
        target.tabs.insert(at, super::pane::Tab { item: tab.item, pinned: false });
        if at <= target.active && target.len() > 1 {
            target.active += 1;
        }
        target.widths.release();
        if self.panes[from_ix].is_empty() && self.panes.len() > 1 {
            self.remove_pane(from, window, cx);
        }
        let at = self.pane_by_id(to).and_then(|pane| pane.position(|tab| tab.path(cx) == path)).unwrap_or(0);
        self.activate_in(to, at, window, cx);
    }

    /// Moves the active tab to the next pane, or splits right with it when
    /// there is one pane.
    fn move_tab_to_next_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.active_pane;
        let ix = self.pane().active;
        if self.pane().is_empty() {
            return;
        }
        let order = self.center.panes();
        let to = match order.iter().position(|id| *id == from) {
            Some(pos) if order.len() > 1 => order[(pos + 1) % order.len()],
            _ => {
                let new = self.new_pane();
                self.center.split(from, new, SplitDirection::Right);
                new
            }
        };
        self.move_tab(from, ix, to, usize::MAX, window, cx);
    }

    /// After an edit in a card tab, the other tabs on its file show it too
    /// (they don't write it; the edited one does).
    pub(super) fn mirror_card_text(&mut self, tab: &Entity<CardTab>, window: &mut Window, cx: &mut Context<Self>) {
        let path = tab.read(cx).path().to_path_buf();
        let others: Vec<_> = self.card_tabs_for(&path, cx).into_iter().filter(|other| other != tab).collect();
        if others.is_empty() {
            return;
        }
        // What the edited tab shows, shown in the others (they don't write it).
        let text = tab.read(cx).shown_text(cx);
        for other in others {
            if other.read(cx).shown_text(cx) != text {
                other.update(cx, |other, cx| other.mirror_text(&text, window, cx));
            }
        }
    }

    /// The panes' actions, on the workspace's root.
    pub(super) fn pane_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &CloseOtherTabs, w, cx| this.close_kind_active(CloseKind::Others, w, cx)))
            .on_action(
                cx.listener(|this, _: &CloseTabsToTheLeft, w, cx| this.close_kind_active(CloseKind::Left, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CloseTabsToTheRight, w, cx| this.close_kind_active(CloseKind::Right, w, cx)),
            )
            .on_action(cx.listener(|this, _: &CloseCleanTabs, w, cx| this.close_kind_active(CloseKind::Clean, w, cx)))
            .on_action(cx.listener(|this, _: &CloseAllTabs, w, cx| this.close_kind_active(CloseKind::All, w, cx)))
            .on_action(cx.listener(|this, _: &CloseAllTabsAndPanes, w, cx| this.close_all_tabs_and_panes(w, cx)))
            .on_action(cx.listener(|this, _: &ReopenClosedTab, w, cx| this.reopen_closed_tab(w, cx)))
            .on_action(cx.listener(|this, _: &TogglePinTab, _, cx| {
                let ix = this.pane().active;
                this.toggle_pin(this.active_pane, ix, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleReadOnlyTab, _, cx| {
                let ix = this.pane().active;
                this.toggle_read_only(this.active_pane, ix, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitLeft, w, cx| this.split(SplitDirection::Left, w, cx)))
            .on_action(cx.listener(|this, _: &SplitRight, w, cx| this.split(SplitDirection::Right, w, cx)))
            .on_action(cx.listener(|this, _: &SplitUp, w, cx| this.split(SplitDirection::Up, w, cx)))
            .on_action(cx.listener(|this, _: &SplitDown, w, cx| this.split(SplitDirection::Down, w, cx)))
            .on_action(cx.listener(|this, _: &ClosePane, w, cx| this.close_active_pane(w, cx)))
            .on_action(
                cx.listener(|this, _: &ActivatePaneLeft, w, cx| this.activate_pane_in(SplitDirection::Left, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ActivatePaneRight, w, cx| this.activate_pane_in(SplitDirection::Right, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ActivatePaneUp, w, cx| this.activate_pane_in(SplitDirection::Up, w, cx)))
            .on_action(
                cx.listener(|this, _: &ActivatePaneDown, w, cx| this.activate_pane_in(SplitDirection::Down, w, cx)),
            )
            .on_action(cx.listener(|this, _: &MoveTabToNextPane, w, cx| this.move_tab_to_next_pane(w, cx)))
            .on_action(cx.listener(|this, _: &SaveWidths, _, cx| this.save_widths(cx)))
    }

    /// Keeps the docks' and the card sidebar's widths in `session.toml`.
    pub(super) fn save_widths(&mut self, cx: &mut Context<Self>) {
        self.widths.card_sidebar = f32::from(super::resize::stored_sidebar_width(cx));
        self.save_session(cx);
    }
}
