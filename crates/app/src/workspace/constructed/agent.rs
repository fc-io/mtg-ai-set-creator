//! What the agent is told in Constructed: the format of the active tab
//! and its sets, its decks, and the open deck's list
//! ([`crate::agent::AgentContext::play`]). It answers in text only: it is
//! given no actions, and [`Workspace::check_play_actions`] refuses any.
//!
//! The seam for deck edits by the agent: give it actions of their own
//! (`crate::agent::play`), carry them out in place of the refusal through
//! [`Workspace::add_to_deck`] and the open [`DeckView`]'s `edit`, which
//! write only the Play library's deck files, each in its history. A
//! set's `AgentAction`s never apply here: their paths are a set's.

use card::decks::Part;

use super::*;
use crate::agent::AgentAction;

/// The panel's first message in Constructed.
pub(super) const GREETING: &str = "Hi! Ask me about your constructed decks: what the open deck is missing, how its \
                                   mana works out, how it would play. I can read the open deck and its format, but \
                                   I can't change decks yet.";

/// The most cards of the format listed.
const POOL_CARDS: usize = 400;

impl Workspace {
    /// The agent's context: the library as its folder and
    /// [`Self::play_context`].
    pub(in crate::workspace) fn constructed_context(&self, cx: &App) -> AgentContext {
        AgentContext { root: self.root(cx), play: Some(self.play_context(cx)), ..Default::default() }
    }

    /// The format and the open deck, as text.
    fn play_context(&self, cx: &App) -> String {
        let mut out = String::new();
        let Some(folder) = self.active_format(cx) else {
            let names: Vec<&str> = self.formats().iter().map(|format| format.name.as_str()).collect();
            return match names.is_empty() {
                true => "There are no formats yet.\n".into(),
                false => format!("No format is open. The formats: {}.\n", names.join(", ")),
            };
        };
        if let Some(format) = self.format(&folder) {
            out.push_str(&format!("# Format: {}\nIts sets: {}\n", format.name, format.sets.join(", ")));
        }
        let decks: Vec<&str> = self.decks_of(&folder).iter().map(|deck| deck.name.as_str()).collect();
        if !decks.is_empty() {
            out.push_str(&format!("Its decks: {}\n", decks.join(", ")));
        }
        let Some(deck) = self.active_deck(cx) else { return out };
        let deck = deck.read(cx);
        let Some(open) = &deck.open else { return out };
        out.push_str(&format!("\n# Open deck: {}\n", deck.deck_name()));
        if !open.deck.notes.trim().is_empty() {
            out.push_str(&format!("Notes: {}\n", open.deck.notes.trim()));
        }
        for part in Part::ALL {
            let mut lines: Vec<String> = Vec::new();
            for line in open.deck.lines(part).0 {
                let key = line.key();
                lines.push(match deck.pool.get(&key) {
                    Some(card) => format!("{} {}", line.count, describe(card)),
                    None => format!("{} {key} (not in the format's sets)", line.count),
                });
            }
            if part != Part::Interest {
                for (ix, count) in open.deck.basics_of(part).counts().into_iter().enumerate().filter(|(_, n)| *n > 0) {
                    lines.push(format!("{count} {}", card::decks::basic_name(ix)));
                }
            }
            if !lines.is_empty() {
                out.push_str(&format!(
                    "\n## {} ({})\n{}\n",
                    part.title(),
                    open.deck.part_count(part),
                    lines.join("\n")
                ));
            }
        }
        if let Some(facts) = deck.facts() {
            let notes = facts.illegal.iter().map(|illegal| &illegal.message).chain(&facts.hints);
            let notes: Vec<String> = notes.map(|note| format!("- {note}")).collect();
            if !notes.is_empty() {
                out.push_str(&format!("\n## The app's notes on it\n{}\n", notes.join("\n")));
            }
        }
        let others: Vec<String> = deck
            .pool
            .iter()
            .filter(|card| !card.is_token() && Part::ALL.iter().all(|part| open.deck.count_of(*part, card.key) == 0))
            .map(|card| describe(card.card))
            .collect();
        if !others.is_empty() {
            let more = others.len().saturating_sub(POOL_CARDS);
            out.push_str(&format!("\n## The format's other cards\n{}\n", others[..others.len() - more].join("\n")));
            if more > 0 {
                out.push_str(&format!("(and {more} more)\n"));
            }
        }
        out
    }

    /// Refuses `actions` in Constructed: none are given, and a set's would
    /// write a set's files.
    pub(in crate::workspace) fn check_play_actions(&self, actions: &[AgentAction]) -> anyhow::Result<()> {
        anyhow::ensure!(!self.is_constructed() || actions.is_empty(), "The agent can't change decks yet");
        Ok(())
    }
}

/// A card on one line: its name, cost, type line, stats and rules text.
fn describe(card: &card::Card) -> String {
    let mut out = card.name.clone();
    if let Some(cost) = card.mana_cost.as_deref().filter(|cost| !cost.is_empty()) {
        out.push_str(&format!(" {cost}"));
    }
    if let Some(types) = &card.type_line {
        out.push_str(&format!(" · {types}"));
    }
    if let (Some(power), Some(toughness)) = (&card.power, &card.toughness) {
        out.push_str(&format!(" · {power}/{toughness}"));
    }
    if let Some(rules) = card.rules_text.as_deref().filter(|rules| !rules.trim().is_empty()) {
        out.push_str(&format!(" · {}", rules.replace('\n', " ")));
    }
    out
}
