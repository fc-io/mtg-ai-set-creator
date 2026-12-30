//! The file tree from the keyboard, as Zed's project panel: a selected row
//! (an outline, apart from the active tab's highlight) that `↑`/`↓` move
//! through the rows shown, into open folders; `→` opens a folder or moves
//! into it, `←` closes it or moves to its folder; `Enter` and `F2` rename
//! the row in place ([`super::tree_rename`]), `Space` opens the file, `⌘⌫`
//! moves it to the archive as the row's menu does, and `Esc` goes back to
//! the tab. The tree takes the keys once clicked (a click opens the file
//! and leaves the keys in the tree, a double click gives them to the file)
//! or after `⌃0` (View: Focus Project Panel). [`step`] is the state machine.
//!
//! A file the arrows select opens as a click does, the keys staying in the
//! tree, in a preview tab as Zed's: the next file they open takes its
//! place, until the keys leave the tree, `Space` or a click opens it, or it
//! has unsaved edits or a pin ([`Workspace::preview_row`]).
//!
//! The tree also follows the active tab, as VS Code's Auto Reveal:
//! [`Workspace::reveal_active_tab`].

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::*;

actions!(
    project_panel,
    [
        SelectNextRow,
        SelectPreviousRow,
        SelectFirstRow,
        SelectLastRow,
        ExpandRow,
        CollapseRow,
        OpenRow,
        RenameRow,
        ArchiveRow,
        /// Constructed's: a deck or a folder of them, to paste.
        CopyRow,
        PasteRow,
        FocusEditor
    ]
);
actions!(workspace, [FocusProjectPanel]);

/// The key context of the tree's rows; with `editing` while a row is
/// being renamed, when its field takes the keys (Space types a space).
pub(super) const CONTEXT: &str = "ProjectPanel";
const KEYS: &str = "ProjectPanel && !editing";
/// Those of Constructed's tree alone.
const KEYS_OF_DECKS: &str = "Constructed > ProjectPanel && !editing";

/// The tree's keys, as Zed's project panel on macOS (`docs/shortcuts.md`).
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", SelectNextRow, Some(KEYS)),
        KeyBinding::new("up", SelectPreviousRow, Some(KEYS)),
        KeyBinding::new("home", SelectFirstRow, Some(KEYS)),
        KeyBinding::new("end", SelectLastRow, Some(KEYS)),
        KeyBinding::new("right", ExpandRow, Some(KEYS)),
        KeyBinding::new("left", CollapseRow, Some(KEYS)),
        KeyBinding::new("enter", RenameRow, Some(KEYS)),
        KeyBinding::new("f2", RenameRow, Some(KEYS)),
        KeyBinding::new("space", OpenRow, Some(KEYS)),
        KeyBinding::new("secondary-backspace", ArchiveRow, Some(KEYS)),
        KeyBinding::new("escape", FocusEditor, Some(KEYS)),
        KeyBinding::new("secondary-c", CopyRow, Some(KEYS_OF_DECKS)),
        KeyBinding::new("secondary-v", PasteRow, Some(KEYS_OF_DECKS)),
    ]);
}

/// One row of the tree as moving through it sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NavRow {
    pub path: PathBuf,
    pub is_dir: bool,
    pub depth: usize,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    Next,
    Previous,
    First,
    Last,
    /// Open the folder, or go to its first row.
    Right,
    /// Close the folder, or go to the folder the row is in.
    Left,
}

/// What a [`Move`] does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Select(PathBuf),
    Expand(PathBuf),
    Collapse(PathBuf),
    Stay,
}

/// What `mv` does from `selected` among `rows` (the rows shown, in order).
/// No selection (or one not shown) starts at the first row, or the last
/// for `↑`. While searching, folders show open and can't close
/// (`can_toggle` false): `→` and `←` only move.
pub(super) fn step(rows: &[NavRow], selected: Option<&Path>, mv: Move, can_toggle: bool) -> Step {
    let Some(last) = rows.len().checked_sub(1) else { return Step::Stay };
    let select = |ix: usize| Step::Select(rows[ix].path.clone());
    let Some(ix) = selected.and_then(|path| rows.iter().position(|row| row.path == path)) else {
        return select(if matches!(mv, Move::Previous | Move::Last) { last } else { 0 });
    };
    let row = &rows[ix];
    match mv {
        Move::Next => select((ix + 1).min(last)),
        Move::Previous => select(ix.saturating_sub(1)),
        Move::First => select(0),
        Move::Last => select(last),
        Move::Right if row.is_dir && !row.open && can_toggle => Step::Expand(row.path.clone()),
        Move::Right if row.is_dir && rows.get(ix + 1).is_some_and(|next| next.depth > row.depth) => select(ix + 1),
        Move::Right => Step::Stay,
        Move::Left if row.is_dir && row.open && can_toggle => Step::Collapse(row.path.clone()),
        Move::Left => rows[..ix].iter().rposition(|parent| parent.depth < row.depth).map_or(Step::Stay, select),
    }
}

