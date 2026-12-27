//! Sharing with a git that is missing or too old to merge
//! (`card::git_check`): it says so, with the version needed, before
//! anything is uploaded or merged, and the history goes on.

use card::git_check::{StandIn, Version, write_git};

use super::*;

const OLD: Version = Version(2, 34, 1);

#[test]
fn a_sync_with_an_old_git_records_the_edits_and_stops_before_github() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/bear.toml", "name = \"Bear\"\n");
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    fredrik.write("set.toml", "name = \"Renamed\"\ncode = \"TST\"\n");
    let known = fredrik.repo.rev(REMOTE_REF);
    {
        let bin = dir.path().join("old");
        write_git(&bin, OLD);
        let _computer = StandIn::with_path(&bin);
        let Outcome::Failed(why) = fredrik.sync() else { panic!("it can't merge") };
        assert!(why.contains("2.34.1") && why.contains("2.38"), "{why}");
        assert!(!why.contains("merge-tree"), "{why}");
        // The edit is a version; nothing came or went.
        assert!(fredrik.history.lock().unwrap().changed_files().unwrap().is_empty());
        assert_eq!(fredrik.repo.rev(REMOTE_REF), known, "nothing fetched");
        assert!(!on_remote(&fredrik, "set.toml").contains("Renamed"), "nothing uploaded");
    }
    {
        let bin = dir.path().join("none");
        std::fs::create_dir(&bin).unwrap();
        let _computer = StandIn::with_path(&bin);
        let Outcome::Failed(why) = fredrik.sync() else { panic!("there is no git") };
        assert!(why.contains("Git isn't installed"), "{why}");
    }
    // Updated: it goes on by itself.
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec!["card/bear.toml".into()], pushed: true });
}

#[test]
fn sharing_and_opening_say_which_git_is_needed_and_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let url = empty_remote(dir.path());
    let root = dir.path().join("set");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let bin = dir.path().join("old");
    write_git(&bin, OLD);
    let _computer = StandIn::with_path(&bin);
    // The history works with it.
    let history = Mutex::new(History::open(&root).unwrap());
    assert!(history.lock().unwrap().commit("First").unwrap().is_some());

    let me = Identity { name: "Me".into(), email: "me@example.com".into() };
    let needs = |err: anyhow::Error| {
        let err = format!("{err:#}");
        assert!(err.contains("2.34.1") && err.contains("2.38"), "{err}");
    };
    needs(setup::share(&root, &history, &url, &me).unwrap_err());
    assert!(!root.join(".git").exists(), "still not shared");
    let copy = dir.path().join("copy");
    needs(setup::share_copy(&root, &copy, &url, &me).map(drop).unwrap_err());
    assert!(!copy.exists(), "no copy left behind");
    let dest = dir.path().join("opened");
    needs(setup::clone(&url, &dest, None, &me).map(drop).unwrap_err());
    assert!(!dest.exists());
}
