//! The set's goals and its own settings changed by an answer: `set_goals`
//! writes `goals.toml` by the Goals page's edits (`card::targets_edit`),
//! `update_set` the lines of `set.toml` its Preview edits
//! (`card::set_edit`): only the lines asked about change, comments and all
//! else kept. Not the app's settings, keys or sharing, which are a person's.

use anyhow::{Context as _, anyhow, bail, ensure};
use card::goals::GOALS_FILE;
use card::project::SET_FILE;
use card::set_edit::{self, ArchetypeField, SetField};
use card::stats::CardType;
use card::targets::{COLOR_KEYS, RARITY_KEYS, Targets};
use card::targets_edit::{self, Goal, GoalEdit};
use serde_json::{Map, Value};

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The action types.
pub const TYPES: [&str; 2] = ["set_goals", "update_set"];

/// How the title of such a change starts.
pub const TITLE: &str = "The set's ";

/// Whether `file` (relative to the set) is one of the two.
pub fn is_settings(file: &str) -> bool {
    [GOALS_FILE, SET_FILE].contains(&file)
}

/// Reads the action and adds it to `actions` as the file's new text; a later
/// one on the same file builds on the earlier. What the person should know
/// beside the change goes in `said`.
pub fn add(
    context: &AgentContext,
    kind: &str,
    action: &Value,
    actions: &mut Vec<AgentAction>,
    said: &mut Vec<String>,
) -> anyhow::Result<()> {
    // An older set has its goals in set.toml.
    let own_goals = context.root.join(GOALS_FILE).is_file() || !card::goals::needs_migration(&context.root);
    let file = if kind == "set_goals" && own_goals { GOALS_FILE } else { SET_FILE };
    let path = context.root.join(file);
    let title = format!("{TITLE}{}", if file == GOALS_FILE { "goals" } else { "name and more" });
    let earlier =
        actions.iter().position(|action| matches!(action, AgentAction::PrintFiles(change) if change.title == title));
    let disk = match (super::linked::read_to_change(&path)?, file) {
        (text, GOALS_FILE) if text.trim().is_empty() => card::goals::template(),
        (text, _) => text,
    };
    let (old, mut summary) = match earlier.map(|ix| &actions[ix]) {
        Some(AgentAction::PrintFiles(change)) => {
            (change.writes[0].1.clone().unwrap_or_default(), change.summary.clone())
        }
        _ => (disk.clone(), Vec::new()),
    };
    let fields = action.as_object().context("the action isn't a table")?;
    let new = match kind {
        "set_goals" => goals(&old, file, fields, &mut summary)?,
        _ => settings(context, &old, fields, &mut summary, said)?,
    };
    ensure!(!summary.is_empty(), "nothing to change was given");
    if new == old {
        return Ok(());
    }
    let change = AgentAction::PrintFiles(PrintChange { title, summary, writes: vec![(path, Some(new))] });
    match earlier {
        Some(ix) => actions[ix] = change,
        None => actions.push(change),
    }
    Ok(())
}

fn number(name: &str, value: &Value) -> anyhow::Result<u32> {
    let n = value.as_u64().or_else(|| value.as_str()?.trim().trim_end_matches('%').parse().ok());
    n.and_then(|n| u32::try_from(n).ok()).with_context(|| format!("{name}: {value} isn't a whole number"))
}

fn table<'v>(name: &str, value: &'v Value) -> anyhow::Result<&'v Map<String, Value>> {
    value.as_object().with_context(|| format!("{name} isn't a table such as {{\"common\": 101}}"))
}

fn color(name: &str) -> anyhow::Result<usize> {
    let own = name.to_lowercase();
    let known = || COLOR_KEYS.map(|keys| keys[1]).join(", ");
    COLOR_KEYS
        .iter()
        .position(|keys| keys.contains(&own.as_str()))
        .ok_or_else(|| anyhow!("no color {name} ({})", known()))
}

fn mana_value(name: &str, most: usize) -> anyhow::Result<usize> {
    let n = name.trim_end_matches('+').parse::<usize>().ok().filter(|n| *n <= most);
    n.with_context(|| format!("the mana value {name} isn't 0 to {most}"))
}

/// A goal by its name in `reset`.
fn goal(name: &str) -> anyhow::Result<Goal> {
    let own = name.to_lowercase();
    if let Some(ix) = RARITY_KEYS.iter().position(|key| *key == own) {
        return Ok(Goal::Rarity(ix));
    }
    if let Some(ix) = CardType::ALL.iter().position(|kind| kind.key() == own) {
        return Ok(Goal::Type(ix));
    }
    Ok(match own.as_str() {
        "size" => Goal::Size,
        "curve" => Goal::Curve(0),
        "creature_share" => Goal::CreatureShare,
        _ => Goal::Color(color(name).map_err(|_| anyhow!("there is no goal {name}"))?),
    })
}

