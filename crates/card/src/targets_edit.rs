//! Goal edits from the Goals page, written into `set.toml` text with
//! `toml_edit`: only the lines of `[targets]` an edit names change; the
//! rest of the file, comments included, stays as it was.

use toml_edit::{Array, DocumentMut, InlineTable, Item, TableLike, Value};

use crate::stats::{CURVE_MAX, CardType};
use crate::targets::{COLOR_KEYS, CurveGoal, RARITY_KEYS, Resolved, Targets};

/// What the Goals page changes.
#[derive(Clone, Debug, PartialEq)]
pub enum GoalEdit {
    /// Aim for this preset at its own size: `preset = <id>`, and `size`
    /// and every explicit goal removed.
    Preset(String),
    /// Back to the preset's own size: `size` removed (and `preset`
    /// written, the one the goals come from).
    FullSize,
    /// Write every goal as it stands now explicitly, keeping the preset
    /// as what it's based on ("Custom").
    Freeze,
    Size(u32),
    /// A rarity's count, by index in [`RARITY_KEYS`].
    Rarity(usize, u32),
    /// A colour group's count, by index in `ColorGroup::ALL`.
    Color(usize, u32),
    /// A card type's count, by index in [`CardType::ALL`].
    Type(usize, u32),
    /// Nonland cards at mana value 0 to 7+; writes the whole curve.
    Curve(usize, u32),
    /// The share of commons that are creatures, in percent.
    CreatureShare(u32),
    /// A mono colour's (WUBRG) commons at mana value 0 to 6+; writes the
    /// colour's whole row of `common_curve`.
    CommonCurve(usize, usize, u32),
    /// The goal back to the base: its explicit value taken out.
    Reset(Goal),
}

/// One goal the Goals page shows as a number field of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Goal {
    Size,
    /// By index in [`RARITY_KEYS`].
    Rarity(usize),
    /// By index in `ColorGroup::ALL`.
    Color(usize),
    /// By index in [`CardType::ALL`].
    Type(usize),
    /// Nonland cards at a mana value (0 to 7+); resetting it resets the
    /// whole curve, which is written as one list.
    Curve(usize),
    /// Creatures among commons, in percent.
    CreatureShare,
    /// A mono colour's commons at a mana value (0 to 6+); resetting it
    /// resets the colour's row.
    CommonCurve(usize, usize),
}

impl Goal {
    /// The goal as it stands.
    pub fn value(self, resolved: &Resolved) -> u32 {
        match self {
            Goal::Size => resolved.size,
            Goal::Rarity(ix) => resolved.rarities[ix],
            Goal::Color(ix) => resolved.colors[ix],
            Goal::Type(ix) => resolved.types[ix],
            Goal::Curve(ix) => resolved.curve[ix],
            Goal::CreatureShare => (resolved.creature_share * 100.).round() as u32,
            Goal::CommonCurve(color, value) => resolved.common_curve[color][value],
        }
    }

    /// The numbers the goal takes.
    pub fn range(self) -> std::ops::RangeInclusive<u32> {
        match self {
            Goal::Size => 1..=1000,
            Goal::CreatureShare => 0..=100,
            _ => 0..=1000,
        }
    }

    /// The edit that sets it to `n`.
    pub fn set(self, n: u32) -> GoalEdit {
        match self {
            Goal::Size => GoalEdit::Size(n),
            Goal::Rarity(ix) => GoalEdit::Rarity(ix, n),
            Goal::Color(ix) => GoalEdit::Color(ix, n),
            Goal::Type(ix) => GoalEdit::Type(ix, n),
            Goal::Curve(ix) => GoalEdit::Curve(ix, n),
            Goal::CreatureShare => GoalEdit::CreatureShare(n),
            Goal::CommonCurve(color, value) => GoalEdit::CommonCurve(color, value, n),
        }
    }

