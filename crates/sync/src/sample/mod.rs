//! The downloadable sample set (`docs/sample-set.md`): `examples/sample-set`
//! zipped with a manifest ([`pack`]), published as the assets of a GitHub
//! release tagged `sample-set-v<N>` ([`release`]), and downloaded,
//! checked and unpacked by the app ([`fetch`]), so everyone has an
//! untouched original to go back to. The checkout's own folder is never
//! opened: the app's copy is, made from it when there is none yet
//! ([`checkout`]). No GPUI; the app's side is
//! `crates/app/src/workspace/sample.rs` and `crates/app/src/repo_sample.rs`.

pub mod checkout;
pub mod fetch;
pub mod pack;
pub mod release;

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

/// The release tags: `sample-set-v1`, `sample-set-v2`, …
pub const TAG_PREFIX: &str = "sample-set-v";
/// The repository the sample set is published in, unless the
/// `sample.repo` setting names another.
pub const DEFAULT_REPO: &str = "fc-io/mtg-ai-set-creator";
/// The folder the app unpacks it into, under `~/Documents/MTG Sets/`.
pub const FOLDER_NAME: &str = "Sample Set";
/// Where in an unpacked copy its manifest is kept: what marks the folder
/// as the app's copy of the sample (copies from "New Set from Sample…"
/// don't have it).
pub const MARKER: &str = ".mtg/sample.json";

/// The zip's name for a version.
pub fn zip_name(version: u32) -> String {
    format!("mtg-sample-set-{version}.zip")
}

/// The manifest's name for a version (beside the zip, not in it: it holds
/// the zip's checksum).
pub fn manifest_name(version: u32) -> String {
    format!("mtg-sample-set-{version}.json")
}

/// What is published beside the zip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// The set's code and name, from its `set.toml`.
    pub set_code: String,
    pub set_name: String,
    /// The N of `sample-set-vN`.
    pub version: u32,
    /// How many files the zip holds.
    pub files: usize,
    /// The zip's size in bytes and its SHA-256 (hex).
    pub size: u64,
    pub sha256: String,
    /// The SHA-256 of the files themselves (paths and contents), the same
    /// whatever the version: publishing compares it to skip a release that
    /// would change nothing.
    pub content_sha256: String,
}

impl Manifest {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("couldn't read {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("{} isn't a sample set manifest", path.display()))
    }

    pub fn write(&self, path: &Path) -> anyhow::Result<()> {
        let text = serde_json::to_string_pretty(self)? + "\n";
        std::fs::write(path, text).with_context(|| format!("couldn't write {}", path.display()))
    }
}

/// Marks `dir` as the app's copy of the sample, as unpacked from `manifest`.
pub fn mark(dir: &Path, manifest: &Manifest) -> anyhow::Result<()> {
    let path = dir.join(MARKER);
    std::fs::create_dir_all(path.parent().expect("the marker is in .mtg/"))?;
    manifest.write(&path)
}

/// The manifest a copy was unpacked from, if `dir` is the app's copy.
pub fn marked(dir: &Path) -> Option<Manifest> {
    Manifest::read(&dir.join(MARKER)).ok()
}

/// The app's copy of the sample among `parent`'s folders ("Sample Set",
/// "Sample Set 2", …), if there is one.
pub fn local_copy(parent: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(parent)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(FOLDER_NAME))
                && marked(path).is_some()
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Where Reset Sample Set… keeps the old copy: beside it, as
/// `Sample Set (before reset 2026-11-22)` (`date`), or ` 2`, ` 3`, … when
/// that is taken.
pub fn before_reset_folder(copy: &Path, date: &str) -> PathBuf {
    let parent = copy.parent().unwrap_or(Path::new("."));
    free_folder(parent, &format!("{FOLDER_NAME} (before reset {date})"))
}

/// Makes `dir` a set of the person's own, no longer the app's copy (the
/// old copy, kept by Reset Sample Set…).
pub fn unmark(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(MARKER)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// `parent/name` if nothing is there, else `parent/name 2`, `name 3`, …
pub fn free_folder(parent: &Path, name: &str) -> PathBuf {
    card::duplicate::free_folder(parent, name)
}

#[cfg(test)]
mod tests;
