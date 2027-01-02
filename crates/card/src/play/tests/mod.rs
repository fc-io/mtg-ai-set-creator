use super::*;
use crate::decks::DeckFile;
use std::path::{Path, PathBuf};

mod collections;
mod commits;
mod concurrent;
mod decks;
mod folders;
mod games;
mod layout;
mod migrate;
mod pool;
mod pool_parts;
mod repos;
mod reviews;
mod set_files;
mod sets;
mod share;
mod steps;
mod transfer;
mod two_files;

/// A library in a temporary folder, beside which sets can be made.
fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    (dir, library)
}

/// The folder `path` spelled another way: through a symbolic link beside
/// it, on Windows (where making one takes a right) as `\\?\C:\…`.
fn spelled_otherwise(path: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        let link = path.with_file_name("another way");
        std::os::unix::fs::symlink(path, &link).unwrap();
        link
    }
    #[cfg(not(unix))]
    path.canonicalize().unwrap() // verbatim-ok: the spelling to test
}

/// One library however its folder is spelled: the paths of its files are
/// the same, and are the editor's ([`crate::platform::canonical`]).
#[test]
fn a_librarys_root_is_resolved_however_it_is_spelled() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("play");
    let first = Library::open(&folder).unwrap();
    let other = spelled_otherwise(&folder);
    assert_ne!(other, first.root());
    assert_eq!(first.root(), canonical(&folder));
    assert_eq!(Library::open(&other).unwrap(), first);
    assert_eq!(Library::at(&other), first);
    assert_eq!(Library::at(&folder), first);
    // Its history, which git writes, works from either.
    Library::open(&other).unwrap().history().unwrap().log(0, 1).unwrap();
    // One that isn't there yet stays as written.
    assert_eq!(Library::at(&dir.path().join("none")).root(), dir.path().join("none"));
}

fn card(name: &str, types: &str, cost: &str) -> String {
    format!("name = \"{name}\"\ntype_line = \"{types}\"\nmana_cost = \"{cost}\"\n")
}

/// A set at `root`: `set.toml` with `name`, `code` and `more`, and a card
/// file per `(id, text)`; its path as the app has it ([`canonical`]).
fn make_set(root: &Path, name: &str, code: &str, more: &str, cards: &[(&str, String)]) -> PathBuf {
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), format!("name = \"{name}\"\ncode = \"{code}\"\n{more}")).unwrap();
    for (id, text) in cards {
        std::fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
    }
    canonical(root)
}

/// `path` resolved as the app resolves a set's folder: on Windows `C:\…`,
/// never the `\\?\C:\…` that `Path::canonicalize` gives there, which git
/// refuses and the library never stores.
fn canonical(path: &Path) -> PathBuf {
    crate::platform::canonical(path).unwrap()
}

/// `unix`, an absolute path with `/`, as an absolute path on this
/// platform, still with `/`: on Windows `C:/sets/swe` for `/sets/swe`,
/// since `/sets/swe` names no drive there and isn't absolute.
fn absolute(unix: &str) -> String {
    assert!(unix.starts_with('/'));
    if cfg!(windows) { format!("C:{unix}") } else { unix.to_owned() }
}

fn candidate(path: &Path, name: &str, code: &str) -> Candidate {
    Candidate { path: path.to_path_buf(), name: name.into(), code: code.into() }
}

/// The library's commit messages, newest first.
fn messages(library: &Library) -> Vec<String> {
    library.history().unwrap().log(0, 50).unwrap().into_iter().map(|c| c.entry.message).collect()
}

/// The messages of the collection's own commits, newest first.
fn messages_in(library: &Library, folder: &str) -> Vec<String> {
    let history = library.collection_history(folder).unwrap();
    let log = history.lock().unwrap().log(0, 100).unwrap();
    log.into_iter().map(|commit| commit.entry.message).collect()
}

/// The files of the collection's newest commit, relative to its folder.
fn last_files_in(library: &Library, folder: &str) -> Vec<(char, String)> {
    let history = library.collection_history(folder).unwrap();
    last_files(&history.lock().unwrap())
}

/// The files of the newest commit.
fn last_files(history: &crate::history::History) -> Vec<(char, String)> {
    history.log(0, 1).unwrap().remove(0).files
}

fn deck(name: &str, main: &[&str]) -> DeckFile {
    DeckFile { main: main.iter().map(|line| line.to_string()).collect(), ..DeckFile::named(name) }
}

/// Set codes, as a collection or pool takes them.
fn codes(list: &[&str]) -> Vec<String> {
    list.iter().map(|code| code.to_string()).collect()
}

/// A deck's key in the collection folder `F`, the tests' usual one.
fn f(stem: &str) -> String {
    deck_key("F", stem)
}

/// `collections/F/decks/<stem>.toml`.
fn f_rel(stem: &str) -> String {
    format!("collections/F/decks/{stem}.toml")
}
