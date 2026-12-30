use super::super::{managed::rules::Stamp, mapped};
use super::*;
use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use std::cell::RefCell;
use std::io::Write;

const ORACLE: &str = "aaa00000-0000-0000-0000-000000000000";
const ART: &str = "bbb00000-0000-0000-0000-000000000000";
const PRINT: &str = "ccc00000-0000-0000-0000-000000000000";

fn gzip(text: &str) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(text.as_bytes()).unwrap();
    gz.finish().unwrap()
}

fn fixture() -> (Manifest, Vec<Vec<u8>>) {
    let en = json!({"object":"card","set":"abc","id":PRINT,"oracle_id":ORACLE,"lang":"en","name":"First // Last",
        "games":["paper"],"layout":"transform","collector_number":"3","card_faces":[
            {"name":"First","type_line":"Creature","oracle_text":"Draw a card.","illustration_id":ART},
            {"name":"Last","type_line":"Land","oracle_text":"Flying"}]});
    let mut fr = en.clone();
    fr["lang"] = json!("fr");
    fr["id"] = json!("eee00000-0000-0000-0000-000000000000");
    fr["card_faces"][0]["printed_name"] = json!("Premier");
    fr["card_faces"][0]["printed_text"] = json!("Piochez une carte.");
    fr["card_faces"][1]["printed_name"] = json!("Dernier");
    fr["card_faces"][1]["printed_type_line"] = json!("Terrain");
    let ruling = json!({"oracle_id":ORACLE,"published_at":"2020-01-01","comment":"A ruling."});
    let art = json!({"label":"a castle","taggings":[{"illustration_id":ART}]});
    let oracle = json!({"label":"draw","taggings":[{"oracle_id":ORACLE}]});
    let files = vec![
        gzip(&format!("{fr}\n{en}\n")),
        gzip(&ruling.to_string()),
        gzip(&art.to_string()),
        gzip(&oracle.to_string()),
    ];
    let entries: Vec<_> = KINDS
        .iter()
        .zip(&files)
        .map(|(kind, file)| {
            let slug = kind.replace('_', "-");
            json!({"type":kind,"updated_at":"2026-12-01T12:00:00Z","compressed_size":file.len(),
            "jsonl_download_uri":format!("https://data.scryfall.io/{slug}/{slug}-20261201120000.jsonl.gz")})
        })
        .collect();
    (Manifest::parse(&json!({"object":"list","data":entries}).to_string()).unwrap(), files)
}

fn sets() -> Vec<SetInfo> {
    vec![SetInfo { code: "abc".into(), name: "Example".into(), card_count: 1, ..Default::default() }]
}

fn write(dir: &Path, files: &[Vec<u8>], m: &Manifest) -> Result<Vec<String>> {
    let calls = RefCell::new(Vec::new());
    install(
        dir,
        m,
        &sets(),
        "2026-12-01",
        |f, path| {
            calls.borrow_mut().push(f.kind.clone());
            fs::write(path, &files[KINDS.iter().position(|k| *k == f.kind).unwrap()])?;
            Ok(())
        },
        |_, _| Ok(()),
    )?;
    Ok(calls.into_inner())
}

#[test]
fn translations_and_reference_data_do_not_change_deck_identity() {
    let dir = tempfile::tempdir().unwrap();
    let (m, files) = fixture();
    assert_eq!(write(dir.path(), &files, &m).unwrap(), KINDS);
    let db = Catalog::open(dir.path()).unwrap().unwrap();
    let info = db.details().unwrap();
    assert_eq!(info.printings, 2);
    assert_eq!(info.languages, ["fr"]);
    assert_eq!(db.sets().unwrap(), sets());
    let objects = db.cards("ABC").unwrap();
    assert_eq!(objects.len(), 1);
    let card = mapped(&objects).pop().unwrap().card;
    assert_eq!(card.name, "First");
    assert_eq!(card.scryfall_id.as_deref(), Some(PRINT));
    assert_eq!(card.rules_text.as_deref(), Some("Draw a card."));
    assert_eq!(card.lang["fr"].name.as_deref(), Some("Premier"));
    assert_eq!(card.faces[0].lang["fr"].type_line.as_deref(), Some("Terrain"));
    assert_eq!(card.faces[0].lang["fr"].rules_text, None);
    assert_eq!(card.extra["scryfall_art_tags"][0].as_str(), Some("a castle"));
    assert_eq!(card.extra["scryfall_oracle_tags"][0].as_str(), Some("draw"));
    assert_eq!(card.extra["scryfall_rulings"][0].as_str(), Some("2020-01-01: A ruling."));
    let stamp = Stamp::of(&card);
    let mut english = crate::Card::from_toml(&card.to_toml()).unwrap();
    english.lang.clear();
    english.faces[0].lang.clear();
    english.extra.clear();
    assert!(stamp.agrees(&english));
    for name in ["First", "Premier", "Dernier", "Last"] {
        assert_eq!(db.printings(&[name.into()]).unwrap()[0].set, "abc");
    }
    assert!(db.cards("def").is_err());
}

#[test]
fn only_changed_files_download_and_tags_are_optional() {
    let dir = tempfile::tempdir().unwrap();
    let (mut m, files) = fixture();
    let basic = m.with_tags(false);
    assert_eq!(write(dir.path(), &files, &basic).unwrap(), ["all_cards", "rulings"]);
    assert_eq!(m.bytes_needed(Some(&basic)), (files[2].len() + files[3].len()) as u64);
    assert_eq!(write(dir.path(), &files, &m).unwrap(), ["art_tags", "oracle_tags"]);
    assert!(write(dir.path(), &files, &m).unwrap().is_empty());
    assert!(write(dir.path(), &files, &basic).unwrap().is_empty());
    let cards = Catalog::open(dir.path()).unwrap().unwrap().cards("abc").unwrap();
    assert!(!cards[0].references.contains_key("scryfall_art_tags"));
    m.0[1].updated_at = "2026-12-02T00:00:00Z".into();
    assert_eq!(write(dir.path(), &files, &m.with_tags(false)).unwrap(), ["rulings"]);
    assert!(write(dir.path(), &files, &basic).is_err());
}

#[test]
fn interrupted_corrupt_and_wrong_host_refreshes_never_replace_a_working_index() {
    let dir = tempfile::tempdir().unwrap();
    let (mut m, mut files) = fixture();
    write(dir.path(), &files, &m).unwrap();
    let old = fs::read(dir.path().join(DB)).unwrap();
    m.0[0].updated_at = "2026-12-02T00:00:00Z".into();
    let failed = install(
        dir.path(),
        &m,
        &sets(),
        "today",
        |_, path| Ok(fs::write(path, &files[0])?),
        |phase, _| {
            ensure!(phase != "Finishing catalog", "cancel");
            Ok(())
        },
    );
    assert!(failed.unwrap_err().to_string().contains("cancel"));
    files[0][0] = 0;
    assert!(write(dir.path(), &files, &m).is_err());
    files[0].pop();
    assert!(write(dir.path(), &files, &m).is_err());
    m.0[0].jsonl_download_uri = "https://data.scryfall.io.invalid/all-cards/all-cards-20261201120000.jsonl.gz".into();
    assert!(install(dir.path(), &m, &sets(), "today", |_, _| panic!("untrusted download"), |_, _| Ok(())).is_err());
    assert_eq!(old, fs::read(dir.path().join(DB)).unwrap());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}
