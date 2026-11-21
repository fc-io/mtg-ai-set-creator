//! The tabs a set had open, so it opens again as it was left:
//! `<set>/.mtg/session.toml`, written when the set closes (switching sets
//! or quitting) and read when it opens. Paths are relative to the set;
//! tabs whose files are gone are dropped when it's read.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::APP_DIR;
use crate::project::atomic_write;

pub const FILE: &str = "session.toml";

/// The set overview's tab, which has no file of its own.
pub const OVERVIEW: &str = "<overview>";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Open tabs, left to right: files relative to the set, or [`OVERVIEW`].
    #[serde(default)]
    pub tabs: Vec<String>,
    /// The active tab's index in `tabs`.
    #[serde(default)]
    pub active: usize,
}

pub fn path(root: &Path) -> PathBuf {
    root.join(APP_DIR).join(FILE)
}

/// The set's last session, keeping only tabs that can open again.
pub fn load(root: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(path(root)).ok()?;
    let saved: Session = toml::from_str(&text).ok()?;
    let mut session = Session::default();
    for (ix, tab) in saved.tabs.iter().enumerate() {
        if tab != OVERVIEW && !root.join(tab).is_file() {
            continue;
        }
        if ix == saved.active {
            session.active = session.tabs.len();
        }
        session.tabs.push(tab.clone());
    }
    session.active = session.active.min(session.tabs.len().saturating_sub(1));
    Some(session)
}

pub fn save(root: &Path, session: &Session) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join(APP_DIR))?;
    let text = toml::to_string(session).map_err(std::io::Error::other)?;
    atomic_write(&path(root), &text)
}

/// A tab's entry: its path relative to `root`, if it's in the set.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(root).ok()?.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_drops_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::write(root.join("cards/a.toml"), "").unwrap();
        std::fs::write(root.join("cards/c.toml"), "").unwrap();
        let session = Session {
            tabs: vec!["cards/a.toml".into(), "cards/gone.toml".into(), OVERVIEW.into(), "cards/c.toml".into()],
            active: 3,
        };
        save(root, &session).unwrap();
        let loaded = load(root).unwrap();
        assert_eq!(loaded.tabs, ["cards/a.toml", OVERVIEW, "cards/c.toml"]);
        assert_eq!(loaded.active, 2);
    }

    #[test]
    fn active_on_a_missing_tab_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.toml"), "").unwrap();
        save(root, &Session { tabs: vec!["a.toml".into(), "gone.toml".into()], active: 1 }).unwrap();
        assert_eq!(load(root).unwrap().active, 0);
        assert!(load(&root.join("nope")).is_none());
        assert_eq!(relative(root, &root.join("cards/x.toml")).as_deref(), Some("cards/x.toml"));
        assert_eq!(relative(root, Path::new("/elsewhere/x.toml")), None);
    }
}
