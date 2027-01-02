//! A private index of Scryfall's JSONL files. Each refresh builds a separate
//! SQLite file. Readers see only complete versions, even on cancellation.
//! The app supplies the network, cancellation and progress callbacks.
mod index;
mod read;
#[cfg(test)]
mod tests;

use super::scryfall::{Page, SetInfo};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::Path;

const DB: &str = "cards-v1.sqlite";
const KINDS: [&str; 4] = ["all_cards", "rulings", "art_tags", "oracle_tags"];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Feed {
    #[serde(rename = "type")]
    pub kind: String,
    pub updated_at: String,
    pub compressed_size: u64,
    pub jsonl_download_uri: String,
}

impl Feed {
    pub fn title(&self) -> &'static str {
        match self.kind.as_str() {
            "all_cards" => "All Cards",
            "art_tags" => "Art Tags",
            "oracle_tags" => "Oracle Tags",
            _ => "Rulings",
        }
    }

    fn validate(&self) -> Result<()> {
        let slug = self.kind.replace('_', "-");
        let timestamp = self
            .jsonl_download_uri
            .strip_prefix(&format!("https://data.scryfall.io/{slug}/{slug}-"))
            .and_then(|s| s.strip_suffix(".jsonl.gz"))
            .context("Unexpected Scryfall download address")?;
        ensure!(timestamp.len() == 14 && timestamp.bytes().all(|b| b.is_ascii_digit()), "Invalid Scryfall file name");
        ensure!(
            (1..=1_000_000_000).contains(&self.compressed_size) && self.updated_at.get(..10).is_some(),
            "Invalid Scryfall file metadata"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Manifest(pub Vec<Feed>);
impl Manifest {
    pub fn parse(json: &str) -> Result<Self> {
        let list = Page::<serde_json::Value>::parse(json)?;
        let mut files = Vec::new();
        for kind in KINDS {
            let Some(entry) = list.data.iter().find(|f| f["type"] == kind) else {
                ensure!(kind.ends_with("_tags"), "Scryfall didn't list {kind}");
                continue;
            };
            let feed: Feed = serde_json::from_value(entry.clone())?;
            feed.validate()?;
            files.push(feed);
        }
        Ok(Self(files))
    }

    pub fn with_tags(&self, tags: bool) -> Self {
        Self(self.0.iter().filter(|f| tags || !f.kind.ends_with("_tags")).cloned().collect())
    }

    pub fn tags(&self) -> bool {
        self.0.len() == 4
    }
    pub fn date(&self) -> &str {
        self.0.first().and_then(|f| f.updated_at.get(..10)).unwrap_or("unknown")
    }
    pub fn bytes_needed(&self, previous: Option<&Self>) -> u64 {
        self.0.iter().filter(|f| !previous.is_some_and(|p| p.0.contains(f))).map(|f| f.compressed_size).sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Details {
    pub manifest: Manifest,
    pub printings: u64,
    pub languages: Vec<String>,
    pub installed: String,
}

pub struct Catalog(Connection);

impl Catalog {
    pub fn installed(dir: &Path) -> bool {
        dir.join(DB).is_file()
    }
    pub fn modified(dir: &Path) -> Result<std::time::SystemTime> {
        Ok(fs::metadata(dir.join(DB))?.modified()?)
    }

    pub fn open(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join(DB);
        if !path.try_exists()? {
            return Ok(None);
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        Ok(Some(Self(db)))
    }

    pub fn details(&self) -> Result<Details> {
        let json: String = self.0.query_row("SELECT details FROM meta", [], |row| row.get(0))?;
        Ok(serde_json::from_str(&json)?)
    }

    /// Set codes with actual card rows, including partial preview sets.
    pub fn codes(&self) -> Result<std::collections::HashSet<String>> {
        Ok(self
            .0
            .prepare("SELECT DISTINCT code FROM cards")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn sets(&self) -> Result<Vec<SetInfo>> {
        let text: String = self.0.query_row("SELECT sets FROM meta", [], |row| row.get(0))?;
        Ok(serde_json::from_str(&text)?)
    }
}

/// One refresh at a time, in any app. Released by unlocking, not only by
/// closing the file: the lock belongs to the open file, and a process that
/// another thread is starting holds a copy of it until its program runs,
/// so the next refresh would find it still held.
struct UpdateLock(File);

impl UpdateLock {
    fn take(path: &Path) -> Result<Self> {
        let file = File::options().create(true).truncate(false).write(true).open(path)?;
        file.try_lock().context("Another catalog download is in progress")?;
        Ok(Self(file))
    }
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        self.0.unlock().ok();
    }
}

/// A verified feed file at a time; the compressed temporary file goes
/// away immediately after it has been indexed.
pub fn install(
    dir: &Path,
    manifest: &Manifest,
    sets: &[SetInfo],
    today: &str,
    fetch: impl Fn(&Feed, &Path) -> Result<()>,
    report: impl Fn(&str, u64) -> Result<()>,
) -> Result<Details> {
    ensure!(!sets.is_empty(), "Missing Scryfall set list");
    ensure!(
        matches!(manifest.0.len(), 2 | 4) && manifest.0.iter().zip(KINDS).all(|(f, k)| f.kind == k),
        "Incomplete catalog"
    );
    for feed in &manifest.0 {
        feed.validate()?;
    }
    fs::create_dir_all(dir)?;
    let _guard = UpdateLock::take(&dir.join("update.lock"))?;
    let old = Catalog::open(dir).ok().flatten().and_then(|db| db.details().ok());
    if let Some(details) = &old {
        for feed in &manifest.0 {
            ensure!(
                !details.manifest.0.iter().any(|f| f.kind == feed.kind && f.updated_at > feed.updated_at),
                "Scryfall's file is older than the installed version. Check again later."
            );
        }
        if &details.manifest == manifest {
            return Ok(details.clone());
        }
    }
    let stage = tempfile::Builder::new().prefix("building-").tempfile_in(dir)?;
    let target = dir.join(DB);
    let unchanged = |feed: &Feed| old.as_ref().is_some_and(|d| d.manifest.0.contains(feed));
    if manifest.0.iter().any(unchanged) {
        report("Keeping unchanged data", 0)?;
        fs::copy(&target, stage.path())?;
    }
    let mut db = Connection::open(stage.path())?;
    // Only the unpublished scratch file ever has journaling turned off.
    db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
        PRAGMA temp_store=FILE; PRAGMA cache_size=-32768;
        CREATE TABLE IF NOT EXISTS meta(details TEXT NOT NULL, sets TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS refs(kind TEXT, id TEXT, value TEXT);
        CREATE INDEX IF NOT EXISTS refs_by_id ON refs(kind,id);",
    )?;
    let tx = db.transaction()?;
    if !manifest.tags() {
        tx.execute("DELETE FROM refs WHERE kind IN ('art_tags','oracle_tags')", [])?;
    }
    for feed in manifest.0.iter().filter(|f| !unchanged(f)) {
        let data = tempfile::Builder::new().prefix("feed-").tempfile_in(dir)?;
        fetch(feed, data.path())?;
        ensure!(data.as_file().metadata()?.len() == feed.compressed_size, "{} download is incomplete", feed.title());
        index::load(&tx, feed, data.reopen()?, &report).with_context(|| format!("Reading {}", feed.title()))?;
    }
    report("Checking catalog", 0)?;
    let printings = tx.query_row("SELECT count(*) FROM cards", [], |row| row.get::<_, i64>(0))?.try_into()?;
    let languages = tx
        .prepare("SELECT DISTINCT lang FROM cards WHERE lang != 'en' ORDER BY lang")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let details = Details { manifest: manifest.clone(), printings, languages, installed: today.to_owned() };
    tx.execute("DELETE FROM meta", [])?;
    tx.execute("INSERT INTO meta VALUES (?,?)", [serde_json::to_string(&details)?, serde_json::to_string(sets)?])?;
    tx.commit()?;
    let check: String = db.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    ensure!(check == "ok", "Catalog verification failed");
    drop(db);
    stage.as_file().sync_all()?;
    report("Finishing catalog", 0)?;
    stage.persist(target).context("Couldn't replace the old catalog")?;
    Ok(details)
}
