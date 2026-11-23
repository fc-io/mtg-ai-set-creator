//! An action's recipe fields written into a print run or booster file,
//! as the configuration page writes them ([`edit::set_value`] and
//! friends, comments kept), then read back with the file's own parser: a
//! value it doesn't take (an unknown key, a count out of range) refuses
//! the action with the parser's reason.

use anyhow::{anyhow, bail};
use card::print_run::boosters::Slot;
use card::print_run::{Folder, Kind, Run, Template, edit};
use serde_json::{Map, Value};
use toml_edit::Value as TomlValue;

use super::desk::Desk;

/// What a `template` names: the spec's names (`rare-sheet`, …,
/// `commons-split`, two runs) and the file's keys (`rare-mythic`, …).
pub fn templates(name: &str) -> anyhow::Result<Vec<Template>> {
    let key = name.trim().to_lowercase().replace([' ', '_'], "-");
    Ok(match key.as_str() {
        "rare-sheet" | "rare" | "rare-mythic" => vec![Template::RareMythic],
        "uncommon-sheet" | "uncommon" => vec![Template::Uncommon],
        "common-sheet" | "common" => vec![Template::Common],
        "commons-split" | "common-split" | "commons-a-b" => vec![Template::CommonA, Template::CommonB],
        "common-a" | "common-sheet-a" => vec![Template::CommonA],
        "common-b" | "common-sheet-b" => vec![Template::CommonB],
        "basic-lands" | "lands" => vec![Template::BasicLands],
        "all-cards-nx" | "all-cards" | "all" | "playset" | "proxies" => vec![Template::All],
        "cube-pool" | "cube" => vec![Template::Cube],
        "custom" | "" => vec![Template::Custom],
        _ => bail!(
            "“{name}” isn't a print run template: rare-sheet, uncommon-sheet, common-sheet, commons-split, \
             basic-lands, all-cards-nx, cube-pool or custom"
        ),
    })
}

/// A booster type: the kind, and whether it has Time Spiral's special
/// slot; `None` for custom slots.
pub fn booster_type(name: &str) -> anyhow::Result<Option<(Kind, bool)>> {
    let key = name.trim().to_lowercase().replace([' ', '_'], "-");
    let key = key.trim_end_matches("-boosters").trim_end_matches("-booster");
    Ok(match key {
        "play" => Some((Kind::PlayBooster, false)),
        "draft" => Some((Kind::DraftBooster, false)),
        "classic" => Some((Kind::ClassicBooster, false)),
        "classic-timespiral" | "classic-time-spiral" | "timespiral" | "time-spiral" => {
            Some((Kind::ClassicBooster, true))
        }
        "custom" => None,
        _ => bail!("“{name}” isn't a booster type: play, draft, classic, classic-timespiral or custom"),
    })
}

/// A JSON value as the TOML value the file takes.
fn toml_value(value: &Value, key: &str) -> anyhow::Result<TomlValue> {
    Ok(match value {
        Value::Bool(on) => TomlValue::from(*on),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(n), _) => TomlValue::from(n),
            (None, Some(f)) => TomlValue::from(f),
            _ => bail!("{key}: not a number TOML takes"),
        },
        Value::String(text) => TomlValue::from(text.as_str()),
        Value::Array(items) => {
            let mut array = toml_edit::Array::new();
            for item in items {
                array.push(toml_value(item, key)?);
            }
            TomlValue::Array(array)
        }
        Value::Null | Value::Object(_) => bail!("{key}: expected a number, text, true/false or a list"),
    })
}

fn set(text: &str, path: &[&str], value: &Value) -> anyhow::Result<String> {
    let value = toml_value(value, &path.join("."))?;
    edit::set_value(text, path, value).map_err(anyhow::Error::msg)
}

/// Each key of `table` (a JSON object) at `[section] key`.
fn set_table(mut text: String, section: &str, table: &Value) -> anyhow::Result<String> {
    let table = table.as_object().ok_or_else(|| anyhow!("{section}: expected an object of settings"))?;
    for (key, value) in table {
        text = set(&text, &[section, key], value)?;
    }
    Ok(text)
}

/// The file reads back with no problem, else the parser's reasons.
pub fn checked(text: String, what: &str) -> anyhow::Result<String> {
    let (_, problems) = Run::parse(&text).map_err(|err| anyhow!("{what} wouldn't be valid TOML: {err}"))?;
    if !problems.is_empty() {
        let reasons: Vec<String> = problems.iter().map(ToString::to_string).collect();
        bail!("{what}: {}", reasons.join("; "));
    }
    Ok(text)
}

