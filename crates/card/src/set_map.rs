//! A compact map of the set for the agent's prompt: what each color group
//! is made of (its rarities, card types, creature types, keywords, mana
//! values and a few of its cards), which cards each archetype has, and
//! how often each of the set's own mechanics is used at each rarity.
//! It complements [`crate::set_facts`], which counts the set as a whole
//! (per rarity, color × rarity, type, curve, keyword by color): the facts
//! say how many, the map says what. It stays within a fixed budget
//! ([`MAP_CHARS`]) however big the set is: fewer example names first,
//! then fewer creature types and keywords per line.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::card::Card;
use crate::design::TARGET_RARITIES;
use crate::keywords;
use crate::project::SetMeta;
use crate::set_facts::{ability_parts, evergreen, has_evergreen_in, subtypes};
use crate::stats::{self, CardType, ColorGroup};

/// The most characters the map takes.
pub const MAP_CHARS: usize = 3_000;

/// How much of each list a line shows: tried biggest first until the map
/// fits [`MAP_CHARS`].
#[derive(Clone, Copy, Debug)]
struct Detail {
    names: usize,
    types: usize,
    keywords: usize,
    archetype_names: usize,
}

const DETAILS: [Detail; 4] = [
    Detail { names: 4, types: 4, keywords: 4, archetype_names: 4 },
    Detail { names: 2, types: 3, keywords: 3, archetype_names: 3 },
    Detail { names: 1, types: 2, keywords: 2, archetype_names: 2 },
    Detail { names: 0, types: 1, keywords: 1, archetype_names: 0 },
];

