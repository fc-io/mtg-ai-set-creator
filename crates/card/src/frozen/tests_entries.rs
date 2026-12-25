//! A history its author wrote by hand, as a set from a ZIP can bring its
//! own `.mtg/history.git`: versions holding links (`120000`) pointing out
//! of the set, a folder or a submodule (`160000`) where a file was, and
//! paths that climb out of the set (`..`). Nothing the app does with them
//! makes a link in the set's folder, writes through one, or reads or
//! writes outside the set.
use super::tests::{deal, new_set, read, write};
use super::*;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::Stdio;
use tempfile::TempDir;

/// A folder outside the set, with files a version may point at.
fn outside() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "target.png", "outside the set");
    write(dir.path(), "fox.toml", "name = \"Outside secret\"\n");
    write(dir.path(), "flying.toml", "name = \"Outside secret\"\n");
    dir
}

fn assert_untouched(outside: &Path) {
    let mut names: Vec<String> =
        fs::read_dir(outside).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["flying.toml", "fox.toml", "target.png"], "nothing made or removed outside the set");
    assert_eq!(read(outside, "target.png"), "outside the set");
}

/// `git <args>` on the history with `input` on its stdin: its output.
fn piped(history: &History, args: &[&str], input: &str) -> String {
    let mut child = history
        .command()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// The object id of `bytes`, written into the history.
fn blob(history: &History, bytes: &str) -> String {
    piped(history, &["hash-object", "-w", "--stdin"], bytes)
}

/// A tree of `entries` (`mode type id\tname` each), written by hand: git
/// checks none of the names.
fn tree(history: &History, entries: &[String]) -> String {
    piped(history, &["mktree"], &entries.iter().map(|entry| format!("{entry}\n")).collect::<String>())
}

/// Records `entries` (`(mode, object, path)`; a mode of `0` takes the path
/// out) in a commit of their own, as its author would by hand: its id.
fn commit_by_hand(history: &History, entries: &[(&str, &str, &str)], message: &str) -> String {
    for (mode, oid, path) in entries {
        if *mode == "0" {
            history.git(&["update-index", "--force-remove", path]).unwrap();
        } else {
            history.git(&["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")]).unwrap();
        }
    }
    history.git(&["commit", "-q", "--no-verify", "-m", message]).unwrap();
    history.git(&["rev-parse", "HEAD"]).unwrap().trim().to_string()
}

/// Every link under `dir`, never following one.
fn links_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let meta = entry.path().symlink_metadata().unwrap();
            if meta.is_symlink() {
                found.push(entry.path());
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    found
}

#[test]
fn a_version_whose_file_is_a_link_reads_as_the_links_text_never_what_it_points_at() {
    let (dir, history) = new_set();
    let root = dir.path();
    let away = outside();
    let target = away.path().join("target.png").to_string_lossy().into_owned();
    let link = blob(&history, &target);
    let id = commit_by_hand(
        &history,
        &[("120000", &link, "card art/Bear.png"), ("120000", &link, "card/wolf.toml"), ("120000", &link, "set.toml")],
        "Links",
    );
    assert_eq!(history.file_at(&id, "card art/Bear.png").unwrap().unwrap(), target.as_bytes());
    let read_together = history.files_at(&[(id.clone(), "card/wolf.toml".into()), (id.clone(), "set.toml".into())]);
    for read in read_together {
        assert_eq!(read.unwrap().unwrap(), target.as_bytes());
    }
    // A card file that is a link is no card of that version.
    let cards = set_cards_at(root, &id).unwrap();
    assert!(cards.contains_key("bear") && !cards.contains_key("wolf"), "{:?}", cards.keys());
    assert_eq!(links_under(root), Vec::<PathBuf>::new());
    assert_untouched(away.path());
}

