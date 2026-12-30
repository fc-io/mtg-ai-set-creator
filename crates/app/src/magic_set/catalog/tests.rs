use super::super::download::{self, Progress as SetProgress};
use super::*;
use card::magic_set::{bulk, managed::rules::Receipt, scryfall::SetInfo};
use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use std::io::Write;
use std::sync::atomic::AtomicUsize;
mod queue;

struct Offline {
    root: PathBuf,
    images: AtomicUsize,
}
impl Source for Offline {
    fn catalog_dir(&self) -> Option<PathBuf> {
        Some(self.root.clone())
    }
    fn text(&self, url: &str) -> Result<String> {
        panic!("unexpected online lookup for {url}")
    }
    fn image(&self, url: &str) -> Result<Vec<u8>> {
        assert_eq!(url, "https://cards.scryfall.io/art_crop/example.jpg");
        self.images.fetch_add(1, Ordering::SeqCst);
        Ok(vec![0xff, 0xd8, 0xff, 0xe0, 0x10])
    }
}
fn gzip(s: String) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(s.as_bytes()).unwrap();
    enc.finish().unwrap()
}

#[test]
fn offline_import_and_deck_lookup_use_the_catalog_and_art_waits_for_a_request() {
    let temp = tempfile::tempdir().unwrap();
    let source = Offline { root: temp.path().join("catalog"), images: AtomicUsize::new(0) };
    let oracle = "11111111-2222-3333-4444-555555555555";
    let en = json!({"id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","oracle_id":oracle,"lang":"en","games":["paper"],
        "set":"tst","name":"Rain","collector_number":"1","oracle_text":"Draw a card.","type_line":"Instant","layout":"normal",
        "image_uris":{"art_crop":"https://cards.scryfall.io/art_crop/example.jpg"}});
    let mut fr = en.clone();
    fr["id"] = json!("11111111-2222-3333-4444-666666666666");
    fr["lang"] = json!("fr");
    fr["printed_name"] = json!("Pluie");
    let cards = gzip(format!("{fr}\n{en}"));
    let rulings = gzip(json!({"oracle_id":oracle,"comment":"Example","published_at":"2020-06-02"}).to_string());
    let file = |kind: &str, size: usize| Feed {
        kind: kind.into(),
        compressed_size: size as u64,
        updated_at: "2026-12-01".into(),
        jsonl_download_uri: format!("https://data.scryfall.io/{0}/{0}-20261201000000.jsonl.gz", kind.replace('_', "-")),
    };
    let manifest = Manifest(vec![file("all_cards", cards.len()), file("rulings", rulings.len())]);
    let set = SetInfo { code: "tst".into(), name: "Test".into(), card_count: 1, ..Default::default() };
    assert!(Library::open(&source).needs_data("tst"));
    assert!(download::find_printings(&source, &vec!["Rain".into(); 13]).is_err());
    bulk::install(
        &source.root,
        &manifest,
        std::slice::from_ref(&set),
        "2026-12-01",
        |f, p| Ok(std::fs::write(p, if f.kind == "rulings" { &rulings } else { &cards })?),
        |_, _| Ok(()),
    )
    .unwrap();
    let mut lib = Library::open(&source);
    assert!(!lib.needs_data("tst"));
    lib.save(Preferences { language: "fr".into(), art: false });
    assert_eq!(download::list_sets(&source).unwrap(), std::slice::from_ref(&set));
    assert_eq!(download::find_printings(&source, &["Pluie".into()]).unwrap()[0].set, "tst");
    let progress = SetProgress::default();
    let added = download::add_text(&source, &set, "ALIAS", &temp.path().join("sets"), &progress).unwrap();
    let root = &added.root;
    assert!(!root.join("template/frames").exists());
    let meta = card::project::load_set(root).unwrap();
    let read = || std::fs::read_to_string(&card::project::card_files(root)[0]).unwrap();
    let before = read();
    let card = card::Card::from_toml(&before).unwrap();
    assert_eq!(meta.locale.name(&card), "Pluie");
    assert_eq!(card.name, "Rain");
    assert_eq!(card.rules_text.as_deref(), Some("Draw a card."));
    assert_eq!(download::left(root).len(), 1);
    assert!(!download::was_cut_short(root));
    assert_eq!(source.images.load(Ordering::SeqCst), 0);
    assert_eq!(download::fetch_art(&source, root, &progress).unwrap(), 0);
    assert_eq!(download::fetch_art(&source, root, &progress).unwrap(), 0);
    assert_eq!(source.images.load(Ordering::SeqCst), 1);
    assert_eq!(before, read());
    assert!(Receipt::load(root).unwrap().differences(root).is_empty());
    assert!(super::super::repair::compare(&source, root, "tst").unwrap().differences.is_empty());
}
