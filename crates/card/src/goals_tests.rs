use super::*;
use crate::project::{SET_FILE, load_set};
use crate::targets_edit::{GoalEdit, apply_goals};

const OLD_SET: &str = r#"# The set
name = "Old"
code = "OLD"

# What we aim for.
[targets]
preset = "zendikar"   # based on Zendikar
size = 60
creature_share = 0.55

# Fewer mythics.
[targets.rarities]
mythic = 3

[targets.common_curve]
r = [0, 3, 6, 4, 3, 1, 1]

[[archetypes]]
pair = "WU"
name = "Fliers"
"#;

fn set_with(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SET_FILE), text).unwrap();
    dir
}

#[test]
fn targets_move_from_set_toml_into_goals_toml() {
    let dir = set_with(OLD_SET);
    let root = dir.path();
    let before = load_set(root).unwrap().targets.unwrap();
    assert!(needs_migration(root));
    assert_eq!(migrate(root).unwrap(), Some(Migrated::Moved));
    assert!(!needs_migration(root));
    let set = std::fs::read_to_string(root.join(SET_FILE)).unwrap();
    assert!(!set.contains("targets") && !set.contains("mythic"), "{set}");
    // The rest of set.toml, comments too, as it was.
    assert!(set.starts_with("# The set\nname = \"Old\"\ncode = \"OLD\"\n"), "{set}");
    assert!(set.contains("[[archetypes]]\npair = \"WU\""), "{set}");
    let goals = std::fs::read_to_string(root.join(GOALS_FILE)).unwrap();
    assert!(goals.starts_with(HEADER), "{goals}");
    assert!(goals.starts_with(&format!("{HEADER}# What we aim for.\npreset")), "{goals}");
    for line in ["preset = \"zendikar\"   # based on Zendikar", "[rarities]", "# Fewer mythics.", "[common_curve]"] {
        assert!(goals.contains(line), "{line} in {goals}");
    }
    assert!(!goals.contains("[targets"), "{goals}");
    // The same goals, read from the new file.
    assert_eq!(load_set(root).unwrap().targets.unwrap(), before);
    assert_eq!(migrate(root).unwrap(), None, "nothing left to move");
}

#[test]
fn an_inline_targets_table_moves_too() {
    let dir = set_with("name = \"A\"\ntargets = { size = 40, preset = \"bloomburrow\" }\n");
    assert_eq!(migrate(dir.path()).unwrap(), Some(Migrated::Moved));
    let goals = load(dir.path()).unwrap().unwrap();
    assert_eq!((goals.size, goals.preset.as_deref()), (Some(40), Some("bloomburrow")));
    assert_eq!(std::fs::read_to_string(dir.path().join(SET_FILE)).unwrap(), "name = \"A\"\n");
}

#[test]
fn goals_toml_wins_over_set_toml_and_migration_keeps_it() {
    let dir = set_with(OLD_SET);
    let root = dir.path();
    std::fs::write(root.join(GOALS_FILE), "preset = \"invasion\"\n").unwrap();
    // Read: goals.toml wins; set.toml's [targets] is only the legacy form.
    assert_eq!(load_set(root).unwrap().targets.unwrap().preset.as_deref(), Some("invasion"));
    assert_eq!(migrate(root).unwrap(), Some(Migrated::Dropped));
    assert_eq!(std::fs::read_to_string(root.join(GOALS_FILE)).unwrap(), "preset = \"invasion\"\n");
    assert!(!std::fs::read_to_string(root.join(SET_FILE)).unwrap().contains("[targets]"));
}

#[test]
fn set_toml_targets_still_count_without_goals_toml() {
    // As the CLI reads an older set it hasn't opened in the app.
    let dir = set_with(OLD_SET);
    let targets = load_set(dir.path()).unwrap().targets.unwrap();
    assert_eq!((targets.size, targets.preset.as_deref()), (Some(60), Some("zendikar")));
    // None at all: the default's goals.
    let dir = set_with("name = \"B\"\n");
    assert!(load_set(dir.path()).unwrap().targets.is_none());
    // A goals.toml that doesn't parse leaves set.toml's.
    let dir = set_with(OLD_SET);
    std::fs::write(dir.path().join(GOALS_FILE), "preset = [").unwrap();
    assert_eq!(load_set(dir.path()).unwrap().targets.unwrap().size, Some(60));
    assert!(load(dir.path()).is_err());
}

#[test]
fn edits_write_the_goals_at_the_top_level_keeping_the_rest() {
    let text = format!("{HEADER}preset = \"zendikar\" # base\n\n[types]\nland = 4 # few lands\n");
    let resolved = from_toml(&text).unwrap().resolve();
    let out = apply_goals(&text, &GoalEdit::Rarity(3, 2), &resolved).unwrap();
    assert!(out.starts_with(HEADER) && out.contains("preset = \"zendikar\" # base"), "{out}");
    assert!(out.contains("rarities = { mythic = 2 }") && out.contains("land = 4 # few lands"), "{out}");
    assert!(!out.contains("[targets"), "{out}");
    let goals = from_toml(&out).unwrap();
    assert_eq!(goals.rarities.unwrap().mythic, Some(2.));
    let out = apply_goals(&out, &GoalEdit::Preset("invasion".into()), &resolved).unwrap();
    assert!(!out.contains("rarities") && !out.contains("[types]"), "{out}");
    assert!(out.starts_with(HEADER) && out.contains("preset = \"invasion\""), "{out}");
    // A new file's template reads as the default.
    let goals = from_toml(&template()).unwrap();
    assert_eq!(goals.preset.as_deref(), Some("default"));
    assert!(!goals.is_custom());
}

#[test]
fn only_the_set_folders_goals_toml_is_the_goals_file() {
    let dir = set_with("name = \"A\"\n");
    assert!(is_goals_file(&dir.path().join(GOALS_FILE)));
    assert!(!is_goals_file(&dir.path().join("card").join(GOALS_FILE)));
    assert!(!is_goals_file(&dir.path().join("set.toml")));
}
