//! Constructed's tree, in the editor's sidebar: a folder per format, and
//! in it its Cards overview, its `format.toml` and its `decks/` (with a
//! "+" for a new deck) with a row per deck, by the deck's name, its colors
//! and its count. The rows are the editor's
//! ([`Workspace::tree_row_base`]), their search is the editor's index
//! ([`tree_filter::Index`]). A card dragged from a card overview onto a
//! deck's row is one copy more in its main deck.

use card::decks::Part;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

use super::super::file_tree_row::TreeFrame;
use super::super::render::file_name;
use super::*;
use crate::deck_view::area::PoolDrag;
use crate::theme;

/// The library's rows: each format's folder and, where `open` says so,
/// what it holds. Nothing else of the library (`sets.toml`, `games/`) is
/// listed.
pub(in crate::workspace) fn library_entries(library: &Library, open: &dyn Fn(&Path) -> bool) -> Vec<Entry> {
    let mut rows = Vec::new();
    for format in library.formats().0.list {
        let dir = library.format_dir(&format.folder);
        rows.push(Entry { path: dir.clone(), depth: 0, is_dir: true });
        if !open(&dir) {
            continue;
        }
        rows.push(Entry { path: dir.join(crate::cards_view::TAB_FILE), depth: 1, is_dir: false });
        rows.push(Entry { path: dir.join(card::play::FORMAT_FILE), depth: 1, is_dir: false });
        let decks = dir.join(card::decks::DIR);
        rows.push(Entry { path: decks.clone(), depth: 1, is_dir: true });
        if open(&decks) {
            let files = card::decks::stems(&dir).into_iter().map(|stem| decks.join(format!("{stem}.toml")));
            rows.extend(files.map(|path| Entry { path, depth: 2, is_dir: false }));
        }
    }
    rows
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

/// An item that does `act` on `of` (a deck's key, a format's folder), its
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
    /// Row `ix` of Constructed's tree: a format, its `format.toml`, its
    /// decks folder or a deck (its Cards overview is a
    /// [`super::super::set_views::Virtual`] row, as a set's).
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
        let deck = self.deck_key_of(&path);
        let folder = self.format_of(&path).unwrap_or_default();
        let is_format = entry.is_dir && entry.depth == 0;
        let summary = deck.as_deref().and_then(|key| self.deck_summary(key));
        let format_error = self.format(&folder).and_then(|format| format.error.clone()).filter(|_| is_format);
        let name = match (&summary, is_format) {
            (Some(deck), _) => deck.name.clone(),
            (None, true) => self.format(&folder).map_or_else(|| folder.clone(), |format| format.name.clone()),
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
        let row = self
            .tree_row_base(frame, ix, entry, renaming, window, cx)
            .child(div().w(px(12.)).flex_none().text_color(colors.icon_muted).child(icon))
            .child(label);
        // The file's own name, when the row shows another.
        let file = file_name(&path);
        let tip: Option<SharedString> = match (&format_error, &summary) {
            (Some(error), _) => Some(error.clone().into()),
            (_, Some(deck)) => Some(deck.error.clone().unwrap_or(file).into()),
            _ => None,
        };
        let row = row
            .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
            .when(format_error.is_some(), |el| el.text_color(colors.error));
        let this = cx.entity().downgrade();
        if let Some(key) = deck {
            return self.deck_row(row, key, path, this, cx);
        }
        if !entry.is_dir {
            return row.context_menu(move |menu, _, _| copies(menu, &this, &path)).into_any_element();
        }
        if is_format {
            return row
                .context_menu(move |menu, _, _| copies(format_menu(menu, &this, &folder), &this, &path))
                .into_any_element();
        }
        // decks/, with its "+".
        let (plus_folder, plus_name) = (folder.clone(), folder.clone());
        row.child(
            div()
                .flex_none()
                .debug_selector(move || format!("decks-plus {plus_name}"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Button::new(("tree-new-deck", ix)).ghost().xsmall().label("+").tooltip("New Deck…").on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.ask_new_deck(plus_folder.clone(), window, cx);
                    }),
                )),
        )
        .context_menu(move |menu, _, _| {
            let menu = menu.item(item(&this, "New Deck…", &folder, |this, folder, window, cx| {
                this.ask_new_deck(folder.to_owned(), window, cx);
                Ok(())
            }));
            copies(menu, &this, &path)
        })
        .into_any_element()
    }

    /// A deck's row: its colors and count, a drop target for a card, and
    /// its menu.
    fn deck_row(
        &self,
        row: Stateful<Div>,
        key: String,
        path: PathBuf,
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
        let formats: Vec<(String, String)> = self
            .formats()
            .iter()
            .filter(|format| split_key(&key).is_none_or(|(here, _)| here != format.folder))
            .map(|format| (format.folder.clone(), format.name.clone()))
            .collect();
        let (selector, drop_key) = (key.clone(), key.clone());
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
            let result = this.add_to_deck(&drop_key, &drag.key, Part::Main, cx);
            this.say_error(result, cx);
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
            let (to_this, to_key, to) = (this.clone(), key.clone(), formats.clone());
            let menu = menu.submenu("Move to Format", window, cx, move |menu, _, _| {
                if to.is_empty() {
                    return menu.item(PopupMenuItem::new("No other format").disabled(true));
                }
                to.iter().fold(menu, |menu, (folder, name)| {
                    let (this, key, folder) = (to_this.clone(), to_key.clone(), folder.clone());
                    menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| {
                            let result = this.move_deck(&key, &folder, cx);
                            this.say_error(result, cx);
                        })
                        .ok();
                    }))
                })
            });
            copies(menu, &this, &path).item(PopupMenuItem::separator()).item(item(
                &this,
                "Move to Archive",
                &key,
                |this, key, window, cx| this.delete_deck(key, window, cx),
            ))
        })
        .into_any_element()
    }

    /// The name `path`'s row is renamed by: a deck's, or a format's for its
    /// folder; none for a row that can't be, and in an editor.
    pub(in crate::workspace) fn library_row_name(&self, path: &Path) -> Option<String> {
        if let Some(key) = self.deck_key_of(path) {
            return Some(self.deck_name(&key));
        }
        let folder = self.format_of(path)?;
        let format = self.format(&folder).filter(|_| *path == self.format_path(&folder))?;
        Some(format.name.clone())
    }

    /// The sidebar heading's right end, where the editor has Card filters:
    /// New Format….
    pub(in crate::workspace) fn render_new_format(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = theme::colors(cx);
        div()
            .id("tree-new-format")
            .debug_selector(|| "tree-new-format".into())
            .cursor_pointer()
            .hover(|el| el.text_color(colors.text))
            .child("New format +")
            .on_click(cx.listener(|this, _, _, cx| this.ask_new_format(cx)))
    }

    /// Under the search box while the library has no format.
    pub(in crate::workspace) fn render_no_formats(&self, cx: &App) -> impl IntoElement + use<> {
        div()
            .px_3()
            .py_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(theme::colors(cx).text_placeholder)
            .child("No formats yet: New Format… picks the sets a format's decks are built from.")
    }
}

/// A format's right-click menu.
fn format_menu(menu: PopupMenu, this: &WeakEntity<Workspace>, folder: &str) -> PopupMenu {
    menu.item(item(this, "New Deck…", folder, |this, folder, window, cx| {
        this.ask_new_deck(folder.to_owned(), window, cx);
        Ok(())
    }))
    .item(item(this, "Open Cards Overview", folder, |this, folder, window, cx| {
        this.open_format_cards(folder, window, cx);
        Ok(())
    }))
    .item(PopupMenuItem::separator())
    .item(item(this, "Rename…", folder, |this, folder, window, cx| {
        let path = this.format_path(folder);
        this.start_rename(path, window, cx);
        Ok(())
    }))
    .item(item(this, "Edit Sets…", folder, |this, folder, _, cx| {
        this.ask_format_sets(folder, cx);
        Ok(())
    }))
    .item(PopupMenuItem::separator())
    .item(item(this, "Delete Format", folder, |this, folder, window, cx| this.delete_format(folder, window, cx)))
}
