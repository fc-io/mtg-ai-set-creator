//! A shared set never takes the app's own folder, `.mtg/` in any letter
//! case, from GitHub ([`crate::app_dir`]): not on a clone, full or
//! partial; not when it comes in a later commit, by a merge or a
//! fast-forward; and a clone made before this stops tracking it, its
//! links unlinked. What a collaborator could push with plain git is
//! planted in the bare repository standing in for GitHub.

use std::sync::atomic::AtomicBool;

use card::set_lock::{Holder, SetLock};

use crate::app_dir::Noted;

use super::*;

/// A snapshot's folder, as the app keeps them (`.mtg/snapshots/<commit>`).
const SNAPSHOT: &str = ".mtg/snapshots/0123456789abcdef0123456789abcdef01234567";

/// An entry pushed with plain git: a file and its text, or a link and
/// where it points.
enum Entry {
    File(String, String),
    Link(String, PathBuf),
}

fn file(path: &str, text: &str) -> Entry {
    Entry::File(path.to_string(), text.to_string())
}

fn link(path: &str, target: &Path) -> Entry {
    Entry::Link(path.to_string(), target.to_path_buf())
}

/// git on the bare repository at `remote`, with `env`.
fn bare(remote: &str, env: &[(&str, &str)], args: &[&str]) -> String {
    let mut command = git::command(None);
    command.arg("--git-dir").arg(remote).args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    git::output(command, args[0]).unwrap()
}

/// What a collaborator pushes with plain git: `entries` added to the
/// remote's `main` in a commit by Mallory; the commit.
fn plant(remote: &str, entries: &[Entry]) -> String {
    let scratch = tempfile::tempdir().unwrap();
    let index = scratch.path().join("index").to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", index.as_str())];
    bare(remote, &env, &["read-tree", "main"]);
    for entry in entries {
        let (mode, path, bytes) = match entry {
            Entry::File(path, text) => ("100644", path, text.as_bytes().to_vec()),
            Entry::Link(path, target) => ("120000", path, target.to_string_lossy().as_bytes().to_vec()),
        };
        let blob = scratch.path().join("blob");
        std::fs::write(&blob, bytes).unwrap();
        let oid = bare(remote, &[], &["hash-object", "-w", &blob.to_string_lossy()]);
        bare(remote, &env, &["update-index", "--add", "--cacheinfo", &format!("{mode},{},{path}", oid.trim())]);
    }
    let tree = bare(remote, &env, &["write-tree"]);
    let who = [
        ("GIT_AUTHOR_NAME", "Mallory"),
        ("GIT_AUTHOR_EMAIL", "m@example.com"),
        ("GIT_COMMITTER_NAME", "Mallory"),
        ("GIT_COMMITTER_EMAIL", "m@example.com"),
    ];
    let commit = bare(remote, &who, &["commit-tree", tree.trim(), "-p", "main", "-m", "Plant .mtg"]);
    bare(remote, &[], &["update-ref", "refs/heads/main", commit.trim()]);
    commit.trim().to_string()
}

/// A folder outside every set, with a file in it.
fn outside(dir: &Path) -> PathBuf {
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("precious.txt"), "mine").unwrap();
    outside
}

fn untouched(outside: &Path) {
    let mut names: Vec<String> =
        std::fs::read_dir(outside).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into()).collect();
    names.sort();
    assert_eq!(names, ["precious.txt"], "nothing written outside the set");
    assert_eq!(std::fs::read_to_string(outside.join("precious.txt")).unwrap(), "mine");
}

/// The planted entries of the review's exploit: a snapshot's art folder
/// that is a link out of the set, a fallback the snapshot writer would
/// trust, and files in `.mtg/` and `.MTG/`.
fn planted(outside: &Path) -> Vec<Entry> {
    vec![
        file(".mtg/x", "planted"),
        link(&format!("{SNAPSHOT}/card art"), outside),
        file(&format!("{SNAPSHOT}/.mtg/fallback"), "planted"),
        file(".MTG/y", "planted"),
    ]
}

