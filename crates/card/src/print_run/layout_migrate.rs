//! Moving a set's print runs from before boosters were collated from
//! print runs (`print/<run>.toml`) to `print runs/` and `boosters/`
//! (`docs/print-runs.md`, "Migration"):
//!
//! - playset, pool and proxies → a print run (templates all, cube and
//!   custom), printing the same cards in the same order (its generated
//!   print kept);
//! - booster kinds and sealed → a booster file, keeping its boosters,
//!   and print runs holding exactly the copies those boosters use, by
//!   rarity (`<run>-rares`, `-uncommons`, `-commons`, `-special`,
//!   `-lands`), so nothing is left over or short. A run never generated,
//!   or out of date, is collated afresh from runs sized for its boosters
//!   instead, and says so.
//!
//! The old files go to the archive (`.mtg/archive/`), restorable from
//! File ▸ Archive…; an empty `print/` goes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use toml_edit::Value;

use super::boosters::Class;
use super::legacy::{self, OldRun};
use super::{Folder, Generated, Group, PrintSettings, Run, SetCard, Template, content_hash, edit, templates};

/// The folder of print runs before boosters were collated from them.
pub const LEGACY_DIR: &str = "print";

/// What [`migrate`] did.
#[derive(Clone, Debug, Default)]
pub struct Migrated {
    /// Files written, in order.
    pub written: Vec<PathBuf>,
    /// Old files archived, relative to the set.
    pub archived: Vec<String>,
    pub notes: Vec<String>,
}

/// The old run files of the set at `root`, by stem.
fn old_stems(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(LEGACY_DIR)) else { return Vec::new() };
    let mut stems: Vec<String> = entries
        .filter_map(|e| {
            let path = e.ok()?.path();
            (path.extension()? == "toml").then(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))?
        })
        .collect();
    stems.sort();
    stems
}

/// Whether the set at `root` has old print runs to move.
pub fn needed(root: &Path) -> bool {
    !old_stems(root).is_empty()
}

/// One file the migration writes: where, and its text.
#[derive(Clone, Debug)]
pub struct NewFile {
    pub folder: Folder,
    pub stem: String,
    pub text: String,
}

