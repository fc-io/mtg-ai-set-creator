//! The file tree in the left dock, and managing cards from it: a filter
//! box over every file (what it matches: [`super::tree_filter`]), "+" on
//! the card folder (and on `lore/`, New Lore Page…, [`super::lore`]),
//! and on each card (hover buttons, or a right-click menu) Duplicate,
//! Rename (the file) and Delete (to the set's archive, [`super::archive`]). Other
//! files get Delete too, and art and part files Rename
//! ([`super::file_delete`]).

use std::path::{Path, PathBuf};

use card::Card;
use card::archive::Archive;
use card::archive_fixups::Change;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::archive_job::Commits;
use super::render::file_name;
use super::*;
use crate::theme;

/// What a folder's "+" (on the right of its row) makes, beside "New
/// Folder…". A folder gets a "+" with a variant here, a line in
/// [`Plus::of`], its id in [`Plus::id`] and its items in [`Plus::items`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plus {
    Card,
    Lore,
    CreatureType,
    Keyword,
    ArtStyle,
}

/// What a "+" item does with its folder.
type PlusAction = fn(&mut Workspace, PathBuf, &mut Window, &mut Context<Workspace>);

impl Plus {
    /// The "+" of the folder at `path` in the set at `root`, if it has one.
    pub(super) fn of(root: &Path, path: &Path) -> Option<Plus> {
        [
            (card::folders::cards_dir(root), Plus::Card),
            (card::folders::lore_dir(root), Plus::Lore),
            (card::folders::creature_types_dir(root), Plus::CreatureType),
            (card::folders::keywords_dir(root), Plus::Keyword),
            (card::folders::art_styles_dir(root), Plus::ArtStyle),
        ]
        .into_iter()
        .find_map(|(dir, plus)| (dir == path).then_some(plus))
    }

    /// The button's element id.
    fn id(self) -> &'static str {
        match self {
            Plus::Card => "tree-new-card",
            Plus::Lore => "tree-new-lore",
            Plus::CreatureType => "tree-new-creature-type",
            Plus::Keyword => "tree-new-keyword",
            Plus::ArtStyle => "tree-new-art-style",
        }
    }

    /// Its menu's items before New Folder…: each label and what it does.
    pub(super) fn items(self) -> Vec<(&'static str, PlusAction)> {
        let creature_type: (&'static str, PlusAction) =
            ("New Creature Type…", |this, _, window, cx| this.new_creature_type(window, cx));
        match self {
            Plus::Card => vec![("New Card", Workspace::new_card_in)],
            Plus::Lore => vec![("New Lore Page…", |this, _, window, cx| this.new_lore_page(window, cx)), creature_type],
            Plus::CreatureType => vec![creature_type],
            Plus::Keyword => vec![("New Keyword…", Workspace::new_keyword_in)],
            // As Set ▸ Create New Art Style…: the page makes the file and opens it.
            Plus::ArtStyle => vec![("New Art Style…", |this, _, window, cx| this.open_art_styles(window, cx))],
        }
    }
}

/// A small glyph for a file tree row.
fn file_icon(path: &Path, is_dir: bool, open: bool) -> &'static str {
    if is_dir {
        return if open { "▾" } else { "▸" };
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("toml") if files::is_card_file(path) => "▤",
        Some("toml") if card::keywords::files::is_keyword_file(path) => "✦",
        Some("toml") => "⚙",
        Some("md" | "markdown") => "¶",
        Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "svg") => "◩",
        _ => "·",
    }
}

/// Moves `path` to the Trash (from the archive only). On macOS through NSFileManager, which needs
/// no permission to script Finder (the `trash` crate's default asks for
/// one, and waits on it).
pub(super) fn move_to_trash(path: &Path) -> Result<(), trash::Error> {
    #[allow(unused_mut)]
    let mut trash = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos as _};
        trash.set_delete_method(DeleteMethod::NsFileManager);
    }
    trash.delete(path)
}

/// The filter box, which redraws the tree as it changes.
pub(super) fn new_filter(window: &mut Window, cx: &mut Context<Workspace>) -> (Entity<InputState>, Subscription) {
    let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search").clean_on_escape());
    let subscription = cx.subscribe_in(&filter, window, |this, _, event: &InputEvent, _, cx| {
        if let InputEvent::Change = event {
            this.search_changed(cx);
        }
    });
    (filter, subscription)
}