impl Workspace {
    /// The rows shown, as [`step`] sees them, and whether folders can
    /// open and close (not while searching).
    fn nav_rows(&self, cx: &App) -> (Vec<NavRow>, bool) {
        let query = self.filter_query(cx);
        let filtering = query.is_some();
        let (entries, _) = self.project_rows(query.as_ref());
        let rows = entries
            .iter()
            .map(|entry| NavRow {
                open: entry.is_dir && (filtering || self.expanded.contains(&entry.path)),
                path: entry.path.clone(),
                is_dir: entry.is_dir,
                depth: entry.depth,
            })
            .collect();
        (rows, !filtering)
    }

    /// The active tab's row: its file, the set page's, Cards' and Issues'
    /// own rows; `None` for no tab or one without a row (the
    /// pages kept under `.mtg/`: Settings, History, Keywords, …).
    pub(super) fn active_tree_path(&self, cx: &App) -> Option<PathBuf> {
        let root = self.root(cx);
        let path = self.active_item()?.path(cx);
        if self.is_game_path(path) {
            return Some(self.game_tree_path(path));
        }
        if self.limited_spot(path).is_some() {
            return Some(path.to_path_buf());
        }
        if super::set_views::Virtual::of(&root, path).is_some() {
            return Some(path.to_path_buf());
        }
        // What [`crate::project::entries`] leaves out has no row.
        let rel = path.strip_prefix(&root).ok().filter(|rel| !rel.as_os_str().is_empty())?;
        let listed = rel.components().all(|part| {
            let name = part.as_os_str().to_string_lossy();
            !name.starts_with('.') && name != "target"
        });
        listed.then(|| path.to_path_buf())
    }

