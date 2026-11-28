//! The set's keywords in the workspace (`docs/keywords.md`): moving an
//! older set's `[[keywords]]` out of `set.toml` into `keywords/` files
//! when it opens.

use gpui_kit::*;

use super::*;

impl Workspace {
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
