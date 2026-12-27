//! Syncing two people's clones through a local bare repository standing
//! in for GitHub (no network).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;
use crate::setup::{self, Identity};

#[path = "force_tests.rs"]
mod force;

#[path = "flag_notes_tests.rs"]
mod flag_notes_migration;

#[path = "partial_clone_tests.rs"]
mod partial_clone;

#[path = "app_dir_tests.rs"]
mod app_dir;

#[path = "collection_tests.rs"]
mod collections;

#[path = "safety_tests.rs"]
mod safety;

#[cfg(unix)]
#[path = "links_tests.rs"]
mod links;

#[cfg(unix)]
#[path = "git_check_tests.rs"]
mod git_check;

/// Tests only: writes `text` at `path` as a program (mode 755), through a
/// child, never this process: a file this process has open for writing
/// is inherited by whatever another test's thread starts at that moment,
/// and running it then fails with "Text file busy" on Linux.
#[cfg(unix)]
fn write_program(path: &std::path::Path, text: &str) {
    use std::io::Write as _;
    let mut writer = std::process::Command::new("/bin/sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writer.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(writer.wait().unwrap().success(), "couldn't write {}", path.display());
}

const ANGEL: &str = "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\n\
rules_text = \"Flying, vigilance\"\nflavor_text = \"Wings.\"\npower = \"4\"\ntoughness = \"4\"\n";

struct Person {
    root: PathBuf,
    repo: Repo,
    history: Mutex<History>,
}

impl Person {
    fn write(&self, file: &str, text: impl AsRef<[u8]>) {
        let path = self.root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.root.join(file)).unwrap()
    }

    fn sync(&self) -> Outcome {
        sync(&self.repo, &self.history, None)
    }
}

fn conflicts(count: usize, pulled: &[&str], pushed: bool) -> Outcome {
    Outcome::Conflicts { count, pulled: pulled.iter().map(|file| file.to_string()).collect(), pushed }
}

/// `file` on GitHub (the bare repository's `main`), empty if it has none.
fn on_remote(person: &Person, file: &str) -> String {
    let remote = person.repo.config("remote.origin.url").unwrap();
    person.repo.git(&[&format!("--git-dir={remote}"), "show", &format!("main:{file}")]).unwrap_or_default()
}

/// An empty bare repository standing in for one just made on GitHub; its
/// address.
fn empty_remote(dir: &Path) -> String {
    let remote = dir.join("remote.git");
    git::output(
        {
            let mut command = git::command(None);
            command.args(["init", "-q", "--bare", "--initial-branch=main"]).arg(&remote);
            command
        },
        "init",
    )
    .unwrap();
    remote.to_string_lossy().into_owned()
}

/// Fredrik's set, shared to a bare repository, and Anna's clone of it.
fn two_people(dir: &Path) -> (Person, Person) {
    let url = empty_remote(dir);

    let root = dir.join("fredrik");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test Set\"\ncode = \"TST\"\n").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    let history = History::open(&root).unwrap();
    history.commit("Snapshot on opening").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    let history = Mutex::new(history);
    let fredrik_id = Identity { name: "Fredrik".into(), email: "f@example.com".into() };
    let moved = setup::share(&root, &history, &url, &fredrik_id).unwrap();
    assert!(moved.is_some(), "the app's history moved into .git");
    assert!(history.lock().unwrap().is_shared());
    let fredrik = Person { repo: Repo::new(&root), root, history };
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });

    let anna_root = dir.join("anna");
    let anna_id = Identity { name: "Anna".into(), email: "a@example.com".into() };
    let repo = setup::clone(&url, &anna_root, None, &anna_id).unwrap();
    let history = Mutex::new(History::open(&anna_root).unwrap());
    assert!(history.lock().unwrap().is_shared());
    let anna = Person { root: anna_root, repo, history };
    assert_eq!(anna.read("card/serra_angel.toml"), ANGEL);
    (fredrik, anna)
}

#[test]
fn sharing_keeps_the_history_and_ignores_the_app_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _) = two_people(dir.path());
    let log = fredrik.history.lock().unwrap().log(0, 10).unwrap();
    assert!(log.iter().any(|commit| commit.entry.message == "Snapshot on opening"), "{log:?}");
    assert!(fredrik.root.join(".gitignore").is_file());
    let tracked = fredrik.repo.git(&["ls-files"]).unwrap();
    assert!(tracked.contains(".gitignore") && tracked.contains("card/serra_angel.toml"));
    assert!(!tracked.contains(".mtg/"));
    assert_eq!(fredrik.repo.config("user.name").as_deref(), Some("Fredrik"));
    assert_eq!(
        status(&fredrik.repo),
        Status { outgoing: 0, incoming: 0, conflicts: 0, shared: true, ..Default::default() }
    );
}