/// The goals in the text of `goals.toml`, or of an older set's `set.toml`.
struct Goals<'a> {
    text: String,
    file: &'a str,
    summary: &'a mut Vec<String>,
}

impl Goals<'_> {
    fn resolved(&self) -> anyhow::Result<card::targets::Resolved> {
        let targets: Targets = match self.file {
            GOALS_FILE => card::goals::from_toml(&self.text)?,
            _ => card::SetMeta::from_toml(&self.text)?.targets.unwrap_or_default(),
        };
        Ok(targets.resolve())
    }

    fn edit(&mut self, edit: &GoalEdit) -> anyhow::Result<()> {
        let apply = if self.file == GOALS_FILE { targets_edit::apply_goals } else { targets_edit::apply };
        let new = apply(&self.text, edit, &self.resolved()?).map_err(|err| anyhow!("{}: {err}", self.file))?;
        self.text = new;
        Ok(())
    }

    /// Sets one goal: "common: 100 → 101".
    fn set(&mut self, name: &str, goal: Goal, value: &Value) -> anyhow::Result<()> {
        let n = number(name, value)?;
        let range = goal.range();
        ensure!(range.contains(&n), "{name} is {} to {}", range.start(), range.end());
        let before = goal.value(&self.resolved()?);
        self.edit(&goal.set(n))?;
        self.summary.push(format!("{name}: {before} → {}", goal.value(&self.resolved()?)));
        Ok(())
    }

    fn preset(&mut self, value: &Value) -> anyhow::Result<()> {
        let name = value.as_str().context("preset isn't a set's name")?;
        let preset = card::presets::find(name).with_context(|| {
            let known: Vec<&str> = card::presets::all().iter().map(|preset| preset.id.as_str()).collect();
            format!("there are no goals of {name} (there are: {})", known.join(", "))
        })?;
        let before = self.resolved()?;
        self.edit(&GoalEdit::Preset(preset.id.clone()))?;
        let own = if before.custom { "; the goals set by hand are gone" } else { "" };
        let was = &before.preset.name;
        self.summary.push(format!("based on {} ({} cards), before on {was}{own}", preset.name, preset.size));
        Ok(())
    }
}

/// `old` (the goals in `file`) with `fields` set, a line for each in `summary`.
fn goals(old: &str, file: &str, fields: &Map<String, Value>, summary: &mut Vec<String>) -> anyhow::Result<String> {
    // What the others start from comes first.
    const ORDER: [&str; 8] =
        ["preset", "size", "rarities", "colors", "types", "creature_share", "curve", "common_curve"];
    for key in fields.keys().filter(|key| !["type", "reset"].contains(&key.as_str())) {
        ensure!(ORDER.contains(&key.as_str()), "there is no goal {key} ({}, reset)", ORDER.join(", "));
    }
    let mut goals = Goals { text: old.to_owned(), file, summary };
    for (key, value) in ORDER.iter().filter_map(|key| Some((*key, fields.get(*key)?))) {
        match key {
            "preset" => goals.preset(value)?,
            "size" => goals.set("size", Goal::Size, value)?,
            "creature_share" => goals.set("creatures among commons, %", Goal::CreatureShare, value)?,
            "rarities" => {
                for (name, value) in table(key, value)? {
                    let ix = RARITY_KEYS.iter().position(|own| name.to_lowercase().trim_end_matches('s') == *own);
                    let ix = ix.with_context(|| format!("no rarity {name} ({})", RARITY_KEYS.join(", ")))?;
                    goals.set(name, Goal::Rarity(ix), value)?;
                }
            }
            "colors" => {
                for (name, value) in table(key, value)? {
                    goals.set(name, Goal::Color(color(name)?), value)?;
                }
            }
            "types" => {
                for (name, value) in table(key, value)? {
                    let ix = CardType::ALL.iter().position(|kind| kind.key() == name.to_lowercase());
                    let known = || CardType::ALL.map(CardType::key).join(", ");
                    let ix = ix.with_context(|| format!("no card type {name} ({})", known()))?;
                    goals.set(name, Goal::Type(ix), value)?;
                }
            }
            "curve" => {
                for (name, value) in table(key, value)? {
                    let at = mana_value(name, card::stats::CURVE_MAX)?;
                    goals.set(&format!("mana value {name}"), Goal::Curve(at), value)?;
                }
            }
            _ => {
                for (name, row) in table(key, value)? {
                    let ix = color(name)?;
                    ensure!(ix < 5, "common_curve is by white, blue, black, red and green");
                    for (at, value) in table(name, row)? {
                        let goal = Goal::CommonCurve(ix, mana_value(at, card::stats::CURVE_MAX - 1)?);
                        goals.set(&format!("{name} commons of mana value {at}"), goal, value)?;
                    }
                }
            }
        }
    }
    for name in super::tools::names(fields.get("reset")) {
        let goal = goal(&name)?;
        goals.edit(&GoalEdit::Reset(goal))?;
        let now = goals.resolved()?;
        goals.summary.push(format!("{name}: back to {}'s, {}", now.preset.name, goal.value(&now)));
    }
    Ok(goals.text)
}

