//! Whether a card has rules text, in Magic's own words: a *vanilla* card
//! has none (flavour text at most), a *French vanilla* card only keyword
//! abilities ("Flying", "Vigilance, lifelink", "Ward {2}"), any other card
//! has abilities. The card filter's Rules text part ([`crate::filter`])
//! uses it.
//!
//! Only the English `rules_text` counts, never flavour text, the type
//! line or P/T. A line is keywords only when every item on it, split at
//! commas and semicolons and with its reminder text in parentheses left
//! out, is a keyword ability with any parameters it takes: one of Magic's
//! (the evergreen ones the lints know, `lint::rules::KEYWORD_ORDER`, and
//! the others in [`KEYWORDS`]: "Protection from red", "Toxic 2", "Equip
//! {2}") or one of the set's own keywords ([`crate::keywords`]; "Pack 1"),
//! keyword actions ("Scry 1.") left out. A line of reminder text alone,
//! a leveler's `LEVEL` lines and a saga's or class's chapters and levels
//! are rules text.
//!
//! Faces: a card is vanilla when every face is, has abilities when any
//! face has, and is French vanilla otherwise (every face vanilla or
//! keywords only, and some face with a keyword).

use crate::Card;
use crate::keywords::Keyword;

/// What a card's (or a face's) rules text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulesKind {
    /// No rules text.
    Vanilla,
    /// Only keyword abilities.
    KeywordsOnly,
    /// Rules text beyond keywords.
    Abilities,
}

/// What a keyword ability takes after its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Param {
    None,
    /// A number or X: `Toxic 2`, `Crew 3`.
    Number,
    /// A cost: mana symbols (`Equip {2}`), a number then a dash and a
    /// cost (`Suspend 4—{U}`), or words after a dash (`Ward—Pay 3 life.`).
    Cost,
    /// Any words, or none: `Protection from red`, `Enchant creature`.
    Words,
}

