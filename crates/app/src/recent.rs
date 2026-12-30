//! The sets opened lately, newest first, for the set switcher and File ▸
//! Open Recent: `~/Library/Application Support/mtg-ai-set-creator/recent.toml`.
//! A set goes to the top each time it opens; its name and code are
//! remembered from then, so sets whose folders are gone still show (grayed,
//! removable). A checkout's `examples/sample-set`, which never opens, shows
//! as the app's copy of the Sample Set ([`crate::repo_sample`]), once.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How many sets the list keeps by default (the "sets remembered" setting).
#[cfg(test)]
const MAX: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentSet {
    pub path: PathBuf,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub code: String,
    /// Seconds since the Unix epoch.
    #[serde(default)]
    pub last_opened: u64,
}

impl RecentSet {
    /// Whether the folder is still a set (it has a `set.toml`).
    pub fn exists(&self) -> bool {
        self.path.join(card::project::SET_FILE).is_file()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentSets {
    #[serde(default, rename = "set")]
    pub sets: Vec<RecentSet>,
}

/// Where the list lives; `MTG_RECENT_FILE` overrides it (tests, screenshots).
pub fn file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_RECENT_FILE") {
        return Some(PathBuf::from(path));
    }
    // Unit tests never read or write the user's list.
    if cfg!(test) {
        return None;
    }
    Some(dirs::data_dir()?.join("mtg-ai-set-creator").join("recent.toml"))
}

impl RecentSets {
    /// The list on disk, a checkout's sample in it as the app's copy
    /// ([`Self::fold_checkout_samples`]): what the set switcher, Open
    /// Recent, Play Mode and the agent list.
    pub fn load() -> Self {
        let mut recent = file().map(|path| Self::load_from(&path)).unwrap_or_default();
        recent.fold_checkout_samples(crate::project::sample_copy);
        recent
    }

    /// Shows a checkout's sample (which opens as the app's copy of the
    /// Sample Set, [`crate::repo_sample`]) as that copy, `copy()`, once:
    /// where the newest of them was, unless the copy is listed above it.
    /// Without a copy yet, only the newest sample stays (opening it makes
    /// the copy). Saved with the next change to the list.
    pub fn fold_checkout_samples(&mut self, copy: impl FnOnce() -> Option<PathBuf>) {
        let is_sample = |set: &RecentSet| sync::sample::checkout::is_checkout_sample(&set.path);
        if !self.sets.iter().any(is_sample) {
            return;
        }
        let copy = copy().map(|copy| card::platform::canonical_or_same(&copy));
        let mut sample_kept = false;
        let mut kept: Vec<RecentSet> = Vec::new();
        for mut set in std::mem::take(&mut self.sets) {
            if is_sample(&set) {
                match &copy {
                    Some(copy) => set.path = copy.clone(),
                    None if sample_kept => continue,
                    None => sample_kept = true,
                }
            }
            if !kept.iter().any(|other| other.path == set.path) {
                kept.push(set);
            }
        }
        self.sets = kept;
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = file() else { return };
        if let Err(err) = self.save_to(&path) {
            eprintln!("mtg-ai-set-creator: can't write {}: {err}", path.display());
        }
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        card::project::atomic_write(path, &text)
    }

    /// Puts the set at `path` first, as opened now.
    pub fn touch(&mut self, path: &Path, name: &str, code: &str) {
        self.sets.retain(|set| set.path != path);
        self.sets.insert(
            0,
            RecentSet { path: path.to_path_buf(), name: name.to_string(), code: code.to_string(), last_opened: now() },
        );
        self.sets.truncate(crate::settings::get_u32(crate::settings::Key::RecentMax).max(1) as usize);
    }

    pub fn remove(&mut self, path: &Path) {
        self.sets.retain(|set| set.path != path);
    }

