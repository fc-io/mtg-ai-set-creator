//! A small positive grammar, not a search for words anywhere in the question.
//! Only the subject can narrow an otherwise semantic search.
use card::Card;
use card::filter::{CardFilter, ColorMode, MAIN_TYPES};
use card::rules_text::{RulesKind, face_kind};

#[derive(Default)]
pub(crate) struct Plan {
    local: bool,
    filter: CardFilter,
    creature: bool,
    spell: bool,
    keywords: Vec<&'static str>,
}

impl Plan {
    pub(crate) fn parse(query: &str) -> Self {
        let query = query.trim().trim_end_matches(['.', '?']).to_ascii_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let mut rest = words.strip_prefix(&["all"]).unwrap_or(&words);
        let Some(&first) = rest.first() else { return Self::default() };
        let mut plan = Plan::default();
        let filter = &mut plan.filter;
        match first {
            "colorless" => filter.colorless = true,
            "multicolor" | "multicolored" => filter.multicolor = true,
            _ => filter.colors.extend(color(first)),
        }
        if !filter.is_empty() {
            filter.color_mode = ColorMode::Including;
            rest = &rest[1..];
        }
        if let Some((word, tail)) = keyword(rest) {
            plan.keywords.push(word);
            rest = tail;
        }
        let mut subject = false;
        if let Some((&word, tail)) = rest.split_first() {
            let kind = if word == "sorceries" { "sorcery" } else { word.strip_suffix('s').unwrap_or(word) };
            if MAIN_TYPES.contains(&kind) || matches!(kind, "battle" | "aura" | "equipment" | "spell") {
                match kind {
                    "creature" => plan.creature = true,
                    "spell" => plan.spell = true,
                    _ => filter.types.push(kind.to_owned()),
                }
                rest = tail;
                subject = true;
            }
            if let ["card" | "cards", tail @ ..] = rest {
                rest = tail;
                subject = true;
            }
        }

        if plan.conditions(rest) {
            plan.local = true;
        } else if subject && matches!(rest, ["that" | "which" | "with", ..]) && unambiguous(rest) {
            // No testing the object ("destroy green creatures"), nor guessing
            // whether a keyword in a longer phrase is actually on this card.
            plan.keywords.clear();
        } else {
            return Self::default();
        }
        plan
    }

    fn conditions<'a>(&mut self, mut words: &'a [&'a str]) -> bool {
        if let ["with", tail @ ..] | ["that" | "which", "have" | "has", tail @ ..] = words
            && let Some((word, tail)) = keyword(tail)
        {
            self.keywords.push(word);
            words = tail;
            while let ["and", tail @ ..] = words {
                let Some((word, tail)) = keyword(tail) else { return false };
                self.keywords.push(word);
                words = tail;
            }
        }
        if words.is_empty() {
            return true;
        }
        let Some((min, max)) = mana(words) else { return false };
        self.filter.mana_min = min;
        self.filter.mana_max = max;
        true
    }

    pub(crate) fn local(&self) -> bool {
        self.local
    }

    /// Only a complete list of colors is a disjunction. Do not generalize
    /// this to arbitrary subjects, predicates, or combinations of the two.
    pub(super) fn any_color(phrase: &str) -> Option<Self> {
        let colors = phrase.split(" or ").map(color).collect::<Option<String>>()?;
        let filter = CardFilter { colors, color_mode: ColorMode::Including, ..Default::default() };
        Some(Self { filter, local: true, ..Default::default() })
    }

    pub(crate) fn matches(&self, card: &Card) -> bool {
        // The AI considers every face, even when the ordinary card filter
        // would only count the front. Don't rule out an alternate face here.
        if !self.local && !card.faces.is_empty() {
            return true;
        }
        (!self.creature || card::stats::is_creature(card))
            && (!self.spell || !(card::stats::is_land(card) || card::game::setup::is_token(card)))
            && (self.filter.is_empty() || self.filter.matches(card, Default::default()))
            && self.keywords.iter().all(|word| {
                has(&card.name, card.rules_text.as_deref(), word)
                    || card.faces.iter().any(|f| has(&f.name, f.rules_text.as_deref(), word))
            })
    }
}

