//! The one-click fixes of several lints on a card at once, as pressing each
//! of Issues' Fix buttons gives: what the agent's `fix_lints` does
//! (`docs/agent.md`, "Fixing lints exactly").

use std::path::Path;

use super::{Lint, apply_fix, art, lint_for_set};
use crate::SetMeta;

/// The most fixes made on a card: only guards against one that brings its
/// lint back.
const MOST: usize = 64;

/// What [`fix_many`] did to a card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fixed {
    /// The card's text with the fixes; as it was when there were none.
    pub text: String,
    /// The lints fixed, one per fix, in order.
    pub fixed: Vec<&'static str>,
    /// Those of the kinds asked for that are left: without a fix of the
    /// app's, or one that renames a file, which is its button's.
    pub left: Vec<Lint>,
}

/// Every lint of the card whose file holds `text`, as Issues lists them.
pub fn all_lints(root: &Path, text: &str, set: &SetMeta) -> anyhow::Result<Vec<Lint>> {
    let card = set.parse_card(text)?;
    let mut lints = lint_for_set(&card, set);
    lints.extend(art::card_art_lints(root, &card));
    Ok(lints)
}

/// Whether `lint` has a fix that changes only the card's file.
pub fn is_fixable(lint: &Lint) -> bool {
    lint.fix.as_ref().is_some_and(|fix| fix.rename.is_none())
}

/// `text` (a card file of the set at `root`) with the fixes of the lints
/// `ids` (every kind when empty) applied, linted again after each. Nothing
/// but the text returned is changed.
pub fn fix_many(root: &Path, text: &str, ids: &[String], set: &SetMeta) -> anyhow::Result<Fixed> {
    let wanted = |lint: &Lint| ids.is_empty() || ids.iter().any(|id| id == lint.id);
    let mut out = Fixed { text: text.to_owned(), ..Fixed::default() };
    // Fixes that change nothing aren't tried again.
    let mut idle: Vec<Lint> = Vec::new();
    loop {
        let mut lints = all_lints(root, &out.text, set)?;
        lints.retain(wanted);
        let next = lints.iter().find(|lint| is_fixable(lint) && !idle.contains(lint));
        let Some((lint, fix)) =
            next.and_then(|lint| Some((lint, lint.fix.as_ref()?))).filter(|_| out.fixed.len() < MOST)
        else {
            out.left = lints;
            return Ok(out);
        };
        let new = apply_fix(&out.text, fix)?;
        match new == out.text {
            true => idle.push(lint.clone()),
            false => {
                out.fixed.push(lint.id);
                out.text = new;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = "name = \"Hound\" # its name\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature - Dog\"\n\
                        rules_text = \"When Hound enters the battlefield, draw a card.\"\npower = \"2\"\n";

    fn fixed(ids: &[&str]) -> Fixed {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        fix_many(Path::new("/nowhere"), CARD, &ids, &SetMeta::default()).unwrap()
    }

    #[test]
    fn every_kind_is_fixed_exactly_and_the_rest_told() {
        let done = fixed(&[]);
        assert!(done.fixed.contains(&"etb-wording"), "{done:?}");
        assert!(done.text.contains("enters, draw a card.") && !done.text.contains("the battlefield"), "{}", done.text);
        assert!(done.text.starts_with("name = \"Hound\" # its name\n"), "{}", done.text);
        // Its toughness is a person's to give.
        assert!(done.left.iter().all(|lint| !is_fixable(lint)) && !done.left.is_empty(), "{:?}", done.left);
        // Nothing more to do on what it made.
        let again = fix_many(Path::new("/nowhere"), &done.text, &[], &SetMeta::default()).unwrap();
        assert_eq!((again.fixed.len(), &again.text), (0, &done.text));
    }

    #[test]
    fn only_the_kinds_asked_for_are_touched() {
        let done = fixed(&["etb-wording"]);
        assert!(done.fixed.iter().all(|id| *id == "etb-wording") && done.left.is_empty(), "{done:?}");
        assert!(done.text.contains("Creature - Dog"), "{}", done.text);
        assert_eq!(fixed(&["no-such-lint"]).text, CARD);
        // As Issues' own Fix does it.
        let one = super::super::fix_all_of(Path::new("/nowhere"), CARD, "etb-wording", &SetMeta::default()).unwrap();
        assert_eq!(one.as_deref(), Some(done.text.as_str()));
    }

    #[test]
    fn a_text_that_doesnt_read_is_an_error() {
        assert!(fix_many(Path::new("/nowhere"), "name = ", &[], &SetMeta::default()).is_err());
    }
}
