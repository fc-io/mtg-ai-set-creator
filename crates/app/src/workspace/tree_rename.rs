//! Renaming in the file tree, as Zed's project panel: the row turns into a
//! text field in place with the name selected (a file's extension stays
//! beside it, not in the field), `Enter` renames, `Esc` cancels, and a
//! click elsewhere (the field losing the keys) renames too. A name that
//! can't be used says why under the field, which stays open. Each kind of
//! row renames through its own path (cards, keywords, art styles, folders,
//! other files), so references follow as before.

use std::path::{Path, PathBuf};

use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::render::file_name;
use super::*;
use crate::theme;

/// The row being renamed and its field.
pub(super) struct TreeRename {
    pub path: PathBuf,
    pub input: Entity<InputState>,
    /// Why the name typed can't be used, shown under the field.
    pub error: Option<SharedString>,
    _subscription: Subscription,
}

/// Whether the tree can rename `path`'s row: a card, a non-top folder, or
/// art, a part, a lore page, a keyword or an art style; not `set.toml`,
/// the set's own folders or the rows of the set's pages.
pub(super) fn can_rename(root: &Path, path: &Path, is_dir: bool) -> bool {
    if set_views::Virtual::of(root, path).is_some() || path == root {
        return false;
    }
    if is_dir {
        return !tree_moves::is_top_folder(root, path);
    }
    if files::is_card_file(path) {
        return true;
    }
    file_delete::can_delete(root, path)
        && (file_delete::is_art_or_part(root, path)
            || card::lore::is_page(root, path)
            || card::keywords::files::is_keyword_file(path)
            || card::art_styles::is_style_file(path))
}

/// What the field shows for `path`: the name without its extension, and
/// the extension (kept) beside it; a folder's whole name.
fn name_and_extension(path: &Path) -> (String, Option<String>) {
    if path.is_dir() {
        return (file_name(path).to_string(), None);
    }
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    (stem, path.extension().map(|ext| format!(".{}", ext.to_string_lossy())))
}

/// Where renaming `path` to `typed` takes it, as its kind names files
/// (a card's or keyword's slug, a style id, a folder name as typed);
/// `None` for the name it has. An error says why it can't.
pub(super) fn target(root: &Path, path: &Path, typed: &str) -> Result<Option<PathBuf>, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("A name can't be empty".into());
    }
    let named = |stem: String, ext: &str| match stem.is_empty() {
        true => Err(format!("“{typed}” has no letters or digits to name a file")),
        false => Ok(path.with_file_name(format!("{stem}{ext}"))),
    };
    let to = if path.is_dir() {
        if !card::moves::valid_folder_name(typed) {
            return Err(format!("“{typed}” isn't a folder name"));
        }
        path.with_file_name(typed)
    } else if card::keywords::files::is_keyword_file(path) {
        named(card::keywords::files::slug(typed.trim_end_matches(".toml").trim()), ".toml")?
    } else if card::art_styles::is_style_file(path) {
        let id = card::art_styles::slug(typed.strip_suffix(".toml").unwrap_or(typed));
        let in_top = path.parent() == Some(card::folders::art_styles_dir(root).as_path());
        if in_top && card::art_styles::is_builtin(&id) {
            return Err(format!("{id} is a built-in style's id"));
        }
        named(id, ".toml")?
    } else if files::is_card_file(path) {
        named(files::slug(typed.trim_end_matches(".toml").trim()), ".toml")?
    } else {
        let ext = name_and_extension(path).1.unwrap_or_default();
        let stem = typed.strip_suffix(ext.as_str()).unwrap_or(typed);
        if stem.contains(['/', '\\']) {
            return Err("A name can't contain / or \\".into());
        }
        named(stem.to_string(), &ext)?
    };
    if to == path {
        return Ok(None);
    }
    if to.exists() {
        return Err(format!("{} already exists", file_name(&to)));
    }
    Ok(Some(to))
}

