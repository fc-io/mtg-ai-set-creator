//! The `README.md` of a shared set: how to install the app, open the set
//! from GitHub, work on it together and print it, generated from
//! `readme.md` with the set's name and code and its repository filled in.
//! Sharing writes it when the set has none ([`write_new`]); the generated
//! part sits between [`BEGIN`] and [`END`], and each sync brings it up to
//! date ([`refresh`]) without touching what anyone wrote around it. A
//! README without the markers is the set's own, and is left alone.

use std::path::Path;

use crate::git::Repo;
use crate::kind::Kind;
use crate::setup;

/// The file, in the set's folder.
pub const FILE: &str = "README.md";
/// Where the generated part starts and ends.
pub const BEGIN: &str = "<!-- mtg-ai-set-creator:begin -->";
pub const END: &str = "<!-- mtg-ai-set-creator:end -->";

const TEMPLATE: &str = include_str!("readme.md");
/// A shared collection's.
const COLLECTION_TEMPLATE: &str = include_str!("readme-collection.md");

/// A download of the app's newest release.
pub struct Download {
    pub label: &'static str,
    /// The release asset's version-less name (`.github/workflows/release.yml`).
    pub asset: &'static str,
}

/// The app's downloads, as the app's own README links them.
pub const DOWNLOADS: [Download; 3] = [
    Download { label: "Windows (x64)", asset: "mtg-ai-set-creator-windows-x86_64.zip" },
    Download { label: "macOS (Apple silicon)", asset: "mtg-ai-set-creator-macos-arm64.dmg" },
    Download { label: "Linux (x64)", asset: "mtg-ai-set-creator-linux-x86_64.tar.gz" },
];

/// The app's page on GitHub.
pub fn app_page() -> String {
    format!("https://github.com/{}", crate::sample::DEFAULT_REPO)
}

/// The newest release's `asset`.
pub fn download_url(asset: &str) -> String {
    format!("{}/releases/latest/download/{asset}", app_page())
}

/// What happened to the README.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Created,
    Updated,
    /// Already up to date, or nothing to update (no README, no remote).
    Unchanged,
    /// The README has no markers: it's the set's own.
    NoMarkers,
}

/// The generated part for the set named `name` (`code`) shared with
/// `remote`, markers included.
pub fn block(name: &str, code: &str, remote: &str) -> String {
    let title = match code.trim() {
        "" => name.to_string(),
        code => format!("{name} ({})", code.to_uppercase()),
    };
    filled(TEMPLATE, &title, remote)
}

/// [`block`] of the collection `collection`: its name, and its sets by code and
/// name.
pub fn collection_block(collection: &card::play::Collection, remote: &str) -> String {
    let format = &collection.format;
    let sets: Vec<String> = format.sets.iter().map(|code| format!("- {}", format.set_label(code))).collect();
    let sets = if sets.is_empty() { "- None yet".to_owned() } else { sets.join("\n") };
    filled(&COLLECTION_TEMPLATE.replace("{{sets}}", &sets), collection.written_name(), remote)
}

/// `template` with the title and what is known of the app and the
/// repository filled in, between the markers.
fn filled(template: &str, title: &str, remote: &str) -> String {
    let (repo, clone_url) = match setup::github_slug(remote) {
        Some((owner, repo)) => (format!("{owner}/{repo}"), setup::github_url(&owner, &repo)),
        None => (remote.to_string(), remote.to_string()),
    };
    let downloads = DOWNLOADS
        .iter()
        .map(|download| format!("- [{}]({})", download.label, download_url(download.asset)))
        .collect::<Vec<_>>()
        .join("\n");
    let body = template
        .replace("{{title}}", title)
        .replace("{{app_page}}", &app_page())
        .replace("{{downloads}}", &downloads)
        .replace("{{repo}}", &repo)
        .replace("{{clone_url}}", &clone_url);
    format!("{BEGIN}\n{}\n{END}", body.trim_end())
}

/// `text` with its generated part replaced by `block`; `None` without the
/// markers.
pub fn replace_block(text: &str, block: &str) -> Option<String> {
    let start = text.find(BEGIN)?;
    let end = start + text[start..].find(END)? + END.len();
    Some(format!("{}{block}{}", &text[..start], &text[end..]))
}

/// The block for the set at `root`, shared with `remote`.
fn block_for(root: &Path, remote: &str) -> String {
    if Kind::of(root) == Some(Kind::Collection) {
        let folder = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let collection = card::play::Collection::read(root, &folder).unwrap_or_default();
        return collection_block(&collection, remote);
    }
    let set = card::project::load_set(root).unwrap_or_default();
    let name = match set.name.trim() {
        "" => root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        name => name.to_string(),
    };
    block(&name, &set.code, remote)
}

/// Writes the README for the set at `root`, shared with `remote`, if it
/// has none.
pub fn write_new(root: &Path, remote: &str) -> std::io::Result<Change> {
    let path = root.join(FILE);
    if path.exists() {
        return Ok(Change::Unchanged);
    }
    card::project::atomic_write(&path, &format!("{}\n", block_for(root, remote)))?;
    Ok(Change::Created)
}

/// Brings the README's generated part up to date with the set's name and
/// code and its remote; a missing README stays missing.
pub fn refresh(root: &Path) -> std::io::Result<Change> {
    let Some(remote) = Repo::new(root).config("remote.origin.url") else { return Ok(Change::Unchanged) };
    let path = root.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Change::Unchanged),
        Err(err) => return Err(err),
    };
    let Some(updated) = replace_block(&text, &block_for(root, &remote)) else { return Ok(Change::NoMarkers) };
    if updated == text {
        return Ok(Change::Unchanged);
    }
    card::project::atomic_write(&path, &updated)?;
    Ok(Change::Updated)
}

/// GitHub ▸ Update README: writes it if there is none, else as [`refresh`].
pub fn update(root: &Path) -> std::io::Result<Change> {
    let Some(remote) = Repo::new(root).config("remote.origin.url") else { return Ok(Change::Unchanged) };
    match write_new(root, &remote)? {
        Change::Created => Ok(Change::Created),
        _ => refresh(root),
    }
}

#[cfg(test)]
#[path = "readme_tests.rs"]
mod tests;
