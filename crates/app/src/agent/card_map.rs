//! The set's cards in the prompt besides the card list's line each
//! ([`super::prompt`]): the cards chosen for the request in full
//! ([`relevant_section`], [`super::relevance::top_cards`]), and the card
//! list's smaller forms for a set too big for the budget ([`smaller`]):
//! grouped by color and rarity with file, name and cost, then file names
//! only.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::AgentContext;
use super::prompt::file_name;
use super::relevance::Ranked;

/// The cards chosen for the request, each as its whole TOML (cut at
/// [`super::refs::MAX_FILE_CHARS`]) with why it was chosen; empty when
/// none was.
/// AI prompt: agent-request
pub fn relevant_section(context: &AgentContext, chosen: &[Ranked]) -> String {
    if chosen.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# The cards this request is most about, in full (chosen by the app: named in the message, open in tabs, \
         linked to the open card, or most like what is asked; the card list above has every card)\n",
    );
    for ranked in chosen {
        let Some((path, card)) = context.cards.iter().find(|(path, _)| *path == ranked.path) else { continue };
        let text = card.to_toml();
        let text = text.trim();
        let len = text.chars().count();
        let shown: String = text.chars().take(super::refs::MAX_FILE_CHARS).collect();
        let _ = writeln!(out, "\n## {} ({})\n```toml\n{shown}\n```", file_name(path), ranked.why.join(", "));
        if let Some(user) = context.memory.user_fields(path) {
            out.push_str(&super::memory::authorship::line(user));
        }
        if len > super::refs::MAX_FILE_CHARS {
            let _ = writeln!(
                out,
                "(Cut: only the first {} of its {len} characters are here.)",
                super::refs::MAX_FILE_CHARS
            );
        }
    }
    out
}

/// The card list's smaller forms, biggest first: grouped by color and
/// rarity, a card as "file Name {cost}"; then file names only.
pub fn smaller(context: &AgentContext) -> Vec<String> {
    if context.cards.is_empty() {
        return Vec::new();
    }
    // By (color's place, rarity's place, color, rarity): each card's line and file stem.
    type Group = (usize, usize, &'static str, String);
    let mut groups: BTreeMap<Group, Vec<(String, String)>> = BTreeMap::new();
    for (path, card) in &context.cards {
        let (order, color) = group(card);
        let rarity = card.rarity.clone().unwrap_or_else(|| "no rarity".into()).to_lowercase();
        let rank = ["common", "uncommon", "rare", "mythic"].iter().position(|r| *r == rarity).unwrap_or(4);
        let cost = card.mana_cost.as_deref().map(|cost| format!(" {cost}")).unwrap_or_default();
        let line = format!("{} {}{cost}", file_name(path), card.full_name());
        let stem = file_name(path).trim_end_matches(".toml").to_string();
        groups.entry((order, rank, color, rarity)).or_default().push((line, stem));
    }
    let mut grouped = format!(
        "# Cards ({}), too many for a line each: grouped by color and rarity, each as file, name and cost \
         (ask about a card by name for its text)\n",
        context.cards.len()
    );
    let mut names = format!(
        "# Cards ({}), too many to list each: their file names (without .toml) by color and rarity (ask about a card \
         by name for its text)\n",
        context.cards.len()
    );
    for ((_, _, color, rarity), cards) in &groups {
        let lines: Vec<&str> = cards.iter().map(|(line, _)| line.as_str()).collect();
        let stems: Vec<&str> = cards.iter().map(|(_, stem)| stem.as_str()).collect();
        let _ = writeln!(grouped, "{color} {rarity} ({}): {}", cards.len(), lines.join("; "));
        let _ = writeln!(names, "{color} {rarity} ({}): {}", cards.len(), stems.join(", "));
    }
    vec![grouped, names]
}

/// A card's color group for the grouped list, with its place: White to
/// Green, Multicolor, Colorless, Land.
fn group(card: &card::Card) -> (usize, &'static str) {
    let is_land = card.type_line.as_deref().is_some_and(|line| line.to_lowercase().contains("land"));
    let colors = card::mana::colors(&card.colour_costs());
    match colors.as_slice() {
        [] if is_land => (7, "Land"),
        [] => (6, "Colorless"),
        [one] => match one.letter() {
            'W' => (0, "White"),
            'U' => (1, "Blue"),
            'B' => (2, "Black"),
            'R' => (3, "Red"),
            _ => (4, "Green"),
        },
        _ => (5, "Multicolor"),
    }
}