    /// Whether `set.toml` gives it explicitly, over the base.
    pub fn is_explicit(self, targets: &Targets) -> bool {
        match self {
            Goal::Size => targets.size.is_some(),
            Goal::Rarity(ix) => targets.explicit_rarity(ix),
            Goal::Color(ix) => targets.explicit_color(ix),
            Goal::Type(ix) => targets.explicit_type(ix),
            Goal::Curve(_) => targets.explicit_curve(),
            Goal::CreatureShare => targets.creature_share.is_some(),
            Goal::CommonCurve(color, _) => {
                let tables = [
                    targets.common_curve.as_ref(),
                    match &targets.curve {
                        Some(CurveGoal::Common(table)) => Some(table),
                        _ => None,
                    },
                ];
                tables
                    .into_iter()
                    .flatten()
                    .any(|table| COLOR_KEYS[color].iter().any(|key| table.colors.contains_key(*key)))
            }
        }
    }
}

/// The goals [`GoalEdit::Preset`] removes.
const OVERRIDES: [&str; 7] = ["rarities", "colors", "color_share", "creature_share", "curve", "types", "common_curve"];

/// `text` with `edit` applied; `resolved` is the goals as they are now
/// (what [`GoalEdit::Freeze`] and [`GoalEdit::Curve`] start from).
pub fn apply(text: &str, edit: &GoalEdit, resolved: &Resolved) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    if !doc.contains_key("targets") {
        let mut table = toml_edit::Table::new();
        // First among the tables, before `[[archetypes]]`.
        table.set_position(Some(0));
        doc.insert("targets", Item::Table(table));
    }
    let targets = doc["targets"].as_table_like_mut().ok_or("[targets] isn't a table")?;
    apply_to(targets, edit, resolved)?;
    Ok(doc.to_string())
}

/// `text` (a `goals.toml`, the goals at its top level,
/// [`crate::goals`]) with `edit` applied, as [`apply`] does to
/// `set.toml`'s `[targets]`; comments and other lines kept.
pub fn apply_goals(text: &str, edit: &GoalEdit, resolved: &Resolved) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    apply_to(doc.as_table_mut(), edit, resolved)?;
    Ok(doc.to_string())
}

/// `edit` applied to the goals' table.
fn apply_to(targets: &mut dyn TableLike, edit: &GoalEdit, resolved: &Resolved) -> Result<(), String> {
    match edit {
        GoalEdit::Preset(id) => {
            set_value(targets, "preset", id.as_str().into());
            targets.remove("size");
            for key in OVERRIDES {
                targets.remove(key);
            }
        }
        GoalEdit::FullSize => {
            set_value(targets, "preset", resolved.preset.id.as_str().into());
            targets.remove("size");
        }
        GoalEdit::Freeze => {
            set_value(targets, "preset", resolved.preset.id.as_str().into());
            set_value(targets, "size", (resolved.size as i64).into());
            for (ix, n) in resolved.rarities.iter().enumerate() {
                set_in(targets, "rarities", &[RARITY_KEYS[ix]], *n)?;
            }
            for (ix, n) in resolved.colors.iter().enumerate() {
                set_in(targets, "colors", &COLOR_KEYS[ix], *n)?;
            }
            for (kind, n) in CardType::ALL.iter().zip(resolved.types) {
                set_in(targets, "types", &[kind.key()], n)?;
            }
            set_curve(targets, &resolved.curve);
            let share = (resolved.creature_share as f64 * 1000.).round() / 1000.;
            set_value(targets, "creature_share", share.into());
        }
        GoalEdit::Size(n) => set_value(targets, "size", (*n as i64).into()),
        GoalEdit::Rarity(ix, n) => set_in(targets, "rarities", &[RARITY_KEYS[*ix]], *n)?,
        GoalEdit::Color(ix, n) => set_in(targets, "colors", &COLOR_KEYS[*ix], *n)?,
        GoalEdit::Type(ix, n) => set_in(targets, "types", &[CardType::ALL[*ix].key()], *n)?,
        GoalEdit::Curve(ix, n) => {
            let mut curve = resolved.curve;
            curve[(*ix).min(CURVE_MAX)] = *n;
            set_curve(targets, &curve);
        }
        GoalEdit::CreatureShare(n) => {
            set_value(targets, "creature_share", ((*n).min(100) as f64 / 100.).into());
        }
        GoalEdit::CommonCurve(color, value, n) => {
            move_common_table(targets);
            let mut row = resolved.common_curve[*color];
            row[(*value).min(CURVE_MAX - 1)] = *n;
            let array: Array = row.iter().map(|n| *n as i64).collect();
            set_in_value(targets, "common_curve", &COLOR_KEYS[*color], Value::Array(array))?;
        }
        GoalEdit::Reset(goal) => reset(targets, *goal),
    }
    Ok(())
}