impl Workspace {
    /// A tree row's path on the clipboard: the full path, or relative to
    /// the set with `/` (`card/serra_angel.toml`).
    pub(super) fn copy_tree_path(&mut self, path: &Path, relative: bool, cx: &mut Context<Self>) {
        let text = match relative {
            true => card::paths::rel(&self.root(cx), path),
            false => path.display().to_string(), // slash-ok: the OS's own full path, to paste into its shell
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.notice = Some(format!("Copied {text}").into());
        cx.notify();
    }

    /// Makes a card from the template, with the next collector number, and
    /// opens it in the TOML view.
    pub(super) fn new_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = card::folders::cards_dir(&self.root(cx));
        self.new_card_in(dir, window, cx);
    }

    /// [`Self::new_card`] in `dir`: the card folder or a subfolder of it.
    pub(super) fn new_card_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let path = files::new_card_path_in(&root, &dir, "New Card");
        let text = files::card_template(&root, "New Card", &files::next_collector_number(&root));
        match files::atomic_write(&path, &text) {
            Ok(()) => {
                self.refresh_entries_from(cx);
                self.open_path(path, window, cx);
                if let Some(tab) = self.active_card_tab().cloned() {
                    tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
                }
            }
            Err(err) => self.notice = Some(format!("Couldn't create a card: {err}").into()),
        }
        cx.notify();
    }

    /// Copies the card at `path` as "<name> Copy" with the next collector
    /// number, and opens the copy.
    pub(super) fn duplicate_card(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let result = std::fs::read_to_string(&path).and_then(|text| {
            let name = Card::from_toml(&text)
                .map(|card| card.name)
                .unwrap_or_else(|_| file_name(&path).trim_end_matches(".toml").to_string());
            let name = format!("{name} Copy");
            let text = files::set_string_field(&text, "name", &name);
            let text = files::set_string_field(&text, "collector_number", &files::next_collector_number(&root));
            let copy = files::new_card_path(&root, &name);
            files::atomic_write(&copy, &text)?;
            Ok(copy)
        });
        match result {
            Ok(copy) => {
                self.refresh_entries_from(cx);
                self.open_path(copy, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't duplicate: {err}").into()),
        }
        cx.notify();
    }

    /// Shows an input in place of `path`'s row to rename the file.
    pub(super) fn start_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let stem = if files::is_card_file(&path) {
            file_name(&path).trim_end_matches(".toml").to_string()
        } else if path.is_dir() {
            file_name(&path).to_string()
        } else {
            path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(stem));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.finish_rename(true, window, cx),
            InputEvent::Blur => this.finish_rename(false, window, cx),
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.renaming = Some((path, input, subscription));
        cx.notify();
    }

    /// Renames the file to the input's text (as a file name: lowercase,
    /// underscores) if `commit`, and closes the input.
    fn finish_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, input, _)) = self.renaming.take() else { return };
        let new_name = input.read(cx).value().to_string();
        if commit && path.is_dir() {
            self.rename_folder(&path, &new_name, window, cx);
        } else if commit && card::keywords::files::is_keyword_file(&path) {
            self.rename_keyword_file(&path, &new_name, window, cx);
        } else if commit && card::art_styles::is_style_file(&path) {
            self.rename_art_style_file(&path, &new_name, window, cx);
        } else if commit && !new_name.trim().is_empty() && !files::is_card_file(&path) {
            self.rename_project_file(&path, &new_name, window, cx);
        } else if commit && !new_name.trim().is_empty() {
            for tab in self.card_tabs_for(&path, cx) {
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
            let root = self.root(cx);
            let before = card::card_ids::ids(&root);
            match files::rename_card_file(&path, &new_name) {
                Ok(to) => {
                    for tab in self.all_items() {
                        if let TabItem::Card(tab) = tab
                            && tab.read(cx).path() == path
                        {
                            tab.update(cx, |tab, _| tab.set_path(to.clone()));
                        }
                    }
                    self.notice = Some(format!("Renamed to {}", file_name(&to)).into());
                    // The print runs follow the ids that changed (the card's,
                    // and any whose file name it now shares or freed).
                    let renames =
                        card::card_ids::changes(&before, &card::card_ids::ids(&root), &[(path.clone(), to.clone())]);
                    // Review threads follow too (`card::reviews`).
                    card::reviews::follow_ids(&root, &renames);
                    for (from, to) in renames {
                        self.runs_renamed(&from, &to, window, cx);
                    }
                }
                Err(err) => self.notice = Some(format!("Couldn't rename: {err}").into()),
            }
        }
        self.refresh_entries_from(cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Moves the card to the archive with its art versions and part
    /// overrides (`card::card_bundle`), as one entry; asks first, listing
    /// what goes, when there is more than the card. What goes with it is
    /// worked out in the background (it reads every card).
    pub(super) fn delete_card(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let texts = self.open_texts(cx);
        let bundle = cx.background_spawn({
            let path = path.clone();
            async move { card::archive_fixups::card_with(&root, &path, &texts) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let (card, with) = bundle.await;
            this.update_in(cx, |this, window, cx| this.confirm_archive_card(path, card, with, window, cx)).ok();
        })
        .detach();
    }

    fn confirm_archive_card(
        &mut self,
        path: PathBuf,
        card: Option<Card>,
        with: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if with.is_empty() {
            self.archive_card(path, with, window, cx);
            return;
        }
        let name = card.map(|card| card.name).unwrap_or_else(|| file_name(&path).to_string());
        let detail = format!(
            "Goes to the archive: {}.\n\n{}\n\nRestoring it from Set ▸ Archive… brings it all back together.",
            card::card_bundle::describe(&with),
            with.join("\n")
        );
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Move {name} to the archive?"),
            Some(&detail),
            &["Move to Archive", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() == Some(0) {
                this.update_in(cx, |this, window, cx| this.archive_card(path, with, window, cx)).ok();
            }
        })
        .detach();
    }

    /// Closes the card's tabs (and those of the files `with` it) and moves
    /// them to the archive as one entry, taking the card out of every print
    /// run (which restoring undoes); a history commit. In the background,
    /// after the archive job running ([`Self::run_archive_job`]).
    fn archive_card(&mut self, path: PathBuf, with: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.when_archive_free(move |this, window, cx| this.archive_card_now(path, with, window, cx), window, cx);
    }

    fn archive_card_now(&mut self, path: PathBuf, with: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let Some(rel) = super::archive::relative(&root, &path) else { return };
        let parts = with.iter().any(|file| file.starts_with(card::card_parts::PARTS_DIR));
        let what = card::card_bundle::describe(&with);
        let texts = self.open_texts(cx);
        self.close_path(&path, window, cx);
        for file in &with {
            self.close_path(&root.join(file), window, cx);
        }
        let work = {
            let (root, path, rel) = (root.clone(), path.clone(), rel.clone());
            move || {
                let id = card::card_ids::id_of(&root, &path)
                    .unwrap_or_else(|| file_name(&path).trim_end_matches(".toml").to_string());
                let name = texts.get(&path).and_then(|text| Card::from_toml(&text).ok()).map(|card| card.name);
                let change = Change::RemoveCards(vec![id]);
                let fixups = change.fixups(&root, &texts);
                Archive::new(&root).archive_with(&rel, with, name, fixups.clone())?;
                let unwritten = card::archive_fixups::write(&root, &fixups).err();
                Ok(((change, fixups, unwritten), format!("Archive {rel}")))
            }
        };
        self.run_archive_job(
            format!("Moving {} to the archive…", file_name(&path)),
            Commits::Yes,
            work,
            move |this, result, window, cx| {
                let (change, fixups, unwritten) = match result {
                    Ok(done) => done,
                    Err(err) => {
                        this.notice = Some(format!("Couldn't delete: {err:#}").into());
                        return;
                    }
                };
                if parts {
                    card_render::invalidate_template(&root);
                }
                // The runs open in tabs (one edited meanwhile keeps the edit).
                this.sync_fixed_tabs(&root, &fixups, |fixup, now| change.redo(fixup, now), window, cx);
                this.notice = Some(match unwritten {
                    Some(err) => format!("Moved {} to the archive, but {err:#}", file_name(&path)).into(),
                    None if what == "the card" => {
                        format!("Moved {} to the archive (Set ▸ Archive…)", file_name(&path)).into()
                    }
                    None => format!("Moved {} to the archive: {what} (Set ▸ Archive…)", file_name(&path)).into(),
                });
            },
            window,
            cx,
        );
    }

    /// The filter's query, `None` while it is empty.
    pub(super) fn filter_query(&self, cx: &App) -> Option<tree_filter::Query> {
        tree_filter::Query::parse(&self.filter.read(cx).value())
    }

    /// The rows to show and, while searching, how many files match: the
    /// tree, or the matching files and the folders they are in, open;
    /// either without the cards the card filter hides.
    pub(super) fn visible_entries(&self, query: Option<&tree_filter::Query>, cx: &App) -> (Vec<Entry>, Option<usize>) {
        let hidden = self.search.hidden_cards(self.filters.read(cx).filter());
        match query {
            None => (self.entries.iter().filter(|entry| !hidden.contains(&entry.path)).cloned().collect(), None),
            Some(query) => {
                let (rows, count) = self.search.rows(query, &hidden);
                (rows, Some(count))
            }
        }
    }

    pub(super) fn render_file_tree(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let tree_focused = self.tree_focus.is_focused(window);
        let root = self.root(cx);
        let set_file = root.join(files::SET_FILE);
        let cards_dir = card::folders::cards_dir(&root);
        let lore_dir = card::folders::lore_dir(&root);
        let keywords_dir = card::folders::keywords_dir(&root);
        let active_path = self.active_tree_path(cx);
        let query = self.filter_query(cx);
        let filtering = query.is_some();
        let (entries, matches) = self.visible_entries(query.as_ref(), cx);
        let card_counts = {
            let state = self.filters.read(cx);
            (!state.filter().active_groups().is_empty()).then(|| state.counts())
        };
        let workspace = cx.entity().downgrade();
        // The tree shows file names; a card's names in a set in another
        // language are its row's tooltip (`crate::card_names`).
        let names_tips: Vec<Option<SharedString>> = {
            let set = &self.project.read(cx).set;
            let card = |entry: &Entry| {
                (!entry.is_dir && files::is_card_file(&entry.path)).then(|| self.search.card(&entry.path)).flatten()
            };
            entries
                .iter()
                .map(|entry| {
                    card(entry).and_then(|card| crate::card_names::both_names(set, card)).map(SharedString::from)
                })
                .collect()
        };
        // The folder a dragged row would drop into, and its rows.
        let drop_target = self.drop_target.clone().filter(|_| cx.has_active_drag());
        // "+" on the card folder, `lore/`, `lore/creature types/`, `keywords/`
        // and `art styles/`: what to make there ([`Plus`]).
        let plus_menu = |ix: usize, kind: Plus, folder: PathBuf| {
            let workspace = workspace.clone();
            div()
                .flex_none()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Button::new((kind.id(), ix)).ghost().xsmall().label("+").dropdown_menu(move |menu, _, _| {
                    let item = |label: &'static str, act: PlusAction| {
                        let (workspace, folder) = (workspace.clone(), folder.clone());
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            workspace.update(cx, |this, cx| act(this, folder.clone(), window, cx)).ok();
                        })
                    };
                    let menu = kind.items().into_iter().fold(menu, |menu, (label, act)| menu.item(item(label, act)));
                    menu.item(item("New Folder…", Workspace::new_folder))
                }))
        };
        let icon_button = |id: (&'static str, usize), glyph: &'static str| {
            div()
                .id(id)
                .size(px(18.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.text))
                .cursor_pointer()
                .child(glyph)
        };
        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                let open = filtering || self.expanded.contains(&entry.path);
                let selected = active_path.as_deref() == Some(entry.path.as_path());
                // The keys' row: an outline, apart from the active tab's
                // highlight (dimmer while the tree hasn't the keys).
                let key_selected = self.tree_selected.as_deref() == Some(entry.path.as_path());
                let path = entry.path.clone();
                if let Some(v) = super::set_views::Virtual::of(&root, &path) {
                    return self.render_virtual_row(ix, v, path, selected, key_selected, tree_focused, cx);
                }
                let is_dir = entry.is_dir;
                let is_set_file = path == set_file;
                let is_card = !is_dir && files::is_card_file(&path);
                let flag: Option<SharedString> =
                    is_card.then(|| self.search.flag(&path)).flatten().map(|note| SharedString::from(note.to_string()));
                let flagged = flag.is_some();
                let names_tip = names_tips[ix].clone();
                let is_cards_dir = path == cards_dir;
                let is_lore_dir = path == lore_dir;
                let plus = Plus::of(&root, &path);
                let in_keywords = is_dir && path.starts_with(&keywords_dir);
                let top_folder = is_dir && tree_moves::is_top_folder(&root, &path);
                let in_cards = is_dir && path.starts_with(&cards_dir);
                // What may be dragged: anything in a folder of the set but
                // the top-level folders themselves.
                let movable = !is_set_file && path.parent() != Some(root.as_path()) && !top_folder;
                let is_drop_target = drop_target.as_deref() == Some(path.as_path());
                let in_drop_target = drop_target.as_deref().is_some_and(|target| path.parent() == Some(target));
                let deletable = !is_dir && !is_card && file_delete::can_delete(&root, &path);
                let renamable = deletable
                    && (file_delete::is_art_or_part(&root, &path)
                        || card::lore::is_page(&root, &path)
                        || card::keywords::files::is_keyword_file(&path)
                        || card::art_styles::is_style_file(&path));
                let is_style = deletable && card::art_styles::is_style_file(&path);
                let renaming = self
                    .renaming
                    .as_ref()
                    .filter(|(renamed, _, _)| *renamed == path)
                    .map(|(_, input, _)| input.clone());
                let label = match renaming {
                    Some(input) => div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&input).small())
                        .into_any_element(),
                    None => {
                        let name = file_name(&entry.path);
                        let ranges = query.as_ref().map(|q| tree_filter::highlights(&name, q)).unwrap_or_default();
                        let highlight = HighlightStyle {
                            color: Some(colors.text_accent),
                            font_weight: Some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        };
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(StyledText::new(name).with_highlights(ranges.into_iter().map(|r| (r, highlight))))
                            .into_any_element()
                    }
                };
                let row = div()
                    .id(("tree-row", ix))
                    .group("tree-row")
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .h(px(24.))
                    .pl(px(10. + entry.depth as f32 * 14.))
                    .pr_1()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(if selected { colors.text } else { colors.text_muted })
                    .when(selected, |el| {
                        el.bg(colors.ghost_element_selected)
                            .border_l_2()
                            .border_color(colors.border_focused)
                    })
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .when(in_drop_target, |el| el.bg(colors.ghost_element_hover))
                    .when(is_drop_target, |el| el.bg(colors.ghost_element_active).text_color(colors.text))
                    .when(movable, |el| {
                        let dragged = tree_moves::DraggedPath { path: path.clone(), is_dir, offset: Point::default() };
                        el.on_drag(dragged, |dragged, offset, _, cx| {
                            cx.new(|_| tree_moves::DraggedPath { offset, ..dragged.clone() })
                        })
                    })
                    .on_drag_move(cx.listener({
                        let path = path.clone();
                        move |this, event: &DragMoveEvent<tree_moves::DraggedPath>, _, cx| {
                            if event.bounds.contains(&event.event.position) {
                                this.drag_over_row(&path, is_dir, cx);
                            }
                        }
                    }))
                    .on_drop(cx.listener({
                        let path = path.clone();
                        move |this, dragged: &tree_moves::DraggedPath, window, cx| {
                            this.drop_on_row(dragged, &path, is_dir, window, cx)
                        }
                    }))
                    .when_some(names_tip, |el, tip| {
                        el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    })
                    .when(is_card, |el| {
                        let path = path.clone();
                        el.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                            if *hovered {
                                this.prefetch_card(&path, window, cx);
                            }
                        }))
                    })
                    .when(key_selected, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .border_1()
                                .border_color(if tree_focused { colors.border_focused } else { colors.border_variant }),
                        )
                    })
                    .on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, window, cx| {
                            this.tree_selected = Some(path.clone());
                            if is_dir {
                                this.toggle_expanded(path.clone(), cx);
                            } else {
                                this.open_path(path.clone(), window, cx);
                            }
                        }
                    }))
                    .child(
                        div()
                            .w(px(12.))
                            .flex_none()
                            .text_color(colors.icon_muted)
                            .child(file_icon(&entry.path, is_dir, open)),
                    )
                    .child(label)
                    .when_some(flag, |el, note| {
                        let tip: SharedString = match note.trim() {
                            "" => "Flagged for review".into(),
                            note => format!("Flagged for review · {note}").into(),
                        };
                        el.child(
                            div()
                                .id(("tree-flag", ix))
                                .flex_none()
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .child(crate::icons::flag(px(11.))),
                        )
                    })
                    .when_some(card_counts.filter(|_| is_cards_dir), |el, (shown, total)| {
                        el.child(
                            div()
                                .flex_none()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_accent)
                                .child(format!("{shown} of {total}")),
                        )
                    })
                    .when_some(plus.filter(|_| is_dir), |el, kind| el.child(plus_menu(ix, kind, path.clone())))
                    .when(is_card, |el| {
                        let (dup, ren, del) = (path.clone(), path.clone(), path.clone());
                        // Over the end of the name, shown on hover.
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .h_full()
                                .pl_1()
                                .pr_1()
                                .items_center()
                                .bg(colors.panel_background)
                                .flex()
                                .flex_row()
                                .invisible()
                                .group_hover("tree-row", |el| el.visible())
                                .child(
                                    icon_button(("tree-duplicate", ix), "⧉").on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.duplicate_card(dup.clone(), window, cx)
                                        },
                                    )),
                                )
                                .child(icon_button(("tree-rename", ix), "✎").on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.start_rename(ren.clone(), window, cx)
                                    }),
                                ))
                                .child(icon_button(("tree-delete", ix), "🗑").on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.delete_card(del.clone(), window, cx)
                                    }),
                                )),
                        )
                    })
                    .when(deletable, |el| {
                        let (dup, ren, del) = (path.clone(), path.clone(), path.clone());
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .h_full()
                                .pl_1()
                                .pr_1()
                                .items_center()
                                .bg(colors.panel_background)
                                .flex()
                                .flex_row()
                                .invisible()
                                .group_hover("tree-row", |el| el.visible())
                                .when(is_style, |el| {
                                    el.child(icon_button(("tree-duplicate", ix), "⧉").on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.duplicate_art_style_file(dup.clone(), window, cx)
                                        },
                                    )))
                                })
                                .when(renamable, |el| {
                                    el.child(icon_button(("tree-rename", ix), "✎").on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.start_rename(ren.clone(), window, cx)
                                        },
                                    )))
                                })
                                .child(icon_button(("tree-delete", ix), "🗑").on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.delete_file(del.clone(), window, cx)
                                    },
                                ))),
                        )
                    });
                let workspace = workspace.clone();
                row.context_menu(move |menu, _, _| {
                    // Every real file and folder: its path, to paste into a
                    // terminal, git or a message.
                    let copy = |label: &'static str, relative: bool| {
                        let (workspace, path) = (workspace.clone(), path.clone());
                        PopupMenuItem::new(label).on_click(move |_, _, cx| {
                            workspace.update(cx, |this, cx| this.copy_tree_path(&path, relative, cx)).ok();
                        })
                    };
                    let copies = |menu: PopupMenu| {
                        menu.item(PopupMenuItem::separator())
                            .item(copy("Copy Path", false))
                            .item(copy("Copy Relative Path", true))
                    };
                    let item = |label: &'static str, act: fn(&mut Workspace, PathBuf, &mut Window, &mut Context<Workspace>)| {
                        let workspace = workspace.clone();
                        let path = path.clone();
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            workspace
                                .update(cx, |this, cx| act(this, path.clone(), window, cx))
                                .ok();
                        })
                    };
                    if is_dir {
                        let menu = match (in_cards, is_lore_dir, in_keywords) {
                            (true, _, _) => menu.item(item("New Card", Workspace::new_card_in)),
                            (_, true, _) => menu
                                .item(item("New Lore Page…", |this, _, window, cx| this.new_lore_page(window, cx)))
                                .item(item("New Creature Type…", |this, _, window, cx| {
                                    this.new_creature_type(window, cx)
                                })),
                            (_, _, true) => menu.item(item("New Keyword…", Workspace::new_keyword_in)),
                            _ => menu,
                        };
                        let menu = menu.item(item("New Folder…", Workspace::new_folder));
                        if top_folder {
                            return copies(menu);
                        }
                        return copies(
                            menu.item(PopupMenuItem::separator())
                                .item(item("Rename…", Workspace::start_rename))
                                .item(item("Move to Archive", Workspace::archive_folder)),
                        );
                    }
                    if deletable {
                        let menu =
                            if is_style { menu.item(item("Duplicate", Workspace::duplicate_art_style_file)) } else { menu };
                        let menu = if renamable { menu.item(item("Rename…", Workspace::start_rename)) } else { menu };
                        return copies(menu.item(item("Move to Archive", Workspace::delete_file)));
                    }
                    if !is_card {
                        // set.toml: nothing but its path.
                        return menu
                            .item(copy("Copy Path", false))
                            .item(copy("Copy Relative Path", true));
                    }
                    let menu = menu.item(item("New Card", |this, _, window, cx| this.new_card(window, cx)));
                    let flag_item = match flagged {
                        false => item("Flag for Review…", |this, path, window, cx| {
                            this.flag_for_review(vec![path], window, cx)
                        }),
                        true => item("Clear Flag", |this, path, window, cx| this.set_flags(&[path], None, window, cx)),
                    };
                    let menu = menu
                        .item(item("Duplicate", Workspace::duplicate_card))
                        .item(item("Rename…", Workspace::start_rename))
                        .item(item("Export as PNG", Workspace::export_card_image))
                        .item(PopupMenuItem::separator())
                        .item(flag_item);
                    copies(menu.item(PopupMenuItem::separator()).item(item("Move to Archive", Workspace::delete_card)))
                })
                .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .w(px(self.widths.left))
            .flex_none()
            .h_full()
            .bg(colors.panel_background)
            .border_r_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child("PROJECT"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1p5()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.filter).small().cleanable(true).prefix(self.search_icon(cx)).suffix(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .when_some(matches, |el, count| {
                                        el.child(
                                            div()
                                                .text_size(theme::TEXT_UI_SM_SIZE)
                                                .text_color(colors.text_placeholder)
                                                .child(count.to_string()),
                                        )
                                    })
                                    .child(self.filter_button(cx)),
                            ),
                        ),
                    ),
            )
            .child(
                self.tree_key_handlers(div().id("file-tree"), cx)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.tree_scroll)
                    .py_1()
                    .children(rows)
                    .when(matches == Some(0), |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("No files match"),
                        )
                    }),
            )
            .child(
                div()
                    .id("tree-archive")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h(px(28.))
                    .px_3()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.open_archive(window, cx)))
                    .child("🗄 Archive")
                    .child(div().flex_1())
                    .when(self.archive_count > 0, |el| {
                        el.child(div().text_color(colors.text_placeholder).child(self.archive_count.to_string()))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::Plus;

    #[test]
    fn the_card_lore_keyword_and_art_style_folders_have_a_plus() {
        let root = std::path::Path::new("/set");
        assert_eq!(Plus::of(root, &root.join("card")), Some(Plus::Card));
        assert_eq!(Plus::of(root, &root.join("lore")), Some(Plus::Lore));
        assert_eq!(Plus::of(root, &root.join("keywords")), Some(Plus::Keyword));
        assert_eq!(Plus::of(root, &root.join("art styles")), Some(Plus::ArtStyle));
        assert_eq!(Plus::of(root, &root.join("lore/creature types")), Some(Plus::CreatureType));
        assert_eq!(Plus::ArtStyle.items()[0].0, "New Art Style…");
        assert_eq!(Plus::of(root, &root.join("card art")), None);
        assert_eq!(Plus::of(root, &root.join("lore/places")), None);
    }
}
