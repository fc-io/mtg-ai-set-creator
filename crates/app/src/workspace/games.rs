//! The tabs of saved games: a **Game Lobby** (a new game and the saved
//! ones), a table per game, and the **Active Games** folder in the tree
//! that takes an unfinished one up again. Whose games, is a [`GamePlace`]:
//! the Play library in Constructed, each of its sets in Limited. A set's
//! editor has none, and all of this does nothing there.
//!
//! A tab or row is known by a path under its place's `.mtg/`:
//! [`GAMES`], [`ACTIVE_GAMES`]`/<id>.resume`, or a lobby's own. They name,
//! they needn't be files: the library keeps `.resume` files, a set none,
//! so nothing new is written into it. In `session.toml` a set's are whole
//! paths, as the set lies outside the workspace's own folder.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use card::game::store;
use card::play::{ACTIVE_GAMES, Library};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::*;

use super::constructed::ConstructedEvent;
use super::file_tree_row::TreeFrame;
use super::{Entry, TabItem, Workspace, tree_filter};
use crate::game_view::{GameEvent, GameView, RenameGame, ResumeGame};
use crate::theme;

pub(super) const GAMES: &str = ".mtg/Games";
pub(super) const LOBBY_LABEL: &str = "Game Lobby";

/// The game a row or tab under Active Games is of.
fn resume_id(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(".resume")
}

fn resume_path(root: &Path, id: &str) -> PathBuf {
    root.join(ACTIVE_GAMES).join(format!("{id}.resume"))
}

fn game_icon_color(path: &Path, colors: theme::ThemeColors) -> Hsla {
    if path.ends_with(GAMES) { colors.error } else { colors.icon_muted }
}

/// Where games are kept, in its `games/`: the Play library or a set.
pub(super) struct GamePlace {
    root: PathBuf,
    /// The library, when it's its: its games play its decks. `None`: a
    /// set's, which play quick decks and the builds of its own events.
    library: Option<Library>,
    /// The set's name, over its rows.
    name: String,
    /// The unfinished games, by ID with their name and turn.
    pub(super) active: BTreeMap<String, String>,
    /// A set's games being read.
    reading: Option<Task<()>>,
}

impl GamePlace {
    pub(super) fn library(library: Library) -> Self {
        let (root, active) = (library.root().to_path_buf(), library.active_games());
        Self { root, library: Some(library), name: String::new(), active, reading: None }
    }

    fn set(root: PathBuf) -> Self {
        let name = set_name(&root, &card::project::load_set(&root).unwrap_or_default());
        Self { root, library: None, name, active: BTreeMap::new(), reading: None }
    }

    /// Whether `path` is a tab of a game or lobby here.
    fn has_tab(&self, path: &Path) -> bool {
        path == self.root.join(GAMES)
            || path.parent().is_some_and(|dir| {
                dir == self.root.join(crate::game_view::TABS)
                    || (dir == self.root.join(ACTIVE_GAMES) && resume_id(path).is_some())
            })
    }

    /// Looks at the game `id` again, for Active Games.
    fn look_at(&mut self, id: &str) {
        let name = match &self.library {
            Some(library) => library.update_active_game(id),
            None => store::active_name(&self.root, id),
        };
        match name {
            Some(name) => self.active.insert(id.to_owned(), name),
            None => self.active.remove(id),
        };
    }
}

fn set_name(root: &Path, set: &card::SetMeta) -> String {
    let named = [&set.name, &set.code].into_iter().find(|name| !name.trim().is_empty()).cloned();
    named.unwrap_or_else(|| super::render::file_name(root))
}

/// The game tabs' part of a workspace.
#[derive(Default)]
pub(super) struct GameTabs {
    /// Constructed's one, the library; Limited's sets, in their order.
    pub(super) places: Vec<GamePlace>,
    /// The tables in sight, whose bots may play.
    shown: Vec<WeakEntity<GameView>>,
    /// Play Mode shows something else.
    suspended: bool,
}

