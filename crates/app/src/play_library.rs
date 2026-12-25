//! The app's side of the Play library (`card::play`): where it lives, and
//! which sets Play Mode may know. No UI.
//!
//! The library is `mtg-ai-set-creator/play` in the app's data folder
//! (`~/Library/Application Support/` on macOS), beside `recent.toml`;
//! `MTG_PLAY_DIR` puts it elsewhere (tests, screenshots), and unit tests
//! have none unless they set it, so they never touch the user's decks.
//! The sets offered to it ([`candidates`]) are the editor's open set, the
//! Recent list's sets whose folders are still there, and the app's copy
//! of the Sample Set.

// Play Mode's window doesn't open the library yet.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use card::play::{Candidate, Library, Registered, Sets};

use crate::recent::{RecentSet, RecentSets};

/// The library's folder; `MTG_PLAY_DIR` overrides it.
pub fn dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_PLAY_DIR") {
        return Some(PathBuf::from(path));
    }
    // Unit tests never read or write the user's library.
    if cfg!(test) {
        return None;
    }
    Some(dirs::data_dir()?.join("mtg-ai-set-creator").join("play"))
}

/// The library, made if it isn't there ([`Library::open`]).
pub fn open() -> anyhow::Result<Library> {
    let dir = dir().context("There is no folder for the Play library")?;
    Library::open(&dir)
}

/// Opens the library and registers the sets the app knows of
/// ([`Library::register`]): what Play Mode does as it opens. `editor` is
/// the set an editor window has open, if any.
pub fn open_with_sets(editor: Option<&Path>) -> anyhow::Result<(Library, Sets, Registered, Vec<String>)> {
    let library = open()?;
    let (sets, registered, problems) = library.register(&candidates(editor))?;
    Ok((library, sets, registered, problems))
}

/// The sets Play Mode may know ([`candidates_from`] of the Recent list
/// and the Sample Set's copy).
pub fn candidates(editor: Option<&Path>) -> Vec<Candidate> {
    // Unit tests never read the user's sets.
    if cfg!(test) {
        return candidates_from(editor, &[], None);
    }
    let recent = RecentSets::load().sets;
    let sample = sync::sample::local_copy(&crate::project::sets_dir());
    candidates_from(editor, &recent, sample.as_deref())
}

/// `editor`'s set (put in the constructed pool when it is new), then the
/// `recent` sets whose folders are still sets, then `sample`; each with
/// its name and code as its `set.toml` says now (else as the Recent list
/// remembers them). The library leaves out those it knows already.
pub fn candidates_from(editor: Option<&Path>, recent: &[RecentSet], sample: Option<&Path>) -> Vec<Candidate> {
    let editor = editor.map(|root| candidate(root, "", "", true));
    let recent = recent.iter().filter(|set| set.exists()).map(|set| candidate(&set.path, &set.name, &set.code, false));
    let sample = sample.map(|root| candidate(root, "", "", false));
    editor.into_iter().chain(recent).chain(sample).filter(|c| c.path.join(card::project::SET_FILE).is_file()).collect()
}

fn candidate(root: &Path, name: &str, code: &str, constructed: bool) -> Candidate {
    let meta = std::fs::read_to_string(root.join(card::project::SET_FILE))
        .ok()
        .and_then(|text| card::project::SetMeta::from_toml(&text).ok())
        .unwrap_or_default();
    let or = |now: &str, then: &str| if now.trim().is_empty() { then.trim().to_owned() } else { now.trim().to_owned() };
    Candidate { path: root.to_path_buf(), name: or(&meta.name, name), code: or(&meta.code, code), constructed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(root: &Path, name: &str, code: &str) -> PathBuf {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join(card::project::SET_FILE), format!("name = \"{name}\"\ncode = \"{code}\"\n")).unwrap();
        root.to_path_buf()
    }

    #[test]
    fn unit_tests_have_no_play_library_unless_they_name_one() {
        if std::env::var_os("MTG_PLAY_DIR").is_none() {
            assert_eq!(dir(), None);
            assert!(open().is_err());
        }
    }

    #[test]
    fn the_candidates_are_the_editors_set_the_recent_sets_still_there_and_the_sample() {
        let dir = tempfile::tempdir().unwrap();
        let editor = set(&dir.path().join("editor"), "Editor Set", "EDI");
        let renamed = set(&dir.path().join("renamed"), "New Name", "");
        let sample = set(&dir.path().join("Sample Set"), "Sample Set", "SMP");
        let recent = |path: PathBuf, name: &str, code: &str| RecentSet {
            path,
            name: name.into(),
            code: code.into(),
            last_opened: 0,
        };
        let list = [
            recent(renamed.clone(), "Old Name", "OLD"),
            recent(dir.path().join("gone"), "Gone", "GON"),
            recent(editor.clone(), "Editor Set", "EDI"),
        ];
        let found = candidates_from(Some(&editor), &list, Some(&sample));
        let summary: Vec<(&str, &str, bool)> =
            found.iter().map(|c| (c.name.as_str(), c.code.as_str(), c.constructed)).collect();
        assert_eq!(
            summary,
            [
                ("Editor Set", "EDI", true),
                ("New Name", "OLD", false),
                ("Editor Set", "EDI", false),
                ("Sample Set", "SMP", false)
            ]
        );

        // Registered in a library, the editor's set comes once, in the pool.
        let library = Library::open(&dir.path().join("play")).unwrap();
        let (sets, registered, problems) = library.register(&found).unwrap();
        assert!(problems.is_empty());
        assert_eq!(registered.added, ["EDI", "OLD", "SMP"]);
        assert_eq!(sets.pool_sets().into_iter().map(|(code, _)| code).collect::<Vec<_>>(), ["EDI"]);
        assert!(candidates(None).is_empty(), "unit tests never read the user's sets");
    }
}