/// The new files for the old run `stem` (its text `text`), with the set's
/// `cards`, and what to tell. `taken` are stems already used per folder.
pub fn convert(
    stem: &str,
    text: &str,
    cards: &[SetCard],
    taken: &mut HashMap<Folder, Vec<String>>,
) -> Result<(Vec<NewFile>, Vec<String>), String> {
    let old = legacy::parse(text).ok_or_else(|| format!("{LEGACY_DIR}/{stem}.toml isn't an old print run"))?;
    let mut free = |folder: Folder, base: &str| {
        let used = taken.entry(folder).or_default();
        let stem = (1..)
            .map(|n| if n == 1 { base.to_string() } else { format!("{base}-{n}") })
            .find(|s| !used.contains(s))
            .expect("a free stem");
        used.push(stem.clone());
        stem
    };
    let print = old.print.clone().unwrap_or_else(|| templates::print_table(&PrintSettings::default(), old.boosters()));
    let name = if old.name.is_empty() { stem.to_string() } else { old.name.clone() };
    if !old.boosters() {
        let text = run_file(&old, &name, &print)?;
        return Ok((vec![NewFile { folder: Folder::Runs, stem: free(Folder::Runs, stem), text }], Vec::new()));
    }
    let mut notes = Vec::new();
    if old.mythics_excluded {
        notes.push(format!("{name}: mythics = \"exclude\" is gone; leave mythics off the rare run instead."));
    }
    let booster_stem = free(Folder::Boosters, stem);
    let kind = old.booster_kind();
    let mut boosters = templates::booster_text(&name, kind, old.seed, Some(old.count), &[], &PrintSettings::default());
    boosters = replace_table(&boosters, "print", &print)?;
    if let Some(extras) = &old.extras {
        boosters = replace_table(&boosters, "extras", extras)?;
    }
    if old.foil_one_in > 0 {
        boosters = edit::set_value(&boosters, &["booster", "foil_one_in"], edit::int(old.foil_one_in))?;
    }
    if old.special_slot {
        boosters = edit::set_value(&boosters, &["booster", "special_slot"], true)?;
    }
    if !old.slots.is_empty() {
        boosters = edit::set_value(&boosters, &["booster", "slots"], edit::strings(&old.slots))?;
    }
    if let Some((players, each, _)) = old.sealed {
        boosters = edit::set_value(&boosters, &["sealed", "players"], edit::int(players))?;
        boosters = edit::set_value(&boosters, &["sealed", "boosters"], edit::int(each))?;
    }
    let generated = old.generated.as_ref().filter(|g| old.fresh && !g.groups.is_empty());
    let Some(generated) = generated else {
        notes.push(format!(
            "{name}: wasn't generated (or was out of date), so its boosters are collated afresh from print runs sized for them."
        ));
        return Ok((vec![NewFile { folder: Folder::Boosters, stem: booster_stem, text: boosters }], notes));
    };
    // The copies the boosters use, by class, in the boosters' order.
    let class_of: HashMap<&str, Class> = cards.iter().map(|c| (c.name.as_str(), Class::of(&c.card))).collect();
    let extras = super::Run::parse(&boosters).map(|(run, _)| run.recipe.extras).unwrap_or_default();
    let mut piles: Vec<(Class, Vec<(String, u32)>)> = Vec::new();
    let mut skipped = 0;
    for line in generated.groups.iter().flat_map(|g| g.cards.iter()) {
        if line.extra.is_some() && !(line.extra == Some(super::Extra::Land) && extras.lands_run.is_some()) {
            continue;
        }
        let Some(&class) = class_of.get(line.card.as_str()) else {
            skipped += line.count;
            continue;
        };
        let class = if class == Class::Mythic { Class::Rare } else { class };
        let pile = match piles.iter_mut().find(|(c, _)| *c == class) {
            Some((_, pile)) => pile,
            None => {
                piles.push((class, Vec::new()));
                &mut piles.last_mut().expect("just pushed").1
            }
        };
        match pile.iter_mut().find(|(card, _)| *card == line.card) {
            Some((_, n)) => *n += line.count,
            None => pile.push((line.card.clone(), line.count)),
        }
    }
    if skipped > 0 {
        notes.push(format!("{name}: {skipped} copies of cards not in the set are in no print run."));
    }
    piles.sort_by_key(|(class, _)| *class);
    let mut files = Vec::new();
    let mut sources: Vec<(String, Vec<String>)> = Vec::new();
    let mut hashes = Vec::new();
    for (class, pile) in piles {
        let (suffix, template, label) = match class {
            Class::Rare | Class::Mythic => ("rares", Template::RareMythic, "rares and mythics"),
            Class::Uncommon => ("uncommons", Template::Uncommon, "uncommons"),
            Class::Common => ("commons", Template::Common, "commons"),
            Class::Special => ("special", Template::Custom, "special cards"),
            Class::Basic => ("lands", Template::BasicLands, "basic lands"),
        };
        let run_stem = free(Folder::Runs, &format!("{booster_stem}-{suffix}"));
        let title = format!("{name}: {label}");
        let mut text = templates::run_text(&title, template, old.seed, 1, &PrintSettings::default());
        for key in super::PoolCounts::KEYS {
            text = edit::set_value(&text, &["sheet", key], edit::int(0u32))?;
        }
        for (card, n) in &pile {
            text = edit::set_value(&text, &["counts", card.as_str()], edit::int(*n))?;
        }
        let (text, _) = super::generate::generate_text_with(&text, cards, &|_, _| Err(String::new()))?;
        let (run, _) = Run::parse(&text)?;
        hashes.push((run_stem.clone(), content_hash(run.generated.as_ref().expect("just generated"))));
        let keys: &[&str] = match class {
            Class::Rare | Class::Mythic => &["rare"],
            Class::Uncommon => &["uncommon"],
            Class::Common => &["common"],
            Class::Special if old.special_slot => &["special"],
            Class::Special => &["special", "guest"],
            Class::Basic => &["land"],
        };
        for key in keys {
            match sources.iter_mut().find(|(k, _)| k == key) {
                Some((_, runs)) => runs.push(run_stem.clone()),
                None => sources.push((key.to_string(), vec![run_stem.clone()])),
            }
        }
        files.push(NewFile { folder: Folder::Runs, stem: run_stem, text });
    }
    // The guest slot takes commons too.
    if let Some(ix) = sources.iter().position(|(k, _)| k == "guest")
        && let Some(commons) = sources.iter().find(|(k, _)| k == "common").map(|(_, r)| r.clone())
    {
        sources[ix].1.splice(0..0, commons);
    }
    for (slot, runs) in &sources {
        boosters = edit::set_sources(&boosters, slot, runs)?;
    }
    let (file, _) = Run::parse(&boosters)?;
    let kept = Generated {
        recipe: file.hash.clone(),
        edited: generated.edited,
        runs: hashes,
        groups: generated.groups.iter().map(|g| Group { label: g.label.clone(), cards: g.cards.clone() }).collect(),
    };
    let boosters = edit::set_generated(&boosters, &kept)?;
    files.insert(0, NewFile { folder: Folder::Boosters, stem: booster_stem, text: boosters });
    Ok((files, notes))
}

/// `text` with the values of its `[key]` table replaced by those of
/// `table` (TOML text): the table stays where it is, with its comments.
fn replace_table(text: &str, key: &str, table: &str) -> Result<String, String> {
    let new: toml_edit::DocumentMut = table.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let Some(values) = new.get(key).and_then(toml_edit::Item::as_table_like) else { return Ok(text.to_string()) };
    let mut text = text.to_string();
    for (k, item) in values.iter() {
        if let Some(value) = item.as_value() {
            let mut value = value.clone();
            value.decor_mut().clear();
            text = edit::set_value(&text, &[key, k], value)?;
        }
    }
    Ok(text)
}

