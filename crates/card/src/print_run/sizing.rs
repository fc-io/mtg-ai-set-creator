//! "Size runs for N boosters": the print runs a booster file needs to
//! fill exactly N boosters ([`plan`]), made or changed and generated, and
//! the boosters collated from them ([`size`]).
//!
//! Each slot needs N × its count copies of its rarity (the varying slots
//! their share of each rarity, as collation deals them out:
//! [`super::collate::plan_slots`]), split over the slot's runs in
//! proportion to the copies of that rarity on each run's sheet, so
//! commons A and B print as often per card. A run then prints as many
//! sheets as it takes, the last one cut short by `total` where a whole
//! sheet would be too many. A slot with no run gets one from the
//! matching template (rare sheet, uncommon sheet, commons A and B, basic
//! lands), added to `[sources]`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::boosters::{self, Class, Slot, apportion, odds, slot_counts};
use super::collate::sources_for;
use super::content::RunContent;
use super::{Folder, PrintSettings, Recipe, Run, SetCard, Template, edit, templates};

/// One run as sized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSize {
    pub stem: String,
    /// The copies the boosters take from it.
    pub need: u32,
    /// Copies on one of its sheets.
    pub per_sheet: u32,
    pub sheets: u32,
    /// 0: whole sheets; else the copies it stops after.
    pub total: u32,
    /// Made from this template (it had no file).
    pub new: Option<Template>,
}

/// What sizing does to a booster file's runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sizing {
    pub runs: Vec<RunSize>,
    /// Slots that got a new run: slot key and runs, for `[sources]`.
    pub sources: Vec<(String, Vec<String>)>,
    pub notes: Vec<String>,
}

/// A run's recipe for sizing: an existing file's, or a template's.
fn template_recipe(template: Template, name: &str) -> Recipe {
    let text = templates::run_text(name, template, 0, 1, &PrintSettings::default());
    Run::parse(&text).expect("a template parses").0.recipe
}

/// The template a slot with no run gets, and the runs' names.
fn templates_for(slot: Slot, commons: usize) -> Vec<Template> {
    match slot {
        Slot::RareOrMythic | Slot::Mythic => vec![Template::RareMythic],
        Slot::Uncommon => vec![Template::Uncommon],
        Slot::Common if commons >= 4 => vec![Template::CommonA, Template::CommonB],
        Slot::Common => vec![Template::Common],
        Slot::Land => vec![Template::BasicLands],
        _ => Vec::new(),
    }
}

/// The copies of `classes` on one sheet of `recipe`.
fn on_sheet(recipe: &Recipe, cards: &[SetCard], classes: &[Class]) -> u32 {
    super::runs::per_sheet(recipe, cards)
        .iter()
        .filter(|(ix, _)| classes.contains(&Class::of(&cards[*ix].card)))
        .map(|(_, n)| n)
        .sum()
}