/// Magic's keyword abilities beside the evergreen ones (rules 702),
/// lowercase, with what each takes. Landwalk ("Forestwalk") and
/// landcycling ("Plainscycling {2}") are matched by their endings.
const KEYWORDS: &[(&str, Param)] = &[
    ("flash", Param::None),
    ("ward", Param::Cost),
    ("protection", Param::Words),
    ("enchant", Param::Words),
    ("equip", Param::Cost),
    ("hexproof", Param::Words),
    ("shroud", Param::None),
    ("fear", Param::None),
    ("intimidate", Param::None),
    ("infect", Param::None),
    ("wither", Param::None),
    ("changeling", Param::None),
    ("devoid", Param::None),
    ("phasing", Param::None),
    ("flanking", Param::None),
    ("horsemanship", Param::None),
    ("banding", Param::None),
    ("affinity", Param::Words),
    ("partner", Param::Words),
    ("champion", Param::Words),
    ("splice", Param::Words),
    ("fortify", Param::Cost),
    ("kicker", Param::Cost),
    ("multikicker", Param::Cost),
    ("cycling", Param::Cost),
    ("flashback", Param::Cost),
    ("buyback", Param::Cost),
    ("cumulative upkeep", Param::Cost),
    ("echo", Param::Cost),
    ("entwine", Param::Cost),
    ("evoke", Param::Cost),
    ("madness", Param::Cost),
    ("morph", Param::Cost),
    ("megamorph", Param::Cost),
    ("disguise", Param::Cost),
    ("ninjutsu", Param::Cost),
    ("unearth", Param::Cost),
    ("embalm", Param::Cost),
    ("eternalize", Param::Cost),
    ("escape", Param::Cost),
    ("foretell", Param::Cost),
    ("dash", Param::Cost),
    ("blitz", Param::Cost),
    ("emerge", Param::Cost),
    ("spectacle", Param::Cost),
    ("surge", Param::Cost),
    ("prowl", Param::Cost),
    ("miracle", Param::Cost),
    ("overload", Param::Cost),
    ("bestow", Param::Cost),
    ("outlast", Param::Cost),
    ("scavenge", Param::Cost),
    ("reconfigure", Param::Cost),
    ("encore", Param::Cost),
    ("disturb", Param::Cost),
    ("cleave", Param::Cost),
    ("plot", Param::Cost),
    ("mutate", Param::Cost),
    ("level up", Param::Cost),
    ("transmute", Param::Cost),
    ("transfigure", Param::Cost),
    ("recover", Param::Cost),
    ("reinforce", Param::Cost),
    ("suspend", Param::Cost),
    ("aura swap", Param::Cost),
    ("replicate", Param::Cost),
    ("awaken", Param::Cost),
    ("offspring", Param::Cost),
    ("squad", Param::Cost),
    ("prototype", Param::Cost),
    ("craft", Param::Words),
    ("impending", Param::Cost),
    ("freerunning", Param::Cost),
    ("more than meets the eye", Param::Cost),
    ("afflict", Param::Number),
    ("afterlife", Param::Number),
    ("amplify", Param::Number),
    ("annihilator", Param::Number),
    ("backup", Param::Number),
    ("bloodthirst", Param::Number),
    ("bushido", Param::Number),
    ("casualty", Param::Number),
    ("crew", Param::Number),
    ("devour", Param::Number),
    ("dredge", Param::Number),
    ("fabricate", Param::Number),
    ("fading", Param::Number),
    ("frenzy", Param::Number),
    ("graft", Param::Number),
    ("modular", Param::Number),
    ("poisonous", Param::Number),
    ("rampage", Param::Number),
    ("renown", Param::Number),
    ("soulshift", Param::Number),
    ("toxic", Param::Number),
    ("tribute", Param::Number),
    ("vanishing", Param::Number),
    ("absorb", Param::Number),
    ("saddle", Param::Number),
    ("mobilize", Param::Number),
    ("convoke", Param::None),
    ("delve", Param::None),
    ("improvise", Param::None),
    ("exalted", Param::None),
    ("persist", Param::None),
    ("undying", Param::None),
    ("prowess", Param::None),
    ("skulk", Param::None),
    ("cascade", Param::None),
    ("rebound", Param::None),
    ("living weapon", Param::None),
    ("evolve", Param::None),
    ("extort", Param::None),
    ("unleash", Param::None),
    ("cipher", Param::None),
    ("soulbond", Param::None),
    ("battle cry", Param::None),
    ("dethrone", Param::None),
    ("myriad", Param::None),
    ("melee", Param::None),
    ("ascend", Param::None),
    ("riot", Param::None),
    ("mentor", Param::None),
    ("jump-start", Param::None),
    ("demonstrate", Param::None),
    ("decayed", Param::None),
    ("daybound", Param::None),
    ("nightbound", Param::None),
    ("ravenous", Param::None),
    ("read ahead", Param::None),
    ("ingest", Param::None),
    ("split second", Param::None),
    ("storm", Param::None),
    ("sunburst", Param::None),
    ("epic", Param::None),
    ("haunt", Param::None),
    ("retrace", Param::None),
    ("conspire", Param::None),
    ("provoke", Param::None),
    ("gravestorm", Param::None),
    ("undaunted", Param::None),
    ("assist", Param::None),
    ("aftermath", Param::None),
    ("training", Param::None),
    ("compleated", Param::None),
    ("enlist", Param::None),
    ("for mirrodin!", Param::None),
    ("living metal", Param::None),
    ("totem armor", Param::None),
    ("umbra armor", Param::None),
    ("bargain", Param::None),
    ("exploit", Param::None),
    ("hideaway", Param::Number),
];

