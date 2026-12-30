use super::rules::{Receipt, Stamp};
use super::*;
use crate::{Card, duplicate, links, magic_set, play::Library};
fn install(dir: &Path) -> PathBuf {
    let path = dir.join("Original");
    std::fs::create_dir_all(path.join("card")).unwrap();
    std::fs::write(path.join("set.toml"), "name='Alpha'\ncode='AX'\n[scryfall]\nset='ax'\n").unwrap();
    let mut list = Vec::new();
    for name in ["Bolt", "Bird", "Drake"] {
        let mut card = Card::named(name);
        card.mana_cost = Some("{R}".into());
        card.type_line = Some("Instant".into());
        card.scryfall_id = Some(format!("00000000-0000-0000-0000-00000000000{}", list.len()));
        let file = crate::project::slug(name);
        std::fs::write(path.join(format!("card/{file}.toml")), card.to_toml()).unwrap();
        list.push(magic_set::Mapped { file, card, art: vec![], note: None });
    }
    Receipt::downloaded("ax", &list).save(&path).unwrap();
    links::opened(&path);
    path
}
#[test]
fn an_open_original_stays_protected_under_another_spelling() {
    let tmp = tempfile::tempdir().unwrap();
    let root = install(tmp.path());
    let alias = root.join("card").join("..");
    std::fs::write(root.join("set.toml"), "name='Renamed'").unwrap();
    assert!(registered(&alias));
    assert!(is_original(&alias));
    assert!(magic_set::check_shareable(&alias).is_err());
    assert!(project::atomic_write(&alias.join("card/bolt.toml"), "changed").is_err());
}

#[test]
fn protects_sources_and_duplicates_are_independent() {
    let tmp = tempfile::tempdir().unwrap();
    let root = install(tmp.path());
    let file = root.join("card/bolt.toml");
    let before = std::fs::read(&file).unwrap();
    assert!(project::atomic_write(&file, "changed").is_err());
    assert!(project::atomic_write(&root.join("set.toml"), "").is_err());
    assert!(links::remove_file(&file).is_err());
    assert!(links::rename(&file, &root.join("card/xx.toml")).is_err());
    assert!(project::atomic_write(&root.join("card/new.toml"), "").is_err());
    assert!(project::atomic_write(&root.join(".mtg/session.toml"), "").is_ok());
    assert!(project::atomic_write(&root.join("export/images/export.png"), "").is_ok());
    let copy = tmp.path().join("Custom");
    duplicate::copy_content(&root, &copy).unwrap();
    duplicate::rename(&copy, "Mine", Some("AX2")).unwrap();
    let set = project::load_set(&copy).unwrap();
    assert!(copy_id(&set).is_some());
    assert!(magic_set::scryfall_code(&set).is_none());
    assert!(magic_set::check_shareable(&copy).is_err());
    assert!(!is_original(&copy));
    assert!(!std::fs::read_to_string(copy.join("card/bolt.toml")).unwrap().contains("scryfall_id"));
    project::atomic_write(&copy.join("card/bolt.toml"), "name='Mine'").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), before);
    std::fs::write(root.join("set.toml"), "name='Renamed'").unwrap();
    assert!(is_original(&root));
    assert!(project::atomic_write(&file, "changed").is_err());
}
#[test]
#[cfg(unix)]
fn aliases_cannot_write_into_originals() {
    let tmp = tempfile::tempdir().unwrap();
    let root = install(tmp.path());
    let alias = tmp.path().join("shortcut");
    std::os::unix::fs::symlink(root.join("card"), &alias).unwrap();
    assert!(project::atomic_write(&alias.join("new.toml"), "").is_err());
    assert!(links::remove_file(&alias.join("bolt.toml")).is_err());
}
#[test]
fn identity_covers_all_faces_but_not_illustrations() {
    let mut card = Card::named("Face");
    card.faces.push(crate::faces::Face { name: "Back".into(), ..Default::default() });
    let original = Stamp::of(&card);
    card.art = Some("card art/face.jpg".into());
    card.faces[0].artist = Some("Artist".into());
    assert_eq!(original, Stamp::of(&card));
    card.faces[0].rules_text = Some("Flying".into());
    assert_ne!(original, Stamp::of(&card));
}