pub(super) fn color(word: &str) -> Option<char> {
    Some(match word {
        "white" => 'W',
        "blue" => 'U',
        "black" => 'B',
        "red" => 'R',
        "green" => 'G',
        _ => return None,
    })
}

fn unambiguous(words: &[&str]) -> bool {
    words.iter().all(|word| {
        word.chars().all(|c| c.is_ascii_alphanumeric())
            && !matches!(*word, "or" | "and" | "nor" | "not" | "no" | "without" | "except" | "but" | "rather")
    })
}

fn keyword<'a>(words: &'a [&'a str]) -> Option<(&'static str, &'a [&'a str])> {
    const SINGLE: &[&str] = &[
        "deathtouch",
        "defender",
        "flash",
        "flying",
        "haste",
        "hexproof",
        "indestructible",
        "lifelink",
        "menace",
        "protection",
        "reach",
        "shroud",
        "trample",
        "vigilance",
        "ward",
    ];
    match words {
        ["first", "strike", tail @ ..] => Some(("first strike", tail)),
        ["double", "strike", tail @ ..] => Some(("double strike", tail)),
        [word, tail @ ..] => SINGLE.iter().copied().find(|k| k == word).map(|k| (k, tail)),
        [] => None,
    }
}

/// A complete keyword noun phrase, whether shorthand or expanded into
/// criteria by the model. Never strip a type, object, modifier or negation.
pub(super) fn english_keyword(query: &str) -> Option<String> {
    let words: Vec<_> = query.split_whitespace().collect();
    let (prefix, rest) = match words.as_slice() {
        [c, rest @ ..] if color(c).is_some() => (Some(*c), rest),
        ["cards", "that" | "which", "are", c, "and", "have", rest @ ..] if color(c).is_some() => (Some(*c), rest),
        [rest @ .., "that" | "which", "are", c] if color(c).is_some() => (Some(*c), rest),
        rest => (None, rest),
    };
    let ability = match rest {
        ["cards" | "card", "with", tail @ ..]
        | ["cards" | "card", "that" | "which", "have" | "has", tail @ ..]
        | ["with", tail @ ..] => tail,
        [head @ .., "card" | "cards"] => head,
        _ => rest,
    };
    let ability = match ability {
        ["the", "keyword" | "ability", tail @ ..] | ["keyword" | "ability", tail @ ..] => tail,
        ["the", head @ .., "keyword" | "ability"] | [head @ .., "keyword" | "ability"] => head,
        _ => ability,
    };
    let (word, []) = keyword(ability)? else { return None };
    let prefix = prefix.map_or_else(String::new, |c| format!("{c} "));
    Some(format!("{prefix}cards with {word}"))
}

/// Swedish color + optional card kind + one whole keyword. Keep the
/// displayed query in Swedish, but share the English local plan and cache.
pub(super) fn swedish_keyword(query: &str) -> Option<String> {
    let (first, rest) = query.split_once(char::is_whitespace)?;
    let color = match first.to_lowercase().as_str() {
        "vit" | "vitt" | "vita" => "white",
        "blå" | "blått" | "blåa" => "blue",
        "svart" | "svarta" => "black",
        "röd" | "rött" | "röda" => "red",
        "grön" | "grönt" | "gröna" => "green",
        _ => return None,
    };
    let lower = rest.to_lowercase();
    let words: Vec<_> = lower.split_whitespace().collect();
    let (kind, rest) = match words.as_slice() {
        ["kort", tail @ ..] => ("cards", tail),
        ["varelse" | "varelser", tail @ ..] => ("creatures", tail),
        _ => ("cards", words.as_slice()),
    };
    let rest = rest.strip_prefix(&["med"]).unwrap_or(rest);
    if !(1..=2).contains(&rest.len()) {
        return None;
    }
    let ability = match keyword(rest) {
        Some((ability, [])) => ability,
        _ => {
            // Use the app's own translations, but only for abilities the
            // local matcher understands. Don't guess based on a substring.
            static SV: std::sync::LazyLock<std::collections::BTreeMap<String, String>> =
                std::sync::LazyLock::new(|| {
                    card::lang::Locale::built_in("sv")
                        .dict
                        .keywords
                        .iter()
                        .map(|(en, sv)| (sv.to_lowercase(), en.to_ascii_lowercase()))
                        .collect()
                });
            let english = SV.get(&rest.join(" "))?;
            let parts: Vec<_> = english.split_whitespace().collect();
            let (ability, []) = keyword(&parts)? else { return None };
            ability
        }
    };
    Some(format!("{color} {kind} with {ability}"))
}

