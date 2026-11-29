//! A set from before the set symbol lived in the template: its
//! `set.toml`'s `symbol = "symbol.svg"` file moves to
//! `template/set-symbol/symbol.svg` when it opens ([`card::set_symbol`]).

use card::set_symbol::{self, Migrated, TEMPLATE_SYMBOL};
use gpui_kit::*;

use super::Workspace;

impl Workspace {
    /// Moves the set's root symbol into the template
    /// ([`set_symbol::migrate`]) in a history commit of its own (the
    /// history is held meanwhile, so the opening snapshot can't take half
    /// of it). What to tell the user, if anything happened.
    pub(super) fn migrate_set_symbol(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        if !set_symbol::needs_migration(root) {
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
        let told = match set_symbol::migrate(root) {
            Ok(Some(Migrated::Moved(file))) => Some(format!("Moved the set symbol {file} to {TEMPLATE_SYMBOL}")),
            Ok(Some(Migrated::Replaced(file))) => Some(format!(
                "Moved the set symbol {file} to {TEMPLATE_SYMBOL}; the template's old symbol is in the archive"
            )),
            Ok(Some(Migrated::Same(file))) => {
                Some(format!("The set symbol is {TEMPLATE_SYMBOL}; its copy {file} is in the archive"))
            }
            Ok(Some(Migrated::Line)) => None,
            Ok(None) => None,
            Err(err) => Some(format!("Couldn't move the set symbol into the template: {err:#}")),
        };
        snapshot("Move the set symbol into template/set-symbol/");
        drop(guard);
        self.project.update(cx, |project, _| project.reload_set());
        self.refresh_entries_from(cx);
        told
    }
}