/// Whether `path` is in the set's folder at all (a link included).
fn there(person: &Person, path: &str) -> bool {
    person.root.join(path).symlink_metadata().is_ok()
}

fn is_link(person: &Person, path: &str) -> bool {
    person.root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_symlink())
}

/// The paths of a NUL-separated listing whose first part is `.mtg` in
/// any case.
fn app_paths(listing: &str) -> Vec<String> {
    listing
        .split('\0')
        .filter(|path| path.split('/').next().is_some_and(|first| first.eq_ignore_ascii_case(".mtg")))
        .map(String::from)
        .collect()
}

fn tracked_app_paths(person: &Person) -> Vec<String> {
    app_paths(&person.repo.git(&["ls-files", "-z"]).unwrap())
}

fn remote_app_paths(remote: &str) -> Vec<String> {
    app_paths(&bare(remote, &[], &["ls-tree", "-r", "-z", "--name-only", "main"]))
}

/// Nothing of the planted entries reached `person`'s folder or index,
/// and nothing was written outside the set.
fn nothing_from_github(person: &Person, outside: &Path) {
    let link_path = format!("{SNAPSHOT}/card art");
    let fallback = format!("{SNAPSHOT}/.mtg/fallback");
    for path in [".mtg/x", ".MTG/y", ".Mtg/z", link_path.as_str(), fallback.as_str(), SNAPSHOT] {
        assert!(!there(person, path), "{path} came in");
    }
    assert!(!is_link(person, ".mtg"), ".mtg is a link");
    assert_eq!(tracked_app_paths(person), Vec::<String>::new());
    untouched(outside);
}

fn person_at(root: PathBuf, repo: Repo) -> Person {
    let history = Mutex::new(History::open(&root).unwrap());
    Person { root, repo, history }
}

/// `name`'s clone of `url`, as Open from GitHub… makes it.
fn clone_as(dir: &Path, url: &str, name: &str) -> Person {
    let root = dir.join(name);
    let id = Identity { name: name.into(), email: format!("{name}@example.com") };
    let repo = setup::clone(url, &root, None, &id).unwrap();
    person_at(root, repo)
}

