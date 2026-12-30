//! The file tree in the left dock, and managing cards from it: a filter
//! box over every file (what it matches: [`super::tree_filter`]), "+" on
//! the card folder (and on `lore/` and every folder in it, New Lore
//! Page…, [`super::lore`]), and on each card and lore page (hover
//! buttons, or a right-click menu) Duplicate,
//! Rename (the file) and Delete (to the set's archive, [`super::archive`]). Other
//! files get Delete too, and art and part files Rename
//! ([`super::file_delete`]).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use card::Card;
use card::archive::Archive;
use card::archive_fixups::Change;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::archive_job::Commits;
use super::render::file_name;
use super::*;
use crate::theme;

/// What a folder's "+" (on the right of its row) makes, beside "New
/// Folder…". A folder gets a "+" with a variant here, a line in
/// [`PlusFolders`], its id in [`Plus::id`] and its items in [`Plus::items`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plus {
    Card,
    Lore,
    /// Any other folder under `lore/`, at any depth.
    LoreFolder,
    CreatureType,
    Keyword,
    ArtStyle,
    SetSymbol,
    /// A collection's `decks/` and every folder in it, in Constructed.
    Deck,
}

/// The folders with a "+" in the set, found once (each
/// name is looked up on the disk, `card` or an older set's `cards`) for
/// every row of a frame.
pub(super) struct PlusFolders {
    dirs: [(PathBuf, Plus); 6],
    lore: PathBuf,
}

impl PlusFolders {
    pub(super) fn of(root: &Path) -> Self {
        let lore = card::folders::lore_dir(root);
        PlusFolders {
            dirs: [
                (card::folders::cards_dir(root), Plus::Card),
                (lore.clone(), Plus::Lore),
                (card::folders::creature_types_dir(root), Plus::CreatureType),
                (card::folders::keywords_dir(root), Plus::Keyword),
                (card::folders::art_styles_dir(root), Plus::ArtStyle),
                (root.join(card::set_symbol::DIR), Plus::SetSymbol),
            ],
            lore,
        }
    }

    /// The "+" of the folder at `path`, if it has one.
    pub(super) fn plus(&self, path: &Path) -> Option<Plus> {
        self.dirs
            .iter()
            .find_map(|(dir, plus)| (dir == path).then_some(*plus))
            .or_else(|| path.starts_with(&self.lore).then_some(Plus::LoreFolder))
    }
}

/// A row's height in the tree (taller only while renaming shows why a
/// name can't be used).
pub(super) const TREE_ROW_HEIGHT: Pixels = px(24.);

/// What a "+" item does with its folder.
pub(super) type PlusAction = fn(&mut Workspace, PathBuf, &mut Window, &mut Context<Workspace>);