/// Plans the runs for `n` boosters of `recipe`; `runs` are the set's
/// print runs' recipes by stem.
pub fn plan(recipe: &Recipe, n: u32, cards: &[SetCard], runs: &HashMap<String, Recipe>) -> Sizing {
    let mut sizing = Sizing::default();
    let mut recipe = recipe.clone();
    let mut runs = runs.clone();
    let mut new: HashMap<String, Template> = HashMap::new();
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let commons = cards.iter().filter(|c| Class::of(&c.card) == Class::Common).count();
    let basics = cards.iter().any(|c| Class::of(&c.card) == Class::Basic);
    for (slot, _) in slot_counts(&slots) {
        if slot.varies() || !sources_for(&recipe, slot).is_empty() {
            continue;
        }
        if slot == Slot::Land && !basics {
            // No basic lands: the land slot takes commons, from the common runs.
            let common = sources_for(&recipe, Slot::Common);
            if !common.is_empty() {
                sizing.notes.push("The set has no basic lands: the land slot takes a common.".into());
                recipe.sources.push((slot.key().to_string(), common.clone()));
                sizing.sources.push((slot.key().to_string(), common));
                continue;
            }
        }
        let made: Vec<String> = templates_for(slot, commons)
            .into_iter()
            .map(|template| {
                let stem = super::slug(template.name());
                if !runs.contains_key(&stem) {
                    runs.insert(stem.clone(), template_recipe(template, template.name()));
                    new.insert(stem.clone(), template);
                }
                stem
            })
            .collect();
        if made.is_empty() {
            sizing.notes.push(format!("No print run feeds the {} slot, and no template fits it.", slot.key()));
            continue;
        }
        recipe.sources.push((slot.key().to_string(), made.clone()));
        sizing.sources.push((slot.key().to_string(), made));
    }
    let mut need: Vec<(String, u32)> = Vec::new();
    let mut add = |stem: &str, k: u32| match need.iter_mut().find(|(s, _)| s == stem) {
        Some((_, n)) => *n += k,
        None => need.push((stem.to_string(), k)),
    };
    let mut notes = Vec::new();
    // `copies` of `classes` from the runs `from`, in proportion to each's sheet.
    let mut split = |copies: u32, from: &[String], classes: &[Class], what: &str| {
        if copies == 0 {
            return;
        }
        let weights: Vec<u32> =
            from.iter().map(|stem| runs.get(stem).map_or(0, |r| on_sheet(r, cards, classes))).collect();
        if weights.iter().all(|w| *w == 0) {
            notes.push(format!("The {what} slot's runs have no cards of its rarity: {copies} copies can't be sized."));
            return;
        }
        for (stem, k) in from.iter().zip(apportion(copies, &weights)) {
            add(stem, k);
        }
    };
    let foil = recipe.booster.foil_one_in;
    let foils = if foil > 0 && slots.contains(&Slot::Common) { (n + foil / 2) / foil } else { 0 };
    let guest_from = sources_for(&recipe, Slot::CommonOrGuest);
    let has_special = guest_from.iter().any(|s| runs.get(s).is_some_and(|r| on_sheet(r, cards, &[Class::Special]) > 0));
    for (slot, k) in slot_counts(&slots) {
        let from = sources_for(&recipe, slot);
        if !slot.varies() {
            let less = if slot == Slot::Common { foils } else { 0 };
            let land_basics = from.iter().any(|s| runs.get(s).is_some_and(|r| on_sheet(r, cards, &[Class::Basic]) > 0));
            let takes = if slot == Slot::Land && !land_basics { &[Class::Common][..] } else { slot.takes() };
            split(n * k as u32 - less, &from, takes, slot.key());
            continue;
        }
        let odds: Vec<(Class, u32)> =
            odds(slot).iter().copied().filter(|(c, _)| has_special || *c != Class::Special).collect();
        let counts = apportion(n, &odds.iter().map(|(_, s)| *s).collect::<Vec<_>>());
        for ((class, _), count) in odds.iter().zip(counts) {
            split(count * k as u32, &from, wanted(*class), slot.key());
        }
    }
    if foils > 0 {
        let from = sources_for(&recipe, Slot::FoilWildcard);
        let odds = odds(Slot::FoilWildcard);
        let counts = apportion(foils, &odds.iter().map(|(_, s)| *s).collect::<Vec<_>>());
        for ((class, _), count) in odds.iter().zip(counts) {
            split(count, &from, wanted(*class), "foil");
        }
    }
    let extras = &recipe.extras;
    if let Some(run) = &extras.lands_run {
        add(run, n * extras.basic_lands);
    }
    if let Some(run) = &extras.proxy_run {
        add(run, n * extras.proxies);
    }
    sizing.notes.extend(notes);
    for (stem, need) in need {
        let Some(run) = runs.get(&stem) else {
            sizing
                .notes
                .push(format!("No print run {}/{stem}.toml: make it, or take it out of [sources].", super::RUNS_DIR));
            continue;
        };
        let per_sheet: u32 = super::runs::per_sheet(run, cards).iter().map(|(_, n)| n).sum();
        if per_sheet == 0 {
            sizing.notes.push(format!("Print run {stem} has no cards on its sheet: it can't be sized."));
            continue;
        }
        let sheets = need.div_ceil(per_sheet).max(1);
        let total = if sheets * per_sheet == need { 0 } else { need };
        sizing.runs.push(RunSize { stem: stem.clone(), need, per_sheet, sheets, total, new: new.get(&stem).copied() });
    }
    sizing
}