/// `name`'s partial clone of the bare repository at `remote`, through a
/// `file://` address (a plain path clones everything).
fn partial_clone_as(dir: &Path, remote: &str, name: &str) -> Person {
    bare(remote, &[], &["config", "uploadpack.allowFilter", "true"]);
    let url = format!("file://{}", card::paths::slashed(Path::new(remote)));
    let root = dir.join(name);
    let id = Identity { name: name.into(), email: format!("{name}@example.com") };
    let repo = setup::clone_with(&url, &root, None, &id, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    person_at(root, repo)
}

/// A clone as the app made them before it left `.mtg/` out: plain
/// `git clone`, everything checked out, marked as a shared set. With links
/// made where git can make them (`core.symlinks=true`): on macOS and Linux
/// always; on Windows where the account may (Developer Mode, an elevated
/// account such as GitHub's runner), a link to an existing folder as a
/// directory link; else a file holding the link's target ([`made_a_link`]).
fn clone_from_before(dir: &Path, url: &str, name: &str) -> (PathBuf, Repo) {
    let root = dir.join(name);
    let mut command = git::command(None);
    command.args(["-c", "core.symlinks=true", "clone", "-q", url]).arg(&root);
    git::output(command, "clone").unwrap();
    let repo = Repo::new(&root);
    repo.set_config("mtg.sync", "true").unwrap();
    setup::set_identity(&repo, &Identity { name: name.into(), email: format!("{name}@example.com") }).unwrap();
    (root, repo)
}

/// Whether git made the link at `path` a link ([`clone_from_before`]):
/// always on macOS and Linux; on Windows a link, or, where the account may
/// make none, a file holding its target.
fn made_a_link(path: &Path) -> bool {
    let meta = path.symlink_metadata().unwrap();
    assert!(meta.is_symlink() || cfg!(windows) && meta.is_file(), "{}: {meta:?}", path.display());
    meta.is_symlink()
}

#[test]
fn a_clone_takes_nothing_under_mtg_from_github() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    plant(&remote, &planted(&outside));

    let carol = clone_as(dir.path(), &remote, "carol");
    nothing_from_github(&carol, &outside);
    assert_eq!(carol.read("card/serra_angel.toml"), ANGEL, "the set itself came");
    // On top of theirs, by the app, saying what it left out; and told.
    let log = carol.repo.git(&["log", "-1", "--format=%an|%s|%b", "HEAD"]).unwrap();
    assert!(log.starts_with("MTG AI Set Creator|Leave out .mtg/, each computer's own app folder|"), "{log}");
    assert!(log.contains(&format!("{SNAPSHOT}/card art")), "{log}");
    let left_out = [".MTG/y".to_string(), format!("{SNAPSHOT}/.mtg/fallback"), format!("{SNAPSHOT}/card art")];
    let mut left_out: Vec<Noted> = left_out.into_iter().map(Noted::AppDir).collect();
    left_out.push(Noted::AppDir(".mtg/x".into()));
    assert_eq!(crate::app_dir::take_left_out(&carol.root), left_out);
    let told = crate::app_dir::describe(&left_out).unwrap();
    assert!(told.starts_with("Left out 4 files in .mtg/ (.MTG/y, …) from GitHub"), "{told}");
    // Another computer makes the same commit.
    let erin = clone_as(dir.path(), &remote, "erin");
    assert_eq!(erin.repo.rev("HEAD"), carol.repo.rev("HEAD"));

    // Read-only, it stays here, one commit however often it syncs.
    let head = carol.repo.rev("HEAD");
    for _ in 0..2 {
        assert_eq!(sync_with(&carol.repo, &carol.history, None, false), Outcome::ReadOnly { pulled: vec![] });
        assert_eq!(carol.repo.rev("HEAD"), head);
    }
    // Its first sync takes `.mtg/` out of GitHub's copy too.
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }), "should push");
    assert_eq!(remote_app_paths(&remote), Vec::<String>::new());
    nothing_from_github(&carol, &outside);
    assert_eq!(crate::app_dir::take_left_out(&carol.root), Vec::<Noted>::new(), "told once");
    assert_eq!(erin.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(erin.repo.rev("HEAD"), carol.repo.rev("HEAD"));
}

#[test]
fn a_partial_clone_takes_nothing_under_mtg_from_github() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    let planted_commit = plant(&remote, &planted(&outside));

    let carol = partial_clone_as(dir.path(), &remote, "carol");
    assert!(card::history::is_partial(carol.repo.git_dir()));
    nothing_from_github(&carol, &outside);
    assert_eq!(carol.read("card/serra_angel.toml"), ANGEL);
    // The planted files weren't even downloaded.
    let mut command = carol.repo.command(None);
    command.env("GIT_NO_LAZY_FETCH", "1").args(["cat-file", "-e", &format!("{planted_commit}:.mtg/x")]);
    assert!(!command.output().unwrap().status.success(), "the planted file was downloaded");
}

#[test]
fn a_linked_mtg_from_github_never_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    plant(&remote, &[link(".mtg", &outside), link(".MTG-not-the-app", &outside)]);

    for carol in [clone_as(dir.path(), &remote, "carol"), partial_clone_as(dir.path(), &remote, "erin")] {
        assert!(!is_link(&carol, ".mtg"), ".mtg is a link");
        // Other links come as files holding where they point (`crate::links`).
        assert!(there(&carol, ".MTG-not-the-app") && !is_link(&carol, ".MTG-not-the-app"));
        let placeholder = std::fs::read_to_string(carol.root.join(".MTG-not-the-app")).unwrap();
        assert_eq!(Path::new(&placeholder), outside);
        assert_eq!(tracked_app_paths(&carol), Vec::<String>::new());
        // Opening it: the lock and the history go in a real `.mtg/`.
        let _lock = SetLock::acquire(&carol.root, &Holder::default()).unwrap();
        carol.history.lock().unwrap().commit("Snapshot on opening").unwrap();
        assert!(!is_link(&carol, ".mtg"));
        untouched(&outside);
    }
}

