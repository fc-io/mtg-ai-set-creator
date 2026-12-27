//! Where decks are: `decks/<stem>.toml`, a stem being the file's path in
//! `decks/` with `/` and without `.toml` (`Burn`, `Aggro/Burn`), so that
//! two decks may share a file name in two folders and each still has one
//! stem. Folders are only structure: every deck is read alike, at any depth.
//!
//! Only real folders count: a link to a folder is never listed, read
//! through or written through, nor is a folder with a hidden name or one
//! Windows keeps for a device, as for a deck's own file name.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};

use super::{DIR, DeckFile};

/// The longest stem, in bytes, its folders included.
pub const MAX_STEM: usize = 800;
/// How deep the folders are read, as a set's ([`crate::folders`]).
const MAX_DEPTH: usize = 16;

/// Whether `name` may be a deck's file name (without `.toml`) or a folder's.
fn check_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 96
            && !name.starts_with('.')
            && !name.contains(['/', '\\', ':', '\0'])
            && name.trim() == name,
        "Invalid deck file name: {name}"
    );
    ensure!(!crate::platform::is_device_name(name), "Reserved deck file name: {name}");
    Ok(())
}

pub(super) fn check_stem(stem: &str) -> Result<()> {
    ensure!(
        stem.len() <= MAX_STEM && stem.split('/').count() <= MAX_DEPTH + 1,
        "The deck's file is too many folders deep, or their names are too long: {stem}"
    );
    stem.split('/').try_for_each(check_name)
}

/// The folder a stem is in: `Aggro/Red` of `Aggro/Red/Burn`, `""` for
/// `decks/` itself.
pub fn dir_of(stem: &str) -> &str {
    stem.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// A stem's file name: `Burn` of `Aggro/Red/Burn`.
pub fn base_of(stem: &str) -> &str {
    stem.rsplit_once('/').map_or(stem, |(_, name)| name)
}

/// The stem of `name` in the folder `dir` (`""` for `decks/` itself).
pub fn in_dir(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") }
}

/// `<set>/decks/<stem>.toml`.
pub fn path(root: &Path, stem: &str) -> PathBuf {
    let mut path = root.join(DIR);
    path.extend(dir_of(stem).split('/').filter(|part| !part.is_empty()));
    path.join(format!("{}.toml", base_of(stem)))
}

/// The deck a path in the set is, if it is one.
pub fn stem_of(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root.join(DIR)).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|part| part.as_os_str().to_str()).collect();
    let rel = parts?.join("/");
    let stem = rel.strip_suffix(".toml")?;
    check_stem(stem).ok().map(|()| stem.to_owned())
}

/// The decks and the folders directly in the folder `dir`, as stems.
fn list(root: &Path, dir: &str) -> (Vec<String>, Vec<String>) {
    let (mut decks, mut dirs) = (Vec::new(), Vec::new());
    let at = root.join(DIR).join(dir);
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let stem = match entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            true => Some((name.as_str(), &mut dirs)),
            false => name.strip_suffix(".toml").map(|name| (name, &mut decks)),
        };
        if let Some((name, list)) = stem {
            let stem = in_dir(dir, name);
            if check_stem(&stem).is_ok() {
                list.push(stem);
            }
        }
    }
    decks.sort_by_key(|s| s.to_lowercase());
    dirs.sort_by_key(|s| s.to_lowercase());
    (decks, dirs)
}

/// The set's decks by stem, in every folder, as the sidebar lists them:
/// each folder's own folders first, then its decks, by name.
pub fn stems(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &str, out: &mut Vec<String>) {
        let (decks, dirs) = list(root, dir);
        dirs.iter().for_each(|dir| walk(root, dir, out));
        out.extend(decks);
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out
}

/// The decks directly in the folder `dir` (`""` for `decks/` itself).
pub fn stems_in(root: &Path, dir: &str) -> Vec<String> {
    list(root, dir).0
}

/// The decks directly in `decks/`: all there are of a library from before
/// formats, whose decks had no folders.
pub fn top_stems(root: &Path) -> Vec<String> {
    stems_in(root, "")
}

/// The folders directly in the folder `dir` (`""` for `decks/` itself), by
/// name: `Aggro/Red`.
pub fn dirs(root: &Path, dir: &str) -> Vec<String> {
    list(root, dir).1
}

/// Removes the folder `dir` (`""` for `decks/` itself) and its own where
/// nothing is left in them.
pub fn remove_empty(root: &Path, dir: &str) {
    dirs(root, dir).iter().for_each(|dir| remove_empty(root, dir));
    std::fs::remove_dir(root.join(DIR).join(dir)).ok();
}

/// An error when a folder of `stem`, in `decks/`, is a link: it could lead
/// anywhere.
fn check_real(root: &Path, stem: &str) -> Result<()> {
    let mut at = root.join(DIR);
    for part in dir_of(stem).split('/').filter(|part| !part.is_empty()) {
        at.push(part);
        let link = at.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
        ensure!(!link, "{DIR}/{stem}.toml is behind a link");
    }
    Ok(())
}

pub fn read(root: &Path, stem: &str) -> Result<DeckFile> {
    check_stem(stem)?;
    check_real(root, stem)?;
    let file = path(root, stem);
    let meta = file.symlink_metadata().with_context(|| format!("Missing {DIR}/{stem}.toml"))?;
    ensure!(meta.is_file() && meta.len() <= 1 << 20, "{DIR}/{stem}.toml is not a deck file");
    let text = std::fs::read_to_string(&file).with_context(|| format!("Cannot read {DIR}/{stem}.toml"))?;
    DeckFile::parse(&text).with_context(|| format!("Cannot read {DIR}/{stem}.toml"))
}

pub fn write(root: &Path, stem: &str, deck: &DeckFile) -> Result<()> {
    check_stem(stem)?;
    check_real(root, stem)?;
    let file = path(root, stem);
    crate::links::create_dir_all(file.parent().context("no folder")?)?;
    crate::project::atomic_write(&file, &deck.to_toml()).with_context(|| format!("Cannot save {DIR}/{stem}.toml"))
}

/// A file stem for a new deck called `name`, in `decks/` itself, that no
/// deck there has yet, and that every platform can save: a deck called
/// "Con" is `con_deck`, as `con` is a device on Windows
/// ([`crate::platform::is_device_name`], [`crate::fold::slug`]).
pub fn new_stem(root: &Path, name: &str) -> String {
    let slug = crate::fold::slug(name, '_', "deck");
    let base =
        if check_stem(&slug).is_ok() || crate::platform::is_device_name(&slug) { slug } else { "deck".to_owned() };
    let taken = top_stems(root);
    let usable = |stem: &String| check_stem(stem).is_ok() && !taken.iter().any(|t| t.eq_ignore_ascii_case(stem));
    std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(usable).unwrap_or(base)
}