#[test]
fn one_sided_changes_travel_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    assert_eq!(status(&anna.repo).outgoing, 1, "an uncommitted file counts");
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });

    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let Outcome::Synced { pulled, pushed: true } = fredrik.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["card/shivan_dragon.toml"]);
    assert_eq!(fredrik.read("card/shivan_dragon.toml"), "name = \"Shivan Dragon\"\n");

    // Anna's commit carries her name; Fredrik's merge his.
    let authors = fredrik.repo.git(&["log", "--format=%an %s"]).unwrap();
    assert!(authors.contains("Anna Edit card/shivan_dragon.toml"), "{authors}");
    assert!(authors.contains("Fredrik Edit card/serra_angel.toml"), "{authors}");
    assert!(authors.contains("Fredrik Merge changes from Anna"), "{authors}");

    let Outcome::Synced { pulled, pushed: false } = anna.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["card/serra_angel.toml"]);
    assert!(anna.read("card/serra_angel.toml").contains("Light."));
}

#[test]
fn a_staged_rename_counts_both_names() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, anna) = two_people(dir.path());
    // A non-ASCII old name whose third byte is inside a letter.
    anna.write("Äär.toml", "name = \"Äär\"\n");
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(status(&anna.repo).outgoing, 0);
    anna.repo.git(&["mv", "Äär.toml", "card/åsa.toml"]).unwrap();
    assert_eq!(status(&anna.repo).outgoing, 2, "the new name and the old one both go out");
}

#[test]
fn different_fields_of_one_card_merge_by_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let card = fredrik.read("card/serra_angel.toml");
    assert!(card.contains("Light.") && card.contains("lifelink"), "{card}");
}

#[test]
fn a_flag_and_an_edit_to_one_card_both_stay() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    // Anna flags the card with a note; Fredrik edits its rules after.
    anna.write("card/serra_angel.toml", format!("{ANGEL}flag = \"Too strong at 5 mana?\"\n"));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let card = fredrik.read("card/serra_angel.toml");
    assert!(card.contains("lifelink") && card.contains("flag = \"Too strong at 5 mana?\""), "{card}");
    // Anna gets the edit and keeps her flag.
    anna.sync();
    let hers = anna.read("card/serra_angel.toml");
    assert_eq!(hers, card);
}

#[test]
fn two_people_commenting_at_once_both_keep_both_comments() {
    use card::reviews::{self, Author, Kind};
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let time = 1_796_558_400;
    // The same second, the same card, each flagging it as they comment.
    for (person, login, text) in [(&fredrik, "fredrik", "Too strong?"), (&anna, "anna", "Make it 5 mana")] {
        let author = Author { login: Some(login.into()), name: None };
        let card = person.root.join("card/serra_angel.toml");
        reviews::write(&person.root, &card, &author, text, time, Kind::Comment).unwrap();
        person.write("card/serra_angel.toml", format!("{ANGEL}flag = true\n"));
    }
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let Outcome::Synced { pulled, pushed: true } = fredrik.sync() else { panic!("should sync without a conflict") };
    assert_eq!(pulled, ["reviews/serra_angel/20261206-120000-anna.md"]);
    assert_eq!(
        anna.sync(),
        Outcome::Synced { pulled: vec!["reviews/serra_angel/20261206-120000-fredrik.md".into()], pushed: false }
    );
    for person in [&fredrik, &anna] {
        let thread = reviews::thread_of(&person.root, &person.root.join("card/serra_angel.toml"));
        let texts: Vec<(String, &str)> = thread.iter().map(|c| (c.author(), c.text.as_str())).collect();
        assert_eq!(texts, [("@anna".into(), "Make it 5 mana"), ("@fredrik".into(), "Too strong?")]);
        assert!(person.read("card/serra_angel.toml").ends_with("flag = true\n"));
    }
    // Each commit says what it is.
    let log = fredrik.repo.git(&["log", "--format=%an %s"]).unwrap();
    assert!(log.contains("Anna Edit card/serra_angel.toml, reviews/serra_angel/"), "{log}");
    fredrik.write("reviews/serra_angel/20261206-130000-fredrik.md", "+++\nlogin = \"fredrik\"\n+++\nDone\n");
    fredrik.sync();
    let log = fredrik.repo.git(&["log", "-1", "--skip=0", "--format=%s", "--", "reviews"]).unwrap();
    assert_eq!(log.trim(), "Comment on card/serra_angel.toml");
}