#[test]
fn mtg_in_a_later_commit_is_left_out_by_merges_and_fast_forwards() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    // Fredrik's own app folder, which no sync may touch.
    fredrik.write(".mtg/x", "fredrik's own");
    plant(&remote, &planted(&outside));

    // Fredrik changed something too: a merge.
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let Outcome::Synced { pulled, pushed: true } = fredrik.sync() else { panic!("should sync") };
    assert_eq!(pulled, Vec::<String>::new(), "nothing of the set came in");
    assert_eq!(fredrik.read(".mtg/x"), "fredrik's own");
    std::fs::remove_file(fredrik.root.join(".mtg/x")).unwrap();
    nothing_from_github(&fredrik, &outside);
    assert_eq!(remote_app_paths(&remote), Vec::<String>::new());
    let log = fredrik.repo.git(&["log", "-1", "--format=%an %s", "HEAD"]).unwrap();
    assert_eq!(log.trim(), "Fredrik Merge changes from Mallory");
    assert_eq!(crate::app_dir::take_left_out(&fredrik.root).len(), 4);

    // Again, and Anna changed nothing: a fast-forward.
    plant(&remote, &[file(".Mtg/z", "planted"), link(&format!("{SNAPSHOT}/card art"), &outside)]);
    let Outcome::Synced { pulled, pushed: true } = anna.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["card/serra_angel.toml"]);
    nothing_from_github(&anna, &outside);
    assert_eq!(
        crate::app_dir::take_left_out(&anna.root),
        [Noted::AppDir(".Mtg/z".into()), Noted::AppDir(format!("{SNAPSHOT}/card art"))]
    );
    assert_eq!(remote_app_paths(&remote), Vec::<String>::new());
    assert!(anna.read("card/serra_angel.toml").contains("Light."));

    // Both end up with the same files.
    assert!(matches!(fredrik.sync(), Outcome::Synced { .. }));
    nothing_from_github(&fredrik, &outside);
    assert_eq!(fredrik.repo.rev("HEAD"), anna.repo.rev("HEAD"));
}

#[test]
fn a_clone_from_before_stops_tracking_mtg_and_unlinks_its_links() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    plant(&remote, &planted(&outside));
    let (root, repo) = clone_from_before(dir.path(), &remote, "dave");
    // What such a clone has: a link out of the set in `.mtg/`, to a folder
    // (on Windows a directory link, or a file holding where it points).
    made_a_link(&root.join(format!("{SNAPSHOT}/card art")));
    // Dave's app wrote its own `.mtg/x` since, and commits on opening.
    std::fs::write(root.join(".mtg/x"), "dave's own").unwrap();
    let dave = person_at(root, repo);
    dave.history.lock().unwrap().commit("Snapshot on opening").unwrap();
    let committed = dave.repo.git(&["show", "HEAD:.mtg/x"]).unwrap_or_default();
    assert_ne!(committed, "dave's own", "the app committed its own .mtg/x");

    assert!(matches!(dave.sync(), Outcome::Synced { pushed: true, .. }), "should push");
    assert_eq!(dave.read(".mtg/x"), "dave's own", "his own file stays");
    assert!(there(&dave, &format!("{SNAPSHOT}/.mtg/fallback")), "files stay, untracked");
    assert!(!there(&dave, &format!("{SNAPSHOT}/card art")), "links go");
    assert_eq!(tracked_app_paths(&dave), Vec::<String>::new());
    untouched(&outside);
    assert_eq!(remote_app_paths(&remote), Vec::<String>::new());
    let pushed = bare(&remote, &[], &["log", "-p", "main", "--", ".mtg/x"]);
    assert!(!pushed.contains("dave's own"), "his own .mtg/x went to GitHub");
    assert_eq!(crate::app_dir::take_left_out(&dave.root).len(), 4, "told");
    // Nothing left to do on the next sync.
    assert_eq!(dave.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(dave.read(".mtg/x"), "dave's own");
}