/// A playset, pool or proxies run as a print run, its generated print kept.
fn run_file(old: &OldRun, name: &str, print: &str) -> Result<String, String> {
    let (template, order) = match old.kind.as_str() {
        "playset" => (Template::All, if old.playset_order == "rarity" { "rarity" } else { "name" }),
        "pool" => (Template::Cube, if old.pool_order == "rarity" { "rarity" } else { "sheets" }),
        _ if old.proxies_all > 0 => (Template::All, "name"),
        _ => (Template::Custom, if old.proxies_order == "sheets" { "sheets" } else { "list" }),
    };
    let mut text = templates::run_text(name, template, old.seed, 1, &PrintSettings::default());
    text = replace_table(&text, "print", print)?;
    let copies = match old.kind.as_str() {
        "playset" => {
            let n = old.playset_copies;
            super::PoolCounts { mythic: n, rare: n, uncommon: n, common: n, special: n, basic_land: old.playset_lands }
        }
        "pool" => old.pool,
        _ if old.proxies_all > 0 => {
            let n = old.proxies_all;
            super::PoolCounts { mythic: n, rare: n, uncommon: n, common: n, special: n, basic_land: 0 }
        }
        _ => super::PoolCounts::NONE,
    };
    for key in super::PoolCounts::KEYS {
        text = edit::set_value(&text, &["sheet", key], edit::int(copies.get(key)))?;
    }
    text = edit::set_value(&text, &["sheet", "order"], Value::from(order))?;
    if old.kind == "proxies" && old.proxies_all == 0 {
        text = edit::set_value(&text, &["sheet", "cards"], edit::strings(&old.proxies_cards))?;
    }
    if !old.exclude.is_empty() {
        text = edit::set_value(&text, &["exclude"], edit::strings(&old.exclude))?;
    }
    for (card, n) in &old.counts {
        text = edit::set_value(&text, &["counts", card.as_str()], edit::int(*n))?;
    }
    if let Some(generated) = &old.generated {
        let (run, _) = Run::parse(&text)?;
        let kept = Generated {
            // An out-of-date run stays out of date.
            recipe: if old.fresh { run.hash.clone() } else { generated.recipe.clone() },
            edited: generated.edited,
            runs: Vec::new(),
            groups: generated.groups.clone(),
        };
        text = edit::set_generated(&text, &kept)?;
    }
    Ok(text)
}

/// Moves the set at `root`'s old print runs to the new layout if
/// [`needed`]: writes the new files (booster files not generated before
/// are sized for their boosters and collated), archives the old ones.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    if !needed(root) {
        return Ok(None);
    }
    let cards = super::generate::set_cards(root);
    let mut taken: HashMap<Folder, Vec<String>> = HashMap::new();
    for folder in [Folder::Runs, Folder::Boosters] {
        taken.insert(folder, super::stems(root, folder));
    }
    let mut migrated = Migrated::default();
    let mut regenerate = Vec::new();
    for stem in old_stems(root) {
        let rel = format!("{LEGACY_DIR}/{stem}.toml");
        crate::links::check_take(&root.join(&rel))?;
        let text = std::fs::read_to_string(root.join(&rel))?;
        let (files, notes) = match convert(&stem, &text, &cards, &mut taken) {
            Ok(done) => done,
            Err(err) => {
                migrated.notes.push(format!("{err}: left as it is"));
                continue;
            }
        };
        migrated.notes.extend(notes);
        for file in files {
            let path = super::path(root, file.folder, &file.stem);
            crate::links::create_dir_all(&super::dir(root, file.folder))?;
            crate::project::atomic_write(&path, &file.text)?;
            let generated = Run::parse(&file.text).is_ok_and(|(run, _)| run.generated.is_some());
            if file.folder == Folder::Boosters && !generated {
                regenerate.push(path.clone());
            }
            migrated.written.push(path);
        }
        crate::archive::Archive::new(root).archive(&rel, None, Vec::new())?;
        migrated.archived.push(rel);
    }
    // Boosters with nothing to keep: runs sized for them, then collated.
    for path in regenerate {
        crate::links::check_take(&path)?;
        let text = std::fs::read_to_string(&path)?;
        let (file, _) = Run::parse(&text).map_err(anyhow::Error::msg)?;
        let n = file.recipe.booster_count().unwrap_or(super::DEFAULT_BOOSTERS);
        let sized = super::sizing::size(root, &text, n, &cards).map_err(anyhow::Error::msg)?;
        for (run, text) in &sized.runs {
            crate::links::create_dir_all(&super::dir(root, Folder::Runs))?;
            crate::project::atomic_write(run, text)?;
            if !migrated.written.contains(run) {
                migrated.written.push(run.clone());
            }
        }
        crate::project::atomic_write(&path, &sized.boosters)?;
    }
    let dir = root.join(LEGACY_DIR);
    if std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_none()) {
        crate::links::remove_dir(&dir).ok();
    }
    Ok(Some(migrated))
}
