//! The Keywords page (Set ▸ Keywords…, `docs/keywords.md`): the set's
//! keyword files ([`card::keywords::files::list`]) listed on the left, the
//! selected one on the right: its fields, edited in place and saved by
//! themselves ([`fields`]), its parameters explained, example cards with
//! sample values drawn by the real renderer with the reminder text, and
//! the set's cards that use it ([`card::keywords::preview`]). It reads the
//! folder again when files change ([`KeywordsView::files_changed`]).
//!
//! A keyword file's tab shows its Preview with the same view on that one
//! keyword ([`KeywordsView::for_file`]): no list, following the editor's
//! text, its edits going into that text ([`KeywordsEvent::Write`]).

mod fields;
mod render;

pub use fields::rename_summary;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use card::keywords::files::{self as keyword_files, KeywordEntry};
use card::keywords::{Keyword, preview};
use card::{Card, SetMeta};
use gpui_kit::*;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/keywords";

/// What the workspace (or a keyword file's tab) does for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum KeywordsEvent {
    /// Opens a file (a keyword's TOML, a card) in a tab.
    Open(PathBuf),
    /// Writes a keyword file's new text: its tab takes it if one is open.
    Write(PathBuf, String),
    /// The keyword at `path` renamed from `old` to `new` (its file's new
    /// text `text`): the workspace writes it and renames it on the set's
    /// cards, as one history step.
    Rename { path: PathBuf, text: String, old: Box<Keyword>, new: Box<Keyword> },
}

impl EventEmitter<KeywordsEvent> for KeywordsView {}

/// A card of the set, for "Used on".
#[derive(Clone)]
struct SetCard {
    id: String,
    path: PathBuf,
    card: Card,
}

pub struct KeywordsView {
    root: PathBuf,
    path: PathBuf,
    entries: Vec<KeywordEntry>,
    /// The selected keyword's id.
    selected: Option<String>,
    /// The selected keyword file's text as last read or written, which
    /// edits change ([`keyword_files::with_fields`]).
    text: String,
    /// The set, for drawing its cards (its keywords as the files say).
    set: SetMeta,
    cards: Vec<SetCard>,
    fields: Option<fields::Fields>,
    message: Option<SharedString>,
    scroll: ScrollHandle,
    /// A keyword file's Preview: the one keyword its tab gives.
    single: bool,
    save_task: Option<Task<()>>,
}

impl KeywordsView {
    /// The Keywords page, `select` (a keyword's name or id) shown.
    pub fn new(root: &Path, select: Option<&str>) -> Self {
        let mut view = Self::empty(root, root.join(TAB_FILE), false);
        view.reload();
        if let Some(wanted) = select {
            view.select_quietly(wanted);
        }
        view
    }

    /// The view a keyword file's tab shows as its Preview.
    pub fn for_file(root: &Path, entry: KeywordEntry, text: String) -> Self {
        let mut view = Self::empty(root, entry.path.clone(), true);
        view.selected = Some(entry.id.clone());
        view.entries = vec![entry];
        view.text = text;
        view.read_set();
        view
    }

    fn empty(root: &Path, path: PathBuf, single: bool) -> Self {
        Self {
            root: root.to_path_buf(),
            path,
            entries: Vec::new(),
            selected: None,
            text: String::new(),
            set: SetMeta::default(),
            cards: Vec::new(),
            fields: None,
            message: None,
            scroll: ScrollHandle::new(),
            single,
            save_task: None,
        }
    }