impl Plus {
    /// The button's element id.
    pub(super) fn id(self) -> &'static str {
        match self {
            Plus::Card => "tree-new-card",
            Plus::Lore => "tree-new-lore",
            Plus::LoreFolder => "tree-new-lore-in",
            Plus::CreatureType => "tree-new-creature-type",
            Plus::Keyword => "tree-new-keyword",
            Plus::ArtStyle => "tree-new-art-style",
            Plus::SetSymbol => "tree-new-set-symbol",
            Plus::Deck => "tree-new-deck",
        }
    }

    /// Its menu's items before New Folder…: each label and what it does.
    pub(super) fn items(self) -> Vec<(&'static str, PlusAction)> {
        let creature_type: (&'static str, PlusAction) =
            ("New Creature Type…", |this, _, window, cx| this.new_creature_type(window, cx));
        let lore_page_in: (&'static str, PlusAction) = ("New Lore Page…", Workspace::new_lore_page_in);
        match self {
            Plus::Card => vec![("New Card", Workspace::new_card_in)],
            Plus::Lore => vec![("New Lore Page…", |this, _, window, cx| this.new_lore_page(window, cx)), creature_type],
            Plus::LoreFolder => vec![lore_page_in],
            Plus::CreatureType => vec![creature_type, lore_page_in],
            Plus::Keyword => vec![("New Keyword…", Workspace::new_keyword_in)],
            Plus::Deck => vec![
                ("New Deck…", Workspace::new_deck_in_row),
                ("Paste Deck List…", Workspace::paste_deck_in_row),
                ("Import Deck…", Workspace::import_deck_in_row),
            ],
            // As Set ▸ Create New Art Style…: the page makes the file and opens it.
            Plus::ArtStyle => vec![("New Art Style…", |this, _, window, cx| this.open_art_styles(window, cx))],
            Plus::SetSymbol => vec![("Generate or Import Set Symbol…", |this, _, window, cx| {
                this.open_path(this.root(cx).join(crate::symbol_view::TAB_FILE), window, cx)
            })],
        }
    }
}

/// A row of a right-click menu before Copy Path: an item, or a line.
pub(super) enum MenuRow {
    Item(&'static str, PlusAction),
    Separator,
}

/// A folder's right-click menu: what its "+" makes (`kind`), New Folder…,
/// and Rename… and Move to Archive but on the set's own folders (`top`).
pub(super) fn folder_menu(kind: Option<Plus>, top: bool) -> Vec<MenuRow> {
    let mut rows: Vec<MenuRow> =
        kind.map(Plus::items).unwrap_or_default().into_iter().map(|(label, act)| MenuRow::Item(label, act)).collect();
    rows.push(MenuRow::Item("New Folder…", Workspace::new_folder));
    if !top {
        rows.push(MenuRow::Separator);
        rows.push(MenuRow::Item("Rename…", Workspace::start_rename));
        rows.push(MenuRow::Item("Move to Archive", Workspace::archive_folder));
    }
    rows
}

/// A lore page's right-click menu, as a card's: New Lore Page… in its
/// folder, Duplicate, Rename… and Move to Archive.
pub(super) fn lore_page_menu() -> Vec<MenuRow> {
    vec![
        MenuRow::Item("New Lore Page…", |this, path, window, cx| {
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            this.new_lore_page_in(folder, window, cx)
        }),
        MenuRow::Item("Duplicate", Workspace::duplicate_lore_page),
        MenuRow::Item("Rename…", Workspace::start_rename),
        MenuRow::Separator,
        MenuRow::Item("Move to Archive", Workspace::delete_file),
    ]
}

/// A small glyph for a file tree row.
/// `is_card`: [`files::is_card_file`], which its row has asked already.
pub(super) fn file_icon(path: &Path, is_dir: bool, is_card: bool, open: bool) -> &'static str {
    if is_dir {
        return if open { "▾" } else { "▸" };
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("toml") if is_card => "▤",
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
        // A copy lands in the set: never from behind a link nobody allowed.
        let result = card::links::check_take(&path).and_then(|()| std::fs::read_to_string(&path)).and_then(|text| {
            let name = Card::from_toml(&text)
                .map(|card| card.name)
                .unwrap_or_else(|_| file_name(&path).trim_end_matches(".toml").to_string());
            let name = format!("{name} Copy");
            let text = card::magic_set::without_ids(&files::set_string_field(&text, "name", &name));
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
    /// The tree's own rows, borrowed, while nothing is hidden.
    pub(super) fn visible_entries(&self, query: Option<&tree_filter::Query>) -> (Cow<'_, [Entry]>, Option<usize>) {
        let hidden = &self.hidden_cards;
        match query {
            None if hidden.is_empty() => (Cow::Borrowed(&self.entries), None),
            None => (self.entries.iter().filter(|entry| !hidden.contains(&entry.path)).cloned().collect(), None),
            Some(query) => {
                let (rows, count) = self.search.rows(query, hidden);
                (Cow::Owned(rows), Some(count))
            }
        }
    }

    /// Makes the tree's list `len` rows long without moving its scroll
    /// position (as `cards_view::grid::resize_rows`: rows added or taken
    /// away at the end), every row to be measured again as it next shows.
    /// The rows not drawn yet count as [`TREE_ROW_HEIGHT`] each, so
    /// scrolling to one far down lands on it.
    pub(super) fn sync_tree_list(&self, len: usize) {
        let list = &self.tree_list;
        let old = list.item_count();
        if len > old {
            list.splice(old..old, len - old);
        } else if len < old {
            list.splice(len..old, 0);
        }
        let _ = list.clone().with_uniform_item_height(TREE_ROW_HEIGHT);
    }

    /// The tree in the left dock: its own view ([`super::file_tree_view`]),
    /// drawn from its last frame unless something it shows changed.
    pub(super) fn render_file_tree(&self) -> impl IntoElement {
        self.tree_view.clone().cached(StyleRefinement::default().w(px(self.widths.left)).flex_none().h_full())
    }

    /// Asks for the tree to be drawn again once this frame is done: for what
    /// changes it while the workspace draws (a notify then is dropped).
    pub(super) fn redraw_tree(&self, cx: &mut Context<Self>) {
        let tree = self.tree_view.clone();
        cx.defer(move |cx| tree.update(cx, |_, cx| cx.notify()));
    }

    /// What [`super::file_tree_view`] draws: the heading, the search box,
    /// the card filters, the rows and the archive's footer.
    pub(super) fn render_tree_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let root = self.root(cx);
        let set_file = root.join(files::SET_FILE);
        let cards_dir = card::folders::cards_dir(&root);
        let keywords_dir = card::folders::keywords_dir(&root);
        let active_path = self.active_tree_path(cx);
        let query = self.filter_query(cx);
        let (entries, matches) = self.project_rows(query.as_ref());
        let card_counts = {
            let state = self.filters.read(cx);
            (!state.filter().active_groups().is_empty()).then(|| state.counts())
        };
        let frame = std::rc::Rc::new(super::file_tree_row::TreeFrame {
            rows: entries.into_owned(),
            root: root.clone(),
            set_file,
            cards_dir,
            keywords_dir,
            plus_folders: PlusFolders::of(&root),
            active_path,
            query,
            card_counts,
            // The folder a dragged row would drop into, and its rows.
            drop_target: self.drop_target.clone().filter(|_| cx.has_active_drag()),
        });
        let no_rows = frame.rows.is_empty();
        self.sync_tree_list(frame.rows.len());
        let rows = list(self.tree_list.clone(), {
            let frame = frame.clone();
            cx.processor(move |this, ix, window, cx| this.render_tree_row(&frame, ix, window, cx))
        });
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
                    .debug_selector(|| "tree-heading".into())
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .justify_between()
                    .child(
                        div()
                            .debug_selector(|| format!("tree-title-{}", self.kind().title()))
                            .child(self.kind().title()),
                    )
                    .when(self.is_constructed(), |el| el.child(self.render_new_collection(cx)))
                    .when(self.limited.is_some(), |el| el.child(self.render_add_set(cx)))
                    .when(self.is_set_editor(), |el| {
                        el.child(
                            div()
                                .id("tree-filter-toggle")
                                .debug_selector(|| "tree-filter-toggle".into())
                                .cursor_pointer()
                                .hover(|el| el.text_color(colors.text))
                                .when(self.tree_filters_open || card_counts.is_some(), |el| {
                                    el.text_color(colors.text_accent)
                                })
                                .child(if self.tree_filters_open { "Card filters ▴" } else { "Card filters ▾" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.tree_filters_open = !this.tree_filters_open;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .debug_selector(|| "tree-search".into())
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
                                    // The card filter: a collection's is in its Cards overview.
                                    .when(self.is_set_editor(), |el| el.child(self.filter_button(cx))),
                            ),
                        ),
                    ),
            )
            .when(self.tree_filters_open, |el| {
                el.child(
                    div()
                        .id("tree-filter-scroll")
                        .max_h(relative(0.45))
                        .min_h_0()
                        .overflow_y_scroll()
                        .border_b_1()
                        .border_color(colors.border_variant)
                        .child(crate::filter_bar::sidebar(&self.filters, cx)),
                )
            })
            .child(
                // Only the rows in view are laid out and drawn (the list's),
                // so a folder of hundreds of cards costs a frame no more
                // than one of a few.
                self.tree_key_handlers(div().id("file-tree"), cx)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .map(|el| match no_rows {
                        true => el.py_1(),
                        false => el.child(rows.flex_1().py_1()),
                    })
                    .when(matches == Some(0), |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("No files match"),
                        )
                    })
                    .when(self.is_constructed() && self.collections().is_empty(), |el| {
                        el.child(self.render_no_collections(cx))
                    })
                    .when(self.limited.is_some() && self.limited_sets().is_empty(), |el| {
                        el.child(self.render_no_sets(cx))
                    }),
            )
            // Limited archives nothing: a set's archive is in its editor.
            .children((self.kind() != WorkspaceKind::Limited).then(|| {
                div()
                    .id("tree-archive")
                    .debug_selector(|| "tree-archive".into())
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
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuRow, Plus, PlusFolders, folder_menu, lore_page_menu};

    fn labels(rows: Vec<MenuRow>) -> Vec<&'static str> {
        rows.into_iter()
            .map(|row| match row {
                MenuRow::Item(label, _) => label,
                MenuRow::Separator => "-",
            })
            .collect()
    }

    #[test]
    fn the_card_lore_keyword_and_art_style_folders_have_a_plus() {
        let root = std::path::Path::new("/set");
        assert_eq!(PlusFolders::of(root).plus(&root.join("card")), Some(Plus::Card));
        assert_eq!(PlusFolders::of(root).plus(&root.join("lore")), Some(Plus::Lore));
        assert_eq!(PlusFolders::of(root).plus(&root.join("keywords")), Some(Plus::Keyword));
        assert_eq!(PlusFolders::of(root).plus(&root.join("art styles")), Some(Plus::ArtStyle));
        assert_eq!(PlusFolders::of(root).plus(&root.join("template/set-symbol")), Some(Plus::SetSymbol));
        assert_eq!(PlusFolders::of(root).plus(&root.join("lore/creature types")), Some(Plus::CreatureType));
        assert_eq!(Plus::ArtStyle.items()[0].0, "New Art Style…");
        assert_eq!(PlusFolders::of(root).plus(&root.join("card art")), None);
    }

    #[test]
    fn every_folder_under_lore_has_a_plus_making_a_page_there() {
        let root = std::path::Path::new("/set");
        for folder in ["lore/places", "lore/characters", "lore/gods/old ones", "lore/creature types/giants"] {
            assert_eq!(PlusFolders::of(root).plus(&root.join(folder)), Some(Plus::LoreFolder), "{folder}");
        }
        let items = |kind: Plus| kind.items().into_iter().map(|(label, _)| label).collect::<Vec<_>>();
        assert_eq!(items(Plus::LoreFolder), ["New Lore Page…"]);
        assert_eq!(items(Plus::CreatureType), ["New Creature Type…", "New Lore Page…"]);
        assert_eq!(items(Plus::Lore), ["New Lore Page…", "New Creature Type…"]);
    }

    #[test]
    fn lore_pages_and_folders_have_right_click_menus_as_cards() {
        assert_eq!(labels(lore_page_menu()), ["New Lore Page…", "Duplicate", "Rename…", "-", "Move to Archive"]);
        assert_eq!(
            labels(folder_menu(Some(Plus::LoreFolder), false)),
            ["New Lore Page…", "New Folder…", "-", "Rename…", "Move to Archive"]
        );
        assert_eq!(
            labels(folder_menu(Some(Plus::CreatureType), false)),
            ["New Creature Type…", "New Lore Page…", "New Folder…", "-", "Rename…", "Move to Archive"]
        );
        assert_eq!(
            labels(folder_menu(Some(Plus::Lore), true)),
            ["New Lore Page…", "New Creature Type…", "New Folder…"]
        );
    }
}
