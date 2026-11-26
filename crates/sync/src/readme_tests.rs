use std::path::{Path, PathBuf};
use std::sync::Mutex;

use card::history::History;

use super::*;
use crate::engine::{self, Outcome};
use crate::git;
use crate::setup::{self, Identity};

/// A bare repository standing in for GitHub, its URL.
fn bare_remote(dir: &Path) -> String {
    let remote = dir.join("remote.git");
    let mut command = git::command(None);
    command.args(["init", "-q", "--bare", "--initial-branch=main"]).arg(&remote);
    git::output(command, "init").unwrap();
    remote.to_string_lossy().into_owned()
}

/// A set named `name` (`code`) at `<dir>/set`, with its history.
fn new_set(dir: &Path, name: &str, code: &str) -> (PathBuf, Mutex<History>) {
    let root = dir.join("set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), format!("name = \"{name}\"\ncode = \"{code}\"\n")).unwrap();
    let history = History::open(&root).unwrap();
    history.commit("Snapshot on opening").unwrap();
    (root, Mutex::new(history))
}

fn identity() -> Identity {
    Identity { name: "Fredrik".into(), email: "f@example.com".into() }
}

fn read(root: &Path) -> String {
    std::fs::read_to_string(root.join(FILE)).unwrap()
}

#[test]
fn the_block_names_the_set_and_its_repository() {
    let text = block("Draftmaster", "dmv", "https://github.com/fc-io/mtg-draftmaster-v1.git");
    assert!(text.starts_with(&format!("{BEGIN}\n# Draftmaster (DMV)\n\nA Magic: The Gathering set made with")));
    assert!(text.ends_with(&format!("generate the boosters again.\n{END}")));
    assert!(text.contains("pick **fc-io/mtg-draftmaster-v1**"));
    assert!(text.contains("git clone https://github.com/fc-io/mtg-draftmaster-v1.git\n"));
    assert!(text.contains(
        "- [Windows (x64)](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-windows-x86_64.zip)"
    ));
    assert!(text.contains("(⌘P on Mac, Ctrl+P on Windows/Linux)"));
    assert!(!text.contains("{{"), "every placeholder is filled: {text}");
    // Not on GitHub (a local remote): its URL stands in.
    assert!(block("Set", "", "/tmp/remote.git").contains("# Set\n"));
}

#[test]
fn the_downloads_are_the_ones_the_app_readme_links() {
    let app_readme = include_str!("../../../README.md");
    for download in &DOWNLOADS {
        assert!(app_readme.contains(&download_url(download.asset)), "{} isn't in README.md", download.asset);
    }
}

#[test]
fn replacing_the_block_keeps_what_is_around_it() {
    let text = format!("Our notes.\n\n{BEGIN}\nold\n{END}\n\n## House rules\n\nNo proxies.\n");
    let updated = replace_block(&text, &format!("{BEGIN}\nnew\n{END}")).unwrap();
    assert_eq!(updated, format!("Our notes.\n\n{BEGIN}\nnew\n{END}\n\n## House rules\n\nNo proxies.\n"));
    assert_eq!(replace_block("# Ours\n", "x"), None);
    assert_eq!(replace_block(&format!("{BEGIN} but no end"), "x"), None);
}

