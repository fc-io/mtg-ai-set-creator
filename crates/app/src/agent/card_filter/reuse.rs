//! A cache key is a question we can ask verbatim, not a bag of words.
//! Factor out only predicates we can check here, on the subject of that
//! question. The original request still names the filter in the UI.
use super::local::Plan;
use card::Card;

pub(crate) struct Query {
    pub base: String,
    pub plan: Plan,
    refinements: Vec<Plan>,
}

/// Cosmetic variants and exact local aliases only. Keep literals (including their whitespace and
/// case) intact, and never stem, sort or drop words inside a description.
pub(crate) fn canonical(query: &str) -> String {
    let query = query.trim();
    if query.contains(['"', '\'', '“', '”', '‘', '’', '`']) {
        return query.to_owned();
    }
    let words =
        query.trim_end_matches(['.', '?']).split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    // A replay, a refresh and an “only …” follow-up must all resolve
    // the same local criteria as the original chat message.
    let text = ["show me all ", "show all ", "show me ", "find all "]
        .iter()
        .find_map(|prefix| words.strip_prefix(prefix))
        .unwrap_or(&words);
    let base = text.split_once("; only ").map_or(text, |(base, _)| base);
    let short = base.strip_prefix("show ").or_else(|| base.strip_prefix("all ")).unwrap_or(base);
    if let Some(english) = super::local::swedish_keyword(short).or_else(|| super::local::english_keyword(short)) {
        return format!("{english}{}", &text[base.len()..]);
    }
    // A standalone “all” can also be part of a description or a name.
    if let Some(rest) = text.strip_prefix("all ")
        && (Plan::parse(rest).local() || narrower(rest).is_some())
    {
        return rest.to_owned();
    }
    text.to_owned()
}

impl Query {
    pub fn parse(query: &str) -> Self {
        let text = canonical(query);
        let mut base = text.as_str();
        let mut refinements = Vec::new();
        // Follow-ups have an explicit boundary even for free-form questions.
        while let Some((before, phrase)) = base.rsplit_once("; only ") {
            let colors = phrase.strip_suffix(" ones").or_else(|| phrase.strip_suffix(" cards")).unwrap_or(phrase);
            if !before.is_empty()
                && let Some(plan) = Plan::any_color(colors)
            {
                refinements.push(plan);
                base = before;
                continue;
            }
            let mut phrase =
                phrase.split_whitespace().map(|w| if w == "ones" { "cards" } else { w }).collect::<Vec<_>>();
            if matches!(phrase.as_slice(), [.., "under", _]) {
                phrase.push("mana");
            }
            let plan = Plan::parse(&phrase.join(" "));
            if before.is_empty() || !plan.local() {
                break;
            }
            refinements.push(plan);
            base = before;
        }
        let plan = Plan::parse(base);
        if !plan.local()
            && let Some((base, constraint)) = narrower(base)
        {
            refinements.push(constraint);
            return Self { plan: Plan::parse(&base), base, refinements };
        }
        Self { base: base.to_owned(), plan, refinements }
    }

    pub fn accepts(&self, card: &Card) -> bool {
        self.refinements.iter().all(|plan| plan.matches(card))
    }
}

fn color(word: &str) -> bool {
    super::local::color(word).is_some() || matches!(word, "multicolor" | "multicolored" | "colorless")
}

fn narrower(query: &str) -> Option<(String, Plan)> {
    let words: Vec<_> = query.split_whitespace().collect();
    let start = usize::from(color(words.first()?));
    // Closed noun phrases. Do not remove a leading type ("creature
    // removal" usually describes the target), or attach a mana condition
    // to the wrong noun in arbitrary prose.
    for len in [2, 1] {
        let Some(role) = words.get(start..start + len) else { continue };
        let name = role.join(" ");
        if !matches!(name.as_str(), "burn" | "burn spells") && super::role(&name).is_none() {
            continue;
        }
        let rest = &words[start + len..];
        if !rest.is_empty()
            && !matches!(
                rest,
                ["with", "mana", "value", ..] | ["under" | "below" | "over" | "above" | "at" | "costing", ..]
            )
        {
            continue;
        }
        let mut subject = words[..start].to_vec();
        subject.push("cards");
        subject.extend_from_slice(rest);
        let plan = Plan::parse(&subject.join(" "));
        return plan.local().then_some((name, plan));
    }

    // "Red creatures that grant flying" asks the same question about each
    // qualifying card as "cards that grant flying". Keep the predicate
    // intact, including objects, and refuse coordination or negation.
    let (subject, connector, predicate) =
        if let Some((subject, tail)) = query.split_once(" that ").or_else(|| query.split_once(" which ")) {
            (subject, "that", tail)
        } else {
            let (subject, tail) = query.split_once(" with ")?;
            (subject, "with", tail)
        };
    if predicate.is_empty()
        || !predicate.split_whitespace().all(|word| {
            word.chars().all(|c| c.is_ascii_alphanumeric())
                && !matches!(word, "and" | "or" | "nor" | "not" | "no" | "without" | "except" | "but" | "rather")
        })
    {
        return None;
    }
    let plan = Plan::parse(subject);
    if !plan.local()
        || !subject.split_whitespace().any(|w| {
            matches!(
                w,
                "cards"
                    | "creatures"
                    | "instants"
                    | "sorceries"
                    | "lands"
                    | "artifacts"
                    | "enchantments"
                    | "planeswalkers"
                    | "battles"
            )
        })
    {
        return None;
    }
    Some((format!("cards {connector} {predicate}"), plan))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_shorthand_and_expanded_criteria_share_the_local_key() {
        let key = "green cards with hexproof";
        for query in [
            "green hexproof",
            "Green hexproof cards",
            "show green hexproof",
            "green cards that have hexproof",
            "green cards with the hexproof keyword",
            "green cards with keyword hexproof",
            "cards with hexproof that are green",
            "cards that are green and have hexproof",
            "gröna kort med hexproof",
            "all green cards with hexproof",
        ] {
            assert_eq!(canonical(query), key, "{query}");
            let parsed = Query::parse(query);
            assert!(parsed.plan.local() && parsed.base == key, "{query}");
            assert_eq!(Query::parse(&format!("{query}; only creatures")).base, key);
        }
        assert_eq!(canonical("hexproof"), "cards with hexproof");
        assert_eq!(canonical("green double strike"), "green cards with double strike");
        for query in [
            "green creatures with hexproof",
            "green cards that grant hexproof",
            "green cards without hexproof",
            "green cards with hexproof from blue",
            r#"green cards named "Hexproof""#,
        ] {
            assert_eq!(canonical(query), query);
        }
    }

    #[test]
    fn keeps_literals_targets_and_ambiguous_descriptions_distinct() {
        for query in [
            "all or nothing",
            "creature removal",
            "red or blue burn spells",
            "red burn spells that target creatures",
            "red creatures that grant flying or haste",
            "red cards that do not grant flying",
            "cards that destroy green creatures",
            "burn spells; only red spells with a drawback",
            r#"cards named "A  B""#,
        ] {
            assert_eq!(Query::parse(query).base, query);
        }
        assert_eq!(Query::parse("red creatures with sacrifice payoffs").base, "cards with sacrifice payoffs");
        assert_eq!(Query::parse("blue instants which draw cards").base, "cards that draw cards");
        assert_eq!(Query::parse("red creatures under three mana that grant flying").base, "cards that grant flying");
    }
}
