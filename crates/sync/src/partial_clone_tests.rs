//! A set opened as a partial clone ([`crate::clone`]) through a bare
//! repository that filters, reached by a `file://` address (a plain path
//! clones locally, everything copied): its progress, cancel, syncing both
//! ways, old versions read from the remote when asked, Force Sync and the
//! flag-note migration's search.

use std::sync::atomic::AtomicBool;

use super::*;
use crate::force;
use crate::progress::Phase;

/// Whether `rev:file`'s contents are here, without fetching.
fn has_locally(person: &Person, rev: &str, file: &str) -> bool {
    let mut command = person.repo.command(None);
    command.env("GIT_NO_LAZY_FETCH", "1").args(["cat-file", "-e", &format!("{rev}:{file}")]);
    command.output().unwrap().status.success()
}

/// Fredrik's set with three versions of Serra Angel's rules text and a
/// big old image, shared to a bare repository that filters; its
/// `file://` address.
fn shared_with_versions(dir: &Path) -> (Person, String) {
    let remote = empty_remote(dir);
    let mut allow = git::command(None);
    allow.args(["--git-dir", &remote, "config", "uploadpack.allowFilter", "true"]);
    git::output(allow, "config").unwrap();
    let root = dir.join("fredrik");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test Set\"\ncode = \"TST\"\n").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    std::fs::write(root.join("art.png"), vec![7u8; 200_000]).unwrap();
    let history = History::open(&root).unwrap();
    history.commit("First").unwrap();
    let history = Mutex::new(history);
    let id = Identity { name: "Fredrik".into(), email: "f@example.com".into() };
    setup::share(&root, &history, &remote, &id).unwrap();
    let fredrik = Person { repo: Repo::new(&root), root, history };
    for (text, message) in [("first strike", "Second"), ("lifelink", "Third")] {
        fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", text));
        fredrik.history.lock().unwrap().commit(message).unwrap();
    }
    fredrik.write("art.png", vec![8u8; 200_000]);
    fredrik.history.lock().unwrap().commit("New art").unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let url = format!("file://{}", card::paths::slashed(Path::new(&remote)));
    (fredrik, url)
}

fn open_partial(dir: &Path, url: &str, phases: &mut Vec<Phase>) -> Person {
    let root = dir.join("anna");
    let id = Identity { name: "Anna".into(), email: "a@example.com".into() };
    let repo =
        setup::clone_with(url, &root, None, &id, &mut |p| phases.push(p.phase), &AtomicBool::new(false)).unwrap();
    let history = Mutex::new(History::open(&root).unwrap());
    Person { root, repo, history }
}

#[test]
fn a_partial_clone_syncs_and_reads_old_versions_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, url) = shared_with_versions(dir.path());
    let mut phases = Vec::new();
    let anna = open_partial(dir.path(), &url, &mut phases);
    assert_eq!(phases.first(), Some(&Phase::Connecting));
    for phase in [Phase::History, Phase::Receiving, Phase::Writing] {
        assert!(phases.contains(&phase), "{phase:?} in {phases:?}");
    }
    let history = anna.history.lock().unwrap().clone();
    assert!(history.is_partial());
    assert!(card::history::is_partial(anna.repo.git_dir()));
    assert_eq!(anna.read("card/serra_angel.toml"), ANGEL.replace("vigilance", "lifelink"));
    assert_eq!(std::fs::read(anna.root.join("art.png")).unwrap(), vec![8u8; 200_000]);
    // The old image and the old versions stayed on the remote.
    assert!(!has_locally(&anna, "HEAD~1", "art.png"));
    assert!(!has_locally(&anna, "HEAD~2", "card/serra_angel.toml"));
    assert!(!has_locally(&anna, "HEAD~3", "card/serra_angel.toml"));

    // The History tab: the log needs no contents, an old version comes now.
    let log = history.file_log("card/serra_angel.toml", 0, 10).unwrap();
    assert_eq!(log.len(), 3, "{log:?}");
    let oldest = history.file_at(&log[2].id, "card/serra_angel.toml").unwrap().unwrap();
    assert_eq!(String::from_utf8(oldest).unwrap(), ANGEL);
    assert!(has_locally(&anna, "HEAD~3", "card/serra_angel.toml"));
    assert!(!has_locally(&anna, "HEAD~1", "art.png"), "nothing else came with it");
    assert!(history.file_at(&log[2].id, "card/missing.toml").unwrap().is_none());

    // Syncing both ways.
    anna.write("card/anna.toml", "name = \"Anna's Card\"\n");
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(fredrik.sync(), Outcome::Synced { .. }));
    assert_eq!(fredrik.read("card/anna.toml"), "name = \"Anna's Card\"\n");
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "deathtouch"));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(anna.sync(), Outcome::Synced { .. }));
    assert_eq!(anna.read("card/serra_angel.toml"), ANGEL.replace("vigilance", "deathtouch"));
    // A fetch keeps the filter: the old image still isn't here.
    assert_eq!(anna.repo.config("remote.origin.partialclonefilter").as_deref(), Some("blob:none"));
    assert!(!has_locally(&anna, "HEAD~3", "art.png"), "the old image");

    // A conflict, merged, and Force Sync's counting.
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "trample"));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "haste"));
    assert!(matches!(anna.sync(), Outcome::Conflicts { count: 1, .. }));
    let state = MergeState::load(&anna.root).unwrap();
    let plan = force::plan(&anna.repo, &state).unwrap();
    assert!(plan.mine.total() > 0 && plan.theirs.total() > 0, "{plan:?}");
}

