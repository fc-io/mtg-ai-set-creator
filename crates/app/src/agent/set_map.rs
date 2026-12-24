//! The set map part of the request: what each color group is made of,
//! the archetypes' cards and the mechanics by rarity, within a fixed
//! budget (`card::set_map`, which complements the set facts' counts).
//! It changes only with the set, so it goes with the set's parts.

use super::AgentContext;

/// The part's text: its heading and the map; nothing for a set without
/// cards.
pub fn section(context: &AgentContext) -> String {
    let cards: Vec<&card::Card> = context.cards.iter().map(|(_, card)| card).collect();
    let map = card::set_map::summary(&context.set, &cards);
    if map.is_empty() {
        return String::new();
    }
    format!("\n# Set map (computed by the app: what each color is made of; the commons first in each e.g.)\n{map}\n")
}