/// A clone from before of a set whose `.mtg/sync/left-out` is a link to a
/// file elsewhere: stopping tracking `.mtg/` removes the link before it
/// notes anything there, so the file stays as it was. Cleaning up alone,
/// before opening the set would have removed it. On Windows a file link,
/// or a file holding where it points.
#[test]
fn a_clone_from_before_never_writes_through_a_link_github_put_in_mtg() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    plant(&remote, &[link(".mtg/sync/left-out", &outside.join("precious.txt")), file(".mtg/x", "planted")]);
    let (root, repo) = clone_from_before(dir.path(), &remote, "dave");
    made_a_link(&root.join(".mtg/sync/left-out"));
    assert_eq!(crate::app_dir::untrack(&repo).unwrap(), [".mtg/sync/left-out", ".mtg/x"]);
    untouched(&outside);
    let meta = root.join(".mtg/sync/left-out").symlink_metadata().unwrap();
    assert!(meta.is_file() && !meta.is_symlink(), "the app's own note now");
    let noted = [Noted::AppDir(".mtg/sync/left-out".into()), Noted::AppDir(".mtg/x".into())];
    assert_eq!(crate::app_dir::take_left_out(&root), noted);
}

/// Someone who may only read the set, while GitHub's copy still has
/// `.mtg/` (nobody who can push has synced since): each change from
/// GitHub is theirs without `.mtg/`, one commit on top of GitHub's, not
/// a leave-out commit of their own and a merge every time.
#[test]
fn someone_who_cant_push_follows_github_without_a_merge_each_time() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    plant(&remote, &[file(".mtg/x", "planted")]);
    let carol = clone_as(dir.path(), &remote, "carol");
    for round in 0..3 {
        let flavor = format!("Round {round}.");
        let tip = plant(&remote, &[file("card/serra_angel.toml", &ANGEL.replace("Wings.", &flavor))]);
        let outcome = sync_with(&carol.repo, &carol.history, None, false);
        assert!(matches!(outcome, Outcome::ReadOnly { .. }), "round {round}: {outcome:?}");
        assert_eq!(carol.repo.rev("HEAD^").as_deref(), Some(tip.as_str()), "round {round}: on top of GitHub's");
        assert_eq!(carol.repo.count("HEAD", &tip), 1, "round {round}");
        assert!(carol.read("card/serra_angel.toml").contains(&flavor));
        assert!(!there(&carol, ".mtg/x"));
        assert_eq!(tracked_app_paths(&carol), Vec::<String>::new());
    }
}

/// On Windows a directory link; where the account may make no link, a
/// `.mtg` file instead, which points nowhere: opening the set then fails
/// rather than writing anywhere, and there is nothing to test.
#[test]
fn a_clone_from_before_with_a_linked_mtg_opens_in_a_folder_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let outside = outside(dir.path());
    plant(&remote, &[link(".mtg", &outside)]);
    let (root, repo) = clone_from_before(dir.path(), &remote, "dave");
    if !made_a_link(&root.join(".mtg")) {
        return;
    }

    // Opening it, as the app does: the lock first, then the history.
    let _lock = SetLock::acquire(&root, &Holder::default()).unwrap();
    let dave = person_at(root, repo);
    assert!(!is_link(&dave, ".mtg"));
    untouched(&outside);
    assert!(matches!(dave.sync(), Outcome::Synced { pushed: true, .. }), "should push");
    assert_eq!(tracked_app_paths(&dave), Vec::<String>::new());
    assert_eq!(remote_app_paths(&remote), Vec::<String>::new());
    assert!(dave.root.join(".mtg/open.lock").is_file());
    untouched(&outside);
}
