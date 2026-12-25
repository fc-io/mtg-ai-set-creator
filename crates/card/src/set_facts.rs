//! Facts about a set that the app computes for the agent's prompt, so the
//! model never counts or derives what the app can: counts per rarity, color
//! × rarity, type and mana value, creature stats per mana value, creature
//! types, keyword use per color, archetypes, duplicate names and which cards
//! still lack flavor text or an art prompt. Each line is short, and lists
//! keep their top entries only, so the section stays small in a big set.
//! Basic lands are left out of the counts, as the goals leave them out
//! ([`crate::design`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::card::Card;
use crate::design::{Report, TARGET_RARITIES};
use crate::keywords::{self, Keyword};
use crate::project::SetMeta;
use crate::stats::{self, CURVE_MAX, CardType, ColorGroup};

/// How many entries a list of creature types or keywords shows.
pub const TOP: usize = 10;
/// How many cards a "missing on" list names.
pub const NAMED: usize = 5;

/// Magic's evergreen keyword abilities the facts count: the ones the lints
/// know ([`crate::lint::KEYWORD_ORDER`]), flash and ward.
pub(crate) fn evergreen() -> impl Iterator<Item = &'static str> {
    crate::lint::KEYWORD_ORDER.into_iter().chain(["flash", "ward"])
}

/// All the facts, a line each starting "- "; empty for a set with no cards.
pub fn summary(set: &SetMeta, cards: &[&Card]) -> String {
    if cards.is_empty() {
        return String::new();
    }
    let report = Report::of(set, cards.iter().copied());
    let lines = [
        Some(counts(&report)),
        color_rarity(&report),
        types(&report),
        curve(&report),
        creature_stats(cards),
        creature_types(cards, TOP),
        keyword_uses(cards, &set.keywords, TOP),
        archetypes(&report),
        duplicate_names(cards),
        Some(text_status(cards, NAMED)),
    ];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// The card count and the rarities: "- 12 cards (1 basic land apart):
/// 6 common, 3 uncommon, 1 rare, 1 mythic".
pub fn counts(report: &Report) -> String {
    let basics = match report.basics {
        0 => String::new(),
        1 => " (1 basic land apart)".into(),
        n => format!(" ({n} basic lands apart)"),
    };
    let rarities: Vec<String> =
        TARGET_RARITIES.iter().zip(report.rarities).map(|(rarity, n)| format!("{n} {}", rarity.name())).collect();
    let cards = if report.cards == 1 { "1 card".to_string() } else { format!("{} cards", report.cards) };
    format!("- {cards}{basics}: {}", rarities.join(", "))
}

/// Each color group's cards and its split by rarity, groups with none left
/// out: "- Color (common/uncommon/rare/mythic): White 3 (2/1/0/0), …".
pub fn color_rarity(report: &Report) -> Option<String> {
    let groups: Vec<String> = ColorGroup::ALL
        .iter()
        .enumerate()
        .filter(|(g, _)| report.colors[*g] > 0)
        .map(|(g, group)| {
            let split = report.skeleton[g].map(|n| n.to_string()).join("/");
            format!("{} {} ({split})", group.label(), report.colors[g])
        })
        .collect();
    (!groups.is_empty()).then(|| format!("- Color (common/uncommon/rare/mythic): {}", groups.join(", ")))
}

/// The main card types with any cards: "- Types (an artifact creature
/// counts in both): 7 creature, 2 instant".
pub fn types(report: &Report) -> Option<String> {
    let types: Vec<String> = CardType::ALL
        .iter()
        .zip(report.types)
        .filter(|(_, n)| *n > 0)
        .map(|(kind, n)| format!("{n} {}", kind.key()))
        .collect();
    (!types.is_empty()).then(|| format!("- Types (an artifact creature counts in both): {}", types.join(", ")))
}

/// The nonland curve: "- Nonland curve, mana value 0 to 7+: 0 / 2 / …".
pub fn curve(report: &Report) -> Option<String> {
    (report.curve.iter().sum::<u32>() > 0)
        .then(|| format!("- Nonland curve, mana value 0 to 7+: {}", report.curve.map(|n| n.to_string()).join(" / ")))
}

/// Creatures (by their front face, with a number for power and toughness)
/// per mana value 0 to 6+, with their average power and toughness:
/// "- Creatures by mana value (count, average P/T): 1: 1 (1.0/1.0), …".
pub fn creature_stats(cards: &[&Card]) -> Option<String> {
    const LAST: usize = CURVE_MAX - 1;
    let mut buckets = [(0u32, 0f32, 0f32); LAST + 1];
    for card in cards.iter().filter(|card| stats::is_creature(card)) {
        let number = |value: &Option<String>| value.as_deref().and_then(|v| v.trim().parse::<f32>().ok());
        let (Some(power), Some(toughness)) = (number(&card.power), number(&card.toughness)) else { continue };
        let bucket = &mut buckets[(card.mana_value() as usize).min(LAST)];
        *bucket = (bucket.0 + 1, bucket.1 + power, bucket.2 + toughness);
    }
    let parts: Vec<String> = buckets
        .iter()
        .enumerate()
        .filter(|(_, (n, _, _))| *n > 0)
        .map(|(value, (n, power, toughness))| {
            let mv = if value == LAST { format!("{value}+") } else { value.to_string() };
            let count = *n as f32;
            format!("{mv}: {n} ({:.1}/{:.1})", power / count, toughness / count)
        })
        .collect();
    (!parts.is_empty()).then(|| format!("- Creatures by mana value (count, average P/T): {}", parts.join(", ")))
}

/// The subtypes after the dash of a type line.
pub(crate) fn subtypes(type_line: &str) -> Vec<String> {
    let after = type_line
        .split_once(['—', '–'])
        .map(|(_, rest)| rest)
        .or_else(|| type_line.split_once(" - ").map(|(_, rest)| rest));
    after.unwrap_or("").split_whitespace().map(str::to_string).collect()
}

/// The most common creature types, a card counted once per type any of
/// its creature faces has: "- Creature types (top 10 of 14): Human 3, …".
pub fn creature_types(cards: &[&Card], top: usize) -> Option<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for card in cards {
        let types: BTreeSet<String> = card
            .face_cards()
            .iter()
            .filter(|face| CardType::Creature.is_of(face))
            .flat_map(|face| subtypes(face.type_line.as_deref().unwrap_or("")))
            .collect();
        for kind in types {
            *counts.entry(kind).or_default() += 1;
        }
    }
    let list = top_list(counts.into_iter().map(|(name, n)| (name.clone(), n, format!("{name} {n}"))).collect(), top)?;
    Some(format!("- Creature types{list}"))
}

