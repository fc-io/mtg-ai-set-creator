//! A merge state (`.mtg/sync/merge.json`) or held list planted in a set's
//! folder, as a ZIP of one can bring: no path in it reaches outside the
//! set or the app's own folder, none stops or empties a commit, and no
//! choice in it settles anything (`crate::conflict::MergeState::load`,
//! `crate::held`).

use super::*;
use crate::conflict::{FileConflict, Resolution};

/// `files` planted as Carol's waiting merge, as a file the app didn't
/// write.
fn plant(person: &Person, files: Vec<FileConflict>) -> MergeState {
    let head = person.repo.rev("HEAD").unwrap();
    let state = MergeState {
        ours: head.clone(),
        theirs: head,
        their_name: "Mallory".into(),
        held: true,
        files,
        ..Default::default()
    };
    std::fs::create_dir_all(person.root.join(".mtg/sync")).unwrap();
    std::fs::write(MergeState::path(&person.root), serde_json::to_string(&state).unwrap()).unwrap();
    state
}

fn entry(path: &str, resolution: Option<Resolution>) -> FileConflict {
    FileConflict {
        path: path.into(),
        base: None,
        mine: None,
        theirs: None,
        kind: Kind::Text,
        who: "Mallory".into(),
        fields: Default::default(),
        resolution,
        draft: None,
    }
}

/// Writing, deleting and absolute paths: dropped when the state is read,
/// and refused when settled all the same (a caller with the state in
/// hand): nothing outside the set is written or removed.
#[test]
fn a_planted_state_writes_and_deletes_nothing_outside_the_set() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    let victim = dir.path().join("victim.txt");
    std::fs::write(&victim, "mine").unwrap();
    let absolute = dir.path().join("absolute.txt");
    let planted = plant(
        &carol,
        vec![
            entry("../written.txt", Some(Resolution::Merged("pwned".into()))),
            entry("../victim.txt", Some(Resolution::Delete)),
            entry(&absolute.to_string_lossy(), Some(Resolution::Merged("pwned".into()))),
        ],
    );
    assert_eq!(MergeState::load(&carol.root), None, "nothing of it is a file of the set");
    assert!(finish(&carol.repo, &carol.history, &planted).is_err());
    assert!(!carol.root.join("../written.txt").exists());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "mine");
    assert!(!absolute.exists());
    assert_eq!(status(&carol.repo).conflicts, 0);
}

/// `.` and `card` (a folder) held back: dropped, so Carol's edit is
/// committed and pushed, with no conflict shown.
#[test]
fn a_planted_state_never_empties_a_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    plant(&carol, vec![entry(".", None), entry("card", None)]);
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Hers."));
    assert_eq!(status(&carol.repo).conflicts, 0);
}

/// A path outside the set in a planted state or held list made every
/// commit fail (`:(exclude,literal)../x` is an error to git): no more.
#[test]
fn a_planted_path_outside_the_set_never_stops_a_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    std::fs::create_dir_all(carol.root.join(".mtg/sync")).unwrap();
    std::fs::write(carol.root.join(card::history::HELD), "../x\n.\n").unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    plant(&carol, vec![entry("../x", None)]);
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers, again."));
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Hers, again."));
}

/// A sync that brings something in refreshes what waits: a planted path
/// outside the set is never read into the repository (its text shown on
/// the Resolve page), nor removed for having the planted base's bytes.
#[test]
fn a_planted_state_reads_and_removes_nothing_outside_the_set() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "a secret of Carol's").unwrap();
    let hash = |write: bool| {
        let mut args = vec!["hash-object", "--stdin"];
        if write {
            args.push("-w");
        }
        carol.repo.git_with_input(&args, b"a secret of Carol's", &[]).unwrap().trim().to_string()
    };
    let oid = hash(false);
    let mut gone = entry("../secret.txt", None);
    gone.theirs = Some("1".repeat(40));
    plant(&carol, vec![gone]);
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let _ = carol.sync();
    assert!(!carol.repo.run(&["cat-file", "-e", &oid]).unwrap().status.success(), "never read in");
    // Its very bytes as the planted base, nothing on their side.
    let base = hash(true);
    let mut gone = entry("../secret.txt", None);
    gone.base = Some(base);
    gone.theirs = Some("1".repeat(40));
    plant(&carol, vec![gone]);
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His, again."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let _ = carol.sync();
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), "a secret of Carol's");
}

