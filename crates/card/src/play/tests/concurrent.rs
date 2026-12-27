//! Two apps on one library: two `Library` handles on the same folder,
//! each with its own `Sets` read at its own time.
use super::*;

/// The library, a second handle on it (the other app), and three sets.
fn two_apps() -> (tempfile::TempDir, Library, Library, [PathBuf; 3]) {
    let (dir, a) = library();
    let b = Library::open(a.root()).unwrap();
    let sets = ["x", "y", "z"].map(|name| make_set(&dir.path().join(name), &name.to_uppercase(), name, "", &[]));
    (dir, a, b, sets)
}

fn codes(sets: &Sets) -> Vec<&str> {
    sets.list().iter().map(|set| set.code.as_str()).collect()
}

/// A choice of one set's: a field of a newer version (`starred`), which
/// two apps merge as any other.
fn on(sets: &Sets, code: &str) -> bool {
    sets.get(code).unwrap().extra.get("starred").and_then(toml::Value::as_bool) == Some(true)
}

/// Sets that choice; whether it changed.
fn star(sets: &mut Sets, code: &str, value: bool) -> bool {
    let set = sets.list_mut().iter_mut().find(|set| set.code == code).unwrap();
    let was = set.extra.insert("starred".into(), toml::Value::Boolean(value));
    was != Some(toml::Value::Boolean(value))
}

#[test]
fn saving_sets_in_one_app_keeps_what_the_other_registered_and_chose() {
    let (_dir, a, b, [x, y, z]) = two_apps();
    a.register(&[candidate(&x, "X", "x"), candidate(&y, "Y", "y")]).unwrap();
    let mut both = a.sets().0;
    star(&mut both, "x", true);
    star(&mut both, "y", true);
    a.save_sets(&both).unwrap();
    let mut mine = b.sets().0;
    // The other app registers Z and turns Y off.
    a.register(&[candidate(&z, "Z", "z")]).unwrap();
    let mut theirs = a.sets().0;
    star(&mut theirs, "z", true);
    star(&mut theirs, "y", false);
    a.save_sets(&theirs).unwrap();

    star(&mut mine, "x", false);
    mine.set_limited(Some("x"));
    b.save_sets(&mine).unwrap();
    let now = a.sets().0;
    assert_eq!(codes(&now), ["x", "y", "z"], "Z, registered by the other app, stays");
    assert!(!on(&now, "x") && !on(&now, "y") && on(&now, "z"), "{now:?}");
    assert_eq!(now.limited().unwrap().code, "x");

    // Saving the same value again carries only what changed since.
    let mut later = a.sets().0;
    star(&mut later, "x", true);
    a.save_sets(&later).unwrap();
    mine.set_limited(None);
    b.save_sets(&mine).unwrap();
    let now = b.sets().0;
    assert!(on(&now, "x"), "the earlier save's base moved on: X isn't turned off again");
    assert!(now.limited().is_none() && !on(&now, "y") && on(&now, "z"));

    // A field both changed: the last writer's value.
    let (mut first, mut second) = (a.sets().0, b.sets().0);
    first.set_limited(Some("y"));
    second.set_limited(Some("z"));
    a.save_sets(&first).unwrap();
    b.save_sets_and_commit(&second, "Change the sets").unwrap();
    assert_eq!(a.sets().0.limited().unwrap().code, "z");
    assert!(a.pending().unwrap().is_empty());
}

#[test]
fn only_a_deliberate_forget_removes_a_set() {
    let (_dir, a, b, [x, y, _]) = two_apps();
    a.register(&[candidate(&x, "X", "x"), candidate(&y, "Y", "y")]).unwrap();
    let mut mine = a.sets().0;
    let mut theirs = b.sets().0;
    theirs.set_limited(Some("x"));
    b.save_sets(&theirs).unwrap();

    assert!(mine.forget("x").is_some());
    a.save_sets(&mine).unwrap();
    assert_eq!(codes(&a.sets().0), ["y"]);
    assert!(a.sets().0.limited().is_none(), "the limited choice went with its set");

    // The other app's copy still has X: changing it doesn't bring it back.
    star(&mut theirs, "x", false);
    star(&mut theirs, "y", false);
    b.save_sets(&theirs).unwrap();
    let now = a.sets().0;
    assert_eq!(codes(&now), ["y"]);
    assert!(!on(&now, "y"));

    // A copy made in memory, with no base, removes nothing.
    let mut fresh = Sets::default();
    fresh.register(&[candidate(&x, "X", "x")]);
    a.save_sets(&fresh).unwrap();
    assert_eq!(codes(&a.sets().0), ["y", "x"]);
}

