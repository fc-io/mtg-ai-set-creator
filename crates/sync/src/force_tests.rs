//! Force Sync between two clones of a local bare repository
//! ([`crate::force`]).

use super::*;
use crate::force::{self, Plan};
use crate::merge::Side;

/// The commit GitHub's `main` is at.
fn remote_main(person: &Person) -> String {
    let remote = person.repo.config("remote.origin.url").unwrap();
    person.repo.git(&[&format!("--git-dir={remote}"), "rev-parse", "main"]).unwrap().trim().to_string()
}

/// A conflict on Serra Angel's rules text, Anna with `extra` cards more.
fn conflict(dir: &Path, extra: usize) -> (Person, Person) {
    let (fredrik, anna) = two_people(dir);
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    for ix in 0..extra {
        anna.write(&format!("card/anna_{ix}.toml"), format!("name = \"Anna {ix}\"\n"));
    }
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    assert!(matches!(fredrik.sync(), Outcome::Conflicts { count: 1, pushed: true, .. }));
    (fredrik, anna)
}

/// Force-syncs Fredrik with `side`, syncs both and checks that nothing
/// waits, nothing was rewritten and both clones match.
fn force_and_converge(fredrik: &Person, anna: &Person, side: Side) -> Plan {
    let state = MergeState::load(&fredrik.root).unwrap();
    let plan = force::plan(&fredrik.repo, &state).unwrap();
    let before = remote_main(fredrik);
    force::apply(&fredrik.repo, &fredrik.history, &state, side).unwrap();
    assert_eq!(MergeState::load(&fredrik.root), None);
    assert!(card::history::held(&fredrik.root).is_empty());
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let after = remote_main(fredrik);
    assert!(fredrik.repo.is_ancestor(&before, &after), "GitHub's main only moved forward");
    assert!(matches!(anna.sync(), Outcome::Synced { .. }));
    let tree = |person: &Person| person.repo.git(&["rev-parse", "HEAD^{tree}"]).unwrap();
    assert_eq!(tree(fredrik), tree(anna), "both clones converge");
    assert_eq!(status(&fredrik.repo).outgoing + status(&anna.repo).outgoing, 0);
    plan
}

/// Every commit's message, and the diffs to `file` (side branches too).
fn log_of(person: &Person, file: &str) -> String {
    let messages = person.repo.git(&["log", "--format=%an %s"]).unwrap();
    messages + &person.repo.git(&["log", "-p", "--full-history", "--format=%an %s", "--", file]).unwrap()
}

#[test]
fn the_side_with_more_changes_wins() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = conflict(dir.path(), 2);
    let plan = force_and_converge(&fredrik, &anna, Side::Theirs);
    assert_eq!(plan.suggested, Side::Theirs);
    assert!(plan.theirs.total() > plan.mine.total(), "{plan:?}");
    assert_eq!((plan.files.as_slice(), plan.their_name.as_str()), (&["card/serra_angel.toml".to_string()][..], "Anna"));
    assert!(fredrik.read("card/serra_angel.toml").contains("first strike"));
    assert!(anna.read("card/serra_angel.toml").contains("first strike"));
    let log = log_of(&fredrik, "card/serra_angel.toml");
    assert!(log.contains("Fredrik Force sync: keep Anna's versions of 1 file"), "{log}");
    assert!(log.contains("+rules_text = \"Flying, lifelink\""), "the loser's version stays in the history: {log}");
}

#[test]
fn use_mine_overrides_the_suggestion() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = conflict(dir.path(), 2);
    let plan = force_and_converge(&fredrik, &anna, Side::Mine);
    assert_eq!(plan.suggested, Side::Theirs);
    assert!(fredrik.read("card/serra_angel.toml").contains("lifelink"));
    assert!(anna.read("card/serra_angel.toml").contains("lifelink"));
    let log = log_of(&anna, "card/serra_angel.toml");
    assert!(log.contains("Force sync: keep Fredrik's versions of 1 file"), "{log}");
    assert!(log.contains("+rules_text = \"Flying, first strike\""), "{log}");
}