/// Takes `goal`'s explicit value out of `[targets]`.
fn reset(targets: &mut dyn TableLike, goal: Goal) {
    match goal {
        Goal::Size => {
            targets.remove("size");
        }
        Goal::Rarity(ix) => remove_in(targets, "rarities", &[RARITY_KEYS[ix]]),
        Goal::Color(ix) => remove_in(targets, "colors", &COLOR_KEYS[ix]),
        Goal::Type(ix) => remove_in(targets, "types", &[CardType::ALL[ix].key()]),
        Goal::Curve(_) => {
            // The older per-colour table under `curve` is the common curve.
            if targets.get("curve").is_some_and(|item| !item.is_table_like()) {
                targets.remove("curve");
            }
        }
        Goal::CreatureShare => {
            targets.remove("creature_share");
        }
        Goal::CommonCurve(color, _) => {
            remove_in(targets, "common_curve", &COLOR_KEYS[color]);
            if targets.get("curve").is_some_and(|item| item.is_table_like()) {
                remove_in(targets, "curve", &COLOR_KEYS[color]);
            }
        }
    }
}

/// `table.key.<each of names>` taken out, and `key` too once it's empty.
fn remove_in(table: &mut dyn TableLike, key: &str, names: &[&str]) {
    let Some(sub) = table.get_mut(key).and_then(Item::as_table_like_mut) else { return };
    for name in names {
        sub.remove(name);
    }
    if sub.is_empty() {
        table.remove(key);
    } else if let Some(Item::Value(Value::InlineTable(inline))) = table.get_mut(key) {
        inline.fmt();
    }
}

/// An older `[targets.curve]` table (the common curve) moved to
/// `common_curve`, unless there is one already.
fn move_common_table(table: &mut dyn TableLike) {
    if table.get("curve").is_some_and(|item| item.is_table_like())
        && !table.contains_key("common_curve")
        && let Some(old) = table.remove("curve")
    {
        table.insert("common_curve", old);
    }
}

/// `key = value`, keeping the old value's comment and spacing.
fn set_value(table: &mut dyn TableLike, key: &str, mut value: Value) {
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
    }
    // In place, so the key keeps its decor (a comment above it).
    match table.get_mut(key) {
        Some(item) => *item = Item::Value(value),
        None => drop(table.insert(key, Item::Value(value))),
    }
}

/// `table.key.<first of names present, else names[0]> = n`, adding
/// `key = { … }` inline when there's no such table yet.
fn set_in(table: &mut dyn TableLike, key: &str, names: &[&str], n: u32) -> Result<(), String> {
    set_in_value(table, key, names, (n as i64).into())
}

/// [`set_in`] with any value.
fn set_in_value(table: &mut dyn TableLike, key: &str, names: &[&str], value: Value) -> Result<(), String> {
    if !table.contains_key(key) {
        table.insert(key, Item::Value(Value::InlineTable(InlineTable::new())));
    }
    let sub =
        table.get_mut(key).and_then(Item::as_table_like_mut).ok_or_else(|| format!("targets.{key} isn't a table"))?;
    let name = names.iter().find(|name| sub.contains_key(name)).unwrap_or(&names[0]);
    set_value(sub, name, value);
    // `{ w = 11, multicolor = 2 }`, not `{ w = 11 , multicolor = 2 }`.
    if let Some(Item::Value(Value::InlineTable(inline))) = table.get_mut(key) {
        inline.fmt();
    }
    Ok(())
}

