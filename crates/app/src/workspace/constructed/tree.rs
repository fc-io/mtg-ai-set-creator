//! Constructed's tree, in the editor's sidebar: a folder per collection, and
//! in it its Cards and Collection overviews, its `format.toml` and its `decks/` with a row
//! per deck, by the deck's name, its colors and its count, in folders of
//! any depth. `decks/` and its folders have the "+", right-click menu,
//! field and drags of a set's folders ([`super::folders`]). The rows are the editor's
//! ([`Workspace::tree_row_base`]), their search is the editor's index
//! ([`tree_filter::Index`]). A card dragged from a card overview onto a
//! deck's row is one copy more in its main deck, and cards dragged from
//! another deck's preview are copied to their sections.

use card::decks::{Part, Slot};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

use super::super::file_tree::{MenuRow, Plus, folder_menu};
use super::super::file_tree_row::{TreeFrame, tree_flag};
use super::super::render::file_name;
use super::transfer::transfer_menus;
use super::*;
use crate::deck_view::area::{Drag as DeckDrag, PoolDrag};
use crate::theme;

fn game_icon_color(path: &Path, colors: theme::ThemeColors) -> gpui_kit::Hsla {
    if path.ends_with(super::games::GAMES) { colors.error } else { colors.icon_muted }
}

/// The library's rows: each collection's folder and, where `open` says so,
/// what it holds. Nothing else of the library (`sets.toml`, `games/`) is
/// listed.
pub(in crate::workspace) fn library_entries(library: &Library, open: &dyn Fn(&Path) -> bool) -> Vec<Entry> {
    let mut rows = Vec::new();
    for collection in library.collections().0.list {
        let dir = library.collection_dir(&collection.folder);
        rows.push(Entry { path: dir.clone(), depth: 0, is_dir: true });
        if !open(&dir) {
            continue;
        }
        // Its overviews, no files, then its own.
        let views = [crate::cards_view::TAB_FILE, crate::constructed_view::DECKS_TAB_FILE];
        for file in views.into_iter().chain([card::play::COLLECTION_FILE, card::play::FORMAT_FILE]) {
            rows.push(Entry { path: dir.join(file), depth: 1, is_dir: false });
        }
        let decks = dir.join(card::decks::DIR);
        rows.push(Entry { path: decks.clone(), depth: 1, is_dir: true });
        if open(&decks) {
            deck_entries(&dir, "", 2, open, &mut rows);
        }
    }
    rows
}

/// The folders and decks in the folder `dir` of a collection's decks, folders
/// first, as the editor lists a set's.
fn deck_entries(collection: &Path, dir: &str, depth: usize, open: &dyn Fn(&Path) -> bool, rows: &mut Vec<Entry>) {
    for dir in card::decks::dirs(collection, dir) {
        let path = dir.split('/').fold(collection.join(card::decks::DIR), |path, part| path.join(part));
        rows.push(Entry { path: path.clone(), depth, is_dir: true });
        if open(&path) {
            deck_entries(collection, &dir, depth + 1, open, rows);
        }
    }
    let decks = card::decks::stems_in(collection, dir).into_iter();
    rows.extend(decks.map(|stem| Entry { path: card::decks::path(collection, &stem), depth, is_dir: false }));
}

/// A deck's color, as the set overview draws a color group.
fn dot(color: card::mana::ManaColor) -> Div {
    use card::mana::ManaColor;
    use card::stats::ColorGroup;
    crate::set_overview::group_dot(match color {
        ManaColor::White => ColorGroup::White,
        ManaColor::Blue => ColorGroup::Blue,
        ManaColor::Black => ColorGroup::Black,
        ManaColor::Red => ColorGroup::Red,
        ManaColor::Green => ColorGroup::Green,
    })
}

/// What a right-click menu's item does.
type Act = fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>) -> anyhow::Result<()>;

/// An item that does `act` on `of` (a deck's key, a collection's folder), its
/// error shown in the status bar.
fn item(this: &WeakEntity<Workspace>, label: impl Into<SharedString>, of: &str, act: Act) -> PopupMenuItem {
    let (this, of) = (this.clone(), of.to_owned());
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        this.update(cx, |this, cx| {
            let result = act(this, &of, window, cx);
            this.say_error(result, cx);
        })
        .ok();
    })
}