/// What Limited's tabs ask of Play Mode's window. The set is its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LimitedEvent {
    /// This file of the set was written, named from the set
    /// (`games/<id>.json`): to commit.
    Changed(PathBuf, String),
    /// A card file to open in an editor of its set.
    Open(PathBuf),
    /// Something to do in the set's editor.
    Editor(PathBuf, crate::draft_view::EditorTask),
    /// The Play library's list of Limited's sets changed: to commit.
    Library,
    /// The added sets that are there now, by folder: to watch.
    Sets(Vec<PathBuf>),
}

impl EventEmitter<LimitedEvent> for Workspace {}

impl Workspace {
    /// Limited's sets, in the tree's order: each has its own Active Games
    /// and Game Lobby. Called again as sets are added and removed; before
    /// the session is restored, as a tab of any other set isn't.
    pub(crate) fn show_games_of(&mut self, sets: &[PathBuf], cx: &mut Context<Self>) {
        debug_assert_eq!(self.kind(), super::kind::WorkspaceKind::Limited);
        let mut old = std::mem::take(&mut self.game_tabs.places);
        for root in sets {
            let root = card::platform::canonical_or_same(root);
            if self.game_tabs.places.iter().any(|place| place.root == root) {
                continue;
            }
            match old.iter().position(|place| place.root == root) {
                Some(ix) => self.game_tabs.places.push(old.swap_remove(ix)),
                None => {
                    self.game_tabs.places.push(GamePlace::set(root.clone()));
                    self.read_games_of(&root, cx);
                }
            }
        }
        self.redraw_tree(cx);
        cx.notify();
    }

