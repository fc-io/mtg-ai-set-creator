//! `compare_sets`: the open set beside real Magic sets, counted by the app
//! (`card::compare::side`). Only sets on this computer: those whose numbers
//! the app comes with (`card::presets`), and the person's other sets, Magic's
//! own that they have added among them.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, ensure};
use card::Card;
use card::compare::side::{Side, table, without_text};
use serde_json::{Value, json};

use super::For;
use super::server::MakeTool;
use crate::agent::card_links::NO_LINK;
use crate::agent::other_sets::{self, OtherSet};

/// The most sets beside the open one.
const MOST: usize = 4;
/// The rows of shares a person is shown.
const SHOWN: usize = 12;

/// The sets that come with the app, by name.
fn built_in() -> impl Iterator<Item = &'static card::presets::Preset> {
    card::presets::all().iter().filter(|preset| !card::reference::own_cards(&preset.id).is_empty())
}

pub(super) fn sets(root: &Path, name: &str, cards: &[&Card], args: &Value, reader: For) -> anyhow::Result<String> {
    beside(name, cards, &super::names(args.get("with")), &other_sets::discover(root), reader)
}

/// The set `name` of `cards` beside those called `with`, of the app's own and
/// `others`.
fn beside(name: &str, cards: &[&Card], with: &[String], others: &[OtherSet], reader: For) -> anyhow::Result<String> {
    let known = || {
        let own = built_in().map(|preset| preset.name.clone());
        own.chain(others.iter().map(|set| set.name.clone())).collect::<Vec<_>>().join(", ")
    };
    if with.is_empty() {
        bail!("Say which sets to compare with. On this computer: {}.", known());
    }
    ensure!(with.len() <= MOST, "At most {MOST} sets at a time.");
    let name = if name.trim().is_empty() { "This set" } else { name };
    let (mut sides, mut missing) = (vec![Side::of_cards(name, cards.iter().copied())], Vec::new());
    for wanted in with {
        // One added has its cards' text too, so it goes before the numbers.
        if let Some(set) = others.iter().find(|set| set.is(wanted)) {
            let cards = crate::agent::linked::load_set(&set.root)
                .map(|meta| crate::workspace::Workspace::agent_cards(&set.root, &meta))?;
            sides.push(Side::of_cards(&set.name, cards.iter().map(|(_, card)| card)));
        } else if let Some(preset) = card::presets::find(wanted) {
            sides.push(Side::of_preset(preset));
        } else {
            missing.push(wanted.as_str());
        }
    }
    let mut out = String::new();
    if sides.len() > 1 {
        let person = reader == For::Person;
        // A row's name is no card, whatever cards are called ("Counterspells").
        let label = |label: &str| if person { format!("{NO_LINK}{label}") } else { label.to_owned() };
        out = table(&sides, if person { SHOWN } else { usize::MAX }, &label);
        out.push_str("\nThe greatest differences first; shares are of each set's own cards.");
        let unknown = without_text(&sides);
        if !unknown.is_empty() {
            let _ = write!(
                out,
                " The app has no card texts of {}, so removal, card draw and the like aren't compared.",
                unknown.join(" and ")
            );
        }
    }
    if !missing.is_empty() {
        out = format!(
            "{} isn't on this computer, so it can't be compared: the person can add a real set with File ▸ Add Magic \
             Set…. There are: {}.\n\n{out}",
            missing.join(", "),
            known()
        );
    }
    Ok(out.trim().to_owned())
}

pub(super) fn tool(tool: &MakeTool) -> Value {
    tool(
        "compare_sets",
        "Compare with other sets",
        "The set side by side with real Magic sets (or the user's others) on this computer: rarities, colors, types, curve, creatures, and removal and other roles where the text is known.",
        json!({"with": {"type": "array", "items": {"type": "string"}, "description": "Names or codes, at most 4."}}),
        &["with"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards() -> Vec<Card> {
        let card = |name: &str, types: &str, rules: &str| Card {
            name: name.into(),
            type_line: Some(types.into()),
            rules_text: Some(rules.into()),
            mana_cost: Some("{1}{R}".into()),
            ..Default::default()
        };
        vec![card("Shock", "Instant", "Shock deals 2 damage to any target."), card("Bear", "Creature — Bear", "")]
    }

    fn ask(with: &[&str], others: &[OtherSet]) -> anyhow::Result<String> {
        let cards = cards();
        let with: Vec<String> = with.iter().map(|name| name.to_string()).collect();
        beside("Mine", &cards.iter().collect::<Vec<_>>(), &with, others, For::Model)
    }

    #[test]
    fn the_sets_the_app_has_are_compared_and_others_are_named_missing() {
        let text = ask(&["Zendikar", "blb", "Alara"], &[]).unwrap();
        assert!(text.contains("Alara isn't on this computer") && text.contains("File ▸ Add Magic Set…"), "{text}");
        assert!(text.contains("|  | Mine | Zendikar (ZEN) | Bloomburrow (BLB) |"), "{text}");
        assert!(
            text.contains("The app has no card texts of Zendikar (ZEN) and Bloomburrow (BLB), so removal"),
            "{text}"
        );
        assert!(!text.contains("not known") && !text.contains("| Removal"), "{text}");
        let none = ask(&["Alara"], &[]).unwrap();
        assert!(!none.contains("| Cards |") && none.contains("There are: ") && none.contains("Zendikar"), "{none}");
        assert!(ask(&[], &[]).unwrap_err().to_string().contains("Bloomburrow"));
        assert!(ask(&["a", "b", "c", "d", "e"], &[]).is_err());
    }

    #[test]
    fn a_set_the_person_added_has_its_roles_counted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = 'Zendikar'\ncode = 'ZEN'\n").unwrap();
        for (ix, card) in cards().iter().enumerate() {
            std::fs::write(dir.path().join(format!("card/{ix}.toml")), card.to_toml()).unwrap();
        }
        let others = [OtherSet::read(dir.path()).unwrap()];
        let text = ask(&["zen"], &others).unwrap();
        assert!(text.contains("|  | Mine | Zendikar |") && text.contains("| Removal | 1 (50%) | 1 (50%) |"), "{text}");
    }
}