/// `curve = [...]`; an older `[targets.curve]` table (the common curve)
/// moves to `common_curve` first.
fn set_curve(table: &mut dyn TableLike, curve: &[u32; CURVE_MAX + 1]) {
    if table.get("curve").is_some_and(|item| item.is_table_like())
        && let Some(old) = table.remove("curve")
        && !table.contains_key("common_curve")
    {
        table.insert("common_curve", old);
    }
    let array: Array = curve.iter().map(|n| *n as i64).collect();
    set_value(table, "curve", Value::Array(array));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::SetMeta;

    const SET: &str = r#"name = "Test"

# What we aim for.
[targets]
size = 60                 # cards when done
creature_share = 0.6

[targets.rarities]
common = 23
uncommon = 18
rare = 14
mythic = 5

[targets.color_share]
white = 17

[targets.curve]
default = [0, 2, 5, 5, 4, 2, 1]

[[archetypes]]
pair = "WU"
name = "Skies"
"#;

    fn resolved(text: &str) -> Resolved {
        SetMeta::from_toml(text).unwrap().targets.unwrap_or_default().resolve()
    }

    fn edit(text: &str, edit: GoalEdit) -> String {
        apply(text, &edit, &resolved(text)).unwrap()
    }

    #[test]
    fn picking_a_preset_drops_size_and_overrides_and_keeps_the_rest() {
        let out = edit(SET, GoalEdit::Preset("zendikar".into()));
        assert!(out.contains("# What we aim for."));
        assert!(out.contains("preset = \"zendikar\""));
        for gone in ["size =", "creature_share", "[targets.rarities]", "color_share", "[targets.curve]"] {
            assert!(!out.contains(gone), "{gone} left in:\n{out}");
        }
        assert!(out.contains("[[archetypes]]\npair = \"WU\""));
        let set = SetMeta::from_toml(&out).unwrap();
        let targets = set.targets.unwrap();
        assert!(!targets.is_custom());
        let resolved = targets.resolve();
        assert_eq!(resolved.size, 229);
        assert_eq!(resolved.rarities, [101, 60, 53, 15]);
    }

    #[test]
    fn a_preset_pick_is_full_size() {
        let text = "name = \"X\"\n\n[targets]\npreset = \"zendikar\"\nsize = 45\n";
        let out = edit(text, GoalEdit::Preset("invasion".into()));
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert_eq!((targets.size, targets.preset.as_deref()), (None, Some("invasion")));
        assert_eq!(targets.resolve().size, 330);
    }

    #[test]
    fn full_size_drops_the_size() {
        let text = "[targets]\npreset = \"zendikar\"\nsize = 60\nrarities = { mythic = 3 }\n";
        let out = edit(text, GoalEdit::FullSize);
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert_eq!(targets.size, None);
        assert!(out.contains("rarities = { mythic = 3 }"), "{out}");
        let full = targets.resolve();
        assert_eq!((full.size, full.rarities), (229, [101, 60, 53, 3]));
        // Without a preset named, the one the goals came from.
        let out = apply("[targets]\nsize = 60\n", &GoalEdit::FullSize, &resolved("[targets]\nsize = 60\n")).unwrap();
        assert_eq!(resolved(&out).size, 261);
    }

    #[test]
    fn goal_edits_write_one_value() {
        let out = edit(SET, GoalEdit::Rarity(3, 2));
        assert!(out.contains("mythic = 2\n"));
        assert!(out.contains("rare = 14\n"));
        let out = edit(SET, GoalEdit::Color(0, 12));
        // The long key already there is the one changed.
        assert!(out.contains("[targets.colors]") || out.contains("colors = { w = 12 }"), "{out}");
        let out = edit(&out, GoalEdit::Color(5, 3));
        assert!(out.contains("colors = { w = 12, multicolor = 3 }"), "{out}");
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert_eq!(targets.resolve().colors[0], 12);
        assert_eq!(targets.resolve().colors[5], 3);
        let out = edit(SET, GoalEdit::Type(5, 1));
        assert!(out.contains("types = { planeswalker = 1 }"), "{out}");
        let out = edit(SET, GoalEdit::Size(80));
        assert!(out.contains("size = 80                 # cards when done"));
    }

    #[test]
    fn a_curve_edit_moves_the_old_table_to_common_curve() {
        let before = resolved(SET);
        let out = edit(SET, GoalEdit::Curve(2, 9));
        assert!(out.contains("[targets.common_curve]\ndefault = [0, 2, 5, 5, 4, 2, 1]"), "{out}");
        let after = resolved(&out);
        assert_eq!(after.curve[2], 9);
        assert_eq!(after.curve[3], before.curve[3]);
        assert_eq!(after.common_curve, before.common_curve);
    }

    #[test]
    fn freeze_writes_every_goal() {
        let text = "[targets]\npreset = \"bloomburrow\"\nsize = 60\n";
        let before = resolved(text);
        let out = edit(text, GoalEdit::Freeze);
        let after = resolved(&out);
        assert!(after.custom);
        assert_eq!(after.preset.id, "bloomburrow");
        assert_eq!(
            (after.rarities, after.colors, after.types, after.curve),
            (before.rarities, before.colors, before.types, before.curve)
        );
    }

    #[test]
    fn adds_targets_to_a_set_without() {
        let out = apply("name = \"X\"\n\n[[archetypes]]\npair = \"WU\"\n", &GoalEdit::Size(40), &resolved("")).unwrap();
        assert!(out.find("[targets]").unwrap() < out.find("[[archetypes]]").unwrap(), "{out}");
        assert_eq!(SetMeta::from_toml(&out).unwrap().targets.unwrap().size, Some(40));
    }

    #[test]
    fn creature_share_and_common_curve_edits() {
        let out = edit(SET, GoalEdit::CreatureShare(55));
        assert!(out.contains("creature_share = 0.55"), "{out}");
        assert_eq!(Goal::CreatureShare.value(&resolved(&out)), 55);
        let before = resolved(SET);
        let out = edit(SET, GoalEdit::CommonCurve(3, 2, 9));
        // The older table moves to common_curve; red gets a row of its own.
        assert!(out.contains("[targets.common_curve]"), "{out}");
        let mut row = before.common_curve[3];
        row[2] = 9;
        let written = format!("r = [{}]", row.map(|n| n.to_string()).join(", "));
        assert!(out.contains(&written), "{written} not in:\n{out}");
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert!(Goal::CommonCurve(3, 0).is_explicit(&targets));
        assert!(!Goal::CommonCurve(0, 0).is_explicit(&targets));
    }

    #[test]
    fn a_reset_takes_out_one_goal() {
        let out = edit(SET, GoalEdit::Reset(Goal::Rarity(3)));
        assert!(!out.contains("mythic"), "{out}");
        assert!(out.contains("rare = 14"));
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert!(!Goal::Rarity(3).is_explicit(&targets));
        assert!(Goal::Rarity(2).is_explicit(&targets));
        // The last colour taken out takes `colors` with it.
        let out = edit(&edit(SET, GoalEdit::Color(1, 9)), GoalEdit::Reset(Goal::Color(1)));
        assert!(!out.contains("colors ="), "{out}");
        let out = edit(SET, GoalEdit::Reset(Goal::CreatureShare));
        assert!(!out.contains("creature_share"));
        let out = edit(SET, GoalEdit::Reset(Goal::Size));
        assert!(!out.contains("size ="));
        assert!(out.contains("# What we aim for."));
        // The curve as a list goes; the older common table stays.
        assert!(edit(SET, GoalEdit::Reset(Goal::Curve(0))).contains("[targets.curve]"));
        let listed = edit(SET, GoalEdit::Curve(1, 4));
        assert!(!edit(&listed, GoalEdit::Reset(Goal::Curve(1))).contains("curve = ["));
        let red = edit(SET, GoalEdit::CommonCurve(3, 1, 2));
        let out = edit(&red, GoalEdit::Reset(Goal::CommonCurve(3, 1)));
        assert!(!out.contains("r = ["), "{out}");
        assert!(out.contains("default = [0, 2, 5, 5, 4, 2, 1]"), "{out}");
    }

    #[test]
    fn goals_set_what_the_old_steppers_did() {
        assert_eq!(Goal::Rarity(1).set(7), GoalEdit::Rarity(1, 7));
        assert_eq!(Goal::Color(5).set(3), GoalEdit::Color(5, 3));
        assert_eq!(Goal::Type(0).set(40), GoalEdit::Type(0, 40));
        assert_eq!(Goal::Curve(7).set(2), GoalEdit::Curve(7, 2));
        assert_eq!(Goal::Size.set(60), GoalEdit::Size(60));
        let r = resolved(SET);
        assert_eq!(Goal::Size.value(&r), 60);
        assert_eq!(Goal::Rarity(0).value(&r), 23);
        assert_eq!(Goal::CreatureShare.value(&r), 60);
        assert_eq!(Goal::CreatureShare.range(), 0..=100);
    }
}