#[test]
fn a_field_both_changed_waits_for_a_person() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike").replace("Wings.", "Light."));
    anna.sync();
    let mine = ANGEL.replace("vigilance", "lifelink");
    fredrik.write("card/serra_angel.toml", &mine);
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
    // Mine stays here, out of commits; the merge pushed keeps hers.
    assert_eq!(fredrik.read("card/serra_angel.toml"), mine);
    assert_eq!(status(&fredrik.repo).conflicts, 1);
    assert_eq!(status(&fredrik.repo).outgoing, 0);
    assert_eq!(fredrik.sync(), conflicts(1, &[], false));
    assert!(on_remote(&fredrik, "card/serra_angel.toml").contains("first strike"));

    let mut state = MergeState::load(&fredrik.root).unwrap();
    let file = &state.files[0];
    assert_eq!((file.kind, file.path.as_str(), file.who.as_str()), (Kind::Fields, "card/serra_angel.toml", "Anna"));
    let merge = field_merge(&fredrik.repo, file).unwrap();
    let conflicts: Vec<_> = merge.conflicts().map(|c| c.path.to_string()).collect();
    assert_eq!(conflicts, ["rules_text"]);

    // Resolving later: edits meanwhile keep being committed.
    fredrik.write("card/new.toml", "name = \"New\"\n");
    commit_local(&fredrik.history.lock().unwrap()).unwrap();

    state.files[0].fields.insert("rules_text".into(), crate::merge::Side::Theirs);
    assert!(matches!(finish(&fredrik.repo, &fredrik.history, &state).unwrap(), Integrated::Updated(_)));
    assert_eq!(MergeState::load(&fredrik.root), None);
    assert!(card::history::held(&fredrik.root).is_empty());
    let card = fredrik.read("card/serra_angel.toml");
    assert!(card.contains("first strike") && card.contains("Light."), "{card}");
    assert!(fredrik.root.join("card/new.toml").is_file());
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    anna.sync();
    assert!(anna.read("card/new.toml").contains("New"));
    assert!(anna.read("card/serra_angel.toml").contains("first strike"));
}

#[test]
fn images_can_keep_both() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let png = |byte: u8| vec![0x89, b'P', b'N', b'G', 0, byte];
    fredrik.write("card art/serra_angel.png", png(1));
    fredrik.sync();
    anna.sync();
    anna.write("card art/serra_angel.png", png(2));
    anna.sync();
    fredrik.write("card art/serra_angel.png", png(3));
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
    let mut state = MergeState::load(&fredrik.root).unwrap();
    assert_eq!(state.files[0].kind, Kind::Binary);
    state.files[0].resolution = Some(Resolution::KeepBoth);
    finish(&fredrik.repo, &fredrik.history, &state).unwrap();
    assert_eq!(std::fs::read(fredrik.root.join("card art/serra_angel.png")).unwrap(), png(3));
    assert_eq!(std::fs::read(fredrik.root.join("card art/serra_angel-2.png")).unwrap(), png(2));
}

#[test]
fn deleted_on_one_side_and_edited_on_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    std::fs::remove_file(anna.root.join("card/serra_angel.toml")).unwrap();
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
    // Deleted on GitHub still; here it's kept, uncommitted.
    assert!(!on_remote(&fredrik, "card/serra_angel.toml").contains("Light."));
    assert!(fredrik.read("card/serra_angel.toml").contains("Light."));
    let mut state = MergeState::load(&fredrik.root).unwrap();
    assert_eq!(state.files[0].kind, Kind::DeletedByThem);
    state.files[0].resolution = Some(Resolution::Restore);
    finish(&fredrik.repo, &fredrik.history, &state).unwrap();
    assert!(fredrik.read("card/serra_angel.toml").contains("Light."));
    fredrik.sync();
    anna.sync();
    assert!(anna.read("card/serra_angel.toml").contains("Light."), "restored for Anna too");
}

