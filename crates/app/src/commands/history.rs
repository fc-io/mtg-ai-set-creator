//! The commands run lately, kept beside the recent sets, which the palette
//! lists first.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How many recent commands are remembered.
const HISTORY_LEN: usize = 12;

/// The commands run lately, most recent first, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub recent: Vec<String>,
}

fn history_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_COMMAND_HISTORY_FILE") {
        return Some(PathBuf::from(path));
    }
    Some(crate::recent::file()?.with_file_name("commands.toml"))
}

impl History {
    pub fn load() -> History {
        history_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Puts `name` first.
    pub fn touch(&mut self, name: &str) {
        self.recent.retain(|recent| recent != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(HISTORY_LEN);
    }

    /// How recently `name` ran: `HISTORY_LEN` for the last command, down
    /// to 1; 0 if not lately.
    pub fn recency(&self, name: &str) -> usize {
        self.recent.iter().position(|recent| recent == name).map_or(0, |ix| HISTORY_LEN - ix)
    }

    pub fn save(&self) {
        let Some(path) = history_file() else { return };
        let written = toml::to_string(self).map_err(std::io::Error::other).and_then(|text| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            card::project::atomic_write(&path, &text)
        });
        if let Err(err) = written {
            eprintln!("couldn't write {}: {err}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HISTORY_LEN, History};

    #[test]
    fn history_keeps_the_latest_first() {
        let mut history = History::default();
        for name in ["A", "B", "A", "C"] {
            history.touch(name);
        }
        assert_eq!(history.recent, ["C", "A", "B"]);
        assert!(history.recency("C") > history.recency("A"));
        assert_eq!(history.recency("Z"), 0);
        for ix in 0..20 {
            history.touch(&ix.to_string());
        }
        assert_eq!(history.recent.len(), HISTORY_LEN);
    }
}
