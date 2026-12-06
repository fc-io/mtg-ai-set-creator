//! New sets in the default sets folder, and File ▸ Duplicate Set…
//! (`docs/features.md`, "Sets"): the folder a new set gets from its name
//! ([`folder_for`], "Draft Night 2" when "Draft Night" is taken), the
//! set's content copied without what belongs to the original's machine or
//! history ([`copy_content`]) and the copy named in its `set.toml`
//! ([`rename`]). Sharing the copy on GitHub is `sync::setup::share_duplicate`.

use std::path::{Path, PathBuf};

use crate::set_edit::{self, SetField};

/// What a duplicate leaves out, at the top of the set's folder: the git
/// repository of a shared set, the app's own folder (the private history,
/// session, caches and archive), exports, and the review threads (the
/// original's conversation, by its people; the cards keep their flags and
/// notes).
pub const DROPPED: [&str; 4] = [".git", crate::history::APP_DIR, "export", crate::reviews::DIR];

/// Files left out anywhere in the folder: the system's and unfinished
/// downloads.
fn junk(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db") || name.ends_with(".partial")
}

/// A folder name for a set called `name`: characters that can't be in a
/// file name on some system become `-`; "My Set" if nothing is left.
pub fn folder_name(name: &str) -> String {
    let cleaned: String =
        name.trim().chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() { "My Set".into() } else { cleaned.into() }
}

/// `parent/<name>`, or `<name> 2`, `<name> 3`… if that's taken.
pub fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| parent.join(format!("{name} {n}"))).find(|path| !path.exists()).expect("some number is free")
}

/// Where a new set called `name` goes in `parent` (the sets folder).
pub fn folder_for(parent: &Path, name: &str) -> PathBuf {
    free_folder(parent, &folder_name(name))
}

/// Copies the set at `from` into `to` (missing or empty), leaving out
/// [`DROPPED`] and junk files. The cards, art, template, lore, keywords,
/// print runs, boosters, goals and art styles all come along.
pub fn copy_content(from: &Path, to: &Path) -> anyhow::Result<()> {
    if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        anyhow::bail!("{} isn't empty", to.display());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if DROPPED.iter().any(|dropped| name == *dropped) {
            continue;
        }
        copy_entry(&entry, &to.join(&name))?;
    }
    Ok(())
}

fn copy_entry(entry: &std::fs::DirEntry, target: &Path) -> std::io::Result<()> {
    if junk(&entry.file_name().to_string_lossy()) {
        return Ok(());
    }
    let kind = entry.file_type()?;
    if kind.is_dir() {
        std::fs::create_dir_all(target)?;
        for child in std::fs::read_dir(entry.path())? {
            let child = child?;
            copy_entry(&child, &target.join(child.file_name()))?;
        }
    } else if kind.is_file() {
        std::fs::copy(entry.path(), target)?;
    }
    Ok(())
}

/// Names the set at `dir` `name` (and `code`, if given) in its
/// `set.toml`, keeping the rest of the file and its comments.
pub fn rename(dir: &Path, name: &str, code: Option<&str>) -> anyhow::Result<()> {
    let path = dir.join(crate::project::SET_FILE);
    let mut text = std::fs::read_to_string(&path)?;
    text = set_edit::with_field(&text, SetField::Name, name)?;
    if let Some(code) = code {
        text = set_edit::with_field(&text, SetField::Code, code)?;
    }
    crate::project::atomic_write(&path, &text)?;
    Ok(())
}

#[cfg(test)]
#[path = "duplicate_tests.rs"]
mod tests;
