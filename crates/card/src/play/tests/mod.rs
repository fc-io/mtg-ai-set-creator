use super::*;
use crate::decks::DeckFile;
use std::path::{Path, PathBuf};

mod decks;
mod games;
mod set_files;
mod sets;

/// A library in a temporary folder, beside which sets can be made.
fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    (dir, library)
}

fn card(name: &str, types: &str, cost: &str) -> String {
    format!("name = \"{name}\"\ntype_line = \"{types}\"\nmana_cost = \"{cost}\"\n")
}

/// A set at `root`: `set.toml` with `name`, `code` and `more`, and a card
/// file per `(id, text)`; its canonical path.
fn make_set(root: &Path, name: &str, code: &str, more: &str, cards: &[(&str, String)]) -> PathBuf {
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), format!("name = \"{name}\"\ncode = \"{code}\"\n{more}")).unwrap();
    for (id, text) in cards {
        std::fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
    }
    root.canonicalize().unwrap()
}

fn candidate(path: &Path, name: &str, code: &str) -> Candidate {
    Candidate { path: path.to_path_buf(), name: name.into(), code: code.into(), constructed: true }
}

/// The library's commit messages, newest first.
fn messages(library: &Library) -> Vec<String> {
    library.history().unwrap().log(0, 50).unwrap().into_iter().map(|c| c.entry.message).collect()
}

/// The files of the newest commit.
fn last_files(history: &crate::history::History) -> Vec<(char, String)> {
    history.log(0, 1).unwrap().remove(0).files
}

fn deck(name: &str, main: &[&str]) -> DeckFile {
    DeckFile { main: main.iter().map(|line| line.to_string()).collect(), ..DeckFile::named(name) }
}