#[test]
fn a_tie_goes_to_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = conflict(dir.path(), 0);
    let plan = force::plan(&fredrik.repo, &MergeState::load(&fredrik.root).unwrap()).unwrap();
    assert_eq!(plan.mine, plan.theirs, "{plan:?}");
    assert_eq!(plan.suggested, Side::Theirs);
}

#[test]
fn changes_that_did_not_conflict_survive_on_both_sides() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike"));
    anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    fredrik.write("card/llanowar_elves.toml", "name = \"Llanowar Elves\"\n");
    fredrik.write("lore/world.md", "# World\n");
    assert!(matches!(fredrik.sync(), Outcome::Conflicts { count: 1, .. }));
    let plan = force_and_converge(&fredrik, &anna, Side::Theirs);
    assert_eq!(plan.suggested, Side::Mine, "{plan:?}");
    for person in [&fredrik, &anna] {
        assert!(person.read("card/shivan_dragon.toml").contains("Shivan"));
        assert!(person.read("card/llanowar_elves.toml").contains("Llanowar"));
        assert_eq!(person.read("lore/world.md"), "# World\n");
        assert!(person.read("card/serra_angel.toml").contains("first strike"));
    }
}

#[test]
fn a_deletion_against_an_edit_follows_the_winner() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    std::fs::remove_file(anna.root.join("card/serra_angel.toml")).unwrap();
    anna.write("card/a.toml", "name = \"A\"\n");
    anna.write("card/b.toml", "name = \"B\"\n");
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert!(matches!(fredrik.sync(), Outcome::Conflicts { count: 1, .. }));
    let state = MergeState::load(&fredrik.root).unwrap();
    assert_eq!(state.files[0].kind, Kind::DeletedByThem);
    let plan = force_and_converge(&fredrik, &anna, Side::Theirs);
    assert_eq!(plan.suggested, Side::Theirs, "{plan:?}");
    assert!(!fredrik.root.join("card/serra_angel.toml").exists());
    assert!(!anna.root.join("card/serra_angel.toml").exists());
    assert!(log_of(&anna, "card/serra_angel.toml").contains("Light."), "the edit stays in the history");
}

#[test]
fn a_kept_deletion_restores_with_use_mine_the_other_way() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    std::fs::remove_file(anna.root.join("card/serra_angel.toml")).unwrap();
    anna.sync();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    fredrik.sync();
    force_and_converge(&fredrik, &anna, Side::Mine);
    assert!(anna.read("card/serra_angel.toml").contains("Light."), "the edit wins back the file");
}

#[test]
fn counts_files_and_edits_with_images_added_and_deleted_files() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let png = |n: u8| [0x89, b'P', b'N', b'G', 0, n];
    fredrik.write("art/x.png", png(1));
    fredrik.write("lore/old.md", "gone\n");
    fredrik.sync();
    anna.sync();
    anna.write("card/serra_angel.toml", ANGEL.replace("vigilance", "first strike").replace("4\"\n", "5\"\n"));
    anna.write("art/x.png", png(2));
    anna.write("lore/new.md", "one\ntwo\n");
    std::fs::remove_file(anna.root.join("lore/old.md")).unwrap();
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("vigilance", "lifelink"));
    fredrik.write("lore/old.md", "gone\nstill here\nand more\n");
    assert!(matches!(fredrik.sync(), Outcome::Conflicts { .. }));
    let plan = force::plan(&fredrik.repo, &MergeState::load(&fredrik.root).unwrap()).unwrap();
    // Theirs: the card (rules, power, toughness), the image (a file, no
    // edits), a new and a deleted page (files only).
    assert_eq!(plan.theirs, force::Changes { files: 4, edits: 3 }, "{plan:?}");
    // Mine: the card's rules, and two lines added to the page.
    assert_eq!(plan.mine, force::Changes { files: 2, edits: 3 }, "{plan:?}");
}