fn mana(words: &[&str]) -> Option<(Option<u32>, Option<u32>)> {
    let number = |word: &str| {
        ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]
            .iter()
            .position(|&w| w == word)
            .map(|n| n as u32)
            .or_else(|| word.parse::<u32>().ok())
    };
    Some(match words {
        ["under" | "below", n, "mana"] | ["with", "mana", "value", "under" | "below", n] => {
            (None, Some(number(n)?.checked_sub(1)?))
        }
        ["over" | "above", n, "mana"] | ["with", "mana", "value", "over" | "above", n] => {
            (Some(number(n)?.checked_add(1)?), None)
        }
        ["at", "most", n, "mana"] | ["with", "mana", "value", "at", "most", n] => (None, Some(number(n)?)),
        ["at", "least", n, "mana"] | ["with", "mana", "value", "at", "least", n] => (Some(number(n)?), None),
        ["with", "mana", "value", n] | ["with", "mana", "value", "of", n] | ["costing", n, "mana"] => {
            let n = number(n)?;
            (Some(n), Some(n))
        }
        _ => return None,
    })
}

fn has(name: &str, rules: Option<&str>, word: &str) -> bool {
    let Some(rules) = rules else { return false };
    let mut text = card::rules_markup::plain(rules).to_lowercase();
    if !text.contains(word) {
        return false;
    }
    let mut depth = 0usize;
    text.retain(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => return depth == 0 || c == '\n',
        }
        false
    });
    let name = name.to_lowercase();
    text.lines().any(|line| {
        let line = line.trim().trim_end_matches('.').trim();
        if !line.contains(word) || line.contains(['"', '“', '”']) {
            return false;
        }
        let list = self_abilities(line, &name).unwrap_or(line);
        let normalized;
        let list = if list.contains(" and ") && !list.contains(" from ") {
            normalized = list.replace(", and ", ", ").replace(" and ", ", ");
            normalized.as_str()
        } else {
            list
        };
        // Validate the *whole* list before looking at individual items. A
        // comma after "target creature gains flying" doesn't start a new ability.
        face_kind(list, &[]) == RulesKind::KeywordsOnly
            && list.split([',', ';']).any(|item| {
                let item = item.trim();
                item == word
                    || item.strip_prefix(word).is_some_and(|rest| match word {
                        "hexproof" | "protection" => rest.starts_with(" from "),
                        "ward" => rest.starts_with([' ', '—', '-']),
                        _ => false,
                    })
            })
    })
}

