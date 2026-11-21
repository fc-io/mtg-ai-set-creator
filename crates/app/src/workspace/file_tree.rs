//! The file tree in the left dock, and managing cards from it: a filter
//! box over the cards' names, types and text, "+" on the `cards` folder,
//! and on each card (hover buttons, or a right-click menu) Duplicate,
//! Rename (the file) and Delete (to the Trash, never for good).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::Card;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::render::file_name;
use super::*;
use crate::theme;

const LEFT_DOCK_WIDTH: Pixels = px(240.);

/// A small glyph for a file tree row.
fn file_icon(path: &Path, is_dir: bool, open: bool) -> &'static str {
    if is_dir {
        return if open { "▾" } else { "▸" };
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("toml") if files::is_card_file(path) => "▤",
        Some("toml") => "⚙",
        Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "svg") => "◩",
        _ => "·",
    }
}

/// Moves `path` to the Trash. On macOS through NSFileManager, which needs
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

/// What the filter matches in each card file: its name, type line and
/// rules text, lowercased.
pub(super) fn search_index(root: &Path) -> HashMap<PathBuf, String> {
    files::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok()?;
            let text = format!(
                "{}\n{}\n{}",
                card.name,
                card.type_line.unwrap_or_default(),
                card.rules_text.unwrap_or_default()
            )
            .to_lowercase();
            Some((path, text))
        })
        .collect()
}

/// The filter box, which redraws the tree as it changes.
pub(super) fn new_filter(window: &mut Window, cx: &mut Context<Workspace>) -> (Entity<InputState>, Subscription) {
    let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter cards…"));
    let subscription = cx.subscribe_in(&filter, window, |_, _, event: &InputEvent, _, cx| {
        if let InputEvent::Change = event {
            cx.notify();
        }
    });
    (filter, subscription)
}

