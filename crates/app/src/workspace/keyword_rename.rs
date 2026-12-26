//! Renaming a keyword (`docs/keywords.md`, "Renaming"): its file from the
//! tree's Rename… (or "Keyword: Rename…"), asking whether the keyword's
//! name follows; its name from the Keywords page or the file's Preview.
//! Renaming the name writes it on the set's cards that use it
//! ([`card::keywords::rename`]); file, name and cards are one history
//! commit, so the Timeline undoes them together.

use std::path::{Path, PathBuf};

use card::keywords::Keyword;
use card::keywords::files as keyword_files;
use gpui_kit::*;

use super::archive::relative;
use super::render::file_name;
use super::*;
use crate::keywords_view::rename_summary;

actions!(workspace, [RenameKeyword]);

/// A keyword's name from what was typed as its file's new name: as typed
/// when it has capitals or spaces ("Letter of Marque"), else from the
/// file name, its words capitalized but small ones (`letter-of-marque`
/// → "Letter of Marque").
pub(super) fn name_from_file_name(typed: &str) -> String {
    let typed = typed.trim().trim_end_matches(".toml").trim();
    if typed.chars().any(|ch| ch.is_uppercase() || ch == ' ') {
        return typed.to_string();
    }
    let small = ["of", "the", "a", "an", "and", "or", "to", "in", "on", "for"];
    typed
        .split(['-', '_'])
        .filter(|word| !word.is_empty())
        .enumerate()
        .map(|(ix, word)| match ix > 0 && small.contains(&word) {
            true => word.to_string(),
            false => {
                let mut chars = word.chars();
                chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

impl Workspace {
    /// "Keyword: Rename…": the active keyword file's (or the Keywords
    /// page's keyword's) name in the file tree to edit.
    pub(super) fn rename_active_keyword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from_tab = self.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf());
        let from_page = match self.active_item() {
            Some(TabItem::Keywords(view)) => view.read(cx).selected_path(),
            _ => None,
        };
        let Some(path) = from_tab.filter(|path| keyword_files::is_keyword_file(path)).or(from_page) else {
            self.notice = Some("Open a keyword first".into());
            cx.notify();
            return;
        };
        self.left_open = true;
        let root = self.root(cx);
        let mut dir = path.parent();
        while let Some(parent) = dir.filter(|dir| dir.starts_with(&root) && *dir != root) {
            self.expanded.insert(parent.to_path_buf());
            dir = parent.parent();
        }
        self.refresh_entries_from(cx);
        self.start_rename(path, window, cx);
    }

    /// The tree's Rename… of a keyword file: to `typed` as a file name
    /// (lowercase, dashes). When the name typed isn't the keyword's,
    /// asks whether the keyword is renamed too, on its cards.
    pub(super) fn rename_keyword_file(
        &mut self,
        path: &Path,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = typed.trim().trim_end_matches(".toml").trim();
        if typed.is_empty() {
            return;
        }
        let to = path.with_file_name(format!("{}.toml", keyword_files::slug(typed)));
        if to == path {
            return;
        }
        if to.exists() {
            self.notice = Some(format!("Couldn't rename: {} already exists", file_name(&to)).into());
            return;
        }
        let text = self.current_text(path, cx).unwrap_or_default();
        let old = Keyword::from_toml(&text).ok().filter(|keyword| !keyword.name.trim().is_empty());
        let new_name = name_from_file_name(typed);
        let Some(old) = old.filter(|old| keyword_files::slug(&old.name) != keyword_files::slug(&new_name)) else {
            self.relocate(path.to_path_buf(), to, "Rename", window, cx);
            return;
        };
        let new = card::keywords::rename::renamed(&old, &new_name);
        let cards = self.keyword_card_writes(&old, &new, cx).len();
        let on = match cards {
            0 => "No card uses it yet.".to_string(),
            1 => format!("It's on 1 card, which says {} instead.", new.head()),
            n => format!("It's on {n} cards, which say {} instead.", new.head()),
        };
        let detail = format!(
            "{} becomes {}. {on} One step in the history; the Timeline undoes it.",
            file_name(path),
            file_name(&to)
        );
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Rename the keyword {} to {} too?", old.name.trim(), new.name),
            Some(&detail),
            &["Rename File and Keyword", "Rename File Only", "Cancel"],
            cx,
        );
        let path = path.to_path_buf();
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await.ok();
            this.update_in(cx, |this, window, cx| match answer {
                Some(0) => {
                    let text = keyword_files::with_fields(&text, &new);
                    this.rename_keyword(&path, &text, &old, &new, Some(to), window, cx);
                }
                Some(1) => this.relocate(path, to, "Rename", window, cx),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    /// The set's card files that renaming `old` to `new` changes, with
    /// their new text (from their tabs when open).
    fn keyword_card_writes(&self, old: &Keyword, new: &Keyword, cx: &App) -> Vec<(PathBuf, String)> {
        files::card_files(&self.root(cx))
            .into_iter()
            .filter_map(|card| {
                let text = self.current_text(&card, cx)?;
                Some((card, card::keywords::rename::rename_in_card(&text, old, new)?))
            })
            .collect()
    }

    /// Renames the keyword at `path` from `old` to `new`: its file's new
    /// `text`, the set's cards that use it, and the file moved to
    /// `move_to` if given, as one history commit. Returns the summary
    /// ("Renamed Pack to Herd on 24 cards"), which the status bar shows.
    #[allow(clippy::too_many_arguments)] // The rename's parts, and GPUI's window and context.
    pub(super) fn rename_keyword(
        &mut self,
        path: &Path,
        text: &str,
        old: &Keyword,
        new: &Keyword,
        move_to: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        let root = self.root(cx);
        self.write_all(cx);
        self.commit_history_now(None);
        let mut path = path.to_path_buf();
        let mut moved = String::new();
        if let Some(to) = move_to {
            match card::moves::move_path(&path, &to) {
                Ok(()) => {
                    for tab in self.all_items() {
                        if let TabItem::Card(tab) = tab
                            && tab.read(cx).path() == path
                        {
                            tab.update(cx, |tab, _| tab.set_path(to.clone()));
                        }
                    }
                    self.tree_selected = Some(to.clone());
                    moved = format!(
                        " ({} to {})",
                        relative(&root, &path).unwrap_or_default(),
                        relative(&root, &to).unwrap_or_default()
                    );
                    path = to;
                    self.save_session(cx);
                }
                Err(err) => {
                    self.notice = Some(format!("Couldn't rename the file: {err}").into());
                    cx.notify();
                }
            }
        }
        self.write_text(&path, text, window, cx);
        let writes = self.keyword_card_writes(old, new, cx);
        for (card, text) in &writes {
            self.write_text(card, text, window, cx);
        }
        let summary = rename_summary(&old.name, &new.name, writes.len());
        let message = format!("Rename keyword {} to {}", old.name.trim(), new.name.trim());
        let message = match writes.len() {
            0 => format!("{message}{moved}"),
            1 => format!("{message} on 1 card{moved}"),
            n => format!("{message} on {n} cards{moved}"),
        };
        self.commit_history(Some(message), cx);
        self.notice = Some(summary.clone().into());
        self.refresh_entries_from(cx);
        cx.notify();
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::name_from_file_name;

    #[test]
    fn names_keywords_from_file_names() {
        assert_eq!(name_from_file_name("herd"), "Herd");
        assert_eq!(name_from_file_name("letter-of-marque.toml"), "Letter of Marque");
        assert_eq!(name_from_file_name("Letter of marque"), "Letter of marque");
    }
}