/// The classes a varying slot takes once its rarity is decided.
fn wanted(class: Class) -> &'static [Class] {
    match class {
        Class::Rare => &[Class::Rare, Class::Mythic],
        Class::Mythic => &[Class::Mythic],
        Class::Uncommon => &[Class::Uncommon],
        Class::Common => &[Class::Common],
        Class::Special => &[Class::Special],
        Class::Basic => &[Class::Basic],
    }
}

/// What [`size`] makes: each run file's new text, the booster file's, and notes.
#[derive(Clone, Debug, Default)]
pub struct Sized {
    pub runs: Vec<(PathBuf, String)>,
    pub boosters: String,
    pub sizing: Sizing,
    pub notes: Vec<String>,
}

/// Sizes the runs of the booster file `text` (in the set at `root`) for
/// `n` boosters: each run made or changed and generated, the file's count
/// set to `n` (unless sealed), new runs added to `[sources]`, and the
/// boosters collated from the sized runs. Nothing is written.
pub fn size(root: &Path, text: &str, n: u32, cards: &[SetCard]) -> Result<Sized, String> {
    let runs = super::runs(root)
        .into_iter()
        .filter_map(|stem| Some((stem.clone(), std::fs::read_to_string(super::run_path(root, &stem)).ok()?)))
        .collect();
    size_with(root, text, n, cards, runs)
}

/// [`size`] with the set's run files given as texts by stem, instead of
/// read from `root` (which only places the paths): the agent sizes runs
/// it hasn't written yet.
pub fn size_with(
    root: &Path,
    text: &str,
    n: u32,
    cards: &[SetCard],
    runs: HashMap<String, String>,
) -> Result<Sized, String> {
    let (file, _) = Run::parse(text)?;
    if !file.recipe.kind.boosters() {
        return Err("only a booster file's runs can be sized".into());
    }
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut recipes: HashMap<String, Recipe> = HashMap::new();
    for (stem, text) in runs {
        if let Ok((run, _)) = Run::parse(&text)
            && !run.recipe.kind.boosters()
        {
            recipes.insert(stem.clone(), run.recipe);
            texts.insert(stem, text);
        }
    }
    let sizing = plan(&file.recipe, n, cards, &recipes);
    let mut out = Sized { sizing: sizing.clone(), notes: sizing.notes.clone(), ..Default::default() };
    for (ix, run) in sizing.runs.iter().enumerate() {
        let mut text = match (run.new, texts.get(&run.stem)) {
            (Some(_), _) | (None, None) => {
                let template = run.new.unwrap_or(Template::Custom);
                let seed = file.recipe.seed.wrapping_mul(31).wrapping_add(ix as u64 + 1) % 1_000_000;
                templates::run_text(template.name(), template, seed, 1, &PrintSettings::default())
            }
            (None, Some(text)) => text.clone(),
        };
        text = edit::set_value(&text, &["sheet", "sheets"], edit::int(run.sheets))?;
        text = edit::set_value(&text, &["sheet", "total"], edit::int(run.total))?;
        let (text, notes) = super::generate::generate_text_with(&text, cards, &|_, _| Err(String::new()))?;
        out.notes.extend(notes.into_iter().map(|note| format!("{}: {note}", run.stem)));
        texts.insert(run.stem.clone(), text.clone());
        out.runs.push((super::path(root, Folder::Runs, &run.stem), text));
    }
    let mut boosters = text.to_string();
    for (slot, runs) in &sizing.sources {
        boosters = edit::set_sources(&boosters, slot, runs)?;
    }
    if file.recipe.sealed.is_none() {
        boosters = edit::set_value(&boosters, &["booster", "count"], edit::int(n))?;
    }
    let read = |stem: &str, cards: &[SetCard]| -> Result<RunContent, String> {
        match texts.get(stem) {
            Some(text) => super::content::run_content(stem, text, cards),
            None => Err(format!("no print run {}/{stem}.toml", super::RUNS_DIR)),
        }
    };
    let (boosters, notes) = super::generate::generate_text_with(&boosters, cards, &read)?;
    out.notes.extend(notes);
    out.boosters = boosters;
    Ok(out)
}