#[test]
fn a_version_with_a_folder_or_a_submodule_where_a_file_was_reads_none_of_its_files() {
    let (dir, history) = new_set();
    let root = dir.path();
    let inner = blob(&history, "name = \"Inside the folder\"\n");
    let missing = "1111111111111111111111111111111111111111";
    let id = commit_by_hand(
        &history,
        &[
            ("0", "", "card/bear.toml"),
            ("100644", &inner, "card/bear.toml/x.toml"),
            ("0", "", "card/wolf.toml"),
            ("160000", missing, "card/wolf.toml"),
        ],
        "Odd",
    );
    // A folder reads as git lists it (names only), never its files' text.
    let folder = history.file_at(&id, "card/bear.toml").unwrap().unwrap();
    let folder = String::from_utf8(folder).unwrap();
    assert!(folder.starts_with("tree ") && !folder.contains("Inside the folder"), "{folder}");
    // A submodule's commit isn't here: no version.
    assert_eq!(history.file_at(&id, "card/wolf.toml").unwrap(), None);
    assert_eq!(links_under(root), Vec::<PathBuf>::new());
}

#[test]
fn a_snapshot_of_a_version_with_links_holds_no_link_and_nothing_they_point_at() {
    let (dir, history) = new_set();
    let root = dir.path();
    let away = outside();
    let target = away.path().join("target.png").to_string_lossy().into_owned();
    let link = blob(&history, &target);
    // The bear's art, the template and set.toml are links in the version
    // the draft is dealt from.
    let id = commit_by_hand(
        &history,
        &[
            ("120000", &link, "card art/Bear.png"),
            ("120000", &link, "template/template.toml"),
            ("120000", &link, "set.toml"),
        ],
        "Links",
    );
    history.commit("Edit").unwrap();
    let mut d = deal(root, &["bear"]);
    d.deal.commit = Some(id.clone());
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    let snap = root.join(snapshot::DIR).join(&id);
    assert_eq!(frozen.root(), snap, "{:?}", frozen.unpinned_reason());
    // What the version has as a link isn't in the snapshot at all: the
    // card is drawn as that version had it, with no art there.
    for path in ["card art/Bear.png", "template/template.toml", "set.toml"] {
        assert!(snap.join(path).symlink_metadata().is_err(), "{path} is in the snapshot");
    }
    assert_eq!(links_under(root), Vec::<PathBuf>::new());
    assert_untouched(away.path());
}

#[test]
fn nothing_the_history_does_writes_a_version_into_the_sets_folder() {
    let (dir, history) = new_set();
    let root = dir.path();
    let away = outside();
    let target = away.path().join("target.png").to_string_lossy().into_owned();
    let link = blob(&history, &target);
    // The newest version has links the folder doesn't: anything that
    // checked a version out would make them.
    let fox = blob(&history, "name = \"Fox\"\n");
    let id = commit_by_hand(
        &history,
        &[
            ("120000", &link, "card art/Fox.png"),
            ("100644", &fox, "card/fox.toml"),
            ("120000", &link, "card art/Owl.png"),
        ],
        "Links",
    );
    let files = ["card/fox.toml".to_string(), "card art/Fox.png".to_string(), "card/bear.toml".to_string()];
    history.changed_files().unwrap();
    history.unrecorded(&files).unwrap();
    history.log(0, 10).unwrap();
    history.file_logs(&files, 5);
    history.files_at(&[(id.clone(), "card art/Fox.png".into())]);
    set_cards_at(root, &id).unwrap();
    let mut days = crate::news::days(&crate::news::load(&history, 0).unwrap(), |_| 0);
    crate::news::fill_fields(&history, &mut days);
    crate::news::fill_titles(&history, &mut days);
    // Dealt and drawn from it, the art painted over since.
    let d = deal(root, &["bear"]);
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    drop(Frozen::for_draft(root, &d));
    history.commit("Edit").unwrap();
    assert!(!root.join("card/fox.toml").exists() && root.join("card art/Fox.png").symlink_metadata().is_err());
    assert_eq!(links_under(root), Vec::<PathBuf>::new());
    assert_untouched(away.path());
}