#[test]
fn agent_changes_keep_who_asked_and_the_ai_through_syncs_and_merges() {
    use card::attribution::AgentMark;
    use card::news::Who;
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    // Anna's agent answer, and an edit of Fredrik's at the same time: her
    // sync pushes it, his merges it.
    anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    let mark = AgentMark::new("codex", "gpt-5.2-codex", "Anna <a@example.com>")
        .with_reasoning("high")
        .with_prompt("A red dragon");
    anna.history.lock().unwrap().commit_as("Agent: created card/shivan_dragon.toml", Some(&mark)).unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    let Outcome::Synced { pulled, pushed: true } = fredrik.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["card/shivan_dragon.toml"]);
    // His own agent answer after the merge; her sync merges it back.
    fredrik.write("card/llanowar_elves.toml", "name = \"Llanowar Elves\"\n");
    let his = AgentMark::new("claude", "claude-opus-4-5-20251101", "Fredrik <f@example.com>")
        .with_reasoning("default")
        .with_tool("Claude Code 2.1.311")
        .with_prompt("An elf");
    fredrik.history.lock().unwrap().commit_as("Agent: created card/llanowar_elves.toml", Some(&his)).unwrap();
    anna.write("set.toml", "name = \"Test Set\"\ncode = \"TS2\"\n");
    fredrik.sync();
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    fredrik.sync();

    let by = |person: &Person, file: &str| {
        let history = person.history.lock().unwrap();
        let log = history.file_log(file, 0, 1).unwrap();
        (log[0].who.label(), log[0].who.clone())
    };
    // Each sees the other's by name, their own as You, the AI and the
    // trailers as written: nothing rewritten to the person syncing.
    let (label, who) = by(&fredrik, "card/shivan_dragon.toml");
    assert_eq!(label, "Anna via Agent (Codex gpt-5.2-codex · high)");
    assert_eq!(who, Who::ViaAgent { by: Box::new(Who::Person("Anna".into())), mark: mark.clone() });
    assert_eq!(by(&anna, "card/shivan_dragon.toml").0, "You via Agent (Codex gpt-5.2-codex · high)");
    assert_eq!(by(&anna, "card/llanowar_elves.toml").0, "Fredrik via Agent (Claude Opus 4.5 · thinking default)");
    assert_eq!(by(&fredrik, "card/llanowar_elves.toml").0, "You via Agent (Claude Opus 4.5 · thinking default)");
    let raw =
        fredrik.repo.git(&["log", "--format=%an <%ae>|%(trailers:only,unfold)", "-1", "--", "card/shivan_dragon.toml"]);
    assert_eq!(
        raw.unwrap().trim(),
        "Anna <a@example.com>|Agent: codex\nModel: gpt-5.2-codex\nReasoning: high\nRequested-by: Anna <a@example.com>\n\
         Prompt: A red dragon"
    );
    // On GitHub too.
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let on_github = fredrik.repo.git(&[
        &format!("--git-dir={remote}"),
        "log",
        "main",
        "--format=%an|%s|%(trailers:key=Agent,valueonly)",
    ]);
    let on_github = on_github.unwrap();
    assert!(on_github.contains("Anna|Agent: created card/shivan_dragon.toml|codex"), "{on_github}");
    assert!(on_github.contains("Fredrik|Agent: created card/llanowar_elves.toml|claude"), "{on_github}");
}

#[test]
fn a_push_race_merges_and_pushes_again() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    // Anna pushes after Fredrik's fetch would have run: simulated by her
    // pushing first; Fredrik's sync fetches, merges and pushes.
    anna.write("a.txt", "a");
    anna.sync();
    fredrik.write("b.txt", "b");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    anna.sync();
    assert_eq!(anna.read("b.txt"), "b");
}

/// Makes `person`'s pushes fail as GitHub's do without write access (a
/// `receive-pack` that says so), or work again.
#[cfg(unix)]
fn refuse_pushes(person: &Person, dir: &Path, refuse: bool) {
    if !refuse {
        person.repo.git(&["config", "--unset", "remote.origin.receivepack"]).unwrap();
        return;
    }
    let script = dir.join("refuse-push");
    write_program(&script, "#!/bin/sh\necho 'ERROR: Permission to fc-io/test.git denied to anna.' >&2\nexit 1\n");
    person.repo.set_config("remote.origin.receivepack", &script.to_string_lossy()).unwrap();
}

