//! An empty library must take the same path for a single set and a format.
use super::*;
use crate::magic_set::jobs::{State, set_source};
use gpui_kit::{Entity, TestAppContext};
use std::collections::BTreeMap;

struct Server {
    dir: PathBuf,
    feeds: BTreeMap<&'static str, Vec<u8>>,
    calls: Mutex<Vec<String>>,
    fail: AtomicBool,
}

fn server(dir: &Path) -> Arc<Server> {
    let oracle = "11111111-2222-3333-4444-555555555555";
    let rows = ["abc", "def", "xyz"]
        .iter()
        .enumerate()
        .map(|(i, code)| {
            json!({
                "set":code,"lang":"en","name":format!("Card {i}"), "games":["paper"],"layout":"normal",
                "id":format!("0000000{i}-1111-2222-3333-444444444444"),"collector_number":"1",
                "oracle_id":oracle,"type_line":"Land"
            })
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let feeds = BTreeMap::from([
        ("all_cards", gzip(rows)),
        ("rulings", gzip(json!({"oracle_id":oracle,"published_at":"2026-01-03","comment":"Ruling"}).to_string())),
        ("art_tags", gzip(json!({"label":"tree","taggings":[{"illustration_id":oracle}]}).to_string())),
        ("oracle_tags", gzip(json!({"label":"blue","taggings":[{"oracle_id":oracle}]}).to_string())),
    ]);
    Arc::new(Server { dir: dir.join("data"), feeds, calls: Mutex::default(), fail: AtomicBool::new(false) })
}

impl Source for Server {
    fn catalog_dir(&self) -> Option<PathBuf> {
        Some(self.dir.clone())
    }
    fn text(&self, url: &str) -> Result<String> {
        self.calls.lock().unwrap().push(url.to_owned());
        let data = match url {
            FEEDS => self
                .feeds
                .iter()
                .map(|(kind, b)| {
                    let slug = kind.replace('_', "-");
                    json!({"type":kind,"compressed_size":b.len(),"updated_at":"2026-12-01",
                    "jsonl_download_uri":format!("https://data.scryfall.io/{slug}/{slug}-20261201000000.jsonl.gz")})
                })
                .collect::<Vec<_>>(),
            "https://api.scryfall.com/sets" => ["abc", "def", "xyz"]
                .map(|code| {
                    json!({
                        "code":code,"name":code.to_uppercase(),"card_count":1,"released_at":"2026-01-01"
                    })
                })
                .to_vec(),
            _ => panic!("Unexpected lookup: {url}"),
        };
        Ok(json!({"object":"list","data":data}).to_string())
    }
    fn bulk_file(&self, feed: &Feed, file: &Path, report: &dyn Fn(String) -> Result<()>) -> Result<()> {
        report(feed.title().into())?;
        self.calls.lock().unwrap().push(feed.kind.clone());
        ensure!(!self.fail.load(Ordering::Relaxed), "No connection");
        Ok(std::fs::write(file, &self.feeds[feed.kind.as_str()])?)
    }
    fn image(&self, _: &str) -> Result<Vec<u8>> {
        panic!("No art was requested")
    }
}

fn queue(jobs: &Entity<Jobs>, codes: &[&str], cx: &mut TestAppContext) {
    jobs.update(cx, |jobs, cx| {
        for code in codes {
            jobs.add(
                SetInfo { code: (*code).into(), name: code.to_uppercase(), ..Default::default() },
                code.to_uppercase(),
                cx,
            );
        }
    });
}

#[gpui_kit::test]
fn the_first_single_add_prepares_data_and_future_sets_reuse_it(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let source = server(temp.path());
    let root = temp.path().join("sets");
    let jobs = cx.update(|cx| set_source(source.clone(), root.clone(), cx));
    assert!(source.calls.lock().unwrap().is_empty());
    queue(&jobs, &["abc"], cx);
    cx.run_until_parked();
    assert!(root.join("ABC/set.toml").exists());
    assert_eq!(
        *source.calls.lock().unwrap(),
        [FEEDS, "https://api.scryfall.com/sets", "all_cards", "rulings", "art_tags", "oracle_tags"]
    );
    queue(&jobs, &["def"], cx);
    cx.run_until_parked();
    assert!(root.join("DEF/set.toml").exists());
    let reopened = cx.update(|cx| set_source(source.clone(), root.clone(), cx));
    queue(&reopened, &["xyz"], cx);
    cx.run_until_parked();
    assert!(root.join("XYZ/set.toml").exists());
    assert_eq!(source.calls.lock().unwrap().len(), 6);
}

#[gpui_kit::test]
fn missing_local_files_rebuild_once_without_switching_to_search(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let source = server(temp.path());
    let root = temp.path().join("sets");
    let jobs = cx.update(|cx| set_source(source.clone(), root.clone(), cx));
    queue(&jobs, &["abc"], cx);
    cx.run_until_parked();
    std::fs::rename(&source.dir, temp.path().join("previous")).unwrap();
    queue(&jobs, &["def", "xyz"], cx);
    cx.run_until_parked();
    assert!(root.join("DEF/set.toml").exists() && root.join("XYZ/set.toml").exists());
    assert_eq!(source.calls.lock().unwrap().iter().filter(|s| *s == "all_cards").count(), 2);
}

#[gpui_kit::test]
fn a_batch_shares_one_attempt_and_a_single_retry(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let source = server(temp.path());
    source.fail.store(true, Ordering::Relaxed);
    let jobs = cx.update(|cx| set_source(source.clone(), temp.path().join("sets"), cx));
    queue(&jobs, &["abc", "def", "xyz"], cx);
    cx.run_until_parked();
    jobs.read_with(cx, |j, _| assert!(j.list.iter().all(|job| matches!(job.state, State::AwaitingData(_)))));
    assert_eq!(source.calls.lock().unwrap().len(), 3);
    assert!(!bulk::Catalog::installed(&source.dir));
    source.fail.store(false, Ordering::Relaxed);
    jobs.update(cx, |j, cx| j.resume_data(cx));
    cx.run_until_parked();
    jobs.read_with(cx, |j, _| assert!(j.list.iter().all(|job| job.state == State::Done(0))));
    assert_eq!(source.calls.lock().unwrap().len(), 9);
}

#[gpui_kit::test]
fn canceling_shared_data_does_not_start_the_next_set(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let source = server(temp.path());
    let jobs = cx.update(|cx| set_source(source.clone(), temp.path().join("sets"), cx));
    queue(&jobs, &["abc", "def"], cx);
    jobs.update(cx, |j, _| j.catalog.cancel());
    cx.run_until_parked();
    assert!(!bulk::Catalog::installed(&source.dir));
    jobs.read_with(cx, |j, _| assert!(j.list.iter().all(|job| matches!(job.state, State::AwaitingData(_)))));
    assert!(source.calls.lock().unwrap().len() <= 1);
}
