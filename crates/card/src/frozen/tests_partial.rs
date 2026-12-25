//! A set opened from GitHub is a partial clone: old versions of files
//! aren't here until read. A local bare repository stands in for GitHub
//! (`file://`, which partial clones need), so no network is used.
use super::*;
use crate::draft::{Draft, store};
use std::fs;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = crate::git::command().current_dir(dir).args(args).output().unwrap();
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// "GitHub" with a set whose bear's art changed after the first version
/// (that version's id), and a blob-less clone of it shared as the app
/// shares one.
fn cloned(dir: &Path) -> (PathBuf, PathBuf, String) {
    cloned_with(dir, false)
}

/// [`cloned`], with `set.toml` changed after the first version too when
/// `set_too`.
fn cloned_with(dir: &Path, set_too: bool) -> (PathBuf, PathBuf, String) {
    let work = dir.join("work");
    fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "--initial-branch=main"]);
    write(&work, "set.toml", "name = \"Test\"\n");
    write(&work, "card/bear.toml", "name = \"Bear\"\n");
    write(&work, "card art/Bear.png", "old bear");
    git(&work, &["add", "-A"]);
    git(&work, &["-c", "user.name=T", "-c", "user.email=t@t.invalid", "commit", "-q", "-m", "First"]);
    let first = git(&work, &["rev-parse", "HEAD"]);
    write(&work, "card art/Bear.png", "new bear");
    if set_too {
        write(&work, "set.toml", "name = \"Test 2\"\n");
    }
    git(&work, &["-c", "user.name=T", "-c", "user.email=t@t.invalid", "commit", "-q", "-am", "Paint"]);
    let remote = dir.join("remote.git");
    git(dir, &["clone", "-q", "--bare", "work", "remote.git"]);
    git(&remote, &["config", "uploadpack.allowFilter", "true"]);
    git(&remote, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    // On Windows `file://C:/…/remote.git`: with `/` only, the form git
    // reads a drive from (connect.c, and `crates/sync`'s tests).
    let url = format!("file://{}", crate::paths::slashed(&remote));
    let set = dir.join("set");
    let output =
        crate::git::command().arg("clone").args(["-q", "--filter=blob:none", &url]).arg(&set).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    git(&set, &["config", "mtg.sync", "true"]);
    (set, remote, first)
}

fn draft_of(first: &str) -> Draft {
    let mut d = Draft { id: store::new_id(), local: true, ..Default::default() };
    d.deal.cards.insert("bear".into(), Card::named("Bear"));
    d.deal.commit = Some(first.to_string());
    d
}

fn has_blob(set: &Path, commit: &str, file: &str) -> bool {
    let oid = git(set, &["rev-parse", &format!("{commit}:{file}")]);
    let output = Command::new("git")
        .current_dir(set)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["cat-file", "-e", &oid])
        .output()
        .unwrap();
    output.status.success()
}

#[test]
fn a_partial_clone_downloads_the_old_versions_a_draft_needs_in_one_go() {
    let dir = tempfile::tempdir().unwrap();
    let (set, _remote, first) = cloned(dir.path());
    let history = History::open(&set).unwrap();
    assert!(history.is_shared() && history.is_partial());
    assert!(!has_blob(&set, &first, "card art/Bear.png"), "the old art isn't here yet");
    let frozen = Frozen::for_draft(&set, &draft_of(&first));
    assert_eq!(frozen.unpinned_reason(), None);
    assert_eq!(frozen.root(), set.join(snapshot::DIR).join(&first));
    assert_eq!(fs::read_to_string(frozen.root().join("card art/Bear.png")).unwrap(), "old bear");
    assert!(has_blob(&set, &first, "card art/Bear.png"));
}

#[test]
fn offline_a_partial_clone_shows_the_current_file_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (set, remote, first) = cloned(dir.path());
    // GitHub can't be reached.
    fs::rename(&remote, dir.path().join("gone.git")).unwrap();
    let d = draft_of(&first);
    let frozen = Frozen::for_draft(&set, &d);
    assert_eq!(fs::read_to_string(frozen.root().join("card art/Bear.png")).unwrap(), "new bear");
    let note = frozen.unpinned_reason().unwrap();
    assert!(note.starts_with("1 file of set version") && note.contains("isn't downloaded yet"), "{note}");
    // Back online, opening the draft again shows the old version.
    fs::rename(dir.path().join("gone.git"), &remote).unwrap();
    let frozen = Frozen::for_draft(&set, &d);
    assert_eq!(frozen.unpinned_reason(), None);
    assert_eq!(fs::read_to_string(frozen.root().join("card art/Bear.png")).unwrap(), "old bear");
}

/// `count` objects GitHub has and no clone of it does (no commit names
/// them): their ids.
fn unreachable_objects(remote: &Path, count: usize) -> Vec<String> {
    use std::io::Write as _;
    let marks = remote.join("marks");
    let mut input = String::new();
    for i in 0..count {
        let data = format!("blob {i}\n");
        input += &format!("blob\nmark :{}\ndata {}\n{data}\n", i + 1, data.len());
    }
    let mut child = crate::git::command()
        .current_dir(remote)
        .args(["fast-import", "--quiet"])
        .arg(format!("--export-marks={}", marks.display())) // slash-ok: a path for git
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let marks = fs::read_to_string(marks).unwrap();
    marks.lines().filter_map(|line| line.split_once(' ').map(|(_, id)| id.to_string())).collect()
}

#[test]
fn thousands_of_old_versions_download_in_one_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let (set, remote, _first) = cloned(dir.path());
    // More ids than one command line holds on any of the platforms.
    let ids = unreachable_objects(&remote, 30_000);
    let history = History::open(&set).unwrap();
    history.fetch_objects(&ids).unwrap();
    let check: String = ids.iter().map(|id| format!("{id}\n")).collect();
    assert!(!history.batch_check(&check).unwrap().contains("missing"));
}

#[test]
fn a_remote_that_stalls_holds_a_draft_back_no_longer_than_a_fetch_may_take() {
    let dir = tempfile::tempdir().unwrap();
    let (set, _remote, first) = cloned_with(dir.path(), true);
    // "GitHub" accepts the connection and never answers.
    git(&set, &["config", "remote.origin.url", "ssh://example.invalid/set.git"]);
    git(&set, &["config", "core.sshCommand", "sh -c 'sleep 20' sh"]);
    git(&set, &["config", "ssh.variant", "simple"]);
    let start = std::time::Instant::now();
    let frozen = Frozen::for_draft(&set, &draft_of(&first));
    // One download at most, stopped at its deadline; nothing before it.
    let most = crate::history::FETCH_DEADLINE + std::time::Duration::from_secs(8);
    assert!(start.elapsed() < most, "took {:?}", start.elapsed());
    assert!(frozen.unpinned_reason().is_some_and(|note| note.contains("downloaded")), "{:?}", frozen.unpinned_reason());
}
