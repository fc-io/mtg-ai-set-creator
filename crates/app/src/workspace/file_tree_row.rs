//! One row of the file tree ([`super::file_tree`]): only the rows in
//! view are drawn, by the tree's `list`, from what a frame's rows share
//! ([`TreeFrame`]).

use std::path::PathBuf;

use card::project as files;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::file_tree::{
    MenuRow, Plus, PlusAction, PlusFolders, TREE_ROW_HEIGHT, file_icon, folder_menu, lore_page_menu,
};
use super::render::file_name;
use super::{Workspace, file_delete, tree_filter, tree_moves, tree_rename};
use crate::project::Entry;
use crate::theme;

/// What the rows of one frame of the tree share, worked out once as it
/// draws rather than for each row.
pub(super) struct TreeFrame {
    pub(super) rows: Vec<Entry>,
    pub(super) root: PathBuf,
    pub(super) set_file: PathBuf,
    pub(super) cards_dir: PathBuf,
    pub(super) keywords_dir: PathBuf,
    /// The folders with a "+", found once for every row.
    pub(super) plus_folders: PlusFolders,
    pub(super) active_path: Option<PathBuf>,
    pub(super) query: Option<tree_filter::Query>,
    /// The cards the filter shows and the set's, while it filters.
    pub(super) card_counts: Option<(usize, usize)>,
    /// The folder a dragged row would drop into.
    pub(super) drop_target: Option<PathBuf>,
}

/// The flag on a flagged card's or deck's row, its thread's latest
/// comment (`note`, "" for none) as the tooltip.
pub(super) fn tree_flag(ix: usize, note: &str) -> Stateful<Div> {
    let tip: SharedString = match note.trim() {
        "" => "Flagged for review".into(),
        note => format!("Flagged for review · {note}").into(),
    };
    div()
        .id(("tree-flag", ix))
        .flex_none()
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(crate::icons::flag(px(11.)))
}