/// The editor's Copy Path items, on any row.
fn copies(menu: PopupMenu, this: &WeakEntity<Workspace>, path: &Path) -> PopupMenu {
    let copy = |label: &'static str, relative: bool| {
        let (this, path) = (this.clone(), path.to_path_buf());
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            this.update(cx, |this, cx| this.copy_tree_path(&path, relative, cx)).ok();
        })
    };
    menu.item(PopupMenuItem::separator()).item(copy("Copy Path", false)).item(copy("Copy Relative Path", true))
}

impl Workspace {
    /// Row `ix` of Constructed's tree: a collection, its `format.toml`, its
    /// decks folder or a deck (its overviews are
    /// [`super::super::set_views::Virtual`] rows, as a set's).
    pub(in crate::workspace) fn render_library_row(
        &self,
        frame: &TreeFrame,
        ix: usize,
        entry: &Entry,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let path = entry.path.clone();
        let open = frame.query.is_some() || self.expanded.contains(&path);
        if let Some((name, icon)) = self.game_row(&path, open) {
            let slot = div().w(px(12.)).flex_none().text_color(game_icon_color(&path, colors));
            // Only saved games are nested. Center the square in the usual icon
            // slot so the label and the whole row's click target stay put.
            let glyph = if entry.depth == 0 {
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
            let row = self.tree_row_base(frame, ix, entry, false, window, cx).child(glyph).child(self.tree_row_label(
                name,
                frame.query.as_ref(),
                cx,
            ));
            if let Some(id) = super::games::resume_id(&path).map(str::to_owned) {
                let this = cx.entity().downgrade();
                return row
                    .context_menu(move |menu, _, _| menu.item(item(&this, "Rename…", &id, Workspace::ask_rename_game)))
                    .into_any_element();
            }
            return row.into_any_element();
        }
        let deck = self.deck_key_of(&path);
        let folder = self.collection_of(&path).unwrap_or_default();
        let is_collection = entry.is_dir && entry.depth == 0;
        let summary = deck.as_deref().and_then(|key| self.deck_summary(key));
        let collection_error = self
            .collection(&folder)
            .and_then(|collection| collection.problem().map(str::to_owned))
            .filter(|_| is_collection);
        let name = match (&summary, is_collection) {
            (Some(deck), _) => deck.name.clone(),
            (None, true) => {
                self.collection(&folder).map_or_else(|| folder.clone(), |collection| collection.name.clone())
            }
            (None, false) => file_name(&path),
        };
        // The editor's glyphs: a card's for a deck, set.toml's.
        let icon = match (entry.is_dir, &deck) {
            (true, _) if open => "▾",
            (true, _) => "▸",
            (false, Some(_)) => "▤",
            (false, None) => "⚙",
        };
        let label = match self.rename_field(&path, cx) {
            Some(field) => field,
            None => self.tree_row_label(name.clone(), frame.query.as_ref(), cx),
        };
        let renaming = self.renaming.as_ref().is_some_and(|rename| rename.path == path);
        let folder_key = self.folder_key_of(&path).filter(|_| entry.is_dir);
        let movable = deck.is_some() || folder_key.as_ref().is_some_and(|key| !key.ends_with('/'));
        let row = self.tree_row_base(frame, ix, entry, renaming, window, cx);
        let row = self
            .tree_row_drags(row, frame, entry, movable, cx)
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(colors.ghost_element_active))
            .on_drop(cx.listener({
                let path = path.clone();
                move |this, files: &ExternalPaths, window, cx| {
                    this.drop_files_on_row(&path, files.paths(), window, cx);
                }
            }))
            .on_drag_move(cx.listener({
                let (path, is_dir) = (path.clone(), entry.is_dir);
                move |this, event: &DragMoveEvent<PoolDrag>, _, cx| {
                    if event.bounds.contains(&event.event.position) {
                        this.card_over_row(&path, is_dir, cx);
                    }
                }
            }))
            .on_drag_move(cx.listener({
                let (path, is_dir) = (path.clone(), entry.is_dir);
                move |this, event: &DragMoveEvent<DeckDrag>, _, cx| {
                    if event.bounds.contains(&event.event.position) {
                        this.card_over_row(&path, is_dir, cx);
                    }
                }
            }))
            .child(
                div()
                    .debug_selector({
                        let rel = card::paths::rel(&frame.root.join(card::play::COLLECTIONS_DIR), &path);
                        move || format!("library-row {rel}")
                    })
                    .w(px(12.))
                    .flex_none()
                    .text_color(colors.icon_muted)
                    .child(icon),
            )
            .child(label);
        // The file's own name, when the row shows another.
        let file = file_name(&path);
        let tip: Option<SharedString> = match (&collection_error, &summary) {
            (Some(error), _) => Some(error.clone().into()),
            (_, Some(deck)) => Some(deck.error.clone().unwrap_or(file).into()),
            _ => None,
        };
        let row = row
            .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
            .when(collection_error.is_some(), |el| el.text_color(colors.error));
        let this = cx.entity().downgrade();
        if let Some(key) = deck {
            let flag = self.search.flag(&path);
            let row = row.children(flag.map(|note| {
                let key = key.clone();
                tree_flag(ix, note).debug_selector(move || format!("deck-flag {key}"))
            }));
            return self.deck_row(row, key, path, flag.is_some(), this, cx);
        }
        if !entry.is_dir {
            return row.context_menu(move |menu, _, _| copies(menu, &this, &path)).into_any_element();
        }
        if is_collection {
            let state = self.sync_of(&path);
            let shared = state.status.shared;
            let on_github = state.remote.as_deref().and_then(sync::setup::github_slug);
            return row
                .context_menu(move |menu, _, _| {
                    let menu =
                        github_menu(collection_menu(menu, &this, &folder), &this, &folder, shared, on_github.clone());
                    copies(menu, &this, &path)
                })
                .into_any_element();
        }
        // decks/ and its folders, with a set's folders' "+" and menu.
        let Some(key) = folder_key else { return row.into_any_element() };
        let selector = key.trim_end_matches('/').to_owned();
        let top = key.ends_with('/');
        row.child(
            self.plus_menu(ix, Plus::Deck, path.clone(), cx).debug_selector(move || format!("decks-plus {selector}")),
        )
        .context_menu(move |menu, window, cx| {
            let menu = folder_menu(Some(Plus::Deck), top).into_iter().fold(menu, |menu, row| match row {
                MenuRow::Separator => menu.item(PopupMenuItem::separator()),
                MenuRow::Item(label, act) => {
                    // Before Move to Archive, as a deck's.
                    let menu = match label == "Move to Archive" {
                        true => transfer_menus(menu, &this, &key, true, window, cx),
                        false => menu,
                    };
                    let (this, path) = (this.clone(), path.clone());
                    menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| act(this, path.clone(), window, cx)).ok();
                    }))
                }
            });
            copies(menu, &this, &path)
        })
        .into_any_element()
    }

    /// A deck's row: its flag, its colors and count, a drop target for a card, and
    /// its menu.
    fn deck_row(
        &self,
        row: Stateful<Div>,
        key: String,
        path: PathBuf,
        flagged: bool,
        this: WeakEntity<Workspace>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let summary = self.deck_summary(&key);
        let broken = summary.is_some_and(|deck| deck.error.is_some());
        let facts = match summary {
            Some(_) if broken => "doesn't read".to_owned(),
            Some(deck) => deck.main.to_string(),
            None => String::new(),
        };
        let dots = summary.map(|deck| deck.colors.iter().map(|color| dot(*color)).collect::<Vec<_>>());
        let (selector, drop_key) = (key.clone(), key.clone());
        let (own_key, deck_key) = (key.clone(), key.clone());
        row.child(
            div()
                .debug_selector(move || format!("deck-row {selector}"))
                .flex()
                .flex_none()
                .items_center()
                .gap_0p5()
                .children(dots.into_iter().flatten()),
        )
        .child(
            div()
                .flex_none()
                .pr_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if broken { colors.error } else { colors.text_placeholder })
                .child(facts),
        )
        .drag_over::<PoolDrag>(move |style, _, _, _| style.bg(colors.ghost_element_active).text_color(colors.text))
        .on_drop(cx.listener(move |this, drag: &PoolDrag, _, cx| {
            let cards: Vec<_> = drag.keys.iter().map(|key| (Part::Main, Slot::Card(key.clone()))).collect();
            let result = this.add_to_deck(&drop_key, &cards, cx);
            this.say_error(result, cx);
        }))
        // Cards of another deck's preview: a copy of each, to its section.
        .drag_over::<DeckDrag>(move |style, drag, _, _| match drag.owner == own_key {
            true => style,
            false => style.bg(colors.ghost_element_active).text_color(colors.text),
        })
        .on_drop(cx.listener(move |this, drag: &DeckDrag, _, cx| {
            let mut cards: Vec<_> = drag.group().into_iter().map(|(part, slot, _)| (part, slot)).collect();
            if drag.from.is_none() {
                cards.push((Part::Main, drag.slot.clone()));
            }
            if drag.owner != deck_key {
                let result = this.add_to_deck(&deck_key, &cards, cx);
                this.say_error(result, cx);
            }
        }))
        .context_menu(move |menu, window, cx| {
            let menu = menu
                .item(item(&this, "Open", &key, |this, key, window, cx| {
                    this.open_deck(key, window, cx);
                    Ok(())
                }))
                .item(item(&this, "Play This Deck", &key, |this, key, _, cx| {
                    this.play_deck(key, cx);
                    Ok(())
                }))
                .item(PopupMenuItem::separator())
                .item(item(&this, "Duplicate…", &key, |this, key, window, cx| {
                    this.ask_duplicate_deck(key.to_owned(), window, cx);
                    Ok(())
                }))
                .item(item(&this, "Rename…", &key, |this, key, window, cx| {
                    if let Some(path) = this.deck_file(key) {
                        this.start_rename(path, window, cx);
                    }
                    Ok(())
                }));
            let menu = menu
                .item(item(&this, "Copy Deck List", &key, |this, key, _, cx| this.copy_deck_list(key, cx)))
                .item(item(&this, "Export to Cockatrice (.cod)…", &key, |this, key, window, cx| {
                    this.ask_export_deck(key, window, cx)
                }));
            let menu = transfer_menus(menu, &this, &key, false, window, cx);
            // As a card's row.
            let flag_item = match flagged {
                false => item(&this, "Flag for Review…", &key, |this, key, window, cx| {
                    let path = this.deck_file(key).into_iter().collect();
                    this.flag_for_review(path, window, cx);
                    Ok(())
                }),
                true => item(&this, "Clear Flag", &key, |this, key, window, cx| {
                    let path: Vec<PathBuf> = this.deck_file(key).into_iter().collect();
                    this.set_flags(&path, None, window, cx);
                    Ok(())
                }),
            };
            let menu = menu.item(PopupMenuItem::separator()).item(flag_item);
            copies(menu, &this, &path).item(PopupMenuItem::separator()).item(item(
                &this,
                "Move to Archive",
                &key,
                |this, key, window, cx| this.delete_deck(key, window, cx),
            ))
        })
        .into_any_element()
    }

    /// The name `path`'s row is renamed by: a deck's, a folder's of decks,
    /// or a collection's for its folder; none for a row that can't be, and in an editor.
    pub(in crate::workspace) fn library_row_name(&self, path: &Path) -> Option<String> {
        if let Some(key) = self.deck_key_of(path) {
            return Some(self.deck_name(&key));
        }
        if let Some(key) = self.folder_key_of(path) {
            return (!key.ends_with('/')).then(|| card::decks::base_of(&key).to_owned());
        }
        let folder = self.collection_of(path)?;
        let collection = self.collection(&folder).filter(|_| *path == self.collection_path(&folder))?;
        Some(collection.name.clone())
    }

    /// The sidebar heading's right end, where the editor has Card filters:
    /// New Deck Collection….
    pub(in crate::workspace) fn render_new_collection(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = theme::colors(cx);
        div()
            .id("tree-new-collection")
            .debug_selector(|| "tree-new-collection".into())
            .cursor_pointer()
            .hover(|el| el.text_color(colors.text))
            .child("New collection +")
            .on_click(cx.listener(|this, _, window, cx| this.ask_new_collection(window, cx)))
    }

    /// Under the search box while the library has no collection.
    pub(in crate::workspace) fn render_no_collections(&self, cx: &App) -> impl IntoElement + use<> {
        div()
            .px_3()
            .py_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(theme::colors(cx).text_placeholder)
            .child("No deck collections yet: New Deck Collection… makes one, and picks the sets its decks may use.")
    }
}