    /// Reads a set's unfinished games in the background: a set may have
    /// many, each a file of its own to replay.
    fn read_games_of(&mut self, root: &Path, cx: &mut Context<Self>) {
        let Some(place) = self.game_tabs.places.iter_mut().find(|place| place.root == root) else { return };
        let root = root.to_path_buf();
        let read = cx.background_spawn({
            let root = root.clone();
            async move { store::active(&root) }
        });
        place.reading = Some(cx.spawn(async move |this, cx| {
            let active = read.await;
            this.update(cx, |this, cx| {
                if let Some(place) = this.game_tabs.places.iter_mut().find(|place| place.root == root) {
                    place.active = active;
                    place.reading = None;
                    this.refresh_limited_finder(cx);
                    this.redraw_tree(cx);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn game_place(&self, root: &Path) -> Option<&GamePlace> {
        self.game_tabs.places.iter().find(|place| place.root == root)
    }

    /// Whose tab `path` is.
    fn place_of_tab(&self, path: &Path) -> Option<&GamePlace> {
        self.game_tabs.places.iter().find(|place| place.has_tab(path))
    }

    /// The unfinished games of the set at `root`, for Go to File: each one's
    /// tab, and its name with when it began.
    pub(super) fn games_to_find(&self, root: &Path) -> Vec<(PathBuf, String)> {
        let Some(place) = self.game_place(root) else { return Vec::new() };
        let games = place.active.iter().rev();
        games.map(|(id, name)| (resume_path(root, id), GameView::timed_label(id, name))).collect()
    }

    /// The set whose game or lobby `path` is: its folder in the tree.
    pub(super) fn set_of_game(&self, path: &Path) -> Option<&Path> {
        self.place_of_tab(path).filter(|place| place.library.is_none()).map(|place| place.root.as_path())
    }

    /// The tree's rows: the files' and, live, each place's games.
    pub(super) fn project_rows(&self, query: Option<&tree_filter::Query>) -> (Cow<'_, [Entry]>, Option<usize>) {
        let (mut rows, mut count) = self.visible_entries(query);
        for place in &self.game_tabs.places {
            if place.library.is_some() {
                let found = self.push_active_rows(place, 0, false, query, rows.to_mut())
                    + self.push_lobby_row(place, 0, false, query, rows.to_mut());
                if let Some(count) = &mut count {
                    *count += found;
                }
                continue;
            }
            // A set's are in its folder, after its own rows ([`super::limited`]).
            let set = self.limited_set(&place.root);
            let name = set.map_or_else(|| place.name.clone(), |set| format!("{} {}", set.name, set.code));
            let named = query.is_some_and(|q| q.matches_game(&name));
            let folder = rows.len();
            rows.to_mut().push(Entry { path: place.root.clone(), depth: 0, is_dir: true });
            let missing = set.is_some_and(|set| set.missing);
            if !missing && (query.is_some() || self.expanded.contains(&place.root)) {
                let rows = rows.to_mut();
                let mut found = self.push_set_rows(&place.root, named, query, rows);
                found += self.push_active_rows(place, 1, named, query, rows);
                found += self.push_draft_lobby_row(&place.root, named, query, rows);
                found += self.push_lobby_row(place, 1, named, query, rows);
                if let Some(count) = &mut count {
                    *count += found;
                }
            }
            if query.is_some() && !named && rows.len() == folder + 1 {
                rows.to_mut().pop();
            }
        }
        (rows, count)
    }

    /// `place`'s Active Games at `depth`: those `query` finds, or `all`.
    /// How many games.
    fn push_active_rows(
        &self,
        place: &GamePlace,
        depth: usize,
        all: bool,
        query: Option<&tree_filter::Query>,
        rows: &mut Vec<Entry>,
    ) -> usize {
        let hits = |name: &str| all || query.is_none_or(|q| q.matches_game(name));
        let dir = place.root.join(ACTIVE_GAMES);
        let whole = hits("Active Games");
        let matches = || place.active.iter().rev().filter(|(_, name)| whole || hits(name));
        if !whole && matches().next().is_none() {
            return 0;
        }
        rows.push(Entry { path: dir.clone(), depth, is_dir: true });
        if query.is_none() && !self.expanded.contains(&dir) {
            return 0;
        }
        let games = matches().map(|(id, _)| resume_path(&place.root, id));
        let before = rows.len();
        rows.extend(games.map(|path| Entry { path, depth: depth + 1, is_dir: false }));
        rows.len() - before
    }

    /// `place`'s Game Lobby at `depth`, if `query` finds it.
    fn push_lobby_row(
        &self,
        place: &GamePlace,
        depth: usize,
        all: bool,
        query: Option<&tree_filter::Query>,
        rows: &mut Vec<Entry>,
    ) -> usize {
        if !(all || query.is_none_or(|q| q.matches_game(LOBBY_LABEL) || q.matches_game("Games"))) {
            return 0;
        }
        rows.push(Entry { path: place.root.join(GAMES), depth, is_dir: false });
        1
    }

    /// The label and icon of a row [`Self::project_rows`] adds.
    pub(super) fn game_row(&self, path: &Path, open: bool) -> Option<(String, &'static str)> {
        let fold = if open { "▾" } else { "▸" };
        self.game_tabs.places.iter().find_map(|place| {
            let games = place.root.join(ACTIVE_GAMES);
            if path == place.root.join(GAMES) {
                Some((LOBBY_LABEL.into(), "⚔︎"))
            } else if path == games {
                Some((format!("Active Games ({})", place.active.len()), fold))
            } else if path.parent()? == games {
                let id = resume_id(path)?;
                Some((GameView::timed_label(id, place.active.get(id)?), "▷"))
            } else if place.library.is_none() && path == place.root {
                Some((place.name.clone(), fold))
            } else {
                None
            }
        })
    }

    /// Row `ix` of the tree, if it is one of [`Self::project_rows`]' own.
    pub(super) fn render_game_row(
        &self,
        frame: &TreeFrame,
        ix: usize,
        entry: &Entry,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let colors = theme::colors(cx);
        let path = entry.path.clone();
        let open = frame.query.is_some() || self.expanded.contains(&path);
        let (name, icon) = self.game_row(&path, open)?;
        let resume = resume_id(&path).is_some();
        let slot = div().w(px(12.)).flex_none().text_color(game_icon_color(&path, colors));
        // A saved game's square is centered in the usual icon slot, so the
        // label and the whole row's click target stay put.
        let glyph = if !resume {
            slot.child(icon)
        } else {
            slot.flex().items_center().justify_center().child(
                div()
                    .debug_selector(|| "resume-game-icon".into())
                    .flex_none()
                    .size(crate::zoom::pt(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .bg(colors.icon_muted.opacity(0.23))
                    .child(icon),
            )
        };
        let label = self.tree_row_label(name, frame.query.as_ref(), cx);
        let row = self.tree_row_base(frame, ix, entry, false, window, cx).child(glyph).child(label);
        if !resume {
            return Some(row.into_any_element());
        }
        let this = cx.entity().downgrade();
        let menu = row.context_menu(move |menu, _, _| {
            let (this, path) = (this.clone(), path.clone());
            menu.item(PopupMenuItem::new("Rename…").on_click(move |_, window, cx| {
                this.update(cx, |this, cx| {
                    let result = this.ask_rename_row(&path, window, cx);
                    this.say_error(result, cx);
                })
                .ok();
            }))
        });
        Some(menu.into_any_element())
    }

    fn ask_rename_row(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let root = self.place_of_tab(path).context("That game isn't here any more.")?.root.clone();
        let id = resume_id(path).context("That isn't a saved game.")?.to_owned();
        self.ask_rename_game(&root, &id, window, cx)
    }

    /// Asks for the name of the game `id` of the set or library at `root`.
    fn ask_rename_game(&mut self, root: &Path, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let game = store::read(root, id)?;
        self.ask_name(
            format!("Rename game: {}", game.display_name()),
            game.custom_name.as_deref().unwrap_or_default(),
            "Enter a game name, or leave it blank to use the matchup",
            super::palette::PaletteKind::RenameGame(root.to_path_buf(), id.to_owned()),
            window,
            cx,
        );
        Ok(())
    }

    /// Names the game `id` of the set or library at `root`.
    pub(super) fn rename_game(&mut self, root: &Path, id: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let place = self.game_place(root).context("That game's set isn't here any more.")?;
        let changed = match &place.library {
            Some(library) => library.rename_game(id, name).map(|()| true),
            None => store::set_name(root, id, name),
        }?;
        let file = crate::game_view::file(id);
        self.games_changed(&HashSet::from([root.join(&file)]), None, cx);
        if changed {
            self.say_game_changed(root, file, cx);
        }
        Ok(())
    }

    /// Tells Play Mode's window that `file` of the set or library at
    /// `root` was written.
    fn say_game_changed(&mut self, root: &Path, file: String, cx: &mut Context<Self>) {
        match self.game_place(root).is_some_and(|place| place.library.is_some()) {
            true => cx.emit(ConstructedEvent::Library),
            false => self.say_set_changed(root, file, cx),
        }
    }

    /// Whether `path` is a game's tab or a lobby's.
    pub(super) fn is_game_path(&self, path: &Path) -> bool {
        self.place_of_tab(path).is_some()
    }

    /// The row of the game tab `path`: its game's while that is unfinished,
    /// else its lobby's.
    pub(super) fn game_tree_path(&self, path: &Path) -> PathBuf {
        match self.place_of_tab(path) {
            Some(place) if self.game_row(path, false).is_none() => place.root.join(GAMES),
            _ => path.to_owned(),
        }
    }

    pub(crate) fn open_games_tab(&mut self, view: Entity<GameView>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_expanded(cx);
        self.follow_games(&view, window, cx);
        self.add_tab(TabItem::Games(view), window, cx);
    }

    pub(super) fn new_games_item(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let place = self.place_of_tab(path)?;
        let (root, library) = (place.root.clone(), place.library.clone());
        let game = if let Some(id) = resume_id(path) {
            if let Some(existing) = self.game_views().find(|view| view.read(cx).tab_path() == path) {
                return Some(TabItem::Games(existing));
            }
            Some(store::read(&root, id).ok()?)
        } else {
            None
        };
        let view = cx.new(|cx| match library {
            Some(library) => GameView::constructed(library, cx),
            None => GameView::new(root, cx),
        });
        self.follow_games(&view, window, cx);
        if let Some(game) = game {
            view.update(cx, |view, cx| view.open(game, cx)).ok()?;
        }
        Some(TabItem::Games(view))
    }

    /// A new Game Lobby of the set at `root`: with `event`, your latest
    /// build of that event in seat 1 (Play This Deck in its tab, which asks
    /// with [`crate::draft_view::DraftEvent::Games`]).
    pub(crate) fn open_set_lobby(
        &mut self,
        root: &Path,
        event: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let event = event.map(|id| card::draft::store::read(root, id)).transpose()?;
        let item = self.new_games_item(&root.join(GAMES), window, cx);
        let Some(TabItem::Games(view)) = item else { anyhow::bail!("That set isn't in Limited.") };
        if let Some(event) = event {
            view.update(cx, |view, _| view.setup_from_draft(&event));
        }
        self.leave_expanded(cx);
        self.add_tab(TabItem::Games(view), window, cx);
        Ok(())
    }

    pub(super) fn split_games(
        &mut self,
        view: &Entity<GameView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let path = view.read(cx).tab_path().to_owned();
        self.new_games_item(&path, window, cx)
    }

    pub(super) fn game_views(&self) -> impl Iterator<Item = Entity<GameView>> + '_ {
        let mut seen = HashSet::new();
        self.all_items().filter_map(move |item| match item {
            TabItem::Games(view) if seen.insert(view.entity_id()) => Some(view.clone()),
            _ => None,
        })
    }

    /// Leaving Play Mode's workspace hides all its panes until the mode is shown again.
    pub(crate) fn sync_game_visibility(&mut self, showing: bool, cx: &mut Context<Self>) {
        self.game_tabs.suspended = !showing;
        self.update_game_panes(showing, cx);
    }

    pub(super) fn update_game_panes(&mut self, showing: bool, cx: &mut Context<Self>) {
        let showing = showing && !self.game_tabs.suspended;
        let visible: Vec<_> = self
            .panes
            .iter()
            .filter_map(|pane| match pane.active_item() {
                Some(TabItem::Games(view)) if showing => Some(view),
                _ => None,
            })
            .collect();
        self.game_tabs.shown.retain(|weak| {
            let Some(view) = weak.upgrade() else { return false };
            if visible.contains(&&view) {
                return true;
            }
            view.update(cx, |view, cx| view.show_tab(false, cx));
            false
        });
        for view in visible {
            if view.read(cx).tab_hidden() {
                view.update(cx, |view, cx| view.show_tab(true, cx));
                self.game_tabs.shown.push(view.downgrade());
            }
        }
    }

    fn follow_games(&mut self, view: &Entity<GameView>, window: &mut Window, cx: &mut Context<Self>) {
        view.update(cx, |v, _| v.as_tab());
        let mut path = view.read(cx).tab_path().to_owned();
        cx.observe(view, move |this, view, cx| {
            if path != view.read(cx).tab_path() {
                path = view.read(cx).tab_path().to_owned();
                this.save_session(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(view, window, |this, from, event: &RenameGame, window, cx| {
            let root = from.read(cx).games_root().to_path_buf();
            let result = this.ask_rename_game(&root, &event.0, window, cx);
            this.say_error(result, cx);
        })
        .detach();
        cx.subscribe_in(view, window, |this, from, event: &ResumeGame, window, cx| {
            let root = from.read(cx).games_root().to_path_buf();
            let path = resume_path(&root, &event.0);
            if !this.show_existing(|tab, cx| tab.path(cx) == path, window, cx) {
                let game = store::read(&root, &event.0);
                from.update(cx, |v, cx| v.run(cx, |v, cx| v.open(game?, cx)));
            }
        })
        .detach();
        cx.subscribe_in(view, window, |this, from, event: &GameEvent, window, cx| {
            let (root, of_set) = {
                let from = from.read(cx);
                (from.games_root().to_path_buf(), from.is_of_set())
            };
            match event {
                GameEvent::Changed(file) => {
                    this.games_changed(&HashSet::from([root.join(file)]), Some(from), cx);
                    this.save_session(cx);
                    this.say_game_changed(&root, file.clone(), cx);
                }
                GameEvent::Open(path) if of_set => cx.emit(LimitedEvent::Open(path.clone())),
                GameEvent::Open(path) => cx.emit(ConstructedEvent::Open(path.clone())),
                GameEvent::Editor(task) if of_set => cx.emit(LimitedEvent::Editor(root, task.clone())),
                GameEvent::Editor(task) => cx.emit(ConstructedEvent::Editor(task.clone())),
                // Only a game of the library's decks asks for them.
                GameEvent::Decks if of_set => {}
                GameEvent::Decks => this.open_some_decks(window, cx),
            }
        })
        .detach();
    }

    /// Files changed, of the library or a set, by the game tab `from` or
    /// outside: Active Games and the other game tabs follow.
    pub(crate) fn games_changed(
        &mut self,
        paths: &HashSet<PathBuf>,
        from: Option<&Entity<GameView>>,
        cx: &mut Context<Self>,
    ) {
        // The places whose games changed, and the sets to read again whole.
        let mut changed = HashSet::new();
        let mut unread = Vec::new();
        let mut renamed = false;
        for place in &mut self.game_tabs.places {
            let dir = place.root.join(store::DIR);
            let whole = paths.iter().any(|path| dir.starts_with(path));
            let ids: Vec<&str> = paths
                .iter()
                .filter(|path| path.parent() == Some(dir.as_path()))
                .filter_map(|path| path.file_name()?.to_str()?.strip_suffix(".json"))
                .collect();
            if place.library.is_none() && paths.contains(&place.root.join(card::project::SET_FILE)) {
                let name = set_name(&place.root, &card::project::load_set(&place.root).unwrap_or_default());
                renamed |= name != place.name;
                place.name = name;
            }
            if !whole && ids.is_empty() {
                continue;
            }
            changed.insert(place.root.clone());
            match &place.library {
                Some(library) if whole => place.active = library.active_games(),
                // What is being read may be older than this change.
                None if whole || place.reading.is_some() => unread.push(place.root.clone()),
                _ => ids.into_iter().for_each(|id| place.look_at(id)),
            }
        }
        for root in unread {
            self.read_games_of(&root, cx);
        }
        for view in self.game_views() {
            if Some(&view) == from {
                continue;
            }
            view.update(cx, |v, cx| {
                let root = v.games_root().to_path_buf();
                if !v.is_of_set() {
                    v.files_changed(paths, None, cx);
                    if !changed.contains(&root) {
                        v.decks_changed(cx);
                    }
                } else if paths.iter().any(|path| path.starts_with(&root) || root.starts_with(path)) {
                    let set = paths.contains(&root.join(card::project::SET_FILE));
                    let set = set.then(|| card::project::load_set(&root).ok()).flatten();
                    v.files_changed(paths, set, cx);
                }
            });
        }
        if renamed || !changed.is_empty() {
            self.redraw_tree(cx);
            cx.notify();
        }
    }
}

#[cfg(test)]
#[path = "games_tests.rs"]
mod tests;
