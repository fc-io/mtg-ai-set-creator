//! The tabs open in a set, kept in `<set>/.mtg/session.toml` so the next
//! launch opens them again (and nothing when there were none), and the
//! set overview's filter (`[overview]`, `card::filter`).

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
    /// The set overview's filter and sort.
    #[serde(default, skip_serializing_if = "CardFilter::is_default_filter")]
    pub overview: CardFilter,
}

/// The overview filter the set had last time.
pub fn load_overview_filter(root: &Path) -> CardFilter {
    Session::load(root).overview
}

/// Keeps the overview's filter, leaving the tabs as they are.
pub fn save_overview_filter(root: &Path, filter: &CardFilter) {
    let mut session = Session::load(root);
    session.overview = filter.clone();
    session.save(root);
}

fn session_path(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join(SESSION_FILE)
}

impl Session {
    pub fn load(root: &Path) -> Session {
        std::fs::read_to_string(session_path(root)).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    /// Writes the session if it changed.
    pub fn save(&self, root: &Path) {
        if Session::load(root) == *self {
            return;
        }
        let path = session_path(root);
        let written = toml::to_string(self).map_err(std::io::Error::other).and_then(|text| {
            std::fs::create_dir_all(path.parent().unwrap_or(root))?;
            files::atomic_write(&path, &text)
        });
        if let Err(err) = written {
            eprintln!("couldn't write {}: {err}", path.display());
        }
    }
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
        // The overview keeps its filter itself.
        Session { tabs, active: self.active, overview: Session::load(&root).overview }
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
            overview: CardFilter { colors: "U".into(), ..Default::default() },
        };
        session.save(dir.path());
        assert!(dir.path().join(".mtg/session.toml").is_file());
        assert_eq!(Session::load(dir.path()), session);
    }
}
