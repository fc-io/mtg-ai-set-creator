//! Goal edits from the set overview, written into `set.toml` text with
//! `toml_edit`: only the lines of `[targets]` an edit names change; the
//! rest of the file, comments included, stays as it was.

use toml_edit::{Array, DocumentMut, InlineTable, Item, TableLike, Value};

use crate::stats::{CURVE_MAX, CardType};
use crate::targets::{COLOR_KEYS, RARITY_KEYS, Resolved};

/// What the overview changes.
#[derive(Clone, Debug, PartialEq)]
pub enum GoalEdit {
    /// Aim for this preset at its own size: `preset = <id>`, and `size`
    /// and every explicit goal removed.
    Preset(String),
    /// Back to the preset's own size: `size` removed (and `preset`
    /// written, so the size is the preset's, not the card count).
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
    }
    Ok(doc.to_string())
}

/// `key = value`, keeping the old value's comment and spacing.
fn set_value(table: &mut dyn TableLike, key: &str, mut value: Value) {
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
    }
    table.insert(key, Item::Value(value));
}

/// `table.key.<first of names present, else names[0]> = n`, adding
/// `key = { … }` inline when there's no such table yet.
fn set_in(table: &mut dyn TableLike, key: &str, names: &[&str], n: u32) -> Result<(), String> {
    if !table.contains_key(key) {
        table.insert(key, Item::Value(Value::InlineTable(InlineTable::new())));
    }
    let sub = table
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("targets.{key} isn't a table"))?;
    let name = names.iter().find(|name| sub.contains_key(name)).unwrap_or(&names[0]);
    set_value(sub, name, (n as i64).into());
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
        SetMeta::from_toml(text).unwrap().targets.unwrap_or_default().resolve(0)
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
        let resolved = targets.resolve(0);
        assert_eq!((resolved.size, resolved.scaled), (229, false));
        assert_eq!(resolved.rarities, [101, 60, 53, 15]);
    }

    #[test]
    fn a_preset_pick_is_full_size() {
        let text = "name = \"X\"\n\n[targets]\npreset = \"zendikar\"\nsize = 45\n";
        let out = edit(text, GoalEdit::Preset("invasion".into()));
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert_eq!((targets.size, targets.preset.as_deref()), (None, Some("invasion")));
        assert_eq!(targets.resolve(3).size, 330);
    }

    #[test]
    fn full_size_drops_the_size() {
        let text = "[targets]\npreset = \"zendikar\"\nsize = 60\nrarities = { mythic = 3 }\n";
        let out = edit(text, GoalEdit::FullSize);
        let targets = SetMeta::from_toml(&out).unwrap().targets.unwrap();
        assert_eq!(targets.size, None);
        assert!(out.contains("rarities = { mythic = 3 }"), "{out}");
        let full = targets.resolve(3);
        assert_eq!((full.size, full.scaled, full.rarities), (229, false, [101, 60, 53, 3]));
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
        assert_eq!(targets.resolve(0).colors[0], 12);
        assert_eq!(targets.resolve(0).colors[5], 3);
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
}
