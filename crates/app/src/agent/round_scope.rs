//! A fresh, focused context for each round of a big job
//! ([`super::job`]): a round's message already says what the job is, what
//! is left and what was done ([`super::prompt::follow_up_request`]), so
//! its request carries only what the round's own items need: the set's
//! rules (set.toml, the card types, the lore always pages, the keywords,
//! the language and its dictionary, the wording: the decisions so far),
//! the cards still to do (the card list without the ones done, and the
//! cards chosen in full among them) and the open card and `@` files. The
//! parts about the whole set (the facts, the set map, the goals, the lore
//! digest, the other sets, the voice, real cards) are left out
//! ([`super::prompt_parts::Section::skip`]); a resumed session keeps its
//! copy of them, so the next message of the user's own finds them as the
//! session last saw them and sends them again only if they changed.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::AgentContext;
use super::prompt_parts::Section;

/// What a round knows of its job.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    /// The files the job changed so far ([`super::job::Done::file`]),
    /// relative to the set.
    pub done: Vec<String>,
}

/// The parts a round leaves out, by key.
pub const SKIPPED: [&str; 11] = [
    "facts",
    "set map",
    "goals",
    "lore",
    "other sets",
    "voice",
    "examples",
    "working on",
    "archive",
    "other cards",
    // The job's own earlier rounds, which its message lists as done.
    "recent",
];

impl Round {
    /// The done files as paths in the set at `root`.
    pub fn done_paths(&self, context: &AgentContext) -> BTreeSet<PathBuf> {
        self.done.iter().map(|file| context.root.join(file)).collect()
    }
}

/// `context` without the cards the round's job did already, for the card
/// list ([`super::prompt`]): what is left to do. `None` outside a round.
pub fn left(context: &AgentContext) -> Option<AgentContext> {
    let round = context.round.as_ref()?;
    let done = round.done_paths(context);
    let cards = context.cards.iter().filter(|(path, _)| !done.contains(path)).cloned().collect();
    Some(AgentContext { cards, ..context.clone() })
}

/// The heading line a round's card list starts with, saying what it
/// leaves out.
pub fn card_list_note(context: &AgentContext) -> String {
    let Some(round) = &context.round else { return String::new() };
    let done = round.done_paths(context);
    let gone = context.cards.iter().filter(|(path, _)| done.contains(path)).count();
    format!(
        "\n# This is a round of a big job: the {gone} cards it did already are left out of the card list below \
         (they are in the list of what is done); the set's other parts are as your earlier rounds saw them.\n"
    )
}

/// Leaves out of a round's `sections` the parts about the whole set
/// ([`SKIPPED`]); print runs too unless the job is about them.
pub fn shape(context: &AgentContext, print: bool, sections: &mut [Section]) {
    if context.round.is_none() {
        return;
    }
    for section in sections.iter_mut() {
        if SKIPPED.contains(&section.key) || (section.key == "print" && !print) {
            section.skip("round");
        }
    }
}
