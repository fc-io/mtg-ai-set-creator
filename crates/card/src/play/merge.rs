//! Saving `sets.toml` when another app may have saved it too. The
//! installed app and a dev build share one library, each holding its own
//! [`Sets`] read some time ago; writing that whole would drop what the
//! other registered or chose since. So a save writes only what changed
//! here ([`merge`]) onto the file as it is now, and checks that nobody
//! wrote it meanwhile ([`super::files`]), reading and merging again when
//! someone did.
//!
//! What changed here is what differs from the [`Sets`]' base: what it was
//! read as ([`Library::sets`]) or last saved as. Saving updates the base of
//! the `Sets` passed in, so saving the same value again after more changes
//! carries only those. The merge:
//!
//! - Sets the file has and this `Sets` doesn't know (another app
//!   registered them) stay.
//! - A field changed here (name, folder, constructed, unknown fields) takes
//!   the value here, even when the other app changed it too: the last
//!   writer wins that field. Fields not changed here keep the file's.
//! - A set removed here ([`Sets::forget`], or folded away by
//!   [`Sets::relink`]) goes; the only ways a set leaves a `Sets`, so a set
//!   is never dropped because this copy is old. A set the other app forgot
//!   stays forgotten, whatever changed here.
//! - A set new here joins unless the file gives its code or its folder to
//!   another set meanwhile: a code keeps naming the set it named first.
//!   The next [`Library::register`] sees the folder again.
//! - The limited choice and unknown top-level fields: as fields.
//! - Entries the file skips stay as the file has them.
//!
//! A file that doesn't read at all has nothing to merge onto, and its
//! empty read would make every set of the base look forgotten by another
//! app: then the whole `Sets` is written, as if new (the broken file goes
//! to the archive first).

use std::fmt;
use std::sync::Mutex;

use anyhow::{Result, bail};

use super::Library;
use super::files::{self, Fingerprint, TRIES};
use super::sets::{KnownSet, MAX_BYTES, SETS_FILE, Sets, read_bounded, same_place};

/// The part of [`Sets`] a person changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Snapshot {
    sets: Vec<KnownSet>,
    limited: Option<String>,
    extra: toml::Table,
}

/// A [`Sets`]' base: updated by a save through `&Sets`, so it sits behind
/// a lock; never part of comparing two `Sets`. `None` for a `Sets` made in
/// memory: all of it counts as changed.
#[derive(Default)]
pub(super) struct Base(Mutex<Option<Snapshot>>);

impl Base {
    fn get(&self) -> Option<Snapshot> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub(super) fn set(&self, snapshot: Option<Snapshot>) {
        *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = snapshot;
    }
}

impl Clone for Base {
    fn clone(&self) -> Self {
        Base(Mutex::new(self.get()))
    }
}

impl PartialEq for Base {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for Base {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Base")
    }
}

impl Sets {
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot { sets: self.sets.clone(), limited: self.limited.clone(), extra: self.extra.clone() }
    }

    /// Takes what these are now as their base: read or saved.
    pub(super) fn rebase(&self) {
        self.base.set(Some(self.snapshot()));
    }

    /// Removes the set `code`, and the limited choice when it was that set.
    fn remove(&mut self, code: &str) -> Option<KnownSet> {
        if self.limited.as_deref() == Some(code) {
            self.limited = None;
        }
        let index = self.sets.iter().position(|set| set.code == code)?;
        Some(self.sets.remove(index))
    }
}

/// `mine`'s changes since its base, onto `disk` (see the module's rules).
pub(super) fn merge(mine: &Sets, disk: &Sets) -> Sets {
    let known = mine.base.get();
    let base = known.clone().unwrap_or_default();
    let mut out = disk.clone();
    for gone in base.sets.iter().filter(|was| mine.get(&was.code).is_none()) {
        out.remove(&gone.code);
    }
    for set in &mine.sets {
        let was = base.sets.iter().find(|was| was.code == set.code);
        let at = out.sets.iter().position(|there| there.code == set.code);
        match (was, at) {
            (Some(was), Some(at)) => {
                let there = &mut out.sets[at];
                if set.name != was.name {
                    there.name = set.name.clone();
                }
                if set.constructed != was.constructed {
                    there.constructed = set.constructed;
                }
                if set.extra != was.extra {
                    there.extra = set.extra.clone();
                }
                if set.path != was.path {
                    there.path = set.path.clone();
                    fold_into(&mut out, &set.code);
                }
            }
            // The other app forgot it.
            (Some(_), None) => {}
            // New here, and there too: the same set if the same folder.
            (None, Some(at)) => {
                if same_place(&out.sets[at].path, &set.path) {
                    let there = &mut out.sets[at];
                    (there.name, there.constructed, there.extra) =
                        (set.name.clone(), set.constructed, set.extra.clone());
                }
            }
            (None, None) => {
                let code_taken = out.sets.iter().any(|there| there.code.eq_ignore_ascii_case(&set.code))
                    || out.rejected.iter().any(|item| {
                        item.get("code")
                            .and_then(|code| code.as_str())
                            .is_some_and(|c| c.eq_ignore_ascii_case(&set.code))
                    });
                let folder_taken = out.sets.iter().any(|there| same_place(&there.path, &set.path));
                if !code_taken && !folder_taken {
                    out.sets.push(set.clone());
                }
            }
        }
    }
    if known.is_none() || mine.limited != base.limited {
        let exists = mine.limited.as_deref().is_none_or(|code| out.get(code).is_some());
        if exists {
            out.limited = mine.limited.clone();
        }
    }
    let keys: std::collections::BTreeSet<&String> = mine.extra.keys().chain(base.extra.keys()).collect();
    for key in keys {
        let (now, then) = (mine.extra.get(key), base.extra.get(key));
        if now == then && known.is_some() {
            continue;
        }
        match now {
            Some(value) => out.extra.insert(key.clone(), value.clone()),
            None if known.is_some() => out.extra.remove(key),
            None => None,
        };
    }
    out
}