#[test]
fn old_versions_come_in_one_fetch_and_offline_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, url) = shared_with_versions(dir.path());
    let anna = open_partial(dir.path(), &url, &mut Vec::new());
    let history = anna.history.lock().unwrap().clone();
    let file = "card/serra_angel.toml";
    let ids: Vec<String> = history.file_log(file, 0, 10).unwrap().into_iter().map(|entry| entry.id).collect();

    // GitHub out of reach: an old version not here is an error, not "the
    // file wasn't there".
    let real = anna.repo.config("remote.origin.url").unwrap();
    let gone = format!("file://{}", card::paths::slashed(&dir.path().join("gone.git")));
    anna.repo.set_config("remote.origin.url", &gone).unwrap();
    let err = history.file_at(&ids[2], file).unwrap_err();
    assert_eq!(err.to_string(), card::history::NOT_DOWNLOADED);
    assert!(history.prefetch(file, &ids).unwrap_err().to_string().starts_with(card::history::NOT_DOWNLOADED));
    assert!(history.file_at("HEAD", file).unwrap().is_some(), "the newest version is here");

    anna.repo.set_config("remote.origin.url", &real).unwrap();
    history.prefetch(file, &ids).unwrap();
    for rev in ["HEAD~2", "HEAD~3"] {
        assert!(has_locally(&anna, rev, file), "{rev}");
    }
    // The flag-note migration's search reads the versions, now here.
    let origin = history.introduced(file, "first strike").unwrap().unwrap();
    assert_eq!(origin.name, "Fredrik");
    assert!(history.introduced(file, "Flying, haste").unwrap().is_none());
}

#[test]
fn cancelling_a_clone_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, url) = shared_with_versions(dir.path());
    let id = Identity { name: "Anna".into(), email: "a@example.com".into() };
    let dest = dir.path().join("anna");
    let err = setup::clone_with(&url, &dest, None, &id, &mut |_| {}, &AtomicBool::new(true)).unwrap_err();
    assert!(err.is::<crate::clone::Cancelled>(), "{err:#}");
    assert!(!dest.exists());
    // Into an empty folder that was there: it stays, empty.
    std::fs::create_dir(&dest).unwrap();
    setup::clone_with(&url, &dest, None, &id, &mut |_| {}, &AtomicBool::new(true)).unwrap_err();
    assert!(dest.is_dir() && std::fs::read_dir(&dest).unwrap().next().is_none());
}

/// Sharing stopped in a partial clone: what it left on GitHub is
/// downloaded first, as nothing can be read from there after; without it,
/// nothing changes.
#[test]
fn sharing_stopped_in_a_partial_clone_brings_every_version() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, url) = shared_with_versions(dir.path());
    let anna = open_partial(dir.path(), &url, &mut Vec::new());
    let (remote, gone) = (dir.path().join("remote.git"), dir.path().join("gone.git"));
    std::fs::rename(&remote, &gone).unwrap();
    assert!(setup::stop_sharing(&anna.root, &anna.history).is_err(), "GitHub can't be reached");
    assert!(card::history::is_shared(&anna.root) && !has_locally(&anna, "HEAD~3", "card/serra_angel.toml"));
    std::fs::rename(&gone, &remote).unwrap();
    setup::stop_sharing(&anna.root, &anna.history).unwrap();
    std::fs::remove_dir_all(&remote).unwrap();
    let history = anna.history.lock().unwrap();
    assert!(!history.is_shared() && !history.is_partial() && !anna.root.join(".git").exists());
    let log = history.file_log("card/serra_angel.toml", 0, 10).unwrap();
    let first = history.file_at(&log.last().unwrap().id, "card/serra_angel.toml").unwrap().unwrap();
    assert_eq!(String::from_utf8(first).unwrap(), ANGEL);
    drop(history);
    anna.write("card/new.toml", "name = \"New\"\n");
    assert!(anna.history.lock().unwrap().commit("Alone").unwrap().is_some());
}