/// A version whose author added, by hand, folders named `..`: its cards
/// folder and keywords folder each hold `../../<outside>/fox.toml` and
/// `flying.toml`, and the set's own folder `../<outside>/fox.toml`.
fn climbing(history: &History, away: &Path) -> String {
    let name = away.file_name().unwrap().to_string_lossy().into_owned();
    let text = blob(history, "name = \"Fox\"\n");
    let files = tree(history, &[format!("100644 blob {text}\tfox.toml"), format!("100644 blob {text}\tflying.toml")]);
    let named = tree(history, &[format!("040000 tree {files}\t{name}")]);
    let up = tree(history, &[format!("040000 tree {named}\t..")]);
    let listed = |folder: &str| -> Vec<String> {
        let out = history.git(&["ls-tree", &format!("HEAD:{folder}")]).unwrap();
        out.lines().map(String::from).collect()
    };
    let with_up = |folder: &str| {
        let mut entries = listed(folder);
        entries.push(format!("040000 tree {up}\t.."));
        tree(history, &entries)
    };
    let (card, keywords) = (with_up("card"), with_up("keywords"));
    let mut top: Vec<String> =
        listed("").into_iter().filter(|entry| !entry.ends_with("\tcard") && !entry.ends_with("\tkeywords")).collect();
    top.extend([format!("040000 tree {card}\tcard"), format!("040000 tree {keywords}\tkeywords")]);
    top.push(format!("040000 tree {named}\t.."));
    let root = tree(history, &top);
    let commit = history.git(&["commit-tree", &root, "-p", "HEAD", "-m", "Climb"]).unwrap().trim().to_string();
    history.git(&["update-ref", "HEAD", &commit]).unwrap();
    commit
}

/// Whether `path` names anything outside the set's folder.
fn climbs(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part == "..")
}

#[test]
fn a_path_a_version_names_outside_the_set_is_never_listed_nor_read() {
    let (dir, history) = new_set();
    let root = dir.path();
    let away = tempfile::tempdir_in(root.parent().unwrap()).unwrap();
    write(away.path(), "fox.toml", "name = \"Outside secret\"\n");
    write(away.path(), "flying.toml", "name = \"Outside secret\"\n");
    climbing(&history, away.path());
    for commit in history.log(0, 5).unwrap() {
        assert!(!commit.files.iter().any(|(_, file)| climbs(file)), "{:?}", commit.files);
    }
    let commits = crate::news::load(&history, 0).unwrap();
    for commit in &commits {
        assert!(!commit.files.iter().any(|(_, file)| climbs(file)), "{:?}", commit.files);
    }
    let mut days = crate::news::days(&commits, |_| 0);
    crate::news::fill_fields(&history, &mut days);
    crate::news::fill_titles(&history, &mut days);
    for (_, item) in days.iter().flat_map(|day| day.items()) {
        assert!(!climbs(&item.file) && item.title.as_deref() != Some("Outside secret"), "{item:?}");
    }
    let changed = history.changed_files().unwrap();
    assert!(!changed.iter().any(|file| climbs(file)), "{changed:?}");
    // Recorded as the set is: the folders named `..` go.
    history.commit("Edit").unwrap();
    let out = history.git(&["ls-tree", "-r", "--name-only", "HEAD"]).unwrap();
    assert!(!out.lines().any(climbs), "{out}");
    assert_eq!(read(away.path(), "fox.toml"), "name = \"Outside secret\"\n");
}

#[test]
fn a_path_is_in_the_set_unless_it_climbs_out_on_some_system() {
    for path in ["card/bear.toml", "card art/Bear 2.png", "lore/..notes.md", "card/Mr. Fox.toml", "card/a\\b.toml"] {
        assert!(history::in_set(path), "{path}");
    }
    for path in [
        "..",
        "../x.toml",
        "card/../../x.toml",
        "card/./x.toml",
        "/etc/x.toml",
        "card//x.toml",
        "card\\..\\..\\x.toml",
        "C:x.toml",
        "c:/x.toml",
        "card/... /x.toml",
        "card/. ./x.toml",
        "card/a\0b.toml",
    ] {
        assert!(!history::in_set(path), "{path:?}");
    }
}