/// After the set `code` moved to a folder another set has: that other set
/// is folded into it, as [`Sets::relink`] does.
fn fold_into(out: &mut Sets, code: &str) {
    let Some(path) = out.get(code).map(|set| set.path.clone()) else { return };
    let others: Vec<String> = out
        .sets
        .iter()
        .filter(|set| set.code != code && same_place(&set.path, &path))
        .map(|set| set.code.clone())
        .collect();
    for other in others {
        let limited = out.limited.as_deref() == Some(other.as_str());
        if let Some(dropped) = out.remove(&other)
            && let Some(set) = out.sets.iter_mut().find(|set| set.code == code)
        {
            set.constructed |= dropped.constructed;
        }
        if limited {
            out.limited = Some(code.to_owned());
        }
    }
}

impl Library {
    /// `sets.toml` now: its fingerprint, the sets, what it skipped, and
    /// whether it is there but doesn't read at all.
    pub(super) fn read_sets(&self) -> (Fingerprint, Sets, Vec<String>, bool) {
        let file = self.root.join(SETS_FILE);
        let seen = Fingerprint::of(&file, MAX_BYTES);
        match read_bounded(&file) {
            Ok(text) => {
                let unreadable = text.parse::<toml::Table>().is_err();
                let (sets, problems) = Sets::parse(&text);
                (seen, sets, problems, unreadable)
            }
            Err(_) if !seen.exists() => (seen, Sets::parse("").0, Vec::new(), false),
            Err(err) => (seen, Sets::parse("").0, vec![format!("{SETS_FILE} doesn't read: {err:#}")], true),
        }
    }

    /// Reads `sets.toml`, lets `change` change it (whether it did; told
    /// whether the file didn't read at all, so what it got is empty), and
    /// writes it if nobody wrote it meanwhile, else reads and changes
    /// again, [`TRIES`] times at most. A file that doesn't read at all is
    /// moved to the archive first. The sets as they are now, read or
    /// written, and what the file skipped.
    pub(super) fn update_sets(&self, mut change: impl FnMut(&mut Sets, bool) -> bool) -> Result<(Sets, Vec<String>)> {
        let file = self.root.join(SETS_FILE);
        for _ in 0..TRIES {
            let (mut seen, mut sets, problems, unreadable) = self.read_sets();
            if !change(&mut sets, unreadable) {
                return Ok((sets, problems));
            }
            if unreadable {
                if Fingerprint::of(&file, MAX_BYTES) != seen {
                    continue;
                }
                crate::archive::Archive::new(&self.root).archive(SETS_FILE, None, Vec::new())?;
                seen = Fingerprint::of(&file, MAX_BYTES);
            }
            if files::replace_if_unchanged(&file, seen, MAX_BYTES, &sets.to_toml())? {
                sets.rebase();
                return Ok((sets, problems));
            }
        }
        bail!("{SETS_FILE} kept changing while it was saved (another app?); try again")
    }

    /// Saves what changed in `sets` since it was read or last saved onto
    /// `sets.toml` as it is now (the module's rules); the sets as written,
    /// with what other apps added. `sets`' base moves to it as it is, so
    /// the next save of it carries only later changes.
    pub fn merge_sets(&self, sets: &Sets) -> Result<Sets> {
        let (written, _) = self.update_sets(|disk, unreadable| {
            // Nothing there to merge onto: all of `sets`, as if new.
            *disk = if unreadable { sets.clone() } else { merge(sets, disk) };
            true
        })?;
        sets.rebase();
        Ok(written)
    }
}
