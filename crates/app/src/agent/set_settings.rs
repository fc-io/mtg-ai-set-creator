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

use super::review::FieldChange;
use super::set_step::{SetEdit, SetStep};
use super::{AgentAction, AgentContext};

/// The action types.
pub const TYPES: [&str; 2] = ["set_goals", "update_set"];

/// Whether `file` (relative to the set) is one of the two.
pub fn is_settings(file: &str) -> bool {
    [GOALS_FILE, SET_FILE].contains(&file)
}

/// What the chat calls it.
pub fn title(file: &str) -> &'static str {
    if file == GOALS_FILE { "The set's goals" } else { "The set's settings" }
}

/// What an action changes, for the answer's list, and what is so already.
#[derive(Default)]
struct Said {
    changes: Vec<FieldChange>,
    already: Vec<String>,
}

impl Said {
    fn change(&mut self, field: impl Into<String>, before: impl ToString, after: impl ToString) {
        let some = |text: String| Some(text).filter(|text| !text.is_empty());
        let (field, before, after) = (field.into(), before.to_string(), after.to_string());
        match before == after {
            true => self.already.push(format!("{field} is {after} already")),
            false => self.changes.push(FieldChange { field, before: some(before), after: some(after) }),
        }
    }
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
    let written = |action: &AgentAction| match action {
        AgentAction::Step(edit) => match &edit.step {
            SetStep::Write { file: own, text, .. } if own == file => Some((text.clone(), edit.changes.clone())),
            _ => None,
        },
        _ => None,
    };
    let earlier = actions.iter().position(|action| written(action).is_some());
    let (old, changes) = match earlier.and_then(|ix| written(&actions[ix])) {
        Some(earlier) => earlier,
        None => {
            let text = super::linked::read_to_change(&context.root.join(file))?;
            let new = file == GOALS_FILE && text.trim().is_empty();
            (if new { card::goals::template() } else { text }, Vec::new())
        }
    };
    let fields = action.as_object().context("the action isn't a table")?;
    let mut told = Said { changes, already: Vec::new() };
    let given = told.changes.len();
    let new = match kind {
        "set_goals" => goals(&old, file, fields, &mut told)?,
        _ => settings(context, &old, fields, &mut told, said)?,
    };
    if !told.already.is_empty() {
        said.push(format!("{}.", super::plain_words::capital(&told.already.join(", "))));
    }
    if told.changes.len() == given {
        ensure!(!told.already.is_empty(), "it doesn't say what to change");
        return Ok(());
    }
    let step = SetStep::Write { file: file.to_owned(), text: new, restored: false };
    let edit = SetEdit { step, title: title(file).to_owned(), changes: told.changes };
    let change = AgentAction::Step(Box::new(edit));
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
    said: &'a mut Said,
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
        let now = goal.value(&self.resolved()?);
        self.said.change(name, before, now);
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
        let own = if before.custom { ", in place of those set by hand" } else { "" };
        match before.preset.id == preset.id && !before.custom {
            true => self.said.already.push(format!("the goals are {}'s already", preset.name)),
            false => self.said.change(
                "based on",
                &before.preset.name,
                format!("{} ({} cards){own}", preset.name, preset.size),
            ),
        }
        Ok(())
    }
}

/// `old` (the goals in `file`) with `fields` set, a line for each in `summary`.
fn goals(old: &str, file: &str, fields: &Map<String, Value>, said: &mut Said) -> anyhow::Result<String> {
    // What the others start from comes first.
    const ORDER: [&str; 8] =
        ["preset", "size", "rarities", "colors", "types", "creature_share", "curve", "common_curve"];
    for key in fields.keys().filter(|key| !["type", "reset"].contains(&key.as_str())) {
        ensure!(ORDER.contains(&key.as_str()), "there is no goal {key} ({}, reset)", ORDER.join(", "));
    }
    let mut goals = Goals { text: old.to_owned(), file, said };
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
        let before = goal.value(&goals.resolved()?);
        goals.edit(&GoalEdit::Reset(goal))?;
        let now = goals.resolved()?;
        goals.said.change(name.as_str(), before, format!("{} (as {})", goal.value(&now), now.preset.name));
    }
    Ok(goals.text)
}

/// `old` (`set.toml`) with `fields` set, a line for each in `summary`.
fn settings(
    context: &AgentContext,
    old: &str,
    fields: &Map<String, Value>,
    told: &mut Said,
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
        told.change(key.replace('_', " "), &before, value);
        if before == value {
            continue;
        }
        text = set_edit::with_field(&text, field, value)?;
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
        told.change(format!("archetype {}", pair.to_uppercase()), "in the set", "removed");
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
                told.change(format!("archetype {pair}"), "", "added");
                archetype(&text, &pair)?.context("the archetype wasn't added")?
            }
        };
        let was = [before.name, before.description];
        for ((key, field), was) in
            [("name", ArchetypeField::Name), ("description", ArchetypeField::Description)].into_iter().zip(was)
        {
            let Some(value) = of(key).filter(|value| !value.is_empty() || !was.is_empty()) else { continue };
            told.change(format!("the {key} of the archetype {pair}"), &was, value);
            if value != was {
                text = set_edit::with_archetype_field(&text, ix, field, value)?;
            }
        }
    }
    card::SetMeta::from_toml(&text).context("set.toml wouldn't read")?;
    Ok(text)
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
