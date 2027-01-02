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

/// The error `result` failed with; a refresh failing for another reason
/// (the lock of the one before, say) must not pass for it.
fn error(result: Result<impl std::fmt::Debug>) -> String {
    format!("{:#}", result.unwrap_err())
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
    assert!(error(write(dir.path(), &files, &basic)).contains("older than the installed version"));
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
    assert_eq!(error(failed), "cancel");
    files[0][0] = 0;
    assert!(error(write(dir.path(), &files, &m)).starts_with("Reading All Cards: "));
    files[0].pop();
    assert_eq!(error(write(dir.path(), &files, &m)), "All Cards download is incomplete");
    m.0[0].jsonl_download_uri = "https://data.scryfall.io.invalid/all-cards/all-cards-20261201120000.jsonl.gz".into();
    let untrusted = install(dir.path(), &m, &sets(), "today", |_, _| panic!("untrusted download"), |_, _| Ok(()));
    assert_eq!(error(untrusted), "Unexpected Scryfall download address");
    assert_eq!(old, fs::read(dir.path().join(DB)).unwrap());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

/// A process another thread starts during a refresh has a copy of the lock
/// file from its fork until its program runs. Here one is held there, in
/// `pre_exec`, until the next refresh is done: that one must find the lock
/// free, as it does once the process runs (under load, in a test run, the
/// next refresh came in that gap now and then).
#[cfg(unix)]
#[test]
fn a_finished_refresh_leaves_no_lock_in_a_process_started_during_it() {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    let dir = tempfile::tempdir().unwrap();
    let (m, files) = fixture();
    let (forked, forked_tx) = std::io::pipe().unwrap();
    let (go_rx, go) = std::io::pipe().unwrap();
    let (tx, rx, go_tx) = (forked_tx.as_raw_fd(), go_rx.as_raw_fd(), go.as_raw_fd());
    let forked_tx = RefCell::new(Some(forked_tx));
    let starting = RefCell::new(None);
    let fetch = |feed: &Feed, path: &Path| -> Result<()> {
        if let Some(forked_tx) = forked_tx.take() {
            let mut command = std::process::Command::new("/bin/sh");
            command.args(["-c", "exit 0"]);
            // SAFETY: only close(2), write(2) and read(2) between the fork
            // and exec. With its own copy of `go` closed, the process goes on
            // as soon as this test writes to it or drops it, even panicking.
            unsafe {
                command.pre_exec(move || {
                    libc::close(go_tx);
                    libc::write(tx, [1_u8].as_ptr().cast(), 1);
                    let mut byte = 0_u8;
                    libc::read(rx, (&raw mut byte).cast(), 1);
                    Ok(())
                });
            }
            // `spawn` returns once the program runs, so on a thread of its own.
            starting.replace(Some(std::thread::spawn(move || -> std::io::Result<_> {
                let started = command.spawn();
                drop(forked_tx); // The read below ends even if it didn't fork.
                started?.wait()
            })));
            (&forked).read_exact(&mut [0]).expect("the process forked");
        }
        fs::write(path, &files[KINDS.iter().position(|k| *k == feed.kind).unwrap()])?;
        Ok(())
    };
    install(dir.path(), &m, &sets(), "today", fetch, |_, _| Ok(())).unwrap();
    let next = write(dir.path(), &files, &m);
    (&go).write_all(&[1]).unwrap();
    let status = starting.take().unwrap().join().unwrap().unwrap();
    assert!(status.success());
    assert_eq!(next.unwrap(), Vec::<String>::new());
}