    /// Makes the selected keyword's fields (which need the window).
    pub fn make_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_fields(window, cx);
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Shows `entry` (the keyword file's text as last parsed), in a
    /// keyword file's Preview.
    pub fn set_entry(&mut self, entry: &KeywordEntry, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.first() == Some(entry) && self.text == text {
            return;
        }
        self.entries = vec![entry.clone()];
        self.selected = Some(entry.id.clone());
        self.text = text.to_string();
        self.sync_fields(window, cx);
        cx.notify();
    }

    /// The set and its cards, read again.
    fn read_set(&mut self) {
        self.set = card::project::load_set(&self.root).unwrap_or_default();
        self.cards = card::card_ids::ids(&self.root)
            .into_iter()
            .filter_map(|id| {
                let card = Card::from_toml(&std::fs::read_to_string(&id.path).ok()?).ok()?;
                Some(SetCard { id: id.id, path: id.path, card })
            })
            .collect();
    }

    fn reload(&mut self) {
        self.read_set();
        if self.single {
            return;
        }
        self.entries = keyword_files::list(&self.root);
        if !self.selected.as_ref().is_some_and(|id| self.entries.iter().any(|entry| entry.id == *id)) {
            self.selected = self.entries.first().map(|entry| entry.id.clone());
        }
        self.text =
            self.selected_entry().and_then(|entry| std::fs::read_to_string(&entry.path).ok()).unwrap_or_default();
    }

    /// Reads the keywords (and the cards) again when a file of the set
    /// changed.
    pub fn files_changed(&mut self, paths: &HashSet<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let dir = card::folders::keywords_dir(&self.root);
        let relevant = paths.iter().any(|path| {
            path.starts_with(&dir)
                || card::project::is_card_file(path)
                || *path == self.root.join(card::project::SET_FILE)
        });
        if !relevant {
            return;
        }
        // Edits not saved yet win over the file.
        if self.save_task.is_some() {
            self.read_set();
        } else {
            self.reload();
            self.sync_fields(window, cx);
        }
        cx.notify();
    }

    /// The selected keyword, as last read or written.
    #[cfg(test)]
    pub fn selected_keyword(&self) -> Option<&KeywordEntry> {
        self.selected_entry()
    }

    /// The selected keyword's file.
    pub fn selected_path(&self) -> Option<PathBuf> {
        self.selected_entry().map(|entry| entry.path.clone())
    }

    fn selected_entry(&self) -> Option<&KeywordEntry> {
        let id = self.selected.as_ref()?;
        self.entries.iter().find(|entry| entry.id == *id)
    }

    /// Selects the keyword named or with the id `wanted`, without a window.
    fn select_quietly(&mut self, wanted: &str) {
        let found = self
            .entries
            .iter()
            .find(|entry| entry.id == wanted || entry.keyword.name.trim().eq_ignore_ascii_case(wanted.trim()));
        if let Some(entry) = found {
            self.selected = Some(entry.id.clone());
            self.text = std::fs::read_to_string(&entry.path).unwrap_or_default();
            self.fields = None;
        }
    }

    /// Shows the keyword named or with the id `wanted`.
    pub fn select(&mut self, wanted: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write_now(cx);
        self.select_quietly(wanted);
        self.message = None;
        self.sync_fields(window, cx);
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// A new keyword file in `keywords/`, shown (in its own tab from a
    /// keyword file's Preview).
    fn new_keyword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keyword = Keyword {
            name: "New keyword".into(),
            pattern: "New keyword {N}".into(),
            reminder: "Reminder text: what it does, with {N:words} for the number.".into(),
            auto_reminder: true,
            ..Default::default()
        };
        match keyword_files::write_new(&self.root, None, &keyword) {
            Ok(path) if self.single => cx.emit(KeywordsEvent::Open(path)),
            Ok(path) => {
                self.reload();
                let id = keyword_files::id_of(&path);
                self.select(&id, window, cx);
                if let Some(fields) = &self.fields {
                    fields.focus_name(window, cx);
                }
            }
            Err(err) => self.message = Some(format!("Couldn't write a keyword file: {err}").into()),
        }
        cx.notify();
    }

    /// The set's cards that use `keyword`.
    fn cards_using(&self, keyword: &Keyword) -> Vec<&SetCard> {
        self.cards.iter().filter(|card| preview::uses(&card.card, keyword)).collect()
    }

    /// The set's cards as the page has them with `old` renamed to `new`
    /// (the workspace writes their files); how many changed.
    fn rename_cards(&mut self, old: &Keyword, new: &Keyword) -> usize {
        use card::keywords::rename::rename_in_text;
        let mut changed = 0;
        for set_card in &mut self.cards {
            let card = &mut set_card.card;
            let name = card.name.clone();
            let mut renamed = false;
            if let Some(rules) = card.rules_text.as_deref().and_then(|rules| rename_in_text(rules, old, new, &[&name]))
            {
                card.rules_text = Some(rules);
                renamed = true;
            }
            for face in &mut card.faces {
                let names = [face.name.as_str(), name.as_str()];
                if let Some(rules) =
                    face.rules_text.as_deref().and_then(|rules| rename_in_text(rules, old, new, &names))
                {
                    face.rules_text = Some(rules);
                    renamed = true;
                }
            }
            changed += usize::from(renamed);
        }
        changed
    }
}
