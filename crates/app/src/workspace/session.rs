//! The tabs open in a set, kept in `<set>/.mtg/session.toml` so the next
//! launch opens them again (and nothing when there were none), the card
//! filter every card view shares (`[filter]`, `card::filter`) and the set
//! overview's sort (`[overview]`).

use std::path::{Path, PathBuf};

use card::filter::{CardFilter, SortKey};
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
    /// The set overview's sort.
    #[serde(default, skip_serializing_if = "OverviewPrefs::is_default")]
    pub overview: OverviewPrefs,
}

/// How the set overview orders and counts its cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverviewPrefs {
    #[serde(skip_serializing_if = "is_default")]
    pub sort: SortKey,
    /// The overview's numbers count the filtered cards, not the set.
    #[serde(skip_serializing_if = "is_default")]
    pub stats_filtered: bool,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl OverviewPrefs {
    fn is_default(&self) -> bool {
        is_default(self)
    }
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

/// The overview's sort the set had last time.
pub fn load_overview_prefs(root: &Path) -> OverviewPrefs {
    Session::load(root).overview
}

pub fn save_overview_prefs(root: &Path, prefs: OverviewPrefs) {
    let mut session = Session::load(root);
    session.overview = prefs;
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
    /// under `[overview]`, with an archetype (now gone, so dropped).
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
        // The filter and the overview's sort are kept as they change.
        let Session { filter, overview, .. } = Session::load(&root);
        Session { tabs, active: self.active, filter, overview }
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
    use super::{CardFilter, OverviewPrefs, Session, SortKey};

    #[test]
    fn round_trips_and_defaults_to_nothing_open() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Session::load(dir.path()), Session::default());
        let session = Session {
            tabs: vec!["cards/serra_angel.toml".into(), "set.toml".into()],
            active: 1,
            filter: CardFilter { colors: "U".into(), ..Default::default() },
            overview: OverviewPrefs { sort: SortKey::Name, stats_filtered: true },
        };
        session.save(dir.path());
        assert!(dir.path().join(".mtg/session.toml").is_file());
        assert_eq!(Session::load(dir.path()), session);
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
        assert_eq!(session.overview, OverviewPrefs { sort: SortKey::ManaValue, stats_filtered: false });
        session.save(dir.path());
        let text = std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap();
        assert!(text.contains("[filter]") && !text.contains("archetype") && !text.contains("angel"), "{text}");
        assert_eq!(Session::load(dir.path()), session);
        // Once kept as `[filter]`, a cleared filter stays cleared.
        let mut cleared = session;
        cleared.filter.clear();
        cleared.save(dir.path());
        assert!(Session::load(dir.path()).filter.is_empty());
    }
}