impl Workspace {
    /// Turns `path`'s row into a field to rename it, the name selected.
    pub(super) fn start_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (name, _) = match self.library_row_name(&path) {
            Some(name) => (name, None),
            None => name_and_extension(&path),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.finish_rename(true, window, cx),
            InputEvent::Change => this.check_rename(cx),
            // As Zed: a click elsewhere renames (switching apps doesn't).
            InputEvent::Blur if window.is_window_active() => this.rename_on_blur(window, cx),
            _ => {}
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.renaming = Some(TreeRename { path: path.clone(), input, error: None, _subscription: subscription });
        self.select_tree_row(path, cx);
    }

    /// Shows why the name typed can't be used, as it's typed.
    fn check_rename(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let library = self.is_constructed();
        let Some(rename) = self.renaming.as_ref() else { return };
        let typed = rename.input.read(cx).value().to_string();
        let refused = if library { self.library_name_error(&rename.path, &typed) } else { None };
        let Some(rename) = self.renaming.as_mut() else { return };
        rename.error = match library {
            true => refused,
            false => target(&root, &rename.path, &typed).err().map(SharedString::from),
        };
        cx.notify();
    }

    /// The field lost the keys: renames, or drops a name that can't be
    /// used (saying why), since the field can't stay open without them.
    fn rename_on_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_constructed() {
            let Some(rename) = self.renaming.as_ref() else { return };
            let refused = self.library_name_error(&rename.path, &rename.input.read(cx).value());
            if let Some(why) = refused.as_ref().filter(|_| self.folder_key_of(&rename.path).is_some()) {
                self.notice = Some(format!("Not renamed: {why}").into());
            }
            return self.finish_rename(refused.is_none(), window, cx);
        }
        let root = self.root(cx);
        let Some(rename) = self.renaming.as_ref() else { return };
        let typed = rename.input.read(cx).value().to_string();
        match target(&root, &rename.path, &typed) {
            Ok(_) => self.finish_rename(true, window, cx),
            Err(err) => {
                self.renaming = None;
                self.notice = Some(format!("Not renamed: {err}").into());
                cx.notify();
            }
        }
    }

    /// Renames to the field's name if `commit` (as the row's kind does:
    /// [`target`]) and closes the field, the keys back in the tree on the
    /// row; a name that can't be used keeps the field open, saying why.
    pub(super) fn finish_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        if self.is_constructed() {
            let Some(rename) = self.renaming.as_ref() else { return };
            let (path, typed) = (rename.path.clone(), rename.input.read(cx).value().to_string());
            let result = if commit { self.rename_library_row(&path, &typed, window, cx) } else { Ok(()) };
            if let Err(err) = result {
                if let Some(rename) = self.renaming.as_mut() {
                    rename.error = Some(format!("{err:#}").into());
                }
                return cx.notify();
            }
            self.renaming = None;
            self.tree_focus.focus(window, cx);
            return cx.notify();
        }
        let Some(rename) = self.renaming.as_mut() else { return };
        let (path, typed) = (rename.path.clone(), rename.input.read(cx).value().to_string());
        let to = match commit.then(|| target(&root, &path, &typed)) {
            Some(Err(err)) => {
                rename.error = Some(err.into());
                cx.notify();
                return;
            }
            Some(Ok(to)) => to,
            None => None,
        };
        self.renaming = None;
        if let Some(to) = &to {
            if path.is_dir() {
                self.rename_folder(&path, &typed, window, cx);
            } else if card::keywords::files::is_keyword_file(&path) {
                self.rename_keyword_file(&path, &typed, window, cx);
            } else if card::art_styles::is_style_file(&path) {
                self.rename_art_style_file(&path, &typed, window, cx);
            } else if files::is_card_file(&path) {
                self.rename_card(&path, &typed, window, cx);
            } else {
                self.rename_project_file(&path, &typed, window, cx);
            }
            self.refresh_entries_from(cx);
            // The selection follows, unless the click that ended the
            // rename (focus moves as the next frame draws) chose a row.
            if to.exists() && self.tree_selected.as_ref() == Some(&path) {
                self.revealed = None;
                self.select_tree_row(to.clone(), cx);
            }
        }
        self.tree_focus.focus(window, cx);
        cx.notify();
    }

    /// Renames the card file at `path`, its tabs, print runs and review
    /// threads following.
    fn rename_card(&mut self, path: &Path, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        for tab in self.card_tabs_for(path, cx) {
            tab.update(cx, |tab, cx| tab.write_now(cx));
        }
        let root = self.root(cx);
        let before = card::card_ids::ids(&root);
        match files::rename_card_file(path, typed) {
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
                    card::card_ids::changes(&before, &card::card_ids::ids(&root), &[(path.to_path_buf(), to.clone())]);
                // Review threads follow too (`card::reviews`).
                card::reviews::follow_ids(&root, &renames);
                for (from, to) in renames {
                    self.runs_renamed(&from, &to, window, cx);
                }
            }
            Err(err) => self.notice = Some(format!("Couldn't rename: {err}").into()),
        }
    }

    /// `Enter` and `F2` in the tree: renames the selected row, or opens it
    /// (giving the file the keys) when it can't be renamed.
    pub(super) fn rename_selected_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let row = self.tree_selected.clone().and_then(|path| self.entries.iter().find(|entry| entry.path == path));
        match row.map(|entry| (entry.path.clone(), entry.is_dir)) {
            Some((path, _)) if self.library_row_name(&path).is_some() => self.start_rename(path, window, cx),
            Some((path, is_dir)) if !self.is_constructed() && can_rename(&root, &path, is_dir) => {
                self.start_rename(path, window, cx)
            }
            _ => self.open_selected_row(false, window, cx),
        }
    }

    /// The field in place of `path`'s name, if it's being renamed. Its
    /// clicks stay in it: they move the caret or select, and never reach
    /// the row (which would open the file, take the keys back to the tree
    /// and so close the field) or start dragging the row.
    pub(super) fn rename_field(&self, path: &Path, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self.renaming.as_ref().filter(|rename| rename.path == path)?;
        let colors = theme::colors(cx);
        let extension = if self.is_constructed() { None } else { name_and_extension(path).1 };
        let field = Input::new(&rename.input).small().when_some(extension, |input, ext| {
            input.suffix(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(ext))
        });
        Some(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .debug_selector(|| "tree-rename-field".into())
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .on_action(cx.listener(|this, _: &Escape, window, cx| this.finish_rename(false, window, cx)))
                .child(field)
                .when_some(rename.error.clone(), |el, error| {
                    el.child(
                        div()
                            .py_0p5()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.error)
                            .whitespace_normal()
                            .child(error),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn names_follow_each_kind_and_refuse_what_cant_be_used() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (rel, text) in [
            ("card/alpha.toml", "name = \"Alpha\"\n"),
            ("card/beta.toml", "name = \"Beta\"\n"),
            ("lore/world.md", "# World\n"),
            ("keywords/flying.toml", "name = \"Flying\"\n"),
        ] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), text).unwrap();
        }
        std::fs::create_dir_all(root.join("card/red")).unwrap();
        let alpha = root.join("card/alpha.toml");
        assert_eq!(target(root, &alpha, "alpha"), Ok(None), "unchanged");
        assert_eq!(target(root, &alpha, "Serra Angel"), Ok(Some(root.join("card/serra_angel.toml"))));
        assert_eq!(target(root, &alpha, "gamma.toml"), Ok(Some(root.join("card/gamma.toml"))));
        assert_eq!(target(root, &alpha, "beta"), Err("beta.toml already exists".into()));
        assert_eq!(target(root, &alpha, "  "), Err("A name can't be empty".into()));
        assert_eq!(target(root, &alpha, "!!!"), Ok(Some(root.join("card/card.toml"))), "as new cards are named");
        let world = root.join("lore/world.md");
        assert_eq!(target(root, &world, "Places"), Ok(Some(root.join("lore/Places.md"))));
        assert!(target(root, &world, "a/b").is_err());
        let flying = root.join("keywords/flying.toml");
        assert_eq!(target(root, &flying, "Double Strike"), Ok(Some(root.join("keywords/double-strike.toml"))));
        let red = root.join("card/red");
        assert_eq!(target(root, &red, "blue"), Ok(Some(root.join("card/blue"))));
        assert!(target(root, &red, "..").is_err());
    }
}