    /// Auto Reveal: once the active tab changes (however it was shown:
    /// opened, switched to, its pane focused, restored, renamed), opens
    /// the folders its row is in (kept, as opening one by hand is),
    /// selects the row and scrolls to it. Run as the workspace draws, so
    /// it costs a comparison until the tab changes. It never moves the
    /// tree under the keys: while the tree has them it waits until they
    /// leave, unless the tab is the row they're on. A tab without a row
    /// leaves the selection alone; a row the filter hides gets its folders
    /// opened but isn't selected or scrolled to.
    pub(super) fn reveal_active_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let active = self.active_tree_path(cx);
        if active == self.revealed {
            return false;
        }
        let Some(path) = active else {
            self.revealed = None;
            return false;
        };
        if self.tree_focus.is_focused(window) && self.tree_selected.as_ref() != Some(&path) {
            return false;
        }
        let root = self.root(cx);
        let mut changed = false;
        // Limited's sets lie outside its own folder, and are folders here.
        let of_set = self
            .set_of_game(&path)
            .map(Path::to_path_buf)
            .or_else(|| self.limited_spot(&path).map(|(set, _)| set.root.clone()));
        let within = |folder: &Path| match &of_set {
            Some(set) => folder.starts_with(set),
            None => folder != root && folder.starts_with(&root),
        };
        // Keep the session path, but reveal the symbol page with its SVGs.
        let symbols = path == root.join(crate::symbol_view::TAB_FILE);
        if symbols || !self.is_set_editor() || super::set_views::Virtual::of(&root, &path).is_none() {
            let mut opened = false;
            let parent =
                if symbols { root.join(card::set_symbol::DIR) } else { path.parent().unwrap_or(&root).to_path_buf() };
            for folder in parent.ancestors().take_while(|folder| within(folder)) {
                if folder.ends_with(card::history::APP_DIR) {
                    continue;
                }
                opened |= self.expanded.insert(folder.to_path_buf());
            }
            if opened {
                self.save_session(cx);
                self.refresh_tree_rows(cx);
            }
            changed |= opened;
        }
        // A file the tree hasn't listed yet: tried again as the next frame draws.
        // Limited's events are listed once they are read.
        let live = self.is_game_path(&path) || self.limited_row_there(&path);
        if !live && !self.entries.iter().any(|entry| entry.path == path) {
            return changed;
        }
        self.revealed = Some(path.clone());
        let (rows, _) = self.nav_rows(cx);
        if let Some(ix) = rows.iter().position(|row| row.path == path) {
            self.sync_tree_list(rows.len());
            self.tree_list.scroll_to_reveal_item(ix);
            self.tree_selected = Some(path);
            changed = true;
        }
        changed
    }

    /// Selects `path`'s row and scrolls it into view.
    pub(super) fn select_tree_row(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let (rows, _) = self.nav_rows(cx);
        if let Some(ix) = rows.iter().position(|row| row.path == path) {
            self.sync_tree_list(rows.len());
            self.tree_list.scroll_to_reveal_item(ix);
        }
        self.tree_selected = Some(path);
        cx.notify();
    }

    fn move_in_tree(&mut self, mv: Move, window: &mut Window, cx: &mut Context<Self>) {
        let (rows, can_toggle) = self.nav_rows(cx);
        match step(&rows, self.tree_selected.as_deref(), mv, can_toggle) {
            Step::Select(path) => {
                self.select_tree_row(path.clone(), cx);
                if rows.iter().any(|row| row.path == path && !row.is_dir) {
                    self.preview_row(path, window, cx);
                }
            }
            Step::Expand(path) | Step::Collapse(path) => self.toggle_expanded(path, cx),
            Step::Stay => {}
        }
    }

    pub(super) fn toggle_expanded(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
        self.save_session(cx);
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// Opens the file the arrows selected, as a click does, keeping the
    /// keys in the tree. A tab it opens is the preview: the next file the
    /// arrows open takes its place (if it's still in the active pane,
    /// unpinned and saved), and a file already open just shows.
    fn preview_row(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // Arrowing past Play Limited must not open a window or steal focus.
        if path == self.root(cx).join(crate::draft_view::TAB_FILE) {
            return;
        }
        // Nor deal packs, or put an event's bots to work: Limited's rows
        // open with Space, Enter or a click.
        if self.kind() == WorkspaceKind::Limited {
            return;
        }
        let had_tab = self.all_items().any(|tab| tab.path(cx) == path);
        let previous = self.tree_preview.take();
        self.open_path(path.clone(), window, cx);
        let opened = self.all_items().any(|tab| tab.path(cx) == path);
        if had_tab || !opened {
            self.tree_preview = previous;
        } else {
            if let Some(previous) = previous.filter(|previous| *previous != path) {
                let pane = self.pane();
                let old = pane.position(|tab| tab.path(cx) == previous);
                if let Some(ix) = old.filter(|&ix| !pane.tabs[ix].pinned && Self::is_clean(&pane.tabs[ix].item, cx)) {
                    let active = pane.active;
                    self.close_tabs_in(self.active_pane, vec![ix], active, window, cx);
                }
            }
            self.tree_preview = Some(path);
        }
        self.tree_focus.focus(window, cx);
    }

    /// A click on a row: selects it and opens the file (a folder opens or
    /// closes), as Zed's: the keys stay in the tree, to go on with the
    /// arrows, but a double click gives them to the file. The preview tab
    /// it opens is kept.
    pub(super) fn click_row(
        &mut self,
        path: PathBuf,
        is_dir: bool,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tree_selected = Some(path.clone());
        if is_dir && !self.is_limited_event(&path) {
            self.toggle_expanded(path, cx);
            return;
        }
        if self.tree_preview.as_ref() == Some(&path) {
            self.tree_preview = None;
        }
        self.open_path(path, window, cx);
        if clicks < 2 {
            self.tree_focus.focus(window, cx);
        }
    }

    /// The keys left the tree: its preview tab is kept.
    pub(super) fn watch_tree_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.tree_focus.clone();
        let subscription = cx.on_focus_out(&focus, window, |this, _, _, _| this.tree_preview = None);
        self._subscriptions.push(subscription);
    }

    /// The selected row, if it is shown.
    fn selected_row(&self, cx: &App) -> Option<NavRow> {
        let selected = self.tree_selected.as_ref()?;
        self.nav_rows(cx).0.into_iter().find(|row| row.path == *selected)
    }

    /// `Space` (`keep_focus`), and `Enter` on a row that can't be renamed:
    /// opens the selected file (the tab kept, not a preview), or opens or
    /// closes the selected folder.
    pub(super) fn open_selected_row(&mut self, keep_focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.selected_row(cx) else {
            self.move_in_tree(Move::First, window, cx);
            return;
        };
        if row.is_dir && !self.is_limited_event(&row.path) {
            if self.filter_query(cx).is_none() {
                self.toggle_expanded(row.path, cx);
            }
            return;
        }
        if self.tree_preview.as_ref() == Some(&row.path) {
            self.tree_preview = None;
        }
        self.open_path(row.path, window, cx);
        if keep_focus {
            self.tree_focus.focus(window, cx);
        }
    }

    /// `⌘⌫`: what the row's menu's Move to Archive does (a card, or any
    /// other file but `set.toml`; never a folder), then selects the next
    /// row.
    fn archive_selected_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.selected_row(cx) else { return };
        if let Some(key) = self.deck_key_of(&row.path) {
            let result = self.delete_deck(&key, window, cx);
            self.tree_focus.focus(window, cx);
            return self.say_error(result, cx);
        }
        if row.is_dir && self.folder_key_of(&row.path).is_some_and(|key| !key.ends_with('/')) {
            return self.archive_folder(row.path, window, cx);
        }
        let root = self.root(cx);
        let is_card = !row.is_dir && files::is_card_file(&row.path);
        if !is_card && (row.is_dir || !self.is_set_editor() || !file_delete::can_delete(&root, &row.path)) {
            self.notice = Some(format!("{} can't be moved to the archive", super::render::file_name(&row.path)).into());
            cx.notify();
            return;
        }
        let (rows, _) = self.nav_rows(cx);
        let ix = rows.iter().position(|other| other.path == row.path).unwrap_or(0);
        let neighbour = rows.get(ix + 1).or(ix.checked_sub(1).and_then(|ix| rows.get(ix))).map(|row| row.path.clone());
        if is_card {
            self.delete_card(row.path.clone(), window, cx);
        } else {
            self.delete_file(row.path.clone(), window, cx);
        }
        if !row.path.exists() {
            self.tree_selected = neighbour;
        }
        self.tree_focus.focus(window, cx);
        cx.notify();
    }

    /// `⌃0`: shows the tree and gives it the keys, selecting the active
    /// tab's row if nothing is selected.
    pub(super) fn focus_project_panel(&mut self, _: &FocusProjectPanel, window: &mut Window, cx: &mut Context<Self>) {
        self.left_open = true;
        self.tree_focus.focus(window, cx);
        if self.selected_row(cx).is_none() {
            let active = self.active_tree_path(cx);
            let (rows, _) = self.nav_rows(cx);
            match active.filter(|path| rows.iter().any(|row| row.path == *path)) {
                Some(path) => self.select_tree_row(path, cx),
                None => self.move_in_tree(Move::First, window, cx),
            }
        }
        cx.notify();
    }

    /// The tree's key handlers, on its rows' element.
    pub(super) fn tree_key_handlers(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let context = if self.renaming.is_some() { "ProjectPanel editing" } else { CONTEXT };
        el.key_context(context)
            .track_focus(&self.tree_focus)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.tree_focus.focus(window, cx)))
            .on_action(cx.listener(|this, _: &SelectNextRow, window, cx| this.move_in_tree(Move::Next, window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectPreviousRow, window, cx| this.move_in_tree(Move::Previous, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectFirstRow, window, cx| this.move_in_tree(Move::First, window, cx)))
            .on_action(cx.listener(|this, _: &SelectLastRow, window, cx| this.move_in_tree(Move::Last, window, cx)))
            .on_action(cx.listener(|this, _: &ExpandRow, window, cx| this.move_in_tree(Move::Right, window, cx)))
            .on_action(cx.listener(|this, _: &CollapseRow, window, cx| this.move_in_tree(Move::Left, window, cx)))
            .on_action(cx.listener(|this, _: &OpenRow, window, cx| this.open_selected_row(true, window, cx)))
            .on_action(cx.listener(|this, _: &RenameRow, window, cx| this.rename_selected_row(window, cx)))
            .on_action(cx.listener(|this, _: &ArchiveRow, window, cx| this.archive_selected_row(window, cx)))
            .on_action(cx.listener(|this, _: &CopyRow, _, cx| this.copy_selected_row(cx)))
            .on_action(cx.listener(|this, _: &PasteRow, window, cx| this.paste_into_selected_row(window, cx)))
            .on_action(cx.listener(|this, _: &FocusEditor, window, cx| this.focus_active_tab(window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Move, NavRow, Step, step};

    /// `set/`: `card/` (open, two cards), `card art/` (closed), `set.toml`.
    fn rows() -> Vec<NavRow> {
        let row = |path: &str, is_dir: bool, depth: usize, open: bool| NavRow {
            path: PathBuf::from(path),
            is_dir,
            depth,
            open,
        };
        vec![
            row("card", true, 0, true),
            row("card/a.toml", false, 1, false),
            row("card/b.toml", false, 1, false),
            row("card art", true, 0, false),
            row("set.toml", false, 0, false),
        ]
    }

    fn sel(path: &str) -> Step {
        Step::Select(PathBuf::from(path))
    }

    #[test]
    fn up_and_down_walk_the_rows_shown() {
        let rows = rows();
        let at = |path: &str| Some(PathBuf::from(path));
        assert_eq!(step(&rows, None, Move::Next, true), sel("card"));
        assert_eq!(step(&rows, None, Move::Previous, true), sel("set.toml"));
        assert_eq!(step(&rows, at("card").as_deref(), Move::Next, true), sel("card/a.toml"), "into the open folder");
        assert_eq!(step(&rows, at("card/b.toml").as_deref(), Move::Next, true), sel("card art"));
        assert_eq!(step(&rows, at("set.toml").as_deref(), Move::Next, true), sel("set.toml"), "stops at the end");
        assert_eq!(step(&rows, at("card").as_deref(), Move::Previous, true), sel("card"), "and the top");
        assert_eq!(step(&rows, at("card art").as_deref(), Move::Previous, true), sel("card/b.toml"));
        assert_eq!(step(&rows, at("card/a.toml").as_deref(), Move::Last, true), sel("set.toml"));
        assert_eq!(step(&rows, at("set.toml").as_deref(), Move::First, true), sel("card"));
        // A selection no longer shown starts again at the top.
        assert_eq!(step(&rows, at("gone.toml").as_deref(), Move::Next, true), sel("card"));
        assert_eq!(step(&[], None, Move::Next, true), Step::Stay);
    }

    #[test]
    fn right_and_left_open_close_and_move() {
        let rows = rows();
        let at = |path: &str| Some(PathBuf::from(path));
        assert_eq!(step(&rows, at("card art").as_deref(), Move::Right, true), Step::Expand("card art".into()));
        assert_eq!(step(&rows, at("card").as_deref(), Move::Right, true), sel("card/a.toml"), "into the open folder");
        assert_eq!(step(&rows, at("card/a.toml").as_deref(), Move::Right, true), Step::Stay);
        assert_eq!(step(&rows, at("card").as_deref(), Move::Left, true), Step::Collapse("card".into()));
        assert_eq!(step(&rows, at("card/b.toml").as_deref(), Move::Left, true), sel("card"), "to the folder");
        assert_eq!(step(&rows, at("card art").as_deref(), Move::Left, true), Step::Stay, "a closed top folder");
        assert_eq!(step(&rows, at("set.toml").as_deref(), Move::Left, true), Step::Stay);
        // While searching, folders stay open: the arrows only move.
        assert_eq!(step(&rows, at("card").as_deref(), Move::Left, false), Step::Stay);
        assert_eq!(step(&rows, at("card art").as_deref(), Move::Right, false), Step::Stay);
        assert_eq!(step(&rows, at("card/a.toml").as_deref(), Move::Left, false), sel("card"));
    }

    #[test]
    fn an_empty_open_folder_has_nowhere_to_go() {
        let rows = vec![
            NavRow { path: "empty".into(), is_dir: true, depth: 0, open: true },
            NavRow { path: "set.toml".into(), is_dir: false, depth: 0, open: false },
        ];
        assert_eq!(step(&rows, Some(Path::new("empty")), Move::Right, true), Step::Stay);
    }
}