    /// The most recent set whose folder is still there.
    pub fn last_existing(&self) -> Option<&RecentSet> {
        self.sets.iter().find(|set| set.exists())
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Adds a set made here to the list on disk, after the one open now: a set
/// being there isn't it being opened.
pub fn remember(path: &Path, name: &str, code: &str) {
    let mut recent = RecentSets::load();
    if recent.sets.iter().any(|set| set.path == path) {
        return;
    }
    let set = RecentSet { path: path.to_path_buf(), name: name.to_owned(), code: code.to_owned(), last_opened: 0 };
    recent.sets.insert(recent.sets.len().min(1), set);
    recent.save();
}

/// Adds the set to the list on disk, first.
pub fn touch(path: &Path, name: &str, code: &str) -> RecentSets {
    let mut recent = RecentSets::load();
    recent.touch(path, name, code);
    recent.save();
    recent
}

/// "3 hours ago", for the switcher.
pub fn ago(seconds: u64) -> String {
    let elapsed = now().saturating_sub(seconds);
    let (n, unit) = match elapsed {
        0..60 => return "just now".into(),
        60..3600 => (elapsed / 60, "minute"),
        3600..86_400 => (elapsed / 3600, "hour"),
        86_400..2_592_000 => (elapsed / 86_400, "day"),
        _ => (elapsed / 2_592_000, "month"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_moves_to_front_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub/recent.toml");
        let mut recent = RecentSets::default();
        recent.touch(Path::new("/a"), "Alpha", "ALP");
        recent.touch(Path::new("/b"), "Beta", "BET");
        recent.touch(Path::new("/a"), "Alpha 2", "ALP");
        assert_eq!(recent.sets.len(), 2);
        assert_eq!(recent.sets[0].name, "Alpha 2");
        recent.save_to(&file).unwrap();
        assert_eq!(RecentSets::load_from(&file), recent);
        recent.remove(Path::new("/a"));
        assert_eq!(recent.sets[0].path, Path::new("/b"));
        assert_eq!(RecentSets::load_from(&dir.path().join("none.toml")), RecentSets::default());
    }

    #[test]
    fn last_existing_skips_missing_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(card::project::SET_FILE), "name = \"X\"\n").unwrap();
        let mut recent = RecentSets::default();
        recent.touch(dir.path(), "X", "XXX");
        recent.touch(Path::new("/definitely/not/here"), "Gone", "GON");
        assert_eq!(recent.last_existing().unwrap().path, dir.path());
    }

    #[test]
    fn keeps_at_most_max() {
        let mut recent = RecentSets::default();
        for i in 0..MAX + 5 {
            recent.touch(Path::new(&format!("/s{i}")), "", "");
        }
        assert_eq!(recent.sets.len(), MAX);
        assert_eq!(recent.sets[0].path, Path::new(&format!("/s{}", MAX + 4)));
    }

    #[test]
    fn a_checkouts_sample_shows_once_as_the_apps_copy() {
        let dir = tempfile::tempdir().unwrap();
        let sample = crate::repo_sample::tests::fake_checkout(dir.path());
        let other = crate::repo_sample::tests::fake_checkout(&dir.path().join("worktree"));
        let copy = dir.path().join("MTG Sets/Sample Set");
        std::fs::create_dir_all(&copy).unwrap();
        let copy = card::platform::canonical_or_same(&copy);
        let list = |paths: &[&Path]| RecentSets {
            sets: paths
                .iter()
                .map(|path| RecentSet {
                    path: path.to_path_buf(),
                    name: "Sample Set".into(),
                    code: "SMP".into(),
                    last_opened: 1,
                })
                .collect(),
        };
        let paths = |recent: &RecentSets| recent.sets.iter().map(|set| set.path.clone()).collect::<Vec<_>>();
        let mine = Path::new("/sets/Mine");

        // Both the copy and the checkout's (as in Fredrik's list): the copy, once.
        let mut recent = list(&[mine, &sample, &copy, &other]);
        recent.fold_checkout_samples(|| Some(copy.clone()));
        assert_eq!(paths(&recent), [mine.to_path_buf(), copy.clone()]);
        // Only the checkout's: the copy in its place.
        let mut recent = list(&[&sample, mine]);
        recent.fold_checkout_samples(|| Some(copy.clone()));
        assert_eq!(paths(&recent), [copy.clone(), mine.to_path_buf()]);
        // No copy yet: the newest sample stays, once (opening it makes one).
        let mut recent = list(&[mine, &other, &sample]);
        recent.fold_checkout_samples(|| None);
        assert_eq!(paths(&recent), [mine.to_path_buf(), other.clone()]);
        // A list without one isn't looked at.
        let mut recent = list(&[mine]);
        recent.fold_checkout_samples(|| panic!("the copy isn't looked for"));
        assert_eq!(paths(&recent), [mine.to_path_buf()]);
    }
}