#[cfg(unix)]
#[test]
fn without_write_access_pulls_keep_coming_and_edits_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    refuse_pushes(&anna, dir.path(), true);

    // Nothing of hers to push: an ordinary sync.
    fredrik.write("card/a.toml", "name = \"A\"\n");
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec!["card/a.toml".into()], pushed: false });

    // Her edit can't go up, but his still come in.
    anna.write("card/b.toml", "name = \"B\"\n");
    fredrik.write("card/c.toml", "name = \"C\"\n");
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(anna.sync(), Outcome::ReadOnly { pulled: vec!["card/c.toml".into()] });
    assert_eq!(status(&anna.repo).outgoing, 1);
    assert!(anna.read("card/c.toml").contains('C'));

    // Known read-only: no push tried, pulls still come.
    fredrik.write("card/d.toml", "name = \"D\"\n");
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(
        sync_with(&anna.repo, &anna.history, None, false),
        Outcome::ReadOnly { pulled: vec!["card/d.toml".into()] }
    );

    // Invited: the waiting commit goes up.
    refuse_pushes(&anna, dir.path(), false);
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(status(&anna.repo).outgoing, 0);
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec!["card/b.toml".into()], pushed: false });
}

#[test]
fn an_unreachable_remote_is_offline_or_failed_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _) = two_people(dir.path());
    fredrik.repo.git(&["remote", "set-url", "origin", "/nonexistent/remote.git"]).unwrap();
    fredrik.write("b.txt", "b");
    assert!(matches!(fredrik.sync(), Outcome::Failed(_) | Outcome::Offline(_)));
    // The README's block follows the new remote, so it changed too.
    assert_eq!(status(&fredrik.repo).outgoing, 2, "the edits are committed locally and wait");
}

/// Fredrik's set, shared to an empty repository and not synced yet.
fn shared_to_an_empty_remote(dir: &Path) -> Person {
    let url = empty_remote(dir);
    let root = dir.join("fredrik");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test Set\"\ncode = \"TST\"\n").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    let history = Mutex::new(History::open(&root).unwrap());
    let id = Identity { name: "Fredrik".into(), email: "f@example.com".into() };
    setup::share(&root, &history, &url, &id).unwrap();
    Person { repo: Repo::new(&root), root, history }
}

#[test]
fn the_first_sync_to_an_empty_repository_pushes_main() {
    let dir = tempfile::tempdir().unwrap();
    let fredrik = shared_to_an_empty_remote(dir.path());
    assert!(!remote_has_branch(&fredrik.repo, None).unwrap(), "nothing there yet");
    assert_eq!(fredrik.repo.rev(REMOTE_REF), None);

    // No fetch, which can hang against an empty GitHub repository: with
    // a value `git fetch` refuses (and `ls-remote` doesn't read), any
    // fetch would fail the sync.
    fredrik.repo.set_config("fetch.output", "not-a-fetch").unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert!(on_remote(&fredrik, "set.toml").contains("Test Set"));
    assert_eq!(on_remote(&fredrik, "card/serra_angel.toml"), ANGEL);
    assert!(remote_has_branch(&fredrik.repo, None).unwrap());
    assert_eq!(fredrik.repo.rev(REMOTE_REF), fredrik.repo.rev("HEAD"));

    // From now on it fetches.
    assert!(matches!(fredrik.sync(), Outcome::Failed(message) if message.contains("fetch.output")));
    fredrik.repo.git(&["config", "--unset", "fetch.output"]).unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: false });
}

/// Counts how often git asks `person`'s remote for its refs: a fetch and
/// an `ls-remote` each run its `upload-pack` once.
#[cfg(unix)]
fn count_asks(person: &Person, dir: &Path) -> impl Fn() -> usize {
    let log = dir.join("upload-pack.log");
    let script = dir.join("count-upload-pack");
    let text = format!("#!/bin/sh\necho asked >> '{}'\nexec git upload-pack \"$@\"\n", log.to_string_lossy());
    write_program(&script, &text);
    person.repo.set_config("remote.origin.uploadpack", &script.to_string_lossy()).unwrap();
    move || std::fs::read_to_string(&log).map_or(0, |text| text.lines().count())
}

#[cfg(unix)]
#[test]
fn only_asks_whether_there_is_a_main_until_one_was_fetched_or_pushed() {
    let dir = tempfile::tempdir().unwrap();
    let fredrik = shared_to_an_empty_remote(dir.path());
    let asks = count_asks(&fredrik, dir.path());

    // Empty: asked (`ls-remote`), not fetched (as the test above shows).
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(asks(), 1, "ls-remote only");

    // `origin/main` known: a fetch, no question first.
    fredrik.write("card/a.toml", "name = \"A\"\n");
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert_eq!(asks(), 2, "one fetch");

    // Not known here but there (a set turned on, a ref deleted): asked,
    // then fetched.
    fredrik.repo.git(&["update-ref", "-d", REMOTE_REF]).unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(asks(), 4, "ls-remote and fetch");
    assert_eq!(fredrik.repo.rev(REMOTE_REF), fredrik.repo.rev("HEAD"));
}

