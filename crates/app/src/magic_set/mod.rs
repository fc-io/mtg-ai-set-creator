//! Real Magic sets from Scryfall: Add Magic Set… and Find Sets With This
//! Card… ([`dialog`], one dialog for the set editor and Constructed), the
//! downloads ([`jobs`], which go on with the dialog closed; [`download`],
//! [`client`]). What a set and its cards become is `card::magic_set`'s.
//!
//! A set is always added whole, as a set of its own in the sets folder
//! ([`crate::project::sets_dir`]), once however many collections use it; a
//! collection only lists its code. It is never uploaded
//! ([`card::magic_set::check_shareable`]). `docs/magic-sets.md`.

mod catalog;
pub mod client;
pub mod dialog;
pub mod download;
mod halves;
pub mod jobs;
pub(crate) mod repair;
pub(crate) mod symbol;

#[cfg(test)]
pub(crate) mod tests;

use std::path::{Path, PathBuf};

use card::magic_set::scryfall_code;

/// A set on this computer, as adding one needs to know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub path: PathBuf,
    pub name: String,
    pub code: String,
    /// Its code at Scryfall, if it is from there.
    pub scryfall: Option<String>,
}

/// The sets on this computer: those at `paths` and in the sets folder.
pub fn own_sets(paths: impl IntoIterator<Item = PathBuf>) -> Vec<Own> {
    own_sets_in(&crate::project::sets_dir(), paths)
}

fn own_sets_in(sets_dir: &Path, paths: impl IntoIterator<Item = PathBuf>) -> Vec<Own> {
    let mut all: Vec<PathBuf> = paths.into_iter().map(|path| card::platform::canonical_or_same(&path)).collect();
    let dir = std::fs::read_dir(sets_dir).into_iter().flatten().flatten();
    let hidden = |path: &Path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'));
    all.extend(dir.map(|entry| card::platform::canonical_or_same(&entry.path())).filter(|path| !hidden(path)));
    all.sort();
    all.dedup();
    all.into_iter()
        .filter(|path| path.join(card::project::SET_FILE).is_file())
        .filter_map(|path| {
            let meta = card::project::load_set(&path).ok()?;
            let scryfall = scryfall_code(&meta).map(str::to_owned);
            Some(Own { path, name: meta.name, code: meta.code, scryfall })
        })
        .collect()
}

/// The set here that is Scryfall's `code`.
pub fn here<'o>(own: &'o [Own], code: &str) -> Option<&'o Own> {
    let mut matching =
        own.iter().filter(|set| set.scryfall.as_deref().is_some_and(|have| have.eq_ignore_ascii_case(code)));
    let first = matching.next()?;
    matching.next().is_none().then_some(first)
}

/// A day as `2026-12-27`, in UTC.
pub fn day(at: std::time::SystemTime) -> String {
    let secs = at.duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    card::reviews::iso_time(secs as i64).chars().take(10).collect()
}

pub fn today() -> String {
    day(std::time::SystemTime::now())
}

/// The room left on the disk `dir` is on, in bytes, where `df` tells.
pub fn free_space(dir: &Path) -> Option<u64> {
    if cfg!(any(test, windows)) {
        return None;
    }
    let there = dir.ancestors().find(|dir| dir.is_dir())?;
    let output = card::platform::command("df").arg("-Pk").arg(there).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let kilobytes: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kilobytes * 1024)
}

/// Whether a card copied from the set at `from` into the one at `to` needs
/// a word: a real Magic card, into a set that is or can be shared.
pub fn warn_of_copy(from: &Path, to: &Path) -> bool {
    card::magic_set::is_real(from) && !card::magic_set::is_real(to)
}

/// Why a set can't be called `code` here; `None` when it can.
pub fn code_problem(own: &[Own], code: &str) -> Option<String> {
    let plain = (2..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric());
    if !plain {
        return Some("A code is 2 to 8 letters and digits.".to_owned());
    }
    let taken = own.iter().find(|set| set.code.trim().eq_ignore_ascii_case(code))?;
    Some(format!("{} has the code {} already.", taken.name, code.to_uppercase()))
}
