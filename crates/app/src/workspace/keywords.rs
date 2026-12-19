//! The set's keywords in the workspace (`docs/keywords.md`): the Keywords
//! page ([`crate::keywords_view`], Set ▸ Keywords…), New Keyword… (in
//! `keywords/` or a subfolder of it, from the file tree's +), the edits
//! a keyword's page or Preview makes, and moving an older set's
//! `[[keywords]]` out of `set.toml` into `keywords/` files when it opens.

use gpui_kit::*;

use super::*;
use crate::keywords_view::{KeywordsEvent, KeywordsView};

actions!(workspace, [OpenKeywords, NewKeyword, NewCardType]);

impl Workspace {
    /// Shows the Keywords page, opening it if it isn't open, with the
    /// keyword named (or with the id) `select` shown.
    pub(super) fn open_keywords(&mut self, select: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.all_items().find_map(|tab| match tab {
            TabItem::Keywords(view) => Some(view.clone()),
            _ => None,
        });
        if let Some(view) = open {
            if let Some(select) = select {
                view.update(cx, |view, cx| view.select(select, window, cx));
            }
            self.show_existing(|tab, _| matches!(tab, TabItem::Keywords(_)), window, cx);
            return;
        }
        let item = self.new_keywords(select, window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_keywords(
        &mut self,
        select: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|_| KeywordsView::new(&root, select));
        view.update(cx, |view, cx| view.make_fields(window, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, _, event: &KeywordsEvent, window, cx| {
            this.run_keywords_event(event, window, cx)
        }));
        TabItem::Keywords(view)
    }

    /// Does what the Keywords page, or a keyword file's Preview, asks.
    pub(super) fn run_keywords_event(&mut self, event: &KeywordsEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            KeywordsEvent::Open(path) => self.open_path(path.clone(), window, cx),
            // Into the file's tab when it has one, so its text follows.
            KeywordsEvent::Write(path, text) => match self.card_tab_for(path, cx) {
                Some(tab) => tab.update(cx, |tab, cx| tab.set_text(text, window, cx)),
                None => {
                    if let Err(err) = files::atomic_write(path, text) {
                        self.notice = Some(format!("Couldn't write {}: {err}", path.display()).into());
                        cx.notify();
                    }
                }
            },
            KeywordsEvent::Rename { path, text, old, new } => {
                self.rename_keyword(path, text, old, new, None, window, cx);
            }
        }
    }

    /// A new keyword file in `dir` (`keywords/` or a subfolder of it),
    /// opened on its Preview to fill in.
    pub(super) fn new_keyword_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let keyword = card::keywords::Keyword {
            name: "New keyword".into(),
            pattern: "New keyword {N}".into(),
            reminder: "Reminder text: what it does, with {N:words} for the number.".into(),
            auto_reminder: true,
            ..Default::default()
        };
        match card::keywords::files::write_new(&root, Some(&dir), &keyword) {
            Ok(path) => {
                self.expanded.insert(dir);
                self.refresh_entries_from(cx);
                self.open_path(path, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't write a keyword file: {err}").into()),
        }
        cx.notify();
    }

    pub(super) fn new_card_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        match card::card_types::create(&root) {
            Ok(path) => {
                self.expanded.insert(root.join(card::card_types::DIR));
                self.refresh_entries_from(cx);
                self.open_path(path, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't create a card type: {err}").into()),
        }
        cx.notify();
    }

    /// Set ▸ New Keyword…: one in `keywords/`.
    pub(super) fn new_keyword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = card::folders::keywords_dir(&self.root(cx));
        self.new_keyword_in(dir, window, cx);
    }

    /// A set from before keyword files: its `set.toml`'s `[[keywords]]`
    /// become files in `keywords/` ([`card::keywords::files::migrate`]), in
    /// a history commit of their own (the history is held meanwhile, so
    /// the opening snapshot can't take half of it). What to tell the user,
    /// if anything happened.
    pub(super) fn migrate_keywords(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        use card::keywords::files;
        if !files::needs_migration(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let told = match files::migrate(root) {
            Ok(Some(migrated)) => {
                let n = migrated.written.len();
                let mut line = format!(
                    "Moved {n} keyword{} from set.toml to keywords/, one file each",
                    if n == 1 { "" } else { "s" }
                );
                if !migrated.skipped.is_empty() {
                    line.push_str(&format!(" ({} had a file already)", migrated.skipped.join(", ")));
                }
                Some(line)
            }
            Ok(None) => None,
            Err(err) => Some(format!("Couldn't move the keywords out of set.toml: {err:#}")),
        };
        snapshot("Move the set's keywords to keywords/");
        drop(guard);
        self.project.update(cx, |project, _| project.reload_set());
        self.refresh_entries_from(cx);
        told
    }
}