/// A print run's recipe fields from `action`: name, template, sheets,
/// total, copies (a number for every rarity but basic lands, or per
/// rarity), cards, counts, exclude, order, seed, print.
pub fn run_fields(mut text: String, action: &Map<String, Value>, set_template: bool) -> anyhow::Result<String> {
    for (key, value) in action {
        text = match key.as_str() {
            "type" | "file" | "filename" | "parameters" => continue,
            "template" if set_template => {
                let name = value.as_str().unwrap_or_default();
                match templates(name)?.as_slice() {
                    [template] => edit::set_template(&text, *template).map_err(anyhow::Error::msg)?,
                    _ => bail!("a run has one template; commons-split makes two runs (create_print_run)"),
                }
            }
            "template" => continue,
            "name" | "seed" => set(&text, &[key], value)?,
            "exclude" => set(&text, &["exclude"], value)?,
            "sheets" | "total" | "order" | "cards" | "part" | "parts" => set(&text, &["sheet", key], value)?,
            "copies" => match value {
                Value::Number(_) => {
                    let mut text = text;
                    for rarity in ["mythic", "rare", "uncommon", "common", "special"] {
                        text = set(&text, &["sheet", rarity], value)?;
                    }
                    text
                }
                other => set_table(text, "sheet", other)?,
            },
            "counts" => {
                let text = edit::remove_value(&text, &["counts"]).map_err(anyhow::Error::msg)?;
                set_table(text, "counts", value)?
            }
            "print" => set_table(text, "print", value)?,
            other => bail!("a print run has no setting “{other}”"),
        };
    }
    Ok(text)
}

/// A booster file's recipe fields from `action`: name, booster_type,
/// slots, count, sealed, foil_one_in, sources, extras, seed, print. Runs
/// named must exist (on disk or made earlier in the answer).
pub fn booster_fields(mut text: String, action: &Map<String, Value>, desk: &Desk) -> anyhow::Result<String> {
    for (key, value) in action {
        text = match key.as_str() {
            "type" | "file" | "filename" | "parameters" => continue,
            "name" | "seed" => set(&text, &[key], value)?,
            "booster_type" | "kind" => match booster_type(value.as_str().unwrap_or_default())? {
                Some((kind, special)) => {
                    let text = set(&text, &["kind"], &Value::from(kind.key()))?;
                    let text = edit::remove_value(&text, &["booster", "slots"]).map_err(anyhow::Error::msg)?;
                    match (kind, special) {
                        (Kind::ClassicBooster, _) => set(&text, &["booster", "special_slot"], &Value::from(special))?,
                        _ => edit::remove_value(&text, &["booster", "special_slot"]).map_err(anyhow::Error::msg)?,
                    }
                }
                None if action.contains_key("slots") => text,
                None => bail!("custom boosters need slots, such as [\"rare\", \"uncommon 3\", \"common 10\"]"),
            },
            "slots" => {
                for spec in value.as_array().into_iter().flatten() {
                    Slot::parse_spec(spec.as_str().unwrap_or_default()).map_err(anyhow::Error::msg)?;
                }
                set(&text, &["booster", "slots"], value)?
            }
            "count" | "foil_one_in" => set(&text, &["booster", key], value)?,
            "sealed" => match value {
                Value::Null | Value::Bool(false) => {
                    edit::remove_value(&text, &["sealed"]).map_err(anyhow::Error::msg)?
                }
                other => set_table(text, "sealed", other)?,
            },
            "sources" => {
                let slots =
                    value.as_object().ok_or_else(|| anyhow!("sources: expected {{\"rare\": [\"rare-sheet\"]}}"))?;
                let mut text = text;
                for (slot, runs) in slots {
                    let runs: Vec<String> = match runs {
                        Value::String(run) => vec![run.clone()],
                        other => other
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect(),
                    };
                    let runs = runs.iter().map(|run| run_stem(desk, run)).collect::<anyhow::Result<Vec<_>>>()?;
                    text = edit::set_sources(&text, slot, &runs).map_err(anyhow::Error::msg)?;
                }
                text
            }
            "extras" => {
                let mut extras = value.as_object().cloned().ok_or_else(|| anyhow!("extras: expected an object"))?;
                for key in ["lands_run", "proxy_run"] {
                    if let Some(run) = extras.get(key).and_then(Value::as_str).filter(|run| !run.trim().is_empty()) {
                        extras.insert(key.to_string(), Value::from(run_stem(desk, run)?));
                    }
                }
                set_table(text, "extras", &Value::Object(extras))?
            }
            "print" => set_table(text, "print", value)?,
            other => bail!("a booster file has no setting “{other}”"),
        };
    }
    Ok(text)
}

/// The stem of an existing print run named `name` (`rare-sheet`,
/// `print runs/rare-sheet.toml`).
pub fn run_stem(desk: &Desk, name: &str) -> anyhow::Result<String> {
    let stem = super::stem_of(name, Folder::Runs)?;
    if !desk.exists(Folder::Runs, &stem) {
        bail!("There is no print run “{name}” (the set's runs: {})", desk.stems(Folder::Runs).join(", "));
    }
    Ok(stem)
}