/// What `card`'s rules text is, all its faces together (module docs),
/// with the set's own `keywords`.
pub fn kind_of(card: &Card, keywords: &[Keyword]) -> RulesKind {
    let texts = std::iter::once(card.rules_text.as_deref()).chain(card.faces.iter().map(|f| f.rules_text.as_deref()));
    let kinds: Vec<RulesKind> = texts.map(|text| face_kind(text.unwrap_or(""), keywords)).collect();
    if kinds.contains(&RulesKind::Abilities) {
        RulesKind::Abilities
    } else if kinds.contains(&RulesKind::KeywordsOnly) {
        RulesKind::KeywordsOnly
    } else {
        RulesKind::Vanilla
    }
}

/// What one face's rules text is.
pub fn face_kind(text: &str, keywords: &[Keyword]) -> RulesKind {
    let text = crate::rules_markup::plain(text);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        RulesKind::Vanilla
    } else if lines.iter().all(|line| keyword_line(line, keywords)) {
        RulesKind::KeywordsOnly
    } else {
        RulesKind::Abilities
    }
}

/// Whether `line` is only keyword abilities (module docs).
fn keyword_line(line: &str, keywords: &[Keyword]) -> bool {
    let bare = without_reminders(line);
    let items: Vec<&str> = bare.split([',', ';']).map(str::trim).collect();
    !bare.trim().is_empty() && items.iter().all(|item| !item.is_empty() && is_keyword(item, keywords))
}

/// `line` with its parenthesised reminder text left out.
fn without_reminders(line: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether `item` is one keyword ability with its parameters.
fn is_keyword(item: &str, keywords: &[Keyword]) -> bool {
    let set_keyword = |keyword: &Keyword| {
        !keyword.is_action() && (keyword.matches(item).is_some() || keyword.matches(&capitalised(item)).is_some())
    };
    if keywords.iter().any(set_keyword) {
        return true;
    }
    let lower = item.to_lowercase();
    let evergreen = crate::lint::KEYWORD_ORDER.iter().map(|name| (*name, Param::None));
    if evergreen.chain(KEYWORDS.iter().copied()).any(|(name, param)| takes(&lower, name, param)) {
        return true;
    }
    // Landwalk and landcycling: "Forestwalk", "Nonbasic landwalk",
    // "Basic landcycling {1}{G}".
    let first = lower.split_whitespace().next().unwrap_or("");
    let walk = lower.ends_with("walk") && lower.split_whitespace().count() <= 2;
    let cycling = first.ends_with("cycling") || lower.starts_with("basic landcycling");
    walk || (cycling && lower.find("cycling").is_some_and(|ix| cost_param(lower[ix + "cycling".len()..].trim())))
}

/// Whether `item` (lowercase) is keyword `name` taking `param`.
fn takes(item: &str, name: &str, param: Param) -> bool {
    let Some(rest) = item.strip_prefix(name) else { return false };
    if !(rest.is_empty() || rest.starts_with([' ', '—', '-'])) {
        return false;
    }
    let rest = rest.trim();
    match param {
        Param::None => rest.is_empty(),
        Param::Number => rest.is_empty() || is_number(rest),
        Param::Cost => cost_param(rest),
        Param::Words => true,
    }
}

fn is_number(text: &str) -> bool {
    text == "x" || (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()))
}

/// A cost after a keyword: none, mana symbols only, or anything after a
/// dash (with a number before it: `4—{U}`).
fn cost_param(rest: &str) -> bool {
    let rest = rest.trim_end_matches('.').trim();
    if rest.is_empty() || rest.starts_with(['—', '-']) {
        return true;
    }
    if let Some((before, _)) = rest.split_once('—') {
        return is_number(before.trim()) || mana_only(before.trim());
    }
    mana_only(rest) || is_number(rest)
}

/// Only mana symbols (`{1}{W}`), spaces between allowed.
fn mana_only(text: &str) -> bool {
    let mut rest = text.trim();
    if !rest.starts_with('{') {
        return false;
    }
    while let Some(after) = rest.strip_prefix('{') {
        let Some(close) = after.find('}') else { return false };
        rest = after[close + 1..].trim_start();
    }
    rest.is_empty()
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
#[path = "rules_text_tests.rs"]
mod tests;