#[test]
fn two_libraries_resolve_a_shared_source_without_rebinding_the_local_alias() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let first = install(a.path());
    let second = install(b.path());
    let left = Library::open(&a.path().join("play")).unwrap();
    let right = Library::open(&b.path().join("play")).unwrap();
    left.know_set(&first, "Alpha", "AX").unwrap();
    right.know_set(&second, "Alpha", "AX2").unwrap();
    let mut format = crate::play::Format::of(&["AX".into()]);
    format.expect_magic_set("AX", "ax", "Alpha");
    for lib in [&left, &right] {
        lib.new_collection_with_format(format.clone(), Some("Test")).unwrap();
    }
    let mut deck = crate::decks::DeckFile::named("Shared");
    deck.main = vec!["1 AX:bolt".into()];
    let (_, deck) = left.new_deck_from("Test", "Shared", &deck).unwrap();
    let mut legacy = deck.clone();
    legacy.extra.remove("card_sources");
    let installed = crate::play::Pool::load_unstamped(&left.sets().0, &format.sets);
    assert!(installed.source_problems(&legacy, Some(&format))[0].contains("unverified"));
    let (_, confirmed) = installed.source_update(&legacy, Some(&format)).unwrap();
    assert!(installed.source_problems(&confirmed, Some(&format)).is_empty());
    let (key, _) = right.new_deck_from("Test", "Shared", &deck).unwrap();
    assert_eq!(right.why_unplayable(&key), None);
    assert!(right.sets().0.get("AX").is_none());
    let file = second.join("card/bolt.toml");
    let mut changed = Card::from_toml(&platform::read_text(&file).unwrap()).unwrap();
    changed.power = Some("10".into());
    std::fs::write(&file, changed.to_toml()).unwrap();
    let pool = || crate::play::Pool::load_unstamped(&right.sets().0.for_format(Some(&format)), &format.sets);
    assert!(pool().source_update(&deck, Some(&format)).is_none());
    let mut next = Receipt::load(&second).unwrap();
    next.cards.insert("bolt".into(), Stamp::of(&changed));
    next.save(&second).unwrap();
    assert!(right.why_unplayable(&key).unwrap().contains("revision"));
    let (names, approved) = pool().source_update(&deck, Some(&format)).unwrap();
    assert_eq!(names, ["Bolt (AX:bolt)"]);
    right.save_deck(&key, &approved).unwrap();
    assert_eq!(right.why_unplayable(&key), None);
    assert_eq!(left.deck("Test/Shared").unwrap(), deck);
}
#[test]
fn custom_collection_preview_remaps_only_the_deck_copies() {
    let dir = tempfile::tempdir().unwrap();
    let original = install(dir.path());
    let fork = dir.path().join("Editable");
    duplicate::copy_content(&original, &fork).unwrap();
    duplicate::rename(&fork, "Edited", "AX2".into()).unwrap();
    std::fs::write(fork.join("card/bolt.toml"), "name='Bolt'\nmana_cost='{2}{R}'\ntype_line='Instant'").unwrap();
    std::fs::remove_file(fork.join("card/drake.toml")).unwrap();
    let lib = Library::open(&dir.path().join("Play")).unwrap();
    lib.know_set(&original, "Alpha", "AX").unwrap();
    lib.new_collection(&["AX".into()], Some("Stock")).unwrap();
    let mut deck = crate::decks::DeckFile::named("Stock deck");
    deck.main = vec!["4 AX:bolt".into()];
    deck.sideboard = vec!["1 AX:bird".into()];
    let (key, old) = lib.new_deck_from("Stock", "Red", &deck).unwrap();
    deck.main.push("1 AX:drake".into());
    lib.new_deck_from("Stock", "Blue", &deck).unwrap();
    let plan = crate::play::custom::Plan::read(&lib, &fork).unwrap();
    let summary = plan.summary();
    assert!(
        summary.contains("Bolt") && summary.contains("AX:drake") && summary.contains("Decks skipped: 1"),
        "{summary}"
    );
    assert_eq!(lib.collections().0.list.len(), 1);
    let custom = plan.create(&lib, true).unwrap();
    assert_eq!(lib.deck(&key).unwrap(), old);
    let keys =
        lib.all_deck_keys().into_iter().filter(|(c, _)| c.name == custom).map(|(_, key)| key).collect::<Vec<_>>();
    assert_eq!(keys.len(), 1);
    let copied = lib.deck(&keys[0]).unwrap();
    assert_eq!(copied.main, ["4 AX2:bolt"]);
    assert_eq!(copied.sideboard, ["1 AX2:bird"]);
    assert!(copied.to_toml().contains("copy:"));
    assert_eq!(lib.why_unplayable(&keys[0]), None);
}

#[test]
fn shared_decks_never_adopt_different_rules_on_save_or_play() {
    use crate::{decks::DeckFile, game::Control, play::ConstructedSeat};
    let tmp = tempfile::tempdir().unwrap();
    let root = install(tmp.path());
    let library = Library::open(&tmp.path().join("Play")).unwrap();
    library.know_set(&root, "Alpha", "AX").unwrap();
    library.new_collection(&["AX".into()], Some("Originals")).unwrap();
    let deck = DeckFile {
        main: vec!["4 AX:bolt".into()],
        sideboard: vec!["1 AX:bird".into()],
        interest: vec!["1 AX:drake".into()],
        ..Default::default()
    };
    let (key, saved) = library.new_deck_from("Originals", "Deck", &deck).unwrap();
    assert!(saved.extra.contains_key("card_sources"));
    assert!(!saved.to_toml().contains("mana_cost"));
    let loaded = library.deck(&key).unwrap();
    assert_eq!(loaded, saved);
    assert_eq!(library.why_unplayable(&key), None);
    let change = |id: &str, field: &str, value: &str| {
        let file = root.join(format!("card/{id}.toml"));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, project::set_string_field(&text, field, value)).unwrap();
    };
    change("bolt", "art", "replacement.jpg");
    change("drake", "mana_cost", "{5}");
    assert_eq!(library.why_unplayable(&key), None);
    change("bird", "mana_cost", "{3}");
    assert!(library.why_unplayable(&key).unwrap().contains("AX:bird"));
    change("bird", "mana_cost", "{R}");
    change("bolt", "mana_cost", "{1}");
    library.save_deck(&key, &loaded).unwrap();
    let seat = || ConstructedSeat { deck: key.clone(), name: "A".into(), control: Control::Human };
    assert!(library.new_constructed_game([seat(), seat()], 0, 12, 123).unwrap_err().to_string().contains("AX:bolt"));
    std::fs::remove_file(root.join("card/bolt.toml")).unwrap();
    assert!(library.why_unplayable(&key).unwrap().contains("missing"));
}
