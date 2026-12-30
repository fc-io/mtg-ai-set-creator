use super::*;
use crate::play::{Collection, legality};

#[test]
fn the_catalog_covers_its_sets_and_rules() {
    let data = catalog();
    assert!(data.formats.len() <= u32::BITS as usize);
    assert!(data.sets.len() <= crate::play::sets::MAX_SETS);
    for f in &data.formats {
        assert!(!f.sets.is_empty());
        assert_eq!(f.sets.len(), f.sets.iter().collect::<std::collections::BTreeSet<_>>().len());
        assert!(f.sets.iter().all(|code| data.sets[code].code == *code));
        for name in f.banned.iter().chain(&f.restricted).chain(&f.commander_only) {
            assert_ne!(MEMBERSHIP[name.as_str()] & f.bit, 0, "{}: {name}", f.name);
        }
        assert!(f.wizards.is_some() || matches!(f.id.as_str(), "standardbrawl" | "extended"));
        let codes: Vec<_> = f.sets.iter().map(|code| code.to_uppercase()).collect();
        let mut format = Format::of(&codes);
        format.official = Some(f.applied(codes.clone()));
        assert_eq!(Format::parse(&format.to_toml()), format);
    }
    let old = catalog().get("extended").unwrap();
    assert!(old.sets.iter().all(|c| data.sets[c].released_at.as_str() <= "2013-07-22"));
    assert_eq!(old.status("Ponder"), Some(Status::Banned));
    assert!(data.get("standard").unwrap().sets.iter().all(|code| !data.sets[code].digital));
    assert_eq!(
        data.get("competitivebrawl").unwrap().status("Minsc & Boo, Timeless Heroes"),
        Some(Status::CommanderOnly)
    );
}

#[test]
fn restricted_across_printings_and_zones_and_banned_by_name() {
    let mut collection = Collection { format: Format::of(&["LEA".into(), "LEB".into()]), ..Default::default() };
    let mut deck = DeckFile::named("Test");
    deck.main = vec!["1 LEA:lotus".into()];
    deck.interest = vec!["4 LEB:lotus".into(), "1 \"Chaos Orb\"".into()];
    let names = |_: &str| Some("Black Lotus".to_owned());
    collection.format.official = Some(catalog().get("vintage").unwrap().applied(vec![]));
    assert!(legality(&deck, &collection, names).is_empty());
    deck.sideboard = vec!["1 LEB:lotus".into(), "1 \"black lotus\"".into(), "1 \"Chaos Orb\"".into()];
    let issues = legality(&deck, &collection, names);
    assert_eq!(issues.len(), 2);
    assert!(issues[0].message.contains("restricted in Vintage: 3 copies"));
    assert!(issues[1].message.contains("Chaos Orb is banned in Vintage"));
    collection.format.official = None;
    assert!(legality(&deck, &collection, names).is_empty());
    collection.format.official = Some(catalog().get("legacy").unwrap().applied(vec![]));
    assert!(legality(&deck, &collection, names)[0].message.contains("Black Lotus is banned in Legacy"));
}

#[test]
fn updates_compare_offline_versions_and_keep_unknown_fields() {
    let format = Format::parse(
        "sets = ['ELD']\ncustom = 42\n[official]\nid = 'standard'\nupdated = '2020-01-01'\nmanaged = ['ELD']\n",
    );
    assert!(format.official.as_ref().unwrap().update_available());
    assert_eq!(format, Format::parse(&format.to_toml()));
    let mut applied = catalog().get("standard").unwrap().applied(Vec::new());
    assert!(!applied.update_available());
    applied.updated = "9999-12-31".into();
    assert!(!applied.update_available());
}