/// What a collection's right-click menu has of GitHub: Share Deck Collection…, or
/// what there is to do with a shared one (`on_github`: its `owner/name`).
fn github_menu(
    menu: PopupMenu,
    this: &WeakEntity<Workspace>,
    folder: &str,
    shared: bool,
    on_github: Option<(String, String)>,
) -> PopupMenu {
    use crate::github::dialog::Mode;
    let dialog = |label: &'static str, mode: Mode| {
        let (this, folder) = (this.clone(), folder.to_owned());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            this.update(cx, |this, cx| {
                let root = this.collection_path(&folder);
                this.github_dialog_on(mode, Some(&root), window, cx);
            })
            .ok();
        })
    };
    let menu = menu.item(PopupMenuItem::separator());
    if !shared {
        return menu.item(dialog("Share Deck Collection…", Mode::Share));
    }
    let menu = menu.item(item(this, "Sync Now", folder, |this, folder, _, cx| {
        let root = this.collection_path(folder);
        this.sync_now(&root, cx);
        Ok(())
    }));
    let menu = match on_github {
        Some((owner, name)) => menu
            .item(PopupMenuItem::new("Open on GitHub").on_click(move |_, _, cx| {
                cx.open_url(&format!("https://github.com/{owner}/{name}"));
            }))
            .item(dialog("Invite People…", Mode::Invite)),
        None => menu,
    };
    menu.item(dialog("Stop Sharing…", Mode::StopSharing))
}

