//! The tabs open in a set, kept in `<set>/.mtg/session.toml` so the next
//! launch opens them again (and nothing when there were none), the card
//! filter every card view shares (`[filter]`, `card::filter`).

use std::path::{Path, PathBuf};

use card::filter::CardFilter;
use serde::{Deserialize, Serialize};

use super::*;

/// The file, under the set's `.mtg/` (left out of git and the history).
const SESSION_FILE: &str = "session.toml";

/// What `session.toml` holds: the open tabs as paths relative to the set
/// (`set.toml` is the overview), and which one is active.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Session {
    #[serde(default)]
    pub tabs: Vec<String>,
    #[serde(default)]
    pub active: usize,
    /// The card filter ([`crate::filters`]).
    #[serde(default, skip_serializing_if = "CardFilter::is_empty")]
    pub filter: CardFilter,
}

/// The card filter the set had last time.
pub fn load_card_filter(root: &Path) -> CardFilter {
    Session::load(root).filter
}

/// Keeps the card filter, leaving the tabs as they are.
pub fn save_card_filter(root: &Path, filter: &CardFilter) {
    let mut session = Session::load(root);
    session.filter = filter.clone();
    session.save(root);
}

fn session_path(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join(SESSION_FILE)
}

impl Session {
    pub fn load(root: &Path) -> Session {
        std::fs::read_to_string(session_path(root)).ok().and_then(|text| Session::parse(&text)).unwrap_or_default()
    }

    /// Reads `session.toml`; a file from before the shared filter had it
    /// under `[overview]`, with an archetype (now gone, so dropped). The
    /// overview's old sort and numbers there are ignored.
    fn parse(text: &str) -> Option<Session> {
        let table: toml::Table = toml::from_str(text).ok()?;
        let mut session: Session = table.clone().try_into().ok()?;
        if !table.contains_key("filter")
            && let Some(old) = table.get("overview")
        {
            session.filter = old.clone().try_into().unwrap_or_default();
        }
        Some(session)
    }

    /// Writes the session if the file differs (an old one is rewritten).
    pub fn save(&self, root: &Path) {
        let path = session_path(root);
        let Ok(text) = toml::to_string(self) else { return };
        match std::fs::read_to_string(&path) {
            Ok(old) if old == text => return,
            Err(_) if *self == Session::default() => return,
            _ => {}
        }
        let written =
            std::fs::create_dir_all(path.parent().unwrap_or(root)).and_then(|()| files::atomic_write(&path, &text));
        if let Err(err) = written {
            eprintln!("couldn't write {}: {err}", path.display());
        }
    }
}

/// Points the session's paths in the renamed folders (`renames`, as
/// `card::folders::rename_legacy_folders` did them) at the new ones.
pub(super) fn rename_folders(root: &Path, renames: &[(&str, &str)]) {
    let mut session = Session::load(root);
    for rel in session.tabs.iter_mut() {
        *rel = renamed(rel, renames);
    }
    session.save(root);
}

/// `rel` with its first folder renamed if `renames` names it.
fn renamed(rel: &str, renames: &[(&str, &str)]) -> String {
    for (from, to) in renames {
        if rel == *from {
            return to.to_string();
        }
        if let Some(rest) = rel.strip_prefix(from).and_then(|rest| rest.strip_prefix('/')) {
            return format!("{to}/{rest}");
        }
    }
    rel.to_string()
}

impl Workspace {
    /// The open tabs, for `session.toml`.
    fn session(&self, cx: &App) -> Session {
        let root = self.root(cx);
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let path = match tab {
                    TabItem::Overview(_) => Path::new(files::SET_FILE),
                    tab => tab.path(cx).strip_prefix(&root).unwrap_or(tab.path(cx)),
                };
                path.to_string_lossy().replace('\\', "/")
            })
            .collect();
        // The filter is kept as it changes.
        let Session { filter, .. } = Session::load(&root);
        Session { tabs, active: self.active, filter }
    }

    /// Writes the open tabs to `session.toml`, unless they are being
    /// opened from it.
    pub(super) fn save_session(&self, cx: &App) {
        if !self.restoring_session {
            self.session(cx).save(&self.root(cx));
        }
    }

    /// Opens the tabs the set had open last time, those still there.
    pub(super) fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let session = Session::load(&root);
        self.restoring_session = true;
        for rel in &session.tabs {
            let path = root.join(rel);
            if rel == files::SET_FILE {
                self.open_overview(window, cx);
            } else if rel == crate::archive_view::TAB_FILE {
                self.open_archive(window, cx);
            } else if rel == crate::history_timeline::TAB_FILE {
                self.open_timeline(window, cx);
            } else if rel == crate::settings_view::TAB_FILE {
                self.open_settings(window, cx);
            } else if rel == crate::filters::TAB_FILE {
                self.open_filters(window, cx);
            } else if path.is_file() {
                self.open_path(path, window, cx);
            }
        }
        // Each tab opens after the active one, so they are in order.
        let active = session.active.min(self.tabs.len().saturating_sub(1));
        self.restoring_session = false;
        if !self.tabs.is_empty() {
            self.activate(active, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CardFilter, Session};

    #[test]
    fn round_trips_and_defaults_to_nothing_open() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Session::load(dir.path()), Session::default());
        let session = Session {
            tabs: vec!["cards/serra_angel.toml".into(), "set.toml".into()],
            active: 1,
            filter: CardFilter { colors: "U".into(), ..Default::default() },
        };
        session.save(dir.path());
        assert!(dir.path().join(".mtg/session.toml").is_file());
        assert_eq!(Session::load(dir.path()), session);
    }

    #[test]
    fn renaming_folders_moves_the_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let session =
            Session { tabs: vec!["cards/a.toml".into(), "art/a.png".into(), "set.toml".into()], ..Default::default() };
        session.save(dir.path());
        super::rename_folders(dir.path(), &[("cards", "card"), ("art", "card art")]);
        assert_eq!(Session::load(dir.path()).tabs, ["card/a.toml", "card art/a.png", "set.toml"]);
        assert_eq!(super::renamed("artwork/a.png", &[("art", "card art")]), "artwork/a.png");
    }

    #[test]
    fn moves_the_old_overview_filter_dropping_archetype() {
        let dir = tempfile::tempdir().unwrap();
        let old = "tabs = [\"set.toml\"]\nactive = 0\n\n[overview]\ncolors = \"U\"\nrarities = [\"rare\"]\n\
                   archetype = \"UR\"\ntext = \"angel\"\nsort = \"manavalue\"\n";
        std::fs::create_dir_all(dir.path().join(".mtg")).unwrap();
        std::fs::write(dir.path().join(".mtg/session.toml"), old).unwrap();
        let session = Session::load(dir.path());
        assert_eq!(
            session.filter,
            CardFilter { colors: "U".into(), rarities: vec!["rare".into()], ..Default::default() }
        );
        session.save(dir.path());
        let text = std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap();
        assert!(text.contains("[filter]") && !text.contains("archetype") && !text.contains("angel"), "{text}");
        assert!(!text.contains("[overview]") && !text.contains("sort"), "{text}");
        assert_eq!(Session::load(dir.path()), session);
        // Once kept as `[filter]`, a cleared filter stays cleared.
        let mut cleared = session;
        cleared.filter.clear();
        cleared.save(dir.path());
        assert!(Session::load(dir.path()).filter.is_empty());
    }
}