impl Workspace {
    /// What every file's and folder's row has, a set's and a library's: its
    /// height and indent, the active tab's highlight, the keys' outline and
    /// the click.
    pub(super) fn tree_row_base(
        &self,
        frame: &TreeFrame,
        ix: usize,
        entry: &Entry,
        renaming: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let (path, is_dir) = (entry.path.clone(), entry.is_dir);
        let selected = frame.active_path.as_ref() == Some(&path);
        // The keys' row: an outline, apart from the active tab's
        // highlight (dimmer while the tree hasn't the keys).
        let key_selected = self.tree_selected.as_ref() == Some(&path);
        let tree_focused = self.tree_focus.is_focused(window);
        div()
            .id(("tree-row", ix))
            // The list lays a row out on its own: as wide as the tree.
            .w_full()
            .debug_selector({
                let name = file_name(&path).to_string();
                move || format!("tree-row {name}")
            })
            .group("tree-row")
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(TREE_ROW_HEIGHT)
            // A name that can't be used says why under the field.
            .when(renaming, |el| el.h_auto().min_h(TREE_ROW_HEIGHT))
            .pl(px(10. + entry.depth as f32 * 14.))
            .pr_1()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(if selected { colors.text } else { colors.text_muted })
            .when(selected, |el| el.bg(colors.ghost_element_selected).border_l_2().border_color(colors.border_focused))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .when(key_selected, |el| {
                el.child(div().absolute().top_0().left_0().size_full().border_1().border_color(if tree_focused {
                    colors.border_focused
                } else {
                    colors.border_variant
                }))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.click_row(path.clone(), is_dir, event.click_count(), window, cx)
            }))
    }

    /// A row's name, what the search matched in it highlighted.
    pub(super) fn tree_row_label(&self, name: String, query: Option<&tree_filter::Query>, cx: &App) -> AnyElement {
        let ranges = query.map(|query| tree_filter::highlights(&name, query)).unwrap_or_default();
        let highlight = HighlightStyle {
            color: Some(theme::colors(cx).text_accent),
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

    /// A row's part in dragging files and folders: it drags when `movable`,
    /// and takes a drop into its folder, highlighted while one is over it.
    pub(super) fn tree_row_drags(
        &self,
        row: Stateful<Div>,
        frame: &TreeFrame,
        entry: &Entry,
        movable: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let (path, is_dir) = (entry.path.clone(), entry.is_dir);
        let target = frame.drop_target.as_deref();
        row.when(target.is_some_and(|target| path.parent() == Some(target)), |el| el.bg(colors.ghost_element_hover))
            .when(target == Some(path.as_path()), |el| el.bg(colors.ghost_element_active).text_color(colors.text))
            .when(movable, |el| {
                let deck = self.deck_key_of(&path).map(|key| self.deck_name(&key));
                let dragged = tree_moves::DraggedPath {
                    path: path.clone(),
                    name: deck.unwrap_or_else(|| file_name(&path)),
                    is_dir,
                    in_library: self.is_constructed(),
                    offset: Point::default(),
                };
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
            .on_drop(cx.listener(move |this, dragged: &tree_moves::DraggedPath, window, cx| {
                this.drop_on_row(dragged, &path, is_dir, window, cx)
            }))
    }

    /// The "+" of the folder `folder`'s row: what to make there ([`Plus`]),
    /// and New Folder….
    pub(super) fn plus_menu(&self, ix: usize, kind: Plus, folder: PathBuf, cx: &mut Context<Self>) -> Div {
        let workspace = cx.entity().downgrade();
        let name = file_name(&folder).to_string();
        div()
            .flex_none()
            .debug_selector(move || format!("tree-plus {name} {}", kind.id()))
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
    }

    /// Row `ix` of the tree.
    pub(super) fn render_tree_row(
        &self,
        frame: &TreeFrame,
        ix: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(entry) = frame.rows.get(ix) else {
            return div().into_any_element();
        };
        #[cfg(test)]
        self.tree_rows_drawn.set(self.tree_rows_drawn.get() + 1);
        let TreeFrame { root, set_file, cards_dir, keywords_dir, active_path, query, .. } = frame;
        let card_counts = frame.card_counts;
        let filtering = query.is_some();
        let colors = theme::colors(cx);
        let tree_focused = self.tree_focus.is_focused(window);
        let workspace = cx.entity().downgrade();
        // The tree shows file names; a card's names in a set in another
        // language are its row's tooltip (`crate::card_names`).
        // Asked once: it looks for the set's `set.toml` on the disk.
        let is_card = !entry.is_dir && files::is_card_file(&entry.path);
        let names_tip: Option<SharedString> = is_card
            .then(|| self.search.card(&entry.path))
            .flatten()
            .and_then(|card| crate::card_names::both_names(&self.project.read(cx).set, card))
            .map(SharedString::from);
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
        let open = filtering || self.expanded.contains(&entry.path);
        let selected = active_path.as_deref() == Some(entry.path.as_path());
        // The keys' row: an outline, apart from the active tab's
        // highlight (dimmer while the tree hasn't the keys).
        let key_selected = self.tree_selected.as_deref() == Some(entry.path.as_path());
        let path = entry.path.clone();
        if let Some(v) = super::set_views::Virtual::of(root, &path) {
            return self.render_virtual_row(ix, v, entry, selected, key_selected, tree_focused, cx);
        }
        if let Some(row) = self.render_limited_row(frame, ix, entry, window, cx) {
            return row;
        }
        if let Some(row) = self.render_game_row(frame, ix, entry, window, cx) {
            return row;
        }
        if self.is_constructed() {
            return self.render_library_row(frame, ix, entry, window, cx);
        }
        let is_dir = entry.is_dir;
        let is_set_file = path == *set_file;
        let flag: Option<SharedString> =
            is_card.then(|| self.search.flag(&path)).flatten().map(|note| SharedString::from(note.to_string()));
        let flagged = flag.is_some();
        let is_cards_dir = path == *cards_dir;
        let locked = self.project.read(cx).original;
        let plus = frame.plus_folders.plus(&path).filter(|_| !locked);
        let in_keywords = is_dir && path.starts_with(keywords_dir);
        let top_folder = is_dir && tree_moves::is_top_folder(root, &path);
        let in_cards = is_dir && path.starts_with(cards_dir);
        // What may be dragged: anything in a folder of the set but
        // the top-level folders themselves.
        let movable = !locked && !is_set_file && path.parent() != Some(root.as_path()) && !top_folder;
        let deletable = !locked && !is_dir && !is_card && file_delete::can_delete(root, &path);
        let renamable = deletable && tree_rename::can_rename(root, &path, false);
        let is_style = deletable && card::art_styles::is_style_file(&path);
        let is_lore_page = deletable && card::lore::is_page(root, &path);
        let rename_field = self.rename_field(&path, cx);
        let renaming = rename_field.is_some();
        let label = match rename_field {
            Some(field) => field,
            None => self.tree_row_label(file_name(&entry.path), query.as_ref(), cx),
        };
        let row = self.tree_row_base(frame, ix, entry, renaming, window, cx);
        let row = self
            .tree_row_drags(row, frame, entry, movable, cx)
            .when_some(names_tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
            .when(is_card, |el| {
                let path = path.clone();
                el.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                    if *hovered {
                        this.prefetch_card(&path, window, cx);
                    }
                }))
            })
            .child({
                let icon = file_icon(&entry.path, is_dir, is_card, open);
                let name = file_name(&path).to_string();
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_color(colors.icon_muted)
                    .debug_selector(move || format!("tree-icon {name} {icon}"))
                    .child(icon)
            })
            .child(label)
            .children(flag.map(|note| tree_flag(ix, &note)))
            .when_some(card_counts.filter(|_| is_cards_dir), |el, (shown, total)| {
                el.child(
                    div()
                        .flex_none()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_accent)
                        .child(format!("{shown} of {total}")),
                )
            })
            .when_some(plus.filter(|_| is_dir), |el, kind| el.child(self.plus_menu(ix, kind, path.clone(), cx)))
            .when(is_card && !renaming && !locked, |el| {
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
                        .child(icon_button(("tree-duplicate", ix), "⧉").on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.duplicate_card(dup.clone(), window, cx)
                            },
                        )))
                        .child(icon_button(("tree-rename", ix), "✎").on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.start_rename(ren.clone(), window, cx)
                            },
                        )))
                        .child(icon_button(("tree-delete", ix), "🗑").on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.delete_card(del.clone(), window, cx)
                            },
                        ))),
                )
            })
            .when(deletable && !renaming, |el| {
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
                        .when(is_style || is_lore_page, |el| {
                            el.child(icon_button(("tree-duplicate", ix), "⧉").on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    match is_style {
                                        true => this.duplicate_art_style_file(dup.clone(), window, cx),
                                        false => this.duplicate_lore_page(dup.clone(), window, cx),
                                    }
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
                    workspace.update(cx, |this, cx| act(this, path.clone(), window, cx)).ok();
                })
            };
            let rows = |menu: PopupMenu, rows: Vec<MenuRow>| {
                rows.into_iter().fold(menu, |menu, row| match row {
                    MenuRow::Item(label, act) => menu.item(item(label, act)),
                    MenuRow::Separator => menu.item(PopupMenuItem::separator()),
                })
            };
            if locked {
                return if is_card {
                    copies(menu.item(item("Export as PNG", Workspace::export_card_image)))
                } else {
                    menu.item(copy("Copy Path", false)).item(copy("Copy Relative Path", true))
                };
            }
            if is_dir {
                let kind = match (in_cards, in_keywords) {
                    (true, _) => Some(Plus::Card),
                    (_, true) => Some(Plus::Keyword),
                    _ => plus.filter(|kind| *kind != Plus::ArtStyle),
                };
                return copies(rows(menu, folder_menu(kind, top_folder)));
            }
            if is_lore_page {
                return copies(rows(menu, lore_page_menu()));
            }
            if deletable {
                let menu =
                    if is_style { menu.item(item("Duplicate", Workspace::duplicate_art_style_file)) } else { menu };
                let menu = if renamable { menu.item(item("Rename…", Workspace::start_rename)) } else { menu };
                return copies(menu.item(item("Move to Archive", Workspace::delete_file)));
            }
            if !is_card {
                // set.toml: nothing but its path.
                return menu.item(copy("Copy Path", false)).item(copy("Copy Relative Path", true));
            }
            let menu = menu.item(item("New Card", |this, _, window, cx| this.new_card(window, cx)));
            let flag_item = match flagged {
                false => {
                    item("Flag for Review…", |this, path, window, cx| this.flag_for_review(vec![path], window, cx))
                }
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
    }
}
