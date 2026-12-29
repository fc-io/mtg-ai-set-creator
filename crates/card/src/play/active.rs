//! The Play library's Active Games folder. Keep one small resume entry per
//! unfinished game, not a second copy of its hands, decks or log. The
//! versioned game is always authoritative, including after an undo, an
//! archive restore or a change outside the app.
use super::Library;
use crate::game::Game;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// A local index, outside the library's and collections' histories.
pub const ACTIVE_GAMES: &str = ".mtg/Active Games";

fn active_label(game: &Game) -> Option<String> {
    if game.closed {
        return None;
    }
    let state = game.state().ok()?;
    if state.loser.is_some() {
        return None;
    }
    let mut decks = game.players.iter().map(|p| p.saved_deck.as_ref().map_or(&p.name, |d| &d.name));
    Some(format!("{} vs {} · Turn {}", decks.next()?, decks.next()?, state.turn))
}

impl Library {
    /// Rebuild at startup, including saves made before the folder existed.
    /// A broken or read-only index never prevents resuming a good game.
    pub fn active_games(&self) -> BTreeMap<String, String> {
        let active: BTreeMap<_, _> = self
            .games_report()
            .games
            .into_iter()
            .filter_map(|game| active_label(&game).map(|name| (game.id, name)))
            .collect();
        if let Some(dir) = self.resume_folder() {
            if let Ok(files) = fs::read_dir(&dir) {
                for file in files.flatten() {
                    let name = file.file_name();
                    if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".resume"))
                        && super::games::is_game_id(id)
                        && !active.contains_key(id)
                    {
                        let _ = fs::remove_file(file.path());
                    }
                }
            }
            for (id, name) in &active {
                write_entry(&dir, id, name);
            }
        }
        active
    }

    /// Just the changed log on a move, close, reopen, deletion or undo.
    pub fn update_active_game(&self, id: &str) -> Option<String> {
        if !super::games::is_game_id(id) {
            return None;
        }
        let label = self.game(id).ok().as_ref().and_then(active_label);
        if let Some(dir) = self.resume_folder() {
            if let Some(name) = &label {
                write_entry(&dir, id, name);
            } else {
                let _ = fs::remove_file(dir.join(format!("{id}.resume")));
            }
        }
        label
    }

    fn resume_folder(&self) -> Option<PathBuf> {
        let mut path = self.root().to_path_buf();
        for part in ACTIVE_GAMES.split('/') {
            path.push(part);
            if let Err(e) = fs::create_dir(&path)
                && e.kind() != std::io::ErrorKind::AlreadyExists
            {
                return None;
            }
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_dir() || crate::platform::is_link(&meta) {
                return None;
            }
        }
        Some(path)
    }
}

fn write_entry(dir: &std::path::Path, id: &str, name: &str) {
    let path = dir.join(format!("{id}.resume"));
    let text = format!("games/{id}.json\n{name}\n");
    if let Ok(meta) = path.symlink_metadata()
        && (!meta.is_file()
            || crate::platform::is_link(&meta)
            || (meta.len() == text.len() as u64 && fs::read_to_string(&path).ok().as_ref() == Some(&text)))
    {
        return;
    }
    let _ = crate::project::atomic_write(&path, &text);
}