#[test]
fn a_new_set_never_takes_a_code_or_folder_the_other_app_gave_meanwhile() {
    let (_dir, a, b, [x, y, _]) = two_apps();
    let (mut mine, mut theirs) = (a.sets().0, b.sets().0);
    mine.register(&[candidate(&x, "X", "SWE")]);
    theirs.register(&[candidate(&y, "Y", "SWE"), candidate(&x, "X", "OTHER")]);
    a.save_sets(&mine).unwrap();
    b.save_sets(&theirs).unwrap();
    let now = a.sets().0;
    assert_eq!(codes(&now), ["SWE"], "SWE keeps naming X; X isn't registered twice");
    assert_eq!(now.get("SWE").unwrap().path, x);
    let (now, registered, _) = b.register(&[candidate(&y, "Y", "SWE")]).unwrap();
    assert_eq!((registered.added, codes(&now)), (vec!["SWE2".to_owned()], vec!["SWE", "SWE2"]));
}

#[test]
fn a_relink_folds_away_the_set_the_other_app_registered_at_the_new_folder() {
    let (dir, a, b, [x, ..]) = two_apps();
    a.register(&[candidate(&x, "X", "x")]).unwrap();
    let mut mine = a.sets().0;
    std::fs::rename(&x, dir.path().join("moved")).unwrap();
    let moved = canonical(&dir.path().join("moved"));
    b.register(&[candidate(&moved, "X", "x")]).unwrap();
    assert_eq!(codes(&b.sets().0), ["x", "x2"]);

    assert_eq!(mine.relink("x", &moved).unwrap(), None, "this copy doesn't know x2");
    a.save_sets(&mine).unwrap();
    let now = b.sets().0;
    assert_eq!(codes(&now), ["x"]);
    assert_eq!(now.get("x").unwrap().path, moved);
}

#[test]
fn a_save_reads_and_merges_again_when_the_file_changes_meanwhile() {
    let (_dir, a, b, [x, y, z]) = two_apps();
    a.register(&[candidate(&x, "X", "x")]).unwrap();
    let mut starred = a.sets().0;
    star(&mut starred, "x", true);
    a.save_sets(&starred).unwrap();
    let mut calls = 0;
    let (sets, _) = a
        .update_sets(|sets, _| {
            calls += 1;
            if calls == 1 {
                // Another app saves between this read and this write.
                b.register(&[candidate(&y, "Y", "y")]).unwrap();
            }
            star(sets, "x", false)
        })
        .unwrap();
    assert_eq!(calls, 2);
    assert_eq!((codes(&sets), on(&sets, "x")), (vec!["x", "y"], false));
    assert_eq!(a.sets().0, sets);

    // An app that never stops writing: a bounded number of tries.
    let mut n = 0;
    let err = a
        .update_sets(|sets, _| {
            n += 1;
            let mut other = b.sets().0;
            star(&mut other, "y", n % 2 == 0);
            b.save_sets(&other).unwrap();
            sets.register(&[candidate(&z, "Z", "z")]).changed()
        })
        .unwrap_err();
    assert!(format!("{err:#}").contains("kept changing"), "{err:#}");
    assert_eq!(n, 5);
    assert!(a.sets().0.get("z").is_none(), "nothing half written");
    let leftovers = std::fs::read_dir(a.root()).unwrap().filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        name.to_string_lossy().ends_with(".partial")
    });
    assert_eq!(leftovers.count(), 0);
}

#[test]
fn the_deck_builder_never_overwrites_a_deck_another_app_saved() {
    let (_dir, a, b, _) = two_apps();
    let burn = f("burn");
    a.save_deck(&burn, &deck("Burn", &["4 SWE:shock"])).unwrap();
    let loaded = a.deck(&burn).unwrap();
    let theirs = deck("Burn", &["4 SWE:shock", "2 SWE:bolt"]);
    b.save_deck(&burn, &theirs).unwrap();

    let mine = deck("Burn", &["3 SWE:shock"]);
    let outcome = a.save_deck_checked(&burn, &mine, Some(&loaded)).unwrap();
    assert_eq!(outcome, DeckSave::Changed(Box::new(theirs.clone())));
    assert_eq!(a.deck(&burn).unwrap(), theirs, "nothing was written");
    assert_eq!(a.save_deck_checked(&burn, &mine, Some(&theirs)).unwrap(), DeckSave::Saved);
    assert_eq!(b.deck(&burn).unwrap(), mine);

    std::fs::write(a.root().join(f_rel("burn")), "main = [").unwrap();
    assert!(matches!(a.save_deck_checked(&burn, &mine, Some(&mine)).unwrap(), DeckSave::Gone(_)));
    b.save_deck_and_commit(&burn, &mine).unwrap();
    b.delete_deck(&burn).unwrap();
    let gone = a.save_deck_checked(&burn, &mine, Some(&mine)).unwrap();
    assert_eq!(gone, DeckSave::Gone("The deck was deleted.".into()));
    assert!(!a.root().join(f_rel("burn")).exists());
    // Unchecked, as before: written whatever is there.
    assert_eq!(a.save_deck_checked(&burn, &mine, None).unwrap(), DeckSave::Saved);
    assert_eq!(a.deck(&burn).unwrap(), mine);
    assert!(a.save_deck_checked("F/../burn", &mine, Some(&mine)).is_err());
    let names: Vec<String> = std::fs::read_dir(a.root().join("collections/F/decks"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["burn.toml"], "no temporary files left");
}
