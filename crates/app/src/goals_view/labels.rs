//! The goal settings' words and checks, without a window: the "Goals
//! based on" dropdown's labels and the size as typed.

use card::targets_edit::GoalEdit;

/// The sizes the size field takes.
pub(super) const SIZES: std::ops::RangeInclusive<u32> = 1..=1000;

/// What typing `text` into the size field asks for, with the set at
/// `size`: nothing when it is the same; the preset's own size, when the
/// set names a preset, removes `size`; any other size is written.
pub fn size_edit(text: &str, size: u32, preset_size: u32, names_preset: bool) -> Result<Option<GoalEdit>, String> {
    let n = text
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| SIZES.contains(n))
        .ok_or_else(|| format!("The size is a whole number from {} to {}", SIZES.start(), SIZES.end()))?;
    Ok(if n == size {
        None
    } else if names_preset && n == preset_size {
        Some(GoalEdit::FullSize)
    } else {
        Some(GoalEdit::Size(n))
    })
}

/// The line under "Goals based on".
pub(super) const GOALS_HINT: &str =
    "Uses another set's card counts as targets for yours. Your set's cards, name and frames are unaffected.";

/// The goals dropdown's label: "Goals based on: Zendikar (229 cards)", or
/// "Custom (based on Zendikar)" once a goal is set over it.
pub fn goals_label(unknown: Option<&str>, custom: bool, name: &str, size: u32) -> String {
    if let Some(unknown) = unknown {
        format!("Goals based on: unknown set “{unknown}” (using Default)")
    } else if custom {
        format!("Custom (based on {name})")
    } else {
        format!("Goals based on: {name} ({size} cards)")
    }
}

/// A dropdown item: "Zendikar (ZEN, 2009) — 229 cards · goals only".
pub fn preset_item_label(label: &str, size: u32) -> String {
    format!("{label} — {size} cards · goals only")
}

#[cfg(test)]
mod tests {
    use super::{goals_label, preset_item_label, size_edit};
    use card::targets_edit::GoalEdit;

    #[test]
    fn the_dropdown_says_what_the_goals_are_based_on() {
        assert_eq!(goals_label(None, false, "Zendikar", 229), "Goals based on: Zendikar (229 cards)");
        assert_eq!(goals_label(None, false, "Default", 261), "Goals based on: Default (261 cards)");
        assert_eq!(goals_label(None, true, "Zendikar", 229), "Custom (based on Zendikar)");
        assert!(goals_label(Some("alara"), false, "Default", 261).contains("“alara”"));
        assert_eq!(preset_item_label("Zendikar", 229), "Zendikar — 229 cards · goals only");
    }

    #[test]
    fn a_typed_size_is_checked_and_written() {
        assert_eq!(size_edit(" 60 ", 229, 229, true), Ok(Some(GoalEdit::Size(60))));
        assert_eq!(size_edit("229", 229, 229, true), Ok(None));
        // The preset's own size removes `size`; with no preset named it is
        // written out.
        assert_eq!(size_edit("229", 60, 229, true), Ok(Some(GoalEdit::FullSize)));
        assert_eq!(size_edit("229", 60, 229, false), Ok(Some(GoalEdit::Size(229))));
        assert_eq!(size_edit("1", 60, 229, true), Ok(Some(GoalEdit::Size(1))));
        assert_eq!(size_edit("1000", 60, 229, true), Ok(Some(GoalEdit::Size(1000))));
        for bad in ["", "0", "1001", "-5", "12.5", "sixty", "6 0"] {
            assert!(size_edit(bad, 60, 229, true).is_err(), "{bad:?}");
        }
    }
}
