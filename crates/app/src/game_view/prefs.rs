//! What the table remembers about each game for this folder, outside the
//! game file: the toggles a person set and the AI requests the game has
//! cost. Kept in `.mtg/game-view.toml` beside the set's (or the Play
//! library's) other view state, never in `games/`.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub(super) const FILE: &str = ".mtg/game-view.toml";

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GamePrefs {
    /// The free local rules hints under log lines.
    #[serde(default = "yes")]
    pub hints: bool,
    /// The judge comments on a person's plays without being asked.
    #[serde(default)]
    pub judge: bool,
    /// Two people: cover the table when it turns.
    #[serde(default = "yes")]
    pub hide_hands: bool,
    /// Two people: both hands face up.
    #[serde(default)]
    pub show_both: bool,
    /// AI requests this game has sent, every role.
    #[serde(default)]
    pub requests: usize,
    /// Of those, the judge's comments nobody asked for.
    #[serde(default)]
    pub comments: usize,
}

impl Default for GamePrefs {
    fn default() -> Self {
        Self { hints: true, judge: false, hide_hands: true, show_both: false, requests: 0, comments: 0 }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    games: BTreeMap<String, GamePrefs>,
}

fn read(root: &Path) -> File {
    std::fs::read_to_string(root.join(FILE)).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
}

/// `id`'s remembered choices, or the defaults.
pub(crate) fn load(root: &Path, id: &str) -> GamePrefs {
    read(root).games.get(id).copied().unwrap_or_default()
}

/// Remember `id`'s choices. View state: a failure to write loses
/// nothing of the game.
pub(crate) fn save(root: &Path, id: &str, prefs: GamePrefs) {
    let mut file = read(root);
    if file.games.get(id) == Some(&prefs) {
        return;
    }
    file.games.insert(id.to_owned(), prefs);
    let path = root.join(FILE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    if let Ok(text) = toml::to_string(&file) {
        card::project::atomic_write(&path, &text).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_games_choices_are_remembered_beside_the_games_not_in_them() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path(), "a"), GamePrefs::default());
        let prefs = GamePrefs { judge: true, hints: false, requests: 3, ..GamePrefs::default() };
        save(dir.path(), "a", prefs);
        assert_eq!(load(dir.path(), "a"), prefs);
        assert_eq!(load(dir.path(), "b"), GamePrefs::default());
        assert!(dir.path().join(FILE).is_file());
        assert!(!dir.path().join("games").exists());
    }
}