/// The keyword abilities of a face's rules text, in lower case, for
/// [`has_evergreen_in`].
pub(crate) fn ability_parts(face: &Card) -> Vec<String> {
    let rules = crate::rules_markup::plain(face.rules_text.as_deref().unwrap_or(""));
    rules.split('\n').filter_map(keywords::keyword_abilities).flatten().map(|part| part.to_lowercase()).collect()
}

/// Whether a face whose [`ability_parts`] are `parts` has the evergreen
/// keyword `keyword` (lower case) in its keyword lines: "Flying", "Ward
/// {2}", "Vigilance, lifelink".
pub(crate) fn has_evergreen_in(parts: &[String], keyword: &str) -> bool {
    parts
        .iter()
        .any(|part| part == keyword || part.strip_prefix(keyword).is_some_and(|rest| rest.starts_with([' ', '—', '-'])))
}

/// How many cards use each keyword, the set's own and Magic's evergreen
/// ones, with the color groups they are in, most used first: "- Keywords
/// (cards, by color group W U B R G M C L): Flying 3 (W2 U1), Pack 2 (G2;
/// set keyword), …".
pub fn keyword_uses(cards: &[&Card], set_keywords: &[Keyword], top: usize) -> Option<String> {
    let mut found: Vec<(String, usize, String)> = Vec::new();
    // Each card's color group and its faces' keyword abilities, found
    // once for every keyword.
    let groups_of: Vec<usize> = cards.iter().map(|card| ColorGroup::of(card).index()).collect();
    let faces: Vec<Vec<Vec<String>>> =
        cards.iter().map(|card| card.face_cards().iter().map(ability_parts).collect()).collect();
    let mut add = |name: String, set: bool, uses: &dyn Fn(usize) -> bool| {
        let mut groups = [0usize; 8];
        for ix in (0..cards.len()).filter(|&ix| uses(ix)) {
            groups[groups_of[ix]] += 1;
        }
        let total: usize = groups.iter().sum();
        if total == 0 {
            return;
        }
        let by_group: Vec<String> = ColorGroup::ALL
            .iter()
            .zip(groups)
            .filter(|(_, n)| *n > 0)
            .map(|(group, n)| format!("{}{n}", group.letter()))
            .collect();
        let own = if set { "; set keyword" } else { "" };
        found.push((name.clone(), total, format!("{name} {total} ({}{own})", by_group.join(" "))));
    };
    for keyword in set_keywords.iter().filter(|k| !k.head().is_empty()) {
        add(keyword.name.trim().to_string(), true, &|ix| keywords::preview::uses(cards[ix], keyword));
    }
    for keyword in evergreen() {
        if set_keywords.iter().any(|k| k.head().eq_ignore_ascii_case(keyword)) {
            continue;
        }
        let mut name = keyword.to_string();
        name[..1].make_ascii_uppercase();
        add(name, false, &|ix| faces[ix].iter().any(|parts| has_evergreen_in(parts, keyword)));
    }
    let list = top_list(found, top)?;
    Some(format!("- Keywords{list} (cards, by color group W U B R G M C L)"))
}