#[test]
fn sharing_writes_the_readme_once_and_syncs_keep_it_current() {
    let dir = tempfile::tempdir().unwrap();
    let url = bare_remote(dir.path());
    let (root, history) = new_set(dir.path(), "Test Set", "tst");
    setup::share(&root, &history, &url, &identity()).unwrap();
    let readme = read(&root);
    assert!(readme.starts_with(&format!("{BEGIN}\n# Test Set (TST)\n")), "{readme}");
    let repo = Repo::new(&root);
    assert!(repo.git(&["ls-files"]).unwrap().contains(FILE), "committed with the share");
    assert_eq!(engine::sync(&repo, &history, None), Outcome::Synced { pulled: vec![], pushed: true });

    // Their own words around the block, then a rename: only the block changes.
    std::fs::write(root.join(FILE), format!("Notes on top.\n\n{readme}\nHouse rules.\n")).unwrap();
    assert_eq!(write_new(&root, &url).unwrap(), Change::Unchanged, "written only once");
    std::fs::write(root.join("set.toml"), "name = \"Renamed\"\ncode = \"rnm\"\n").unwrap();
    assert_eq!(engine::sync(&repo, &history, None), Outcome::Synced { pulled: vec![], pushed: true });
    let after = read(&root);
    assert!(after.starts_with(&format!("Notes on top.\n\n{BEGIN}\n# Renamed (RNM)\n")), "{after}");
    assert!(after.ends_with(&format!("{END}\n\nHouse rules.\n")), "{after}");
    assert_eq!(after, format!("Notes on top.\n\n{}\n\nHouse rules.\n", block("Renamed", "rnm", &url)));
    let pushed = repo.git(&["show", "origin/main:README.md"]).unwrap();
    assert_eq!(pushed, after, "the updated README was pushed");
    assert_eq!(refresh(&root).unwrap(), Change::Unchanged);
}

#[test]
fn a_readme_without_the_markers_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let url = bare_remote(dir.path());
    let (root, history) = new_set(dir.path(), "Test Set", "tst");
    std::fs::write(root.join(FILE), "# Our set\n").unwrap();
    setup::share(&root, &history, &url, &identity()).unwrap();
    assert_eq!(read(&root), "# Our set\n", "sharing keeps a README the set has");
    std::fs::write(root.join("set.toml"), "name = \"Renamed\"\n").unwrap();
    assert_eq!(refresh(&root).unwrap(), Change::NoMarkers);
    assert_eq!(update(&root).unwrap(), Change::NoMarkers);
    assert_eq!(read(&root), "# Our set\n");
}

#[test]
fn update_readme_writes_one_for_a_shared_set_without() {
    let dir = tempfile::tempdir().unwrap();
    let url = bare_remote(dir.path());
    let (root, history) = new_set(dir.path(), "Test Set", "tst");
    // Not shared: nothing to do, as for a new set.
    assert_eq!(update(&root).unwrap(), Change::Unchanged);
    assert!(!root.join(FILE).exists());
    setup::share(&root, &history, &url, &identity()).unwrap();
    std::fs::remove_file(root.join(FILE)).unwrap();
    assert_eq!(refresh(&root).unwrap(), Change::Unchanged, "a sync doesn't bring a deleted README back");
    assert_eq!(update(&root).unwrap(), Change::Created);
    assert_eq!(read(&root), format!("{}\n", block("Test Set", "tst", &url)));
}

#[test]
fn sharing_a_copy_writes_the_readme_in_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let url = bare_remote(dir.path());
    let (root, _history) = new_set(dir.path(), "Sample", "smp");
    let to = dir.path().join("copy");
    let history = setup::share_copy(&root, &to, &url, &identity()).unwrap();
    assert!(read(&to).contains("# Sample (SMP)"));
    assert!(!root.join(FILE).exists(), "the original is as it was");
    let repo = Repo::new(&to);
    assert_eq!(engine::sync(&repo, &history, None), Outcome::Synced { pulled: vec![], pushed: true });
    assert!(repo.git(&["show", "origin/main:README.md"]).unwrap().contains(BEGIN));
    // Renamed in the copy: the next sync updates the block and pushes it.
    std::fs::write(to.join("set.toml"), "name = \"Sample Two\"\ncode = \"sm2\"\n").unwrap();
    assert_eq!(engine::sync(&repo, &history, None), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(read(&to), format!("{}\n", block("Sample Two", "sm2", &url)));
    assert!(repo.git(&["show", "origin/main:README.md"]).unwrap().contains("# Sample Two (SM2)\n"));
}
