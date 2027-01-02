//! `sets.toml`: the sets Play Mode knows, each under the code its cards go
//! by in decks (`2 SWE:shock`), and the set last used for limited. Which
//! sets a collection draws from is the collection's ([`super::Collections`]); an older
//! file's `constructed = true` (the one shared constructed pool) is read
//! once, by the move to collections ([`super::Library::migrate_constructed`]),
//! and then left out.
//!
//! ```toml
//! limited = "SWE"
//!
//! [[set]]
//! code = "SWE"
//! name = "Swedish Folk Tales"
//! path = "/Users/ann/Documents/MTG Sets/Swedish Folk Tales"
//! in_limited = true
//!
//! [[set]]
//! code = "SWE2"
//! name = "Swedish Folk Tales (copy)"
//! path = "/Users/ann/Documents/MTG Sets/Swedish Folk Tales 2"
//! ```
//!
//! `in_limited` marks the sets a person added to Limited, whose tree lists
//! only those ([`Sets::set_in_limited`]). It sits with the set's code and
//! folder, so the set keeps its place there when it moves or is missing.
//!
//! The rules ([`Sets::register`], [`Sets::relink`]):
//!
//! - A code keeps naming its set. Once registered, a set stays in the file
//!   when it is no longer among the candidates, and its code never
//!   changes, not even when its own `set.toml` takes another code later
//!   ([`Registered::recoded`] says so; decks go on calling it by the old
//!   one).
//! - A set is recognized by its folder's canonical path only. A moved or
//!   renamed folder is a new set to [`Sets::register`]; [`Sets::relink`]
//!   points the old code at the new folder (and [`Sets::suggestions`]
//!   offers the likely pairs).
//! - A new set takes its own code when that is a valid code no other set
//!   has (ignoring case); else the code with a number added (`SWE2`,
//!   `SWE3`); a set without a usable code gets one from its name (the
//!   initials of several words, else its first three letters), else `SET`.
//! - A set whose folder is gone stays, marked missing
//!   ([`KnownSet::is_missing`]): its cards are left out of pools, so
//!   decks naming them show hints, never errors.
//! - Reading never fails hard: unknown fields are kept and written back,
//!   and an entry that doesn't read (a bad code, a relative path, a code or
//!   folder twice) is skipped, reported, and written back as it was.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::Library;
use super::merge::Base;
use crate::platform::canonical;
use crate::project;

/// The file, in the library.
pub const SETS_FILE: &str = "sets.toml";
pub(super) const MAX_BYTES: u64 = 1 << 20;
pub(super) const MAX_SETS: usize = 500;
const MAX_NAME: usize = 200;

const HEADER: &str = "# The sets Play Mode knows. A deck names a card of one as CODE:card, so a\n# code keeps naming its set: when a set moves, change its path (Play Mode can\n# relink it), not its code.\n";

fn is_false(on: &bool) -> bool {
    !on
}

/// A set Play Mode knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownSet {
    /// What decks call it: `SWE` in `2 SWE:shock`. Never changes.
    pub code: String,
    /// Its name as last seen, for showing.
    #[serde(default)]
    pub name: String,
    /// Its folder, absolute (canonical when registered).
    pub path: PathBuf,
    /// Whether it was added to Limited, whose tree lists only those.
    #[serde(default, skip_serializing_if = "is_false")]
    pub in_limited: bool,
    /// Fields this version doesn't know are kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl KnownSet {
    /// Whether its folder is no longer a set (it has no `set.toml`).
    pub fn is_missing(&self) -> bool {
        !self.path.join(project::SET_FILE).is_file()
    }

    /// "Swedish Folk Tales (SWE)", or the code alone.
    pub fn label(&self) -> String {
        match self.name.trim() {
            "" => self.code.clone(),
            name => format!("{name} ({})", self.code),
        }
    }
}

/// A set the caller knows of: from the Recent list, the editor's open set,
/// the Sample Set's copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub name: String,
    /// Its `set.toml` code; may be empty or invalid.
    pub code: String,
}

/// The most set codes a commit message lists ([`Registered::message`]).
pub const MAX_LISTED: usize = 10;