/// `entries` (name, count, shown) most first, then by name, at most `top`:
/// " (top 10 of 14): A 3, B 2, …", or ": A 3, B 2" when all fit; `None`
/// for none.
fn top_list(mut entries: Vec<(String, usize, String)>, top: usize) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let all = entries.len();
    let shown: Vec<String> = entries.into_iter().take(top).map(|(_, _, shown)| shown).collect();
    let head = if all > top { format!(" (top {top} of {all})") } else { String::new() };
    Some(format!("{head}: {}", shown.join(", ")))
}

/// Each archetype's tagged cards, commons and signpost uncommons:
/// "- Archetypes (tagged cards; signpost uncommons): WU Skies 2 (1
/// common; signpost Sky Signpost), RG Stompy 0 (no signpost)".
pub fn archetypes(report: &Report) -> Option<String> {
    let parts: Vec<String> = report
        .archetypes
        .iter()
        .map(|a| {
            let commons = if a.tagged > 0 { format!("{} common; ", a.commons) } else { String::new() };
            let signposts = match a.signposts.as_slice() {
                [] => "no signpost".to_string(),
                names => format!("signpost {}", names.join(", ")),
            };
            format!("{} {} {} ({commons}{signposts})", a.pair, a.name.trim(), a.tagged)
        })
        .collect();
    (!parts.is_empty()).then(|| format!("- Archetypes (tagged cards; signpost uncommons): {}", parts.join(", ")))
}

/// Names more than one card has (in any case), basic lands apart:
/// "- Duplicate names: Shock ×2".
pub fn duplicate_names(cards: &[&Card]) -> Option<String> {
    let mut names: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for card in cards.iter().filter(|card| !stats::is_basic_land(card) && !card.name.trim().is_empty()) {
        let entry = names.entry(card.name.trim().to_lowercase()).or_insert_with(|| (card.name.trim().to_string(), 0));
        entry.1 += 1;
    }
    let dupes: Vec<String> =
        names.into_values().filter(|(_, n)| *n > 1).map(|(name, n)| format!("{name} ×{n}")).collect();
    (!dupes.is_empty()).then(|| format!("- Duplicate names: {}", dupes.join(", ")))
}

/// How many cards have flavor text and an art prompt, naming the first
/// `named` without an art prompt: "- Flavor text on 3 of 5 cards;
/// art_prompt on 4 of 5 (missing: Bolt)".
pub fn text_status(cards: &[&Card], named: usize) -> String {
    let flavor = cards.iter().filter(|card| card.flavor_text.as_deref().is_some_and(|t| !t.trim().is_empty())).count();
    let missing: Vec<&str> = cards
        .iter()
        .filter(|card| card.art_prompt.as_ref().is_none_or(|prompts| prompts.count() == 0))
        .map(|card| card.name.trim())
        .collect();
    let total = cards.len();
    let mut out =
        format!("- Flavor text on {flavor} of {total} cards; art_prompt on {} of {total}", total - missing.len());
    if !missing.is_empty() {
        let mut list = missing.iter().take(named).copied().collect::<Vec<_>>().join(", ");
        if missing.len() > named {
            list.push_str(&format!(", +{} more", missing.len() - named));
        }
        out.push_str(&format!(" (missing: {list})"));
    }
    out
}

#[cfg(test)]
#[path = "set_facts_tests.rs"]
mod tests;