/// Static self-abilities, including conditions on either side of the clause.
/// Not "if this creature has ...", "enchanted creature has ..." or "gains ...".
fn self_abilities<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let own = |s: &str| {
        matches!(
            s,
            "~" | "cardname"
                | "this creature"
                | "this card"
                | "this permanent"
                | "this artifact"
                | "this enchantment"
                | "this land"
                | "this planeswalker"
        ) || s == name
            || name.split_once(',').is_some_and(|(short, _)| s == short)
    };
    let clause = |text: &'a str| {
        let (subject, abilities) = text.split_once(" has ")?;
        own(subject).then_some(abilities)
    };
    let abilities = clause(line).or_else(|| {
        let (condition, effect) = line.split_once(", ")?;
        if let Some(abilities) = clause(effect) {
            return Some(abilities);
        }
        // "As long as this creature has a counter on it, it has ..."
        let antecedent = condition.strip_prefix("as long as ").or_else(|| condition.strip_prefix("if "))?;
        clause(antecedent)?;
        effect.strip_prefix("it has ")
    })?;
    Some(
        [" as long as ", " while ", " during ", " if "]
            .iter()
            .fold(abilities, |a, &condition| a.split_once(condition).map_or(a, |(before, _)| before)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(cost: &str, kind: &str, rules: &str) -> Card {
        let mut card = Card::named("Canopy Scout");
        card.mana_cost = Some(cost.into());
        card.type_line = Some(kind.into());
        card.rules_text = Some(rules.into());
        card
    }

    #[test]
    fn green_includes_multicolor_but_hexproof_must_belong_to_the_card() {
        let plan = Plan::parse("Green cards with Hexproof");
        assert!(plan.local());
        for rules in [
            "Hexproof",
            "Flying, hexproof (Reminder text.), trample\nDraw a card.",
            "Flash; hexproof from black",
            "As long as you control a Forest, this creature has hexproof.",
            "Canopy Scout has hexproof during your turn.",
            "This creature has flying and hexproof as long as it has a counter on it.",
            "As long as this creature has a counter on it, it has hexproof.",
            "~ has hexproof as long as it's untapped.",
        ] {
            assert!(plan.matches(&card("{G}{U}", "Creature", rules)), "{rules}");
        }
        assert!(!plan.matches(&card("{U}", "Creature", "Hexproof")));
        for rules in [
            "Target creature gains hexproof.",
            "Other creatures you control have flying, hexproof, trample.",
            "Create a 1/1 green Scout creature token with flying, hexproof.",
            "Equipped creature has hexproof.",
            "Flying (Reminder, hexproof)",
            "Creatures with hexproof can't block.",
            "If this creature has hexproof, draw a card.",
            "Put a hexproof counter on this creature.",
            "As long as equipped creature has flying, it has hexproof.",
            "{G}: This creature gains hexproof until end of turn.",
        ] {
            assert!(!plan.matches(&card("{G}", "Creature", rules)), "{rules}");
        }
    }

    #[test]
    fn colors_types_keywords_and_mana_are_intersections() {
        let scout = card("{1}{G}", "Artifact Creature — Scout", "First strike, vigilance");
        for query in [
            "creatures",
            "green creature cards",
            "artifacts with first strike and vigilance",
            "green creatures under three mana",
            "cards with mana value of 2",
        ] {
            let plan = Plan::parse(query);
            assert!(plan.local() && plan.matches(&scout), "{query}");
        }
        for query in ["blue creatures", "sorceries", "creatures with double strike", "cards under 2 mana"] {
            let plan = Plan::parse(query);
            assert!(plan.local() && !plan.matches(&scout), "{query}");
        }
    }

    #[test]
    fn creatures_keeps_its_front_type_meaning_but_ai_can_consider_other_faces() {
        let mut spell = card("{U}", "Sorcery", "");
        spell.faces.push(card::Face {
            name: "Hidden Scout".into(),
            type_line: Some("Creature — Scout".into()),
            rules_text: Some("Hidden Scout has hexproof during your turn.".into()),
            ..Default::default()
        });
        assert!(!Plan::parse("creatures").matches(&spell));
        assert!(Plan::parse("cards with hexproof").matches(&spell));
        let plan = Plan::parse("creatures that protect me");
        assert!(!plan.local() && plan.matches(&spell));
    }

    #[test]
    fn only_a_clear_subject_can_narrow_an_ai_query() {
        let green = card("{G}", "Instant", "");
        let red = card("{R}", "Sorcery", "");
        let plan = Plan::parse("green cards that synergize with sacrificing creatures");
        assert!(!plan.local() && plan.matches(&green) && !plan.matches(&red));
        for query in [
            "cards that destroy green creatures",
            "green or blue creatures",
            "green cards with hexproof or red spells",
            "green cards without flying",
            "not green cards",
            "burn spells",
        ] {
            let plan = Plan::parse(query);
            assert!(!plan.local() && plan.matches(&green) && plan.matches(&red), "{query}");
        }
    }
}