#[test]
fn refuses_a_set_inside_another_repository() {
    let dir = tempfile::tempdir().unwrap();
    git::output(
        {
            let mut command = git::command(None);
            command.args(["init", "-q"]).arg(dir.path());
            command
        },
        "init",
    )
    .unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"S\"\n").unwrap();
    assert!(setup::enclosing_repo(&root).is_some());
    let history = Mutex::new(History::open(&root).unwrap());
    let id = Identity { name: "F".into(), email: "f@x".into() };
    let err = setup::share(&root, &history, "/tmp/x.git", &id).unwrap_err().to_string();
    assert!(err.contains("inside another Git repository"), "{err}");
    assert!(!root.join(".git").exists());
}

#[test]
fn shares_a_copy_of_a_set_inside_another_repository() {
    let dir = tempfile::tempdir().unwrap();
    let outer = dir.path().join("app");
    git::output(
        {
            let mut command = git::command(None);
            command.args(["init", "-q"]).arg(&outer);
            command
        },
        "init",
    )
    .unwrap();
    let root = outer.join("examples/sample-set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Sample\"\ncode = \"SMP\"\n").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    History::open(&root).unwrap().commit("Snapshot on opening").unwrap();
    let remote = dir.path().join("remote.git");
    git::output(
        {
            let mut command = git::command(None);
            command.args(["init", "-q", "--bare", "--initial-branch=main"]).arg(&remote);
            command
        },
        "init",
    )
    .unwrap();
    let url = remote.to_string_lossy().into_owned();
    let id = Identity { name: "Fredrik".into(), email: "f@example.com".into() };

    let to = dir.path().join("Shared/sample-set");
    assert!(setup::copy_target_free(&to));
    let history = setup::share_copy(&root, &to, &url, &id).unwrap();
    assert!(history.lock().unwrap().is_shared());
    assert!(card::history::is_shared(&to));
    assert_eq!(Repo::new(&to).config("remote.origin.url").as_deref(), Some(url.as_str()));
    assert!(!to.join(card::history::APP_DIR).join("history.git").exists(), "the copy's history moved into .git");
    let log = history.lock().unwrap().log(0, 10).unwrap();
    assert!(log.iter().any(|commit| commit.entry.message == "Snapshot on opening"), "{log:?}");
    assert_eq!(sync(&Repo::new(&to), &history, None), Outcome::Synced { pulled: vec![], pushed: true });

    // The original is as it was: in the outer repository, not shared,
    // with its own history.
    assert!(!root.join(".git").exists());
    assert!(!card::history::is_shared(&root));
    assert!(root.join(card::history::APP_DIR).join("history.git").join("HEAD").is_file());
    assert_eq!(std::fs::read_to_string(root.join("card/serra_angel.toml")).unwrap(), ANGEL);
    let outer_status = Repo::new(&outer).git(&["status", "--porcelain", "--", "examples"]).unwrap();
    assert!(!outer_status.contains(".git/"), "{outer_status}");

    // Someone invited opens it from the remote.
    let anna = dir.path().join("anna");
    setup::clone(&url, &anna, None, &Identity { name: "Anna".into(), email: "a@example.com".into() }).unwrap();
    assert_eq!(std::fs::read_to_string(anna.join("card/serra_angel.toml")).unwrap(), ANGEL);

    // A second copy into the same folder is refused before anything happens.
    assert!(!setup::copy_target_free(&to));
    assert!(setup::share_copy(&root, &to, &url, &id).is_err());
}

#[test]
fn an_older_waiting_merge_merged_by_hand_clears() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    commit_local(&fredrik.history.lock().unwrap()).unwrap();
    fredrik.repo.git(&["fetch", "-q", "origin", "+refs/heads/main:refs/remotes/origin/main"]).unwrap();
    // A merge an older version saved (it waited whole), then merged in a
    // terminal, keeping theirs.
    let theirs = fredrik.repo.rev("refs/remotes/origin/main").unwrap();
    let ours = fredrik.repo.rev("HEAD").unwrap();
    MergeState { ours, theirs, files: vec![], ..Default::default() }.save(&fredrik.root).unwrap();
    fredrik.repo.git(&["merge", "-q", "-X", "theirs", "-m", "Merge by hand", "refs/remotes/origin/main"]).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(MergeState::load(&fredrik.root), None);
    assert!(fredrik.read("card/serra_angel.toml").contains("first strike"));
}