impl Workspace {
    /// Makes a card from the template, with the next collector number, and
    /// opens it in the TOML view.
    pub(super) fn new_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let path = files::new_card_path(&root, "New Card");
        let text = files::card_template("New Card", &files::next_collector_number(&root));
        match files::atomic_write(&path, &text) {
            Ok(()) => {
                self.refresh_entries_from(cx);
                self.open_path(path, window, cx);
                if let Some(tab) = self.active_card_tab().cloned() {
                    tab.update(cx, |tab, cx| {
                        tab.set_view(crate::card_tab::CardView::Toml, window, cx)
                    });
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
            let text = files::set_string_field(
                &text,
                "collector_number",
                &files::next_collector_number(&root),
            );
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
        let stem = file_name(&path).trim_end_matches(".toml").to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(stem));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            match event {
                InputEvent::PressEnter { .. } => this.finish_rename(true, window, cx),
                InputEvent::Blur => this.finish_rename(false, window, cx),
                _ => {}
            }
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
        if commit && !new_name.trim().is_empty() {
            if let Some(TabItem::Card(tab)) =
                self.tabs.iter().find(|tab| tab.path(cx) == path.as_path())
            {
                tab.update(cx, |tab, cx| tab.write_now(cx));
            }
            match files::rename_card_file(&path, &new_name) {
                Ok(to) => {
                    for tab in &self.tabs {
                        if let TabItem::Card(tab) = tab
                            && tab.read(cx).path() == path
                        {
                            tab.update(cx, |tab, _| tab.set_path(to.clone()));
                        }
                    }
                    self.notice = Some(format!("Renamed to {}", file_name(&to)).into());
                    let stem = |path: &Path| file_name(path).trim_end_matches(".toml").to_string();
                    self.pick_order_renamed(&stem(&path), &stem(&to), window, cx);
                }
                Err(err) => self.notice = Some(format!("Couldn't rename: {err}").into()),
            }
        }
        self.refresh_entries_from(cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Closes the card's tab and moves its file to the Trash.
    pub(super) fn delete_card(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path(cx) == path.as_path()) {
            self.close_tab(ix, window, cx);
        }
        match move_to_trash(&path) {
            Ok(()) => {
                self.notice = Some(format!("Moved {} to the Trash", file_name(&path)).into());
                let card = file_name(&path).trim_end_matches(".toml").to_string();
                self.pick_order_removed(&card, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't delete: {err}").into()),
        }
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// The rows to show: the tree, or while filtering the `cards` folder
    /// and the cards that match.
    fn visible_entries(&self, cx: &App) -> Vec<Entry> {
        let query = self.filter.read(cx).value().trim().to_lowercase();
        if query.is_empty() {
            return self.entries.clone();
        }
        let root = self.root(cx);
        let mut rows = vec![Entry {
            path: root.join(files::CARDS_DIR),
            depth: 0,
            is_dir: true,
        }];
        rows.extend(
            files::card_files(&root)
                .into_iter()
                .filter(|path| {
                    let text = self.card_search.get(path).map(String::as_str).unwrap_or("");
                    query.split_whitespace().all(|word| {
                        text.contains(word) || file_name(path).to_lowercase().contains(word)
                    })
                })
                .map(|path| Entry {
                    path,
                    depth: 1,
                    is_dir: false,
                }),
        );
        rows
    }

    pub(super) fn render_file_tree(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let root = self.root(cx);
        let set_file = root.join(files::SET_FILE);
        let cards_dir = root.join(files::CARDS_DIR);
        // The overview shows as `set.toml` in the tree.
        let active_path = self.tabs.get(self.active).map(|tab| match tab {
            TabItem::Overview(_) => set_file.clone(),
            tab => tab.path(cx).to_path_buf(),
        });
        let filtering = !self.filter.read(cx).value().trim().is_empty();
        let entries = self.visible_entries(cx);
        let matches = entries.len().saturating_sub(1);
        let workspace = cx.entity().downgrade();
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
                let path = entry.path.clone();
                let is_dir = entry.is_dir;
                let is_set_file = path == set_file;
                let is_card = !is_dir && files::is_card_file(&path);
                let is_cards_dir = path == cards_dir;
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
                    None => div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(file_name(&entry.path))
                        .into_any_element(),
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
                    .on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, window, cx| {
                            if is_dir {
                                this.toggle_expanded(path.clone(), cx);
                            } else if is_set_file {
                                this.open_overview(window, cx);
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
                    .when(is_cards_dir, |el| {
                        el.child(
                            icon_button(("tree-new-card", ix), "+")
                                .text_color(colors.text_muted)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.new_card(window, cx)
                                })),
                        )
                    })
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
                    });
                if !(is_card || is_cards_dir) {
                    return row.into_any_element();
                }
                let workspace = workspace.clone();
                row.context_menu(move |menu, _, _| {
                    let item = |label: &'static str, act: fn(&mut Workspace, PathBuf, &mut Window, &mut Context<Workspace>)| {
                        let workspace = workspace.clone();
                        let path = path.clone();
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            workspace
                                .update(cx, |this, cx| act(this, path.clone(), window, cx))
                                .ok();
                        })
                    };
                    let menu = menu.item(item("New Card", |this, _, window, cx| this.new_card(window, cx)));
                    if !is_card {
                        return menu;
                    }
                    menu.item(item("Duplicate", Workspace::duplicate_card))
                        .item(item("Rename…", Workspace::start_rename))
                        .item(PopupMenuItem::separator())
                        .item(item("Move to Trash", Workspace::delete_card))
                })
                .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .w(LEFT_DOCK_WIDTH)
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
                    .px_2()
                    .py_1p5()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(Input::new(&self.filter).small().cleanable(true)),
            )
            .child(
                div()
                    .id("file-tree")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py_1()
                    .children(rows)
                    .when(filtering && matches == 0, |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("No cards match"),
                        )
                    }),
            )
    }
}