/// `old` (`set.toml`) with `fields` set, a line for each in `summary`.
fn settings(
    context: &AgentContext,
    old: &str,
    fields: &Map<String, Value>,
    summary: &mut Vec<String>,
    said: &mut Vec<String>,
) -> anyhow::Result<String> {
    let mut text = old.to_owned();
    for (key, value) in fields.iter().filter(|(key, _)| *key != "type") {
        if key == "archetypes" || key == "remove_archetypes" {
            continue;
        }
        let field = SetField::ALL.into_iter().find(|field| field.key() == key);
        // The symbol is a file, picked in set.toml's Preview.
        let field = field.filter(|field| *field != SetField::Symbol).with_context(|| {
            format!(
                "{key} isn't a setting the agent changes (name, code, description, art_style, copyright, language, \
                 archetypes, remove_archetypes)"
            )
        })?;
        let value = match value {
            Value::Null => "",
            value => value.as_str().with_context(|| format!("{key} isn't text"))?.trim(),
        };
        match field {
            SetField::Name | SetField::Code => ensure!(!value.is_empty(), "the set needs a {key}"),
            SetField::ArtStyle if !value.is_empty() => {
                let known = card::art_styles::find(&context.root, value).is_some();
                ensure!(known, "the set has no art style {value}: make it first, or give one of the request's ids");
            }
            _ => {}
        }
        let before = value_of(&text, key);
        if before == value {
            continue;
        }
        text = set_edit::with_field(&text, field, value)?;
        summary.push(format!("{key}: {} → {}", shown(&before), shown(value)));
        match field {
            SetField::Code => said.push(format!(
                "Decks in Play Mode go on calling this set {before}, the code it had when Play Mode first knew it."
            )),
            SetField::Language => said.push(
                "The set's language is what every card is drawn in: cards without that translation show in English."
                    .to_owned(),
            ),
            _ => {}
        }
    }
    for pair in super::tools::names(fields.get("remove_archetypes")) {
        let (ix, _) = archetype(&text, &pair)?.with_context(|| format!("there is no archetype {pair}"))?;
        text = set_edit::with_archetype_removed(&text, ix)?;
        summary.push(format!("archetype {} removed", pair.to_uppercase()));
    }
    let given = match fields.get("archetypes") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(list)) => list,
        Some(one) => std::slice::from_ref(one),
    };
    for value in given {
        let of = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim);
        let pair = of("pair").context("an archetype is a table such as {\"pair\": \"UR\", \"name\": \"Spells\"}")?;
        let two = pair.chars().count() == 2 && pair.chars().all(|c| "WUBRG".contains(c.to_ascii_uppercase()));
        let pair = if two { pair.to_uppercase() } else { bail!("{pair} isn't a pair of colors such as UR") };
        let (ix, before) = match archetype(&text, &pair)? {
            Some(found) => found,
            None => {
                text = set_edit::with_archetype_added(&text, &pair)?;
                summary.push(format!("archetype {pair} added"));
                archetype(&text, &pair)?.context("the archetype wasn't added")?
            }
        };
        let was = [before.name, before.description];
        for ((key, field), was) in
            [("name", ArchetypeField::Name), ("description", ArchetypeField::Description)].into_iter().zip(was)
        {
            if let Some(value) = of(key).filter(|value| *value != was) {
                text = set_edit::with_archetype_field(&text, ix, field, value)?;
                summary.push(format!("{pair} {key}: {} → {}", shown(&was), shown(value)));
            }
        }
    }
    card::SetMeta::from_toml(&text).context("set.toml wouldn't read")?;
    Ok(text)
}

fn shown(value: &str) -> &str {
    if value.is_empty() { "none" } else { value }
}

/// `set.toml`'s own `key` as text.
fn value_of(text: &str, key: &str) -> String {
    let table = text.parse::<toml::Table>().unwrap_or_default();
    table.get(key).and_then(toml::Value::as_str).unwrap_or_default().to_owned()
}

/// The archetype of `pair`, in either order of its colors, and its place.
fn archetype(text: &str, pair: &str) -> anyhow::Result<Option<(usize, card::targets::Archetype)>> {
    let letters = |pair: &str| {
        let mut letters: Vec<char> = pair.trim().to_uppercase().chars().collect();
        letters.sort_unstable();
        letters
    };
    let list = card::SetMeta::from_toml(text)?.archetypes;
    Ok(list.into_iter().enumerate().find(|(_, own)| letters(&own.pair) == letters(pair)))
}

#[cfg(test)]
#[path = "set_settings_tests.rs"]
mod tests;