/// The map, a line each starting "- ", within [`MAP_CHARS`]; empty for a
/// set without cards. Basic lands are left out, as the facts leave them.
pub fn summary(set: &SetMeta, cards: &[&Card]) -> String {
    let cards: Vec<&Card> = cards.iter().copied().filter(|card| !stats::is_basic_land(card)).collect();
    if cards.is_empty() {
        return String::new();
    }
    // Each card's keywords, found once for every try.
    let keywords: Vec<BTreeSet<String>> = cards.iter().map(|card| keywords_of(set, card)).collect();
    let mut last = String::new();
    for detail in DETAILS {
        last = with_detail(set, &cards, &keywords, detail);
        if last.chars().count() <= MAP_CHARS {
            return last;
        }
    }
    // Still over: whole lines from the end.
    let mut out = String::new();
    for line in last.lines() {
        if out.chars().count() + line.chars().count() + 1 > MAP_CHARS {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim_end().to_string()
}

/// The map with `detail`, `keywords` being each card's ([`keywords_of`]).
fn with_detail(set: &SetMeta, cards: &[&Card], keywords: &[BTreeSet<String>], detail: Detail) -> String {
    let mut lines: Vec<String> =
        ColorGroup::ALL.iter().filter_map(|group| group_line(*group, cards, keywords, detail)).collect();
    lines.extend(archetype_line(set, cards, detail.archetype_names));
    lines.extend(mechanics_line(set, cards, keywords));
    lines.join("\n")
}

/// Most first, then by name: "Zombie 20, Human 2".
fn ranked(counts: BTreeMap<String, usize>, top: usize) -> Vec<String> {
    let mut entries: Vec<(String, usize)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries.into_iter().take(top).map(|(name, n)| format!("{name} {n}")).collect()
}

/// The keywords (the set's and evergreen ones) on `card`'s faces.
fn keywords_of(set: &SetMeta, card: &Card) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for keyword in set.keywords.iter().filter(|k| !k.head().is_empty()) {
        if keywords::preview::uses(card, keyword) {
            out.insert(keyword.name.trim().to_string());
        }
    }
    let faces: Vec<Vec<String>> = card.face_cards().iter().map(ability_parts).collect();
    for keyword in evergreen() {
        if set.keywords.iter().any(|k| k.head().eq_ignore_ascii_case(keyword)) {
            continue;
        }
        if faces.iter().any(|parts| has_evergreen_in(parts, keyword)) {
            let mut name = keyword.to_string();
            name[..1].make_ascii_uppercase();
            out.insert(name);
        }
    }
    out
}

/// A color group's line: "- Black 23 (C20 U2 R1 M0): creature 21, instant
/// 2 · types Zombie 20, Human 1 · keywords Lifelink 5 · mana value 2–5 ·
/// e.g. Ashen Embalmer, Hollow Tithe".
fn group_line(group: ColorGroup, cards: &[&Card], keywords: &[BTreeSet<String>], detail: Detail) -> Option<String> {
    let (mine, mine_keywords): (Vec<&Card>, Vec<&BTreeSet<String>>) =
        cards.iter().copied().zip(keywords).filter(|(card, _)| ColorGroup::of(card) == group).unzip();
    if mine.is_empty() {
        return None;
    }
    let mut rarities = [0usize; 4];
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    let mut creature_types: BTreeMap<String, usize> = BTreeMap::new();
    let mut keyword_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut values = BTreeSet::new();
    for (card, card_keywords) in mine.iter().zip(mine_keywords) {
        let rarity = card.rarity.as_deref().unwrap_or("").to_lowercase();
        if let Some(ix) = TARGET_RARITIES.iter().position(|r| r.name() == rarity) {
            rarities[ix] += 1;
        }
        for kind in CardType::all_of(card) {
            *types.entry(kind.key().to_string()).or_default() += 1;
        }
        let subtypes: BTreeSet<String> = card
            .face_cards()
            .iter()
            .filter(|face| CardType::Creature.is_of(face))
            .flat_map(|face| subtypes(face.type_line.as_deref().unwrap_or("")))
            .collect();
        for subtype in subtypes {
            *creature_types.entry(subtype).or_default() += 1;
        }
        for keyword in card_keywords {
            *keyword_counts.entry(keyword.clone()).or_default() += 1;
        }
        if !stats::is_land(card) {
            values.insert(card.mana_value());
        }
    }
    let split: Vec<String> =
        TARGET_RARITIES.iter().zip(rarities).map(|(r, n)| format!("{}{n}", r.name()[..1].to_uppercase())).collect();
    let mut out = format!("- {} {} ({}): {}", group.label(), mine.len(), split.join(" "), ranked(types, 4).join(", "));
    let creature_types = ranked(creature_types, detail.types);
    if !creature_types.is_empty() {
        let _ = write!(out, " · types {}", creature_types.join(", "));
    }
    let keywords = ranked(keyword_counts, detail.keywords);
    if !keywords.is_empty() {
        let _ = write!(out, " · keywords {}", keywords.join(", "));
    }
    match (values.first(), values.last()) {
        (Some(low), Some(high)) if low == high => {
            let _ = write!(out, " · mana value {low}");
        }
        (Some(low), Some(high)) => {
            let _ = write!(out, " · mana value {low}–{high}");
        }
        _ => {}
    }
    if detail.names > 0 {
        let names = example_names(&mine, detail.names);
        if !names.is_empty() {
            let _ = write!(out, " · e.g. {}", names.join(", "));
        }
    }
    Some(out)
}

/// `n` of the group's cards, by rarity from common up then by name, so
/// the line shows what the group's commons look like first.
fn example_names(cards: &[&Card], n: usize) -> Vec<String> {
    let rank = |card: &Card| {
        let rarity = card.rarity.as_deref().unwrap_or("").to_lowercase();
        TARGET_RARITIES.iter().position(|r| r.name() == rarity).unwrap_or(TARGET_RARITIES.len())
    };
    let mut sorted: Vec<&Card> = cards.to_vec();
    sorted.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    let mut names: Vec<String> = Vec::new();
    for card in sorted {
        let name = card.full_name();
        if !name.trim().is_empty() && !names.contains(&name) {
            names.push(name);
        }
        if names.len() >= n {
            break;
        }
    }
    names
}

/// "- Archetype cards (tagged): BR Sacrifice 3 (Ashen Leech, …); UB …";
/// none when no card is tagged.
fn archetype_line(set: &SetMeta, cards: &[&Card], names: usize) -> Option<String> {
    let parts: Vec<String> = set
        .archetypes
        .iter()
        .filter_map(|archetype| {
            let tagged: Vec<&Card> =
                cards.iter().copied().filter(|card| crate::design::tagged_for(card, &archetype.pair)).collect();
            if tagged.is_empty() {
                return None;
            }
            let shown = example_names(&tagged, names);
            let list = match shown.is_empty() {
                true => String::new(),
                false => format!(" ({})", shown.join(", ")),
            };
            Some(format!("{} {} {}{list}", archetype.pair, archetype.name.trim(), tagged.len()))
        })
        .collect();
    (!parts.is_empty()).then(|| format!("- Archetype cards (tagged): {}", parts.join("; ")))
}

/// The set's own keywords by rarity, and the evergreen ones the set uses
/// most, by color group: "- Mechanics by rarity (C/U/R/M): Tidecall 12
/// (9/2/1/0; set keyword), Flying 10 (4/3/2/1)". New World Order shows in
/// how much of a mechanic is at common.
fn mechanics_line(set: &SetMeta, cards: &[&Card], keywords: &[BTreeSet<String>]) -> Option<String> {
    let mut counts: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    for (card, card_keywords) in cards.iter().zip(keywords) {
        let rarity = card.rarity.as_deref().unwrap_or("").to_lowercase();
        let Some(ix) = TARGET_RARITIES.iter().position(|r| r.name() == rarity) else { continue };
        for keyword in card_keywords {
            counts.entry(keyword.clone()).or_default()[ix] += 1;
        }
    }
    let own: BTreeSet<String> = set.keywords.iter().map(|k| k.name.trim().to_string()).collect();
    let mut entries: Vec<(String, [usize; 4])> = counts.into_iter().collect();
    // The set's own first, then most used.
    entries.sort_by(|a, b| {
        let total = |e: &(String, [usize; 4])| e.1.iter().sum::<usize>();
        own.contains(&b.0).cmp(&own.contains(&a.0)).then(total(b).cmp(&total(a))).then_with(|| a.0.cmp(&b.0))
    });
    let parts: Vec<String> = entries
        .iter()
        .take(8)
        .map(|(name, split)| {
            let total: usize = split.iter().sum();
            let tag = if own.contains(name) { "; set keyword" } else { "" };
            format!("{name} {total} ({}{tag})", split.map(|n| n.to_string()).join("/"))
        })
        .collect();
    (!parts.is_empty()).then(|| format!("- Mechanics by rarity (common/uncommon/rare/mythic): {}", parts.join(", ")))
}

#[cfg(test)]
#[path = "set_map_tests.rs"]
mod tests;