/// A collection's right-click menu.
fn collection_menu(menu: PopupMenu, this: &WeakEntity<Workspace>, folder: &str) -> PopupMenu {
    menu.item(item(this, "New Deck…", folder, |this, folder, window, cx| {
        this.ask_new_deck(folder.to_owned(), window, cx);
        Ok(())
    }))
    .item(item(this, "Paste Deck List…", folder, |this, folder, window, cx| {
        this.ask_paste_deck(folder, window, cx);
        Ok(())
    }))
    .item(item(this, "Import Deck…", folder, |this, folder, window, cx| {
        this.ask_import_deck(folder.to_owned(), window, cx);
        Ok(())
    }))
    .item(item(this, "Open Cards Overview", folder, |this, folder, window, cx| {
        this.open_format_cards(folder, window, cx);
        Ok(())
    }))
    .item(item(this, "Open Collection Overview", folder, |this, folder, window, cx| {
        this.open_decks_overview(folder, window, cx);
        Ok(())
    }))
    .item(PopupMenuItem::separator())
    .item(item(this, "Rename…", folder, |this, folder, window, cx| {
        let path = this.collection_path(folder);
        this.start_rename(path, window, cx);
        Ok(())
    }))
    .item(item(this, "Edit Format's Sets…", folder, |this, folder, window, cx| {
        this.ask_format_sets(folder, window, cx);
        Ok(())
    }))
    .item(PopupMenuItem::separator())
    .item(item(this, "Delete Deck Collection", folder, |this, folder, window, cx| {
        this.delete_collection(folder, window, cx)
    }))
}

#[cfg(test)]
mod tests {
    use super::{game_icon_color, theme};
    use std::path::Path;

    #[test]
    fn only_the_lobby_has_a_red_game_icon() {
        let colors = theme::ThemeColors::one_dark();
        let root = Path::new("library");
        let active = root.join(card::play::ACTIVE_GAMES);
        assert_eq!(game_icon_color(&root.join(super::super::games::GAMES), colors), colors.error);
        assert_eq!(game_icon_color(&active, colors), colors.icon_muted);
        assert_eq!(game_icon_color(&active.join("example.resume"), colors), colors.icon_muted);
    }
}