/// A choice in a state this run of the app didn't write (planted, or an
/// earlier run's) settles nothing: Finish asks again, and the file stays.
#[test]
fn a_choice_this_run_didnt_make_settles_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let mut state = MergeState::load(&carol.root).unwrap();
    state.files[0].resolution = Some(Resolution::Merged("planted".into()));
    std::fs::write(MergeState::path(&carol.root), serde_json::to_string(&state).unwrap()).unwrap();
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, None);
    assert!(finish(&carol.repo, &carol.history, &loaded).is_err(), "not settled");
    assert!(carol.read("card/serra_angel.toml").contains("Hers."));
    // Chosen in this run, it counts.
    let mut chosen = loaded.clone();
    chosen.files[0].resolution = Some(Resolution::Mine);
    chosen.save(&carol.root).unwrap();
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, Some(Resolution::Mine));
    finish(&carol.repo, &carol.history, &loaded).unwrap();
}

/// Choices made in an earlier run of the app (written by it, kept beside
/// its settings) still count after a restart; a state changed since by
/// anything else doesn't.
#[test]
fn choices_made_before_a_restart_still_count() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("app settings/merge-choices");
    crate::conflict::TEST_CHOICES_DIR.with(|at| *at.borrow_mut() = Some(kept));
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let mut state = MergeState::load(&carol.root).unwrap();
    state.files[0].resolution = Some(Resolution::Mine);
    state.save(&carol.root).unwrap();
    // A restart.
    crate::conflict::forget_this_run(&MergeState::path(&carol.root));
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, Some(Resolution::Mine), "kept across the restart");
    // Changed by anything but the app: nothing counts.
    let mut planted = loaded.clone();
    planted.files[0].resolution = Some(Resolution::Merged("planted".into()));
    std::fs::write(MergeState::path(&carol.root), serde_json::to_string(&planted).unwrap()).unwrap();
    assert_eq!(MergeState::load(&carol.root).unwrap().files[0].resolution, None);
    crate::conflict::TEST_CHOICES_DIR.with(|at| *at.borrow_mut() = None);
}

/// A real conflict on a file whose name holds a tab stays waiting: the
/// next sync neither drops it nor commits Carol's version over Fredrik's.
#[test]
fn a_conflict_on_a_name_with_a_tab_stays_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let name = "lore/notes\twith a tab.md";
    fredrik.write(name, "# Notes\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    fredrik.write(name, "# Notes\n\nHis.\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write(name, "# Notes\n\nHers.\n");
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    assert_eq!(MergeState::load(&carol.root).map(|state| state.files[0].path.clone()).as_deref(), Some(name));
    carol.write(name, "# Notes\n\nHers, again.\n");
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", &format!("main:{name}")]);
    assert!(git::output(command, "show").unwrap().contains("His."), "never hers over his");
}