#[test]
fn other_files_keep_flowing_while_a_conflict_waits() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let card = "card/serra_angel.toml";
    anna.write(card, ANGEL.replace("vigilance", "first strike"));
    anna.sync();
    let mine = ANGEL.replace("vigilance", "lifelink");
    fredrik.write(card, &mine);
    fredrik.write("card/mine.toml", "name = \"Mine\"\n");
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
    let theirs_before = MergeState::load(&fredrik.root).unwrap().files[0].theirs.clone();

    // Unrelated edits go both ways; neither side's version of the card is
    // clobbered.
    assert!(matches!(anna.sync(), Outcome::Synced { .. }));
    assert!(anna.read("card/mine.toml").contains("Mine"));
    assert!(anna.read(card).contains("first strike"), "Anna keeps hers");
    anna.write("card/hers.toml", "name = \"Hers\"\n");
    // A third change to the card while it waits.
    anna.write(card, ANGEL.replace("vigilance", "first strike").replace("Wings.", "Light."));
    anna.sync();
    fredrik.write("card/later.toml", "name = \"Later\"\n");
    assert_eq!(fredrik.sync(), conflicts(1, &["card/hers.toml"], true));
    assert_eq!(fredrik.read(card), mine, "mine stays here");
    assert!(on_remote(&fredrik, card).contains("Light."));
    assert!(!on_remote(&fredrik, card).contains("lifelink"), "GitHub never gets mine unsettled");
    anna.sync();
    assert!(anna.read("card/later.toml").contains("Later"));

    // The Resolve page's "theirs" is her newest.
    let mut state = MergeState::load(&fredrik.root).unwrap();
    let file = &state.files[0];
    assert_ne!(file.theirs, theirs_before);
    assert!(text_of(&fredrik.repo, file.theirs.as_ref()).unwrap().contains("Light."));
    assert_eq!(file.who, "Anna");

    // Settled: both sides end up with the same card.
    state.files[0].fields.insert("rules_text".into(), crate::merge::Side::Mine);
    finish(&fredrik.repo, &fredrik.history, &state).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    anna.sync();
    let settled = fredrik.read(card);
    assert!(settled.contains("lifelink") && settled.contains("Light."), "{settled}");
    assert_eq!(anna.read(card), settled);
    assert_eq!(status(&fredrik.repo).outgoing, 0);
}

#[test]
fn a_second_conflict_joins_the_waiting_one() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
    anna.sync();
    anna.write("notes.md", "Hers\n");
    anna.sync();
    fredrik.write("notes.md", "Mine\n");
    assert_eq!(fredrik.sync(), conflicts(2, &[], true));
    assert_eq!(fredrik.read("notes.md"), "Mine\n");
    assert_eq!(on_remote(&fredrik, "notes.md"), "Hers\n");
    let held = card::history::held(&fredrik.root);
    assert_eq!(held, ["card/serra_angel.toml", "notes.md"]);
    // Choosing mine here matches what she has: it settles by itself.
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    assert_eq!(fredrik.sync(), conflicts(1, &["card/serra_angel.toml"], false));
}

#[test]
fn a_merge_left_half_done_by_hand_waits_and_aborts() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    commit_local(&fredrik.history.lock().unwrap()).unwrap();
    fredrik.repo.git(&["fetch", "-q", "origin", "+refs/heads/main:refs/remotes/origin/main"]).unwrap();
    // `git merge` in a terminal stops on the conflict.
    assert!(fredrik.repo.git(&["merge", "-q", "refs/remotes/origin/main"]).is_err());
    assert_eq!(crate::unfinished::detect(&fredrik.repo), Some(HandOp::Merge));
    assert_eq!(fredrik.sync(), Outcome::Unfinished(HandOp::Merge));
    assert_eq!(status(&fredrik.repo).unfinished, Some(HandOp::Merge));
    crate::unfinished::abort(&fredrik.repo, &fredrik.history).unwrap();
    assert_eq!(crate::unfinished::detect(&fredrik.repo), None);
    assert!(fredrik.read("card/serra_angel.toml").contains("lifelink"), "back as before");
    assert_eq!(fredrik.sync(), conflicts(1, &[], true));
}

