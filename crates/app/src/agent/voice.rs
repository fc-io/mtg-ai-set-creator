//! The set's own voice: a few of its flavor texts and card names as tone
//! examples, so new text sounds like the set rather than like Magic in
//! general. The choice is deterministic: the cards with flavor text the
//! request is most about first ([`super::relevance::rank_cards`]: named,
//! in a tab, of the colors, types and words it names), then the rest by
//! file; a flavor text of a usual length (not a one-liner, not a
//! paragraph) before others. The open card's own is in full already and
//! isn't repeated. The set's history doesn't say who wrote a line, so
//! the user's own lines aren't told apart from the agent's.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::AgentContext;

/// How many flavor texts go in.
pub const FLAVOR_TEXTS: usize = 5;
/// How many names go in besides.
pub const NAMES: usize = 12;
/// The most characters the part takes.
pub const VOICE_CHARS: usize = 1_600;
/// A flavor text longer than this is cut.
const FLAVOR_MAX: usize = 220;

/// The part for `message`: its heading, up to [`FLAVOR_TEXTS`] lines of
/// flavor text and a line of names; nothing when the set has no flavor
/// text and no other names.
pub fn section(context: &AgentContext, message: &str) -> String {
    let open = context.active.as_ref().map(|(path, _)| path.clone());
    let ranked: Vec<PathBuf> = super::relevance::rank_cards(context, message).into_iter().map(|r| r.path).collect();
    // The ranked cards first, then every other card by file.
    let mut order: Vec<&(PathBuf, card::Card)> = Vec::new();
    for path in &ranked {
        if let Some(entry) = context.cards.iter().find(|(p, _)| p == path) {
            order.push(entry);
        }
    }
    let mut rest: Vec<&(PathBuf, card::Card)> = context.cards.iter().filter(|(p, _)| !ranked.contains(p)).collect();
    rest.sort_by(|a, b| a.0.cmp(&b.0));
    order.extend(rest);
    order.retain(|(path, card)| Some(path) != open.as_ref() && !card::stats::is_basic_land(card));
    fn flavor(card: &card::Card) -> Option<&str> {
        card.flavor_text.as_deref().map(str::trim).filter(|text| !text.is_empty())
    }
    let usual = |text: &str| (40..=160).contains(&text.chars().count());
    // Usual lengths first, keeping the order within each.
    let mut with_flavor: Vec<&(PathBuf, card::Card)> =
        order.iter().copied().filter(|(_, c)| flavor(c).is_some()).collect();
    with_flavor.sort_by_key(|(_, card)| !usual(flavor(card).unwrap_or("")));
    let mut out = String::new();
    for (_, card) in with_flavor.iter().take(FLAVOR_TEXTS) {
        let text = flavor(card).unwrap_or("").replace('\n', " ");
        let text = match text.chars().count() > FLAVOR_MAX {
            true => format!("{}…", text.chars().take(FLAVOR_MAX).collect::<String>()),
            false => text,
        };
        let rarity = card.rarity.as_deref().unwrap_or("");
        let line = format!("- {} ({}, {rarity}): \u{201c}{text}\u{201d}\n", card.full_name(), card.frame().name());
        if out.chars().count() + line.chars().count() > VOICE_CHARS {
            break;
        }
        out.push_str(&line);
    }
    let names: Vec<String> =
        order.iter().map(|(_, card)| card.full_name()).filter(|n| !n.trim().is_empty()).take(NAMES).collect();
    if !names.is_empty() {
        let line = format!("Names: {}\n", names.join(", "));
        if out.chars().count() + line.chars().count() <= VOICE_CHARS {
            out.push_str(&line);
        }
    }
    if out.is_empty() {
        return out;
    }
    let mut section = String::from(
        "\n# The set's voice (its own flavor text and names, as tone examples: write new text and names that \
         sound like these; don't copy them)\n",
    );
    let _ = write!(section, "{out}");
    section
}
