//! Two people's apps moving the same flag note into the review thread
//! at once (`card::flag_notes`): both write the same comment file, so the
//! sync merges the two migrations without a conflict.

use super::*;
use card::flag_notes;

#[test]
fn two_clones_moving_the_same_flag_note_end_up_identical() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    // An older app of Fredrik's flags the card with a note; Anna gets it.
    fredrik.write("card/serra_angel.toml", format!("{ANGEL}flag = \"Too strong at 5 mana?\"\n"));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: false, .. }));

    // Both open the set in a newer app before either syncs again.
    let moved = flag_notes::migrate(&fredrik.root).unwrap();
    assert_eq!(flag_notes::migrate(&anna.root).unwrap(), moved);
    let comment = moved[0].clone();
    assert!(comment.starts_with("reviews/serra_angel/") && comment.contains("-flag-"), "{comment}");
    assert_eq!(fredrik.read(&comment), anna.read(&comment), "the same file on both sides");

    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let Outcome::Synced { pushed, .. } = anna.sync() else { panic!("should merge without a conflict") };
    assert!(pushed, "her merge commit goes up");
    assert!(matches!(fredrik.sync(), Outcome::Synced { .. }));
    for file in ["card/serra_angel.toml", comment.as_str()] {
        assert_eq!(fredrik.read(file), anna.read(file), "{file}");
        assert_eq!(on_remote(&fredrik, file), fredrik.read(file), "{file}");
    }
    assert!(fredrik.read("card/serra_angel.toml").ends_with("flag = true\n"));
    for person in [&fredrik, &anna] {
        let thread = card::reviews::thread_of(&person.root, &person.root.join("card/serra_angel.toml"));
        let texts: Vec<(String, &str)> = thread.iter().map(|c| (c.author(), c.text.as_str())).collect();
        assert_eq!(texts, [("Fredrik".to_string(), "Too strong at 5 mana?")]);
        assert!(person.repo.git(&["status", "--porcelain"]).unwrap().trim().is_empty());
        assert!(flag_notes::migrate(&person.root).unwrap().is_empty());
    }
    let log = anna.repo.git(&["log", "--format=%s"]).unwrap();
    assert_eq!(log.matches(flag_notes::MESSAGE).count(), 2, "{log}");
}