#[test]
fn a_rebase_left_half_done_by_hand_waits_and_aborts() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    commit_local(&fredrik.history.lock().unwrap()).unwrap();
    fredrik.repo.git(&["fetch", "-q", "origin", "+refs/heads/main:refs/remotes/origin/main"]).unwrap();
    assert!(fredrik.repo.git(&["rebase", "-q", "refs/remotes/origin/main"]).is_err());
    assert_eq!(crate::unfinished::detect(&fredrik.repo), Some(HandOp::Rebase));
    assert_eq!(fredrik.sync(), Outcome::Unfinished(HandOp::Rebase));
    crate::unfinished::abort(&fredrik.repo, &fredrik.history).unwrap();
    assert_eq!(crate::unfinished::detect(&fredrik.repo), None);
    assert!(fredrik.read("card/serra_angel.toml").contains("lifelink"));
}

/// `set.toml` of a set from Scryfall.
const MAGIC: &str = "name = \"Duskmourn\"\ncode = \"DSK\"\n\n[scryfall]\nset = \"dsk\"\n";

/// Every commit on GitHub (the bare repository), of any branch.
fn commits_on(url: &str) -> usize {
    let mut command = git::command(None);
    command.arg(format!("--git-dir={url}")).args(["rev-list", "--all"]);
    git::output(command, "rev-list").unwrap().lines().count()
}

#[test]
fn a_set_of_real_magic_cards_is_never_uploaded() {
    let dir = tempfile::tempdir().unwrap();
    let url = empty_remote(dir.path());
    let root = dir.path().join("dsk");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), MAGIC).unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    let history = Mutex::new(History::open(&root).unwrap());
    history.lock().unwrap().commit("Add Duskmourn").unwrap();
    let id = Identity { name: "Fredrik".into(), email: "f@example.com".into() };
    let refused = |result: anyhow::Result<()>| {
        assert_eq!(result.unwrap_err().to_string(), card::magic_set::NOT_SHAREABLE);
        assert_eq!(commits_on(&url), 0);
    };
    refused(setup::share(&root, &history, &url, &id).map(drop));
    refused(setup::turn_on_with(&root, &history, &url, &id));
    let copy = dir.path().join("copy");
    refused(setup::share_copy(&root, &copy, &url, &id).map(drop));
    assert!(!copy.exists(), "nothing is made for a share that can't be");
    // A duplicate keeps the mark (`card::duplicate` copies set.toml).
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("set.toml"), MAGIC.replace("Duskmourn", "Mine")).unwrap();
    refused(setup::share_duplicate(&copy, &url, &id).map(drop));
    // It keeps its own history.
    assert!(!history.lock().unwrap().is_shared());
    assert_eq!(history.lock().unwrap().log(0, 10).unwrap().len(), 1);
}

#[test]
fn a_shared_folder_made_a_magic_set_stops_uploading() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let url = fredrik.repo.config("remote.origin.url").unwrap();
    let before = commits_on(&url);
    // The folder has its GitHub repository already: still nothing goes up,
    // by a sync or a Force Sync's (the same), and it isn't "offline".
    fredrik.write("set.toml", MAGIC);
    fredrik.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    assert_eq!(fredrik.sync(), Outcome::Failed(card::magic_set::NOT_SHAREABLE.into()));
    assert_eq!((commits_on(&url), on_remote(&fredrik, "card/shivan_dragon.toml")), (before, String::new()));
    // What others change still comes in when only fetching.
    anna.write("card/anna.toml", "name = \"Anna\"\n");
    assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let after = commits_on(&url);
    assert!(matches!(sync_with(&fredrik.repo, &fredrik.history, None, false), Outcome::ReadOnly { .. }));
    assert_eq!((fredrik.read("card/anna.toml"), commits_on(&url)), ("name = \"Anna\"\n".to_owned(), after));

    // A set that comes to be one with what is fetched isn't pushed either.
    let other = dir.path().join("plain");
    let repo =
        setup::clone(&url, &other, None, &Identity { name: "Eva".into(), email: "e@example.com".into() }).unwrap();
    std::fs::write(anna.root.join("set.toml"), MAGIC).unwrap();
    anna.history.lock().unwrap().commit("By hand").unwrap();
    anna.repo.git(&["push", "-q", "origin", "HEAD:main"]).unwrap();
    std::fs::write(other.join("card/eva.toml"), "name = \"Eva\"\n").unwrap();
    let eva = Person { root: other.clone(), repo, history: Mutex::new(History::open(&other).unwrap()) };
    assert_eq!(eva.sync(), Outcome::Failed(card::magic_set::NOT_SHAREABLE.into()));
    assert_eq!(on_remote(&eva, "card/eva.toml"), "");
}
