//! Commands given a list of files, thousands of them (an agent reply
//! that touched them all, a sync conflict over a whole folder): on
//! Windows a command line holds 32,767 characters at most, so the files
//! go to git on its stdin, never on its command line.
use super::*;
use std::fs;

/// Windows' longest command line, in characters.
const WINDOWS_MOST: usize = 32_767;

/// The longest command line this thread's git commands had since the
/// last call.
fn longest_command() -> usize {
    LONGEST_COMMAND.with(|longest| longest.replace(0))
}

/// `count` card files' names, longer than most (as a set's often are).
fn names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("card/a card with a longer name than most {i:05}.toml")).collect()
}

/// A set with `count` cards, recorded, then each changed.
fn changed_set(count: usize) -> (tempfile::TempDir, History, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("card")).unwrap();
    let files = names(count);
    for (i, file) in files.iter().enumerate() {
        fs::write(root.join(file), format!("name = \"C{i}\"\n")).unwrap();
    }
    let history = History::open(root).unwrap();
    history.commit("Snapshot").unwrap().unwrap();
    for (i, file) in files.iter().enumerate() {
        fs::write(root.join(file), format!("name = \"C{i}\"\nrules_text = \"x\"\n")).unwrap();
    }
    (dir, history, files)
}

/// The files commit `id` changed.
fn changed_in(history: &History, id: &str) -> Vec<String> {
    let out = history.git(&["show", "--name-only", "-z", "--format=", id]).unwrap();
    out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect()
}

#[test]
fn thousands_of_files_are_committed_alone_together() {
    let (dir, history, files) = changed_set(3000);
    // Another change, left for the next commit.
    fs::write(dir.path().join("set.toml"), "name = \"Other\"\n").unwrap();
    longest_command();
    let id = history.commit_files("Edit", &files).unwrap().expect("recorded");
    assert!(longest_command() < WINDOWS_MOST, "a command line longer than Windows takes");
    let mut recorded = changed_in(&history, &id);
    recorded.sort();
    assert_eq!(recorded, files);
    assert_eq!(history.changed_files().unwrap(), ["set.toml"]);
    // Nothing changed: nothing recorded.
    assert_eq!(history.commit_files("Edit", &files).unwrap(), None);
}

#[test]
fn a_commit_leaves_out_thousands_of_held_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let output = crate::git::command().current_dir(root).args(args).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["init", "-q", "--initial-branch=main"]);
    git(&["config", "mtg.sync", "true"]);
    fs::create_dir_all(root.join("card")).unwrap();
    let files = names(3000);
    for file in &files {
        fs::write(root.join(file), "name = \"Old\"\n").unwrap();
    }
    fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
    let history = History::open(root).unwrap();
    assert!(history.is_shared());
    history.commit("Snapshot").unwrap().unwrap();
    // A sync conflict holds them all back.
    for file in &files {
        fs::write(root.join(file), "name = \"Mine\"\n").unwrap();
    }
    fs::create_dir_all(root.join(".mtg/sync")).unwrap();
    fs::write(root.join(HELD), files.iter().map(|file| format!("{file}\n")).collect::<String>()).unwrap();
    fs::write(root.join("card/bear.toml"), "name = \"Bear\"\nrules_text = \"Trample\"\n").unwrap();
    longest_command();
    let id = history.commit("Edit").unwrap().expect("recorded");
    assert!(longest_command() < WINDOWS_MOST, "a command line longer than Windows takes");
    assert_eq!(changed_in(&history, &id), ["card/bear.toml"]);
}

#[test]
fn whether_thousands_of_files_are_recorded_can_be_asked() {
    let (_dir, history, files) = changed_set(20);
    history.commit("Edit").unwrap().unwrap();
    // More files than any command line holds, on any system, the one
    // changed among them.
    let mut asked = names(40_000);
    asked.push("set.toml".into());
    fs::write(history.root().join("set.toml"), "name = \"New\"\n").unwrap();
    longest_command();
    assert_eq!(history.unrecorded(&asked).unwrap(), Some(Unrecorded::Changed("set.toml".into())));
    assert_eq!(history.unrecorded(&files).unwrap(), None, "as recorded");
    assert!(longest_command() < WINDOWS_MOST, "a command line longer than Windows takes");
}

#[test]
fn the_logs_of_thousands_of_files_are_read_together() {
    let (_dir, history, files) = changed_set(3000);
    history.commit("Edit").unwrap().unwrap();
    longest_command();
    // In one git log (else one each, thousands of them at once).
    assert_eq!(history.joint_file_logs(&files, 5).unwrap().len(), files.len());
    let logs = history.file_logs(&files, 5);
    assert!(longest_command() < WINDOWS_MOST, "a command line longer than Windows takes");
    assert_eq!(logs.len(), files.len());
    for log in logs {
        let messages: Vec<String> = log.unwrap().into_iter().map(|entry| entry.message).collect();
        assert_eq!(messages, ["Edit", "Snapshot"]);
    }
}