/// What [`Sets::register`] changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registered {
    /// The codes of the sets added.
    pub added: Vec<String>,
    /// Known sets whose name changed.
    pub renamed: Vec<String>,
    /// Known sets whose own code is now another: `(code here, its code)`.
    /// Not a change to `sets.toml`; decks keep the code here.
    pub recoded: Vec<(String, String)>,
    /// Candidates passed over, and why.
    pub skipped: Vec<String>,
}

impl Registered {
    /// Whether `sets.toml` needs saving.
    pub fn changed(&self) -> bool {
        !self.added.is_empty() || !self.renamed.is_empty()
    }

    /// What `now` has that `before` hadn't: the sets added, and those
    /// renamed. What a commit of `sets.toml` says it changed.
    pub fn between(before: &Sets, now: &Sets) -> Registered {
        let mut registered = Registered::default();
        for set in now.list() {
            match before.get(&set.code) {
                None => registered.added.push(set.code.clone()),
                Some(was) if was.name != set.name => registered.renamed.push(set.code.clone()),
                Some(_) => {}
            }
        }
        registered
    }

    /// A commit message: "Add sets SWE, NOR", "Rename set SWE"; more than
    /// [`MAX_LISTED`] by their number, "Add 150 sets: LEA, …, 3ED and 140 more".
    pub fn message(&self) -> String {
        let list = |verb: &str, codes: &[String]| match codes {
            [] => None,
            [one] => Some(format!("{verb} set {one}")),
            more if more.len() <= MAX_LISTED => Some(format!("{verb} sets {}", more.join(", "))),
            more => Some(format!(
                "{verb} {} sets: {} and {} more",
                more.len(),
                more[..MAX_LISTED].join(", "),
                more.len() - MAX_LISTED
            )),
        };
        let parts: Vec<String> =
            [list("Add", &self.added), list("Rename", &self.renamed)].into_iter().flatten().collect();
        match parts.as_slice() {
            [] => "Change the sets".to_owned(),
            [first, rest @ ..] => std::iter::once(first.clone())
                .chain(rest.iter().map(|part| super::lower_first(part)))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

/// A likely move ([`Sets::suggestions`]): the missing set `missing` may be
/// the set `found` now registered at `path` (the same name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub missing: String,
    pub found: String,
    pub path: PathBuf,
}

/// `sets.toml` read ([`Sets::parse`], [`Library::sets`]). Two are equal
/// when they hold the same sets and choices, whatever their bases.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sets {
    pub(super) sets: Vec<KnownSet>,
    pub(super) limited: Option<String>,
    /// Top-level fields this version doesn't know.
    pub(super) extra: toml::Table,
    /// `[[set]]` entries that didn't read, written back as they were.
    pub(super) rejected: Vec<toml::Value>,
    /// What these were read or last saved as, so that saving writes only
    /// what changed here ([`super::merge`]).
    pub(super) base: Base,
}

/// Whether `code` is a set code a deck line can carry: 1 to 16 ASCII
/// letters, digits, `_` or `-` ([`crate::decks::Line::parse`]'s rule).
pub(super) fn is_code(code: &str) -> bool {
    crate::decks::Line::parse(&format!("1 {code}:x")).is_ok_and(|line| line.set.as_deref() == Some(code))
}

/// An absolute path without `.` or `..` parts, as text.
fn plain_absolute(path: &Path) -> bool {
    path.is_absolute()
        && path.to_str().is_some()
        && path
            .components()
            .all(|part| matches!(part, Component::Prefix(_) | Component::RootDir | Component::Normal(_)))
}

/// Whether two folders are the same: canonically when both are there.
pub(super) fn same_place(a: &Path, b: &Path) -> bool {
    match (canonical(a), canonical(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn short_name(name: &str) -> String {
    let name = name.trim();
    name[..name.floor_char_boundary(MAX_NAME)].to_owned()
}

/// The code a new set wants: its own, cleaned, else one made from its name.
fn wanted_code(code: &str, name: &str) -> String {
    let clean: String =
        code.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).take(16).collect();
    if !clean.is_empty() {
        return clean;
    }
    let folded = crate::fold::fold(name);
    let words: Vec<&str> = folded.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let made: String = match words.as_slice() {
        [] => String::new(),
        [word] => word.chars().take(3).collect(),
        more => more.iter().filter_map(|w| w.chars().next()).take(3).collect(),
    };
    if made.is_empty() { "SET".to_owned() } else { made.to_ascii_uppercase() }
}

impl Sets {
    /// `sets.toml`'s text read, and what in it was skipped. Never fails:
    /// a file that isn't TOML reads as no sets.
    pub fn parse(text: &str) -> (Sets, Vec<String>) {
        let mut problems = Vec::new();
        let mut table: toml::Table = match text.parse() {
            Ok(table) => table,
            Err(err) => {
                let sets = Sets::default();
                sets.rebase();
                return (sets, vec![format!("{SETS_FILE} doesn't read: {err}")]);
            }
        };
        let mut sets = Sets::default();
        let (entries, limited) = (table.remove("set"), table.remove("limited"));
        sets.extra = table;
        match entries {
            None => {}
            Some(toml::Value::Array(items)) => {
                for (index, item) in items.into_iter().enumerate() {
                    if sets.sets.len() + sets.rejected.len() >= MAX_SETS {
                        problems.push(format!("{SETS_FILE}: more than {MAX_SETS} sets; the rest are left out"));
                        break;
                    }
                    match sets.check(item.clone()) {
                        Ok(set) => sets.sets.push(set),
                        Err(why) => {
                            problems.push(format!("{SETS_FILE}, set {}: {why}; skipped", index + 1));
                            sets.rejected.push(item);
                        }
                    }
                }
            }
            Some(_) => problems.push(format!("{SETS_FILE}: `set` isn't a list of sets; left out")),
        }
        match limited {
            None => {}
            Some(toml::Value::String(code)) if sets.get(&code).is_some() => sets.limited = Some(code),
            Some(other) => problems.push(format!("{SETS_FILE}: limited = {other} isn't a known set; left out")),
        }
        sets.rebase();
        (sets, problems)
    }

    /// One `[[set]]` entry, if it is a set these don't have yet.
    fn check(&self, item: toml::Value) -> Result<KnownSet, String> {
        let mut set: KnownSet = item.try_into().map_err(|err| format!("it isn't a set ({err})"))?;
        if !is_code(&set.code) {
            return Err(format!("\"{}\" isn't a set code (1 to 16 letters, digits, _ or -)", set.code));
        }
        if !plain_absolute(&set.path) {
            return Err(format!("\"{}\" isn't a full path to a folder", set.path.display()));
        }
        if let Some(other) = self.sets.iter().find(|other| other.code.eq_ignore_ascii_case(&set.code)) {
            return Err(format!("{} already has the code {}", other.label(), set.code));
        }
        // As written: registering stored them canonical.
        if let Some(other) = self.sets.iter().find(|other| other.path == set.path) {
            return Err(format!("its folder is already {}", other.label()));
        }
        set.name = short_name(&set.name);
        Ok(set)
    }

    /// The file's text: unknown fields and skipped entries as they were.
    pub fn to_toml(&self) -> String {
        let mut table = self.extra.clone();
        if let Some(code) = &self.limited {
            table.insert("limited".into(), toml::Value::String(code.clone()));
        }
        let mut list: Vec<toml::Value> = self.sets.iter().filter_map(|set| toml::Value::try_from(set).ok()).collect();
        list.extend(self.rejected.iter().cloned());
        if !list.is_empty() {
            table.insert("set".into(), toml::Value::Array(list));
        }
        format!("{HEADER}\n{}", toml::to_string_pretty(&table).unwrap_or_default())
    }

    /// Every known set, in the order they were registered.
    pub fn list(&self) -> &[KnownSet] {
        &self.sets
    }

    /// Every known set, to change their fields.
    pub(super) fn list_mut(&mut self) -> &mut [KnownSet] {
        &mut self.sets
    }

    /// The set with `code`, exactly as decks write it.
    pub fn get(&self, code: &str) -> Option<&KnownSet> {
        self.sets.iter().find(|set| set.code == code)
    }

    /// Check the origin, not the library alias or the card's printed name.
    pub fn original_card(&self, key: &str) -> bool {
        crate::decks::split_key(key)
            .and_then(|(code, _)| self.get(code))
            .is_some_and(|s| crate::magic_set::managed::is_original(&s.path))
    }

    fn get_mut(&mut self, code: &str) -> Option<&mut KnownSet> {
        self.sets.iter_mut().find(|set| set.code == code)
    }

    /// The sets with `codes` whose folders are there, as
    /// a pool reads them ([`super::Pool`]), in code order. Codes no set has
    /// are left out.
    pub fn roots_of(&self, codes: &[String]) -> Vec<(String, PathBuf)> {
        let mut sets: Vec<(String, PathBuf)> = self
            .sets
            .iter()
            .filter(|set| codes.contains(&set.code) && !set.is_missing())
            .map(|set| (set.code.clone(), set.path.clone()))
            .collect();
        sets.sort();
        sets
    }

    pub fn limited(&self) -> Option<&KnownSet> {
        self.limited.as_deref().and_then(|code| self.get(code))
    }

    /// Remembers the set used for limited (`None` forgets it); whether
    /// anything changed. An unknown code changes nothing.
    pub fn set_limited(&mut self, code: Option<&str>) -> bool {
        let code = match code {
            Some(code) if self.get(code).is_none() => return false,
            code => code.map(str::to_owned),
        };
        let changed = self.limited != code;
        self.limited = code;
        changed
    }

    /// The sets added to Limited, in the order they were registered.
    pub fn in_limited(&self) -> impl Iterator<Item = &KnownSet> {
        self.sets.iter().filter(|set| set.in_limited)
    }

    /// Adds the set `code` to Limited, or takes it out: only the list
    /// changes, never the set or its drafts. Whether anything changed; an
    /// unknown code changes nothing.
    pub fn set_in_limited(&mut self, code: &str, on: bool) -> bool {
        self.get_mut(code).is_some_and(|set| std::mem::replace(&mut set.in_limited, on) != on)
    }

    /// The folder of the set a game's card stem comes from: `~set/SWE/x`
    /// ([`crate::decks::stem_for`]) is SWE's. Its art paths are relative
    /// to that folder.
    pub fn root_of_stem(&self, stem: &str) -> Option<&Path> {
        let rest = stem.strip_prefix(crate::game::SYNTHETIC)?.strip_prefix("set/")?;
        let code = rest.split_once('/')?.0;
        self.get(code).map(|set| set.path.as_path())
    }

    /// Codes no new set may take: the known ones and those of skipped
    /// entries (which a person may fix by hand), ignoring case.
    fn taken(&self, code: &str) -> bool {
        self.sets.iter().any(|set| set.code.eq_ignore_ascii_case(code))
            || self
                .rejected
                .iter()
                .filter_map(|item| item.get("code")?.as_str())
                .any(|taken| taken.eq_ignore_ascii_case(code))
    }

    /// A code for a new set ([`wanted_code`], numbered when taken).
    fn free_code(&self, code: &str, name: &str) -> String {
        let base = wanted_code(code, name);
        if !self.taken(&base) {
            return base;
        }
        (2..)
            .map(|n: usize| {
                let n = n.to_string();
                format!("{}{n}", &base[..base.len().min(16 - n.len())])
            })
            .find(|code| !self.taken(code))
            .unwrap_or(base)
    }

    /// Adds the `candidates` not known yet, each under a code of its own,
    /// and takes in known sets' new names. Known sets that aren't among
    /// them stay. Save when [`Registered::changed`].
    pub fn register(&mut self, candidates: &[Candidate]) -> Registered {
        let mut out = Registered::default();
        for candidate in candidates {
            let shown = candidate.path.display();
            let Ok(path) = canonical(&candidate.path) else {
                out.skipped.push(format!("{shown} isn't there"));
                continue;
            };
            if !path.join(project::SET_FILE).is_file() || !plain_absolute(&path) {
                out.skipped.push(format!("{shown} isn't a set's folder"));
                continue;
            }
            crate::magic_set::managed::remember(&path);
            let name = short_name(&candidate.name);
            if let Some(set) = self.sets.iter_mut().find(|set| same_place(&set.path, &path)) {
                if !name.is_empty() && set.name != name {
                    set.name = name;
                    out.renamed.push(set.code.clone());
                }
                let own = candidate.code.trim();
                if !own.is_empty() && own != set.code {
                    out.recoded.push((set.code.clone(), own.to_owned()));
                }
                continue;
            }
            if self.sets.len() + self.rejected.len() >= MAX_SETS {
                out.skipped.push(format!("{shown}: Play Mode knows {MAX_SETS} sets already"));
                continue;
            }
            let code = self.free_code(&candidate.code, &name);
            out.added.push(code.clone());
            self.sets.push(KnownSet { code, name, path, in_limited: false, extra: BTreeMap::new() });
        }
        out
    }

    /// Points the set `code` at its folder's new place `path` (it moved,
    /// or was renamed). Another code registered for that folder meanwhile
    /// is folded into this one and dropped: its code, returned, no longer
    /// names a set, so decks naming it show hints.
    pub fn relink(&mut self, code: &str, path: &Path) -> Result<Option<String>> {
        ensure!(self.get(code).is_some(), "No set has the code {code}");
        let path = canonical(path).with_context(|| format!("{} isn't there", path.display()))?;
        if !path.join(project::SET_FILE).is_file() || !plain_absolute(&path) {
            bail!("{} isn't a set's folder", path.display());
        }
        let other = self.sets.iter().position(|set| set.code != code && same_place(&set.path, &path));
        let dropped = other.map(|index| self.sets.remove(index));
        let name = project::load_set(&path).map(|meta| short_name(&meta.name)).unwrap_or_default();
        let set = self.get_mut(code).context("No such set")?;
        if let Some(current) = crate::magic_set::managed::rules::Receipt::load(&set.path) {
            let other = crate::magic_set::managed::rules::Receipt::load(&path);
            ensure!(
                other.is_some_and(|r| r.set == current.set),
                "This code belongs to a verified Magic set. Verify the matching original before relinking."
            );
        }
        set.path = path;
        if !name.is_empty() {
            set.name = name;
        }
        set.in_limited |= dropped.as_ref().is_some_and(|dropped| dropped.in_limited);
        let Some(dropped) = dropped else { return Ok(None) };
        if self.limited.as_deref() == Some(dropped.code.as_str()) {
            self.limited = Some(code.to_owned());
        }
        Ok(Some(dropped.code))
    }

    /// Makes the sets whose folders `moved` says are another's the set at
    /// `to` (the app's copy of a folder it never opens): the first points
    /// at `to` under its own code ([`Self::relink`]) when no set is known
    /// there yet; any other is forgotten, the one at `to` taking its place
    /// in Limited. Whether that changed anything, and the codes forgotten
    /// (decks naming them show hints).
    pub fn fold_into(&mut self, moved: &dyn Fn(&Path) -> bool, to: &Path) -> Result<(bool, Vec<String>)> {
        let to = canonical(to).with_context(|| format!("{} isn't there", to.display()))?;
        ensure!(!moved(&to), "{} can't take its own place", to.display());
        let (mut changed, mut forgotten) = (false, Vec::new());
        while let Some(code) = self.sets.iter().find(|set| moved(&set.path)).map(|set| set.code.clone()) {
            changed = true;
            let Some(kept) = self.sets.iter().find(|set| same_place(&set.path, &to)).map(|set| set.code.clone()) else {
                self.relink(&code, &to)?;
                continue;
            };
            let limited = self.limited.as_deref() == Some(code.as_str());
            let gone = self.forget(&code).context("No such set")?;
            self.get_mut(&kept).context("No such set")?.in_limited |= gone.in_limited;
            if limited {
                self.limited = Some(kept);
            }
            forgotten.push(code);
        }
        Ok((changed, forgotten))
    }

    /// Forgets the set `code` (a person removing it): decks naming it show
    /// hints, and a later set may take the code.
    pub fn forget(&mut self, code: &str) -> Option<KnownSet> {
        let index = self.sets.iter().position(|set| set.code == code)?;
        if self.limited.as_deref() == Some(code) {
            self.limited = None;
        }
        Some(self.sets.remove(index))
    }

    /// Missing sets that may have moved: each with a set that is there
    /// under the same name, to offer [`Self::relink`].
    pub fn suggestions(&self) -> Vec<Suggestion> {
        let present: Vec<&KnownSet> = self.sets.iter().filter(|set| !set.is_missing()).collect();
        self.sets
            .iter()
            .filter(|set| !set.name.trim().is_empty() && set.is_missing())
            .flat_map(|missing| {
                present.iter().filter(|found| found.name.trim().eq_ignore_ascii_case(missing.name.trim())).map(
                    |found| Suggestion {
                        missing: missing.code.clone(),
                        found: found.code.clone(),
                        path: found.path.clone(),
                    },
                )
            })
            .collect()
    }
}

/// `sets.toml`'s text, if it is a file of a sane size.
pub(super) fn read_bounded(file: &Path) -> Result<String> {
    let meta = file.symlink_metadata()?;
    ensure!(meta.is_file() && meta.len() <= MAX_BYTES, "{SETS_FILE} is not a file of at most 1 MiB");
    let mut bytes = Vec::new();
    std::fs::File::open(file)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "{SETS_FILE} is larger than 1 MiB");
    Ok(String::from_utf8(bytes)?)
}

impl Library {
    /// The sets Play Mode knows, and what in `sets.toml` was skipped
    /// (shown to the person, never an error).
    pub fn sets(&self) -> (Sets, Vec<String>) {
        let (_, sets, problems, _) = self.read_sets();
        (sets, problems)
    }

    /// Saves what changed in `sets` since it was read or last saved onto
    /// `sets.toml` as it is now, keeping what another app saved meanwhile
    /// ([`Self::merge_sets`], [`super::merge`]). A file there that doesn't
    /// read at all is moved to the library's archive first, so a hand edit
    /// gone wrong isn't lost.
    pub fn save_sets(&self, sets: &Sets) -> Result<()> {
        self.merge_sets(sets).map(|_| ())
    }

    /// [`Self::save_sets`], committed with `message`.
    pub fn save_sets_and_commit(&self, sets: &Sets, message: &str) -> Result<()> {
        self.save_sets(sets)?;
        self.record(message, &[SETS_FILE.to_owned()]);
        Ok(())
    }

    /// [`Sets::fold_into`] on `sets.toml` as it is now, committed with
    /// `message` when it changed it. The codes forgotten.
    pub fn fold_sets_into(&self, moved: &dyn Fn(&Path) -> bool, to: &Path, message: &str) -> Result<Vec<String>> {
        let (mut changed, mut forgotten, mut failed) = (false, Vec::new(), None);
        self.update_sets(|sets, _| match sets.fold_into(moved, to) {
            Ok((did, codes)) => {
                (changed, forgotten) = (did, codes);
                did
            }
            Err(err) => {
                failed = Some(err);
                false
            }
        })?;
        if let Some(err) = failed {
            return Err(err);
        }
        if changed {
            self.record(message, &[SETS_FILE.to_owned()]);
        }
        Ok(forgotten)
    }

    /// Registers `candidates` ([`Sets::register`]) in `sets.toml` as it is
    /// now, saving and committing when that changed it: what Play Mode
    /// does as it opens. Registering runs again on a fresh read when
    /// another app saved the file meanwhile. The sets, what changed, and
    /// what `sets.toml` skipped.
    pub fn register(&self, candidates: &[Candidate]) -> Result<(Sets, Registered, Vec<String>)> {
        let (sets, registered, problems) = self.register_uncommitted(candidates)?;
        if registered.changed() {
            self.record(&registered.message(), &[SETS_FILE.to_owned()]);
        }
        Ok((sets, registered, problems))
    }

    /// [`Self::register`] without its commit: `sets.toml` saved, and left
    /// for [`Self::commit_sets`] to commit, with other registrations since
    /// (the sets an import brings, one after another).
    pub fn register_uncommitted(&self, candidates: &[Candidate]) -> Result<(Sets, Registered, Vec<String>)> {
        let mut registered = Registered::default();
        let (sets, problems) = self.update_sets(|sets, _| {
            registered = sets.register(candidates);
            registered.changed()
        })?;
        Ok((sets, registered, problems))
    }

    /// Commits `sets.toml` alone, if it changed since its last commit, saying
    /// what changed in it ([`Self::sets_message`]): the registrations
    /// [`Self::register_uncommitted`] left, in one commit. Its id, or `None`.
    pub fn commit_sets(&self) -> Result<Option<String>> {
        let history = self.history()?;
        if !history.changed_files()?.iter().any(|file| file == SETS_FILE) {
            return Ok(None);
        }
        self.commit_own(&self.sets_message(), &[SETS_FILE.to_owned()], self.mark.as_ref())
    }

    /// What changed in `sets.toml` since its last commit, as a commit
    /// message: "Add sets SWE, NOR"; "Change the sets" when no set was
    /// added or renamed.
    pub(super) fn sets_message(&self) -> String {
        let before = self.history().and_then(|history| history.file_at("HEAD", SETS_FILE)).ok().flatten();
        let before = Sets::parse(&String::from_utf8_lossy(&before.unwrap_or_default())).0;
        Registered::between(&before, &self.sets().0).message()
    }
}
