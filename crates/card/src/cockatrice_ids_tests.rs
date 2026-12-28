//! That a card's ID stays, and is no other card's.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::{cockatrice, project};

/// A set in a folder of its own, its history begun.
fn new_set(dir: &Path, name: &str) -> PathBuf {
    let root = dir.join(name);
    fs::create_dir_all(root.join("card/red")).unwrap();
    fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = 'TST'\n")).unwrap();
    card(&root, "bolt", "name = 'Bolt'\ncollector_number = '1'");
    let smith = "name = 'Smith'\nlayout = 'transform'\ncollector_number = '2'\n[[faces]]\nname = 'Howler'";
    card(&root, "smith", smith);
    begin(&root);
    root
}

fn card(root: &Path, file: &str, text: &str) {
    fs::write(root.join(format!("card/{file}.toml")), text).unwrap();
}

fn begin(root: &Path) {
    History::open(root).unwrap().commit("Begin").unwrap();
}

fn xml(root: &Path) -> String {
    fs::read_to_string(cockatrice::export(root, None).unwrap().0).unwrap()
}

/// The IDs of the set's export, by the names they are given to.
fn uuids(root: &Path) -> Vec<(String, String)> {
    let xml = xml(root);
    let between = |text: &str, from: &str, to: &str| {
        text.split_once(from).and_then(|(_, rest)| rest.split_once(to)).map(|(value, _)| value.to_owned())
    };
    let cards = xml.split("<card>").skip(1);
    cards.map(|c| (between(c, "<name>", "<").unwrap(), between(c, " uuid=\"", "\"").unwrap())).collect()
}

fn ids_only(root: &Path) -> Vec<String> {
    uuids(root).into_iter().map(|(_, id)| id).collect()
}

#[test]
fn an_id_is_a_uuid_that_never_changes() {
    let ids = SetIds::from_first_commit("0123456789abcdef0123456789abcdef01234567");
    // Written down: a change of how it is made changes every card's.
    assert_eq!([ids.card("bolt", 0), ids.card("bolt", 1), ids.card("red/bolt", 0)], PINNED);
    for id in PINNED {
        assert_eq!((id.len(), &id[14..15]), (36, "8"));
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
    }
}

const PINNED: [&str; 3] = [
    "193c5362-4020-8b58-85ef-35b718bb2c52",
    "0e9a99f6-03a4-88cd-b70b-47e10f5eb9e4",
    "44cb5c03-6820-8299-bf0b-f02f1e2c242e",
];

#[test]
fn a_cards_id_stays_when_the_card_and_the_set_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    let before = uuids(&root);
    assert_eq!(before.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Bolt", "Smith", "Howler"]);
    assert_eq!(uuids(&root), before, "exported again");
    // Another name, number, text and art; the set another name, code and
    // language; more history.
    card(&root, "bolt", "name = 'Zap'\ncollector_number = '9'\nart = 'x.png'\n[lang.sv]\nname = 'Blixt'");
    fs::write(root.join("set.toml"), "name = 'Other'\ncode = 'OTH'\nlanguage = 'sv'\n").unwrap();
    begin(&root);
    let after = uuids(&root);
    assert_eq!(after[0], ("Blixt".into(), before[0].1.clone()));
    assert_eq!(after[1..], before[1..]);
    // Moved to another folder, and other cards before it.
    fs::rename(root.join("card/bolt.toml"), root.join("card/red/bolt.toml")).unwrap();
    card(&root, "aaa", "name = 'Aaa'");
    let moved: BTreeSet<String> = ids_only(&root).into_iter().collect();
    assert!(moved.len() == 4 && before.iter().all(|(_, id)| moved.contains(id)));
}

#[test]
fn a_copied_card_and_a_duplicated_set_have_ids_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    fs::copy(root.join("card/bolt.toml"), root.join("card/bolt_copy.toml")).unwrap();
    let ids: BTreeSet<String> = ids_only(&root).into_iter().collect();
    assert_eq!(ids.len(), 4);
    let copy = dir.path().join("Copy");
    crate::duplicate::copy_content(&root, &copy).unwrap();
    crate::duplicate::rename(&copy, "Copy", None).unwrap();
    begin(&copy);
    let copied: BTreeSet<String> = ids_only(&copy).into_iter().collect();
    assert!(copied.len() == 4 && copied.is_disjoint(&ids));
}

#[test]
fn everyone_who_has_a_shared_set_has_its_ids() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    let before = uuids(&root);
    // As sharing does: the history moved into `.git`, marked; then cloned.
    let other = dir.path().join("Anna");
    let git = |args: &[&str], at: &Path| {
        let mut command = crate::git::command();
        assert!(command.args(args).current_dir(at).output().unwrap().status.success(), "{args:?}");
    };
    let from = root.join(".mtg/history.git");
    git(&["clone", "-q", from.to_str().unwrap(), other.to_str().unwrap()], dir.path());
    git(&["config", "mtg.sync", "true"], &other);
    assert!(crate::history::is_shared(&other));
    assert_eq!(uuids(&other), before);
}

#[test]
fn the_ids_are_all_that_the_export_gained() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    let with = xml(&root);
    fs::remove_dir_all(root.join(".mtg")).unwrap();
    let without = xml(&root);
    assert!(!without.contains("uuid"), "no history, no IDs");
    let ids = regex::Regex::new(r#" uuid="[0-9a-f-]{36}""#).unwrap();
    assert_eq!(ids.find_iter(&with).count(), 3);
    assert_eq!(ids.replace_all(&with, ""), without);
    let set = project::load_set(&root).unwrap();
    assert_eq!(without, cockatrice::to_xml(&set, &cockatrice::load_cards(&root).0, |_, _| None));
}

#[test]
fn every_card_and_side_of_the_sample_set_has_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let root = dir.path().join("Sample");
    fs::create_dir_all(&root).unwrap();
    crate::duplicate::copy_content(&sample, &root).unwrap();
    begin(&root);
    let ids = ids_only(&root);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
    let cards = cockatrice::load_cards(&root).0.len();
    assert!(cards > 30 && ids.len() > cards, "{} IDs of {cards} cards, some with a back", ids.len());
}

#[test]
fn an_export_is_known_to_have_a_decks_cards() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    let set = project::load_set(&root).unwrap();
    let ids = SetIds::of(&root).unwrap();
    let deck = [ids.card("bolt", 0), ids.card("smith", 0)];
    assert!(!exported(&root, &set, deck.iter()), "never exported");
    cockatrice::export(&root, None).unwrap();
    assert!(exported(&root, &set, deck.iter()));
    let newer = [ids.card("bolt", 0), ids.card("newer", 0)];
    assert!(!exported(&root, &set, newer.iter()), "a card made since");
}

#[test]
fn a_magic_sets_export_has_scryfalls_ids() {
    let dir = tempfile::tempdir().unwrap();
    let root = new_set(dir.path(), "Test");
    let own = uuids(&root);
    let id = "6904ea20-e504-47da-95a0-08739fdde260";
    let smith = fs::read_to_string(root.join("card/smith.toml")).unwrap();
    card(&root, "smith", &format!("scryfall_id = '{id}'\n{smith}"));
    assert_eq!(uuids(&root), own, "a card copied to one's own set");
    let set = fs::read_to_string(root.join("set.toml")).unwrap();
    fs::write(root.join("set.toml"), format!("{set}[scryfall]\nset = 'tst'\n")).unwrap();
    // Both sides the card's, as in Cockatrice's database; the other as ever.
    assert_eq!(ids_only(&root), [own[0].1.as_str(), id, id]);
}
