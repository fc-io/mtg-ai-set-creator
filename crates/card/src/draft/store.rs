//! One versioned file per table, in the set's work tree. The workspace
//! commits it through `History` along with the set's other edits. Fields
//! a newer version added are kept (`extra` on the draft and its deal) and
//! count as part of the draft here: a save that would drop or change the
//! draft's is refused like a rewritten pick.
use super::Draft;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const VERSION: u32 = 1;
// A shared set may contain arbitrary files. Bound reads, including files
// that grow after the metadata check, and never write one we can't read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record<T> {
    version: u32,
    draft: T,
}

/// Time first for history order, monotonic even on a coarse clock. The
/// random suffix keeps simultaneous drafts in different clones separate.
pub fn new_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as u64;
    NEXT.fetch_max(now, Ordering::Relaxed);
    let tick = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{tick:020}-{:016x}", RandomState::new().hash_one(tick))
}

fn check_id(id: &str) -> Result<()> {
    ensure!(
        (1..=96).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
        "Invalid draft ID"
    );
    // These are devices even with a .json extension on Windows.
    let device = crate::platform::is_device_name(id);
    ensure!(!device, "Reserved draft ID: {id}");
    Ok(())
}

fn validate(d: &Draft) -> Result<()> {
    super::validate(d)?;
    // Frozen cards are rendered on replay, and their stems can be opened
    // in the editor. Don't take paths outside the set from another clone.
    let relative =
        |s: &str| !s.contains(['\\', ':', '\0']) && s.split('/').all(|part| !matches!(part, "" | "." | ".."));
    for (stem, card) in d.deal.cards.iter().chain(&d.deal.basics) {
        ensure!(relative(stem), "Invalid card path in draft");
        let art = card.art.iter().chain(&card.card_image).chain(card.faces.iter().filter_map(|f| f.art.as_ref()));
        for path in art {
            ensure!(path.is_empty() || relative(path), "Invalid image path for {stem} in draft");
        }
    }
    // The set version is passed to git.
    d.deal.commit.as_deref().map_or(Ok(()), crate::frozen::validate)?;
    ensure!(crate::frozen::valid_live(&d.deal.live), "Invalid live files in draft");
    let extra = crate::game::extra_fits(&d.extra) && crate::game::extra_fits(&d.deal.extra);
    ensure!(extra, "This draft holds too much this version doesn't know");
    Ok(())
}

/// Don't follow links in a checked out set, even dangling ones.
fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    // A symbolic link or a junction; a OneDrive file is fine.
    ensure!(!crate::platform::is_link(&meta), "Draft history cannot use symbolic links");
    Ok(Some(meta))
}

fn directory_exists(dir: &Path) -> Result<bool> {
    let Some(meta) = metadata(dir)? else { return Ok(false) };
    ensure!(meta.is_dir(), "Expected a drafts directory");
    Ok(true)
}

fn read_file(path: &Path, id: &str) -> Result<Option<Draft>> {
    let Some(meta) = metadata(path)? else { return Ok(None) };
    ensure!(meta.is_file(), "Expected a regular draft file");
    ensure!(meta.len() <= MAX_BYTES, "Draft exceeds the 16 MiB limit");
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Draft exceeds the 16 MiB limit");
    let Record { version, draft }: Record<Draft> = serde_json::from_slice(&bytes)?;
    ensure!(version == VERSION, "Unsupported draft history version {version}");
    ensure!(draft.id == id, "Draft ID does not match the file name");
    validate(&draft)?;
    Ok(Some(draft))
}

pub fn read(root: &Path, id: &str) -> Result<Draft> {
    check_id(id)?;
    let dir = root.join("drafts");
    ensure!(directory_exists(&dir)?, "No drafts directory");
    read_file(&dir.join(format!("{id}.json")), id)
        .with_context(|| format!("Cannot read drafts/{id}.json"))?
        .with_context(|| format!("Missing drafts/{id}.json"))
}

/// Newest first. A broken or newer-format log is an error, not a missing
/// draft or a smaller sample for the pick order.
pub fn load(root: &Path) -> Result<Vec<Draft>> {
    let dir = root.join("drafts");
    if !directory_exists(&dir)? {
        return Ok(Vec::new());
    }
    let mut drafts = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        if !name.as_encoded_bytes().ends_with(b".json") {
            continue;
        }
        let id = name.to_str().and_then(|s| s.strip_suffix(".json")).context("Draft file name is not UTF-8")?;
        drafts.push(read(root, id)?);
    }
    drafts.sort_unstable_by(|a, b| b.id.cmp(&a.id));
    Ok(drafts)
}

/// The files [`load`] stops at, each with why it can't be read, by name:
/// what to put right before the drafts are listed and ranked again. Empty
/// when it is `drafts/` itself that can't be.
pub fn unreadable(root: &Path) -> Vec<(String, anyhow::Error)> {
    let Ok(entries) = fs::read_dir(root.join("drafts")) else { return Vec::new() };
    let names = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    let mut found: Vec<_> = names
        .filter_map(|name| {
            let why = read(root, name.strip_suffix(".json")?).err()?;
            Some((name, why))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The IDs of the saved drafts, unread: one that doesn't read is among them.
pub fn ids(root: &Path) -> Result<Vec<String>> {
    let dir = root.join("drafts");
    if !directory_exists(&dir)? {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        ids.extend(name.to_str().and_then(|name| name.strip_suffix(".json")).map(str::to_owned));
    }
    ids.sort_unstable();
    Ok(ids)
}

pub fn save(root: &Path, d: &Draft) -> Result<()> {
    check_id(&d.id)?;
    validate(d)?;
    let mut bytes = serde_json::to_vec_pretty(&Record { version: VERSION, draft: d })?;
    bytes.push(b'\n');
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Draft exceeds the 16 MiB limit");
    let dir = root.join("drafts");
    if !directory_exists(&dir)? {
        fs::create_dir(&dir)?;
    }
    let path = dir.join(format!("{}.json", d.id));
    if let Some(old) = read_file(&path, &d.id).with_context(|| format!("Cannot replace drafts/{}.json", d.id))? {
        ensure!(
            d.deal == old.deal
                && d.extra == old.extra
                && d.picks.starts_with(&old.picks)
                && d.builds.starts_with(&old.builds),
            "Draft {} changed on disk; reopen it to avoid losing picks or builds",
            d.id
        );
    }

    // create_new won't truncate a file through a planted temporary link.
    // *.partial is excluded from History even if the app stops mid-write.
    let tmp = dir.join(format!(".{}.partial", new_id()));
    let mut file = File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.with_context(|| format!("Cannot save drafts/{}.json", d.id))
}

#[cfg(test)]
mod tests;