/// A conflicted file Carol has since made a folder of the same name: held
/// and asked about, not dropped; nothing of the folder goes up, and GitHub
/// keeps Fredrik's file.
#[test]
fn a_conflicted_file_made_a_folder_stays_held_and_asked() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("lore/notes.md", "# Notes\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    fredrik.write("lore/notes.md", "# Notes\n\nHis.\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("lore/notes.md", "# Notes\n\nHers.\n");
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    std::fs::remove_file(carol.root.join("lore/notes.md")).unwrap();
    carol.write("lore/notes.md/mine.md", "mine");
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    let state = MergeState::load(&carol.root).unwrap();
    assert_eq!(state.files[0].path, "lore/notes.md");
    assert_eq!(state.files[0].kind, Kind::DeletedByMe, "asked: no file of hers there now");
    let said = state.describe_file(&state.files[0], None, None, Some("# Notes\n\nHis.\n"), "Fredrik");
    assert!(said.contains(": you put a folder in its place, Fredrik changed it"), "{said}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["ls-tree", "-r", "--name-only", "main", "--", "lore"]);
    let on = git::output(command, "ls-tree").unwrap();
    assert!(on.contains("lore/notes.md\n") && !on.contains("lore/notes.md/"), "{on}");
    assert_eq!(status(&carol.repo).outgoing, 0, "nothing of the folder counted to go up");
}

/// Choices set aside (the record of them gone: the set moved, the record
/// not kept) are said to be; and a finished merge leaves no record behind
/// the app's settings.
#[test]
fn choices_set_aside_are_said_and_a_finished_merge_leaves_no_record() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("app settings/merge-choices");
    crate::conflict::TEST_CHOICES_DIR.with(|at| *at.borrow_mut() = Some(kept.clone()));
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let mut state = MergeState::load(&carol.root).unwrap();
    assert!(!state.choices_reset);
    state.files[0].resolution = Some(Resolution::Mine);
    state.save(&carol.root).unwrap();
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1, "the record kept");
    // The record gone (a restart with the set moved): set aside, and said.
    crate::conflict::forget_this_run(&MergeState::path(&carol.root));
    std::fs::remove_dir_all(&kept).unwrap();
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, None);
    assert!(loaded.choices_reset);
    // Chosen again and finished: no record left.
    let mut chosen = loaded.clone();
    chosen.files[0].resolution = Some(Resolution::Mine);
    chosen.save(&carol.root).unwrap();
    finish(&carol.repo, &carol.history, &MergeState::load(&carol.root).unwrap()).unwrap();
    assert_eq!(std::fs::read_dir(&kept).map_or(0, |files| files.count()), 0, "no record left");
    crate::conflict::TEST_CHOICES_DIR.with(|at| *at.borrow_mut() = None);
}

/// “Keep It Deleted” for a conflicted file Carol made a folder of: Finish
/// goes through (the file is gone already, her folder in its place), and
/// her folder then goes up in place of Fredrik's file.
#[test]
fn keeping_it_deleted_with_a_folder_in_its_place_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("lore/notes.md", "# Notes\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    fredrik.write("lore/notes.md", "# Notes\n\nHis.\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("lore/notes.md", "# Notes\n\nHers.\n");
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    std::fs::remove_file(carol.root.join("lore/notes.md")).unwrap();
    carol.write("lore/notes.md/mine.md", "mine");
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let mut state = MergeState::load(&carol.root).unwrap();
    state.files[0].resolution = Some(Resolution::Delete);
    state.save(&carol.root).unwrap();
    finish(&carol.repo, &carol.history, &MergeState::load(&carol.root).unwrap()).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["ls-tree", "-r", "--name-only", "main", "--", "lore"]);
    let on = git::output(command, "ls-tree").unwrap();
    assert!(on.contains("lore/notes.md/mine.md\n") && !on.contains("lore/notes.md\n"), "{on}");
}

/// Choices set aside at a restart (the record gone) are still to be said
/// after a sync has read and saved the state before the Resolve page did.
#[test]
fn choices_set_aside_are_still_to_say_after_a_sync() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let mut state = MergeState::load(&carol.root).unwrap();
    state.files[0].resolution = Some(Resolution::Mine);
    state.save(&carol.root).unwrap();
    // A restart with no record of it, then the sync the opening starts.
    crate::conflict::forget_this_run(&MergeState::path(&carol.root));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, None);
    assert!(loaded.choices_reset, "still to be said on the Resolve page");
}

/// A merged text set aside with the choices is kept as a draft, through a
/// sync, never applied by itself.
#[test]
fn a_merged_text_set_aside_is_kept_as_a_draft() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let merged = ANGEL.replace("Wings.", "His and hers, by hand.");
    let mut state = MergeState::load(&carol.root).unwrap();
    state.files[0].resolution = Some(Resolution::Merged(merged.clone()));
    state.save(&carol.root).unwrap();
    crate::conflict::forget_this_run(&MergeState::path(&carol.root));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    let loaded = MergeState::load(&carol.root).unwrap();
    assert_eq!(loaded.files[0].resolution, None, "not applied");
    assert_eq!(loaded.files[0].draft.as_deref(), Some(merged.as_str()));
    assert!(carol.read("card/serra_angel.toml").contains("Hers."), "the file here as it was");
}
