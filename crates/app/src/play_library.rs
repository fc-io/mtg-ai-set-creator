//! The app's side of the Play library (`card::play`): where it lives, and
//! which sets Play Mode may know. No UI.
//!
//! The library is `mtg-ai-set-creator/play` in the app's data folder
//! (`~/Library/Application Support/` on macOS), beside `recent.toml`;
//! `MTG_PLAY_DIR` puts it elsewhere. A run scripted by
//! `MTG_SCREENSHOT_STEPS` without `MTG_PLAY_DIR` gets a fresh folder of
//! its own in the temporary folder ([`dir_for`]), and unit tests have
//! none unless they set it: neither touches the user's decks, games or
//! sets. The sets offered to it ([`candidates`]) are the editor's open
//! set, the Recent list's sets whose folders are still there, and the
//! app's copy of the Sample Set in the sets folder: a screenshot run's own
//! ([`crate::project::sets_dir`]), never the user's.

use std::path::{Path, PathBuf};

use card::play::Candidate;

use crate::recent::{RecentSet, RecentSets};

/// The library's folder ([`dir_for`] of this run).
pub fn dir() -> Option<PathBuf> {
    // Unit tests never read or write the user's library.
    let play_dir = std::env::var_os("MTG_PLAY_DIR").map(PathBuf::from);
    if cfg!(test) {
        return play_dir;
    }
    let scripted = std::env::var_os("MTG_SCREENSHOT_STEPS").is_some();
    let run = std::env::temp_dir().join(format!("mtg-ai-set-creator-play-{}", std::process::id()));
    dir_for(play_dir, scripted, run, dirs::data_dir())
}

/// Where the library is: `play_dir` (`MTG_PLAY_DIR`) when it is set; in a
/// `scripted` run (`MTG_SCREENSHOT_STEPS`), the run's own folder `run`, so
/// a screenshot or agent run never registers its sets in, or writes games
/// and decks to, the user's library; else `play` in the app's data folder.
fn dir_for(play_dir: Option<PathBuf>, scripted: bool, run: PathBuf, data: Option<PathBuf>) -> Option<PathBuf> {
    match (play_dir, scripted) {
        (Some(dir), _) => Some(dir),
        (None, true) => Some(run),
        (None, false) => Some(data?.join("mtg-ai-set-creator").join("play")),
    }
}

/// The sets Play Mode may know ([`candidates_from`] of the Recent list
/// and the Sample Set's copy).
pub fn candidates(editor: Option<&Path>) -> Vec<Candidate> {
    // Unit tests never read the user's sets.
    if cfg!(test) {
        return candidates_from(editor, &[], None);
    }
    let recent = RecentSets::load().sets;
    let sample = crate::project::sample_copy();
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
    let meta = card::platform::read_text(&root.join(card::project::SET_FILE))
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
        }
    }

    #[test]
    fn a_scripted_run_keeps_its_play_library_to_itself() {
        let (run, data) = (PathBuf::from("/tmp/run-play"), PathBuf::from("/Users/ann/Library/Application Support"));
        let users = data.join("mtg-ai-set-creator").join("play");
        // A screenshot or agent run: its own folder, never the user's.
        assert_eq!(dir_for(None, true, run.clone(), Some(data.clone())), Some(run.clone()));
        // MTG_PLAY_DIR names one, scripted or not.
        let named = PathBuf::from("/tmp/named");
        assert_eq!(dir_for(Some(named.clone()), true, run.clone(), Some(data.clone())), Some(named.clone()));
        assert_eq!(dir_for(Some(named.clone()), false, run.clone(), Some(data.clone())), Some(named));
        // The app as people run it: the data folder's.
        assert_eq!(dir_for(None, false, run.clone(), Some(data)), Some(users));
        assert_eq!(dir_for(None, false, run, None), None);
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
        let library = card::play::Library::open(&dir.path().join("play")).unwrap();
        let (sets, registered, problems) = library.register(&found).unwrap();
        assert!(problems.is_empty());
        assert_eq!(registered.added, ["EDI", "OLD", "SMP"]);
        assert_eq!(sets.pool_sets().into_iter().map(|(code, _)| code).collect::<Vec<_>>(), ["EDI"]);
        assert!(candidates(None).is_empty(), "unit tests never read the user's sets");
    }
}
