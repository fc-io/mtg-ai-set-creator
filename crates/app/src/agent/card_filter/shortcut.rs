//! Read-only chat proposals. A destination is not part of a search or its
//! cache key. Switching tabs with the same results needs no new request.
use super::{Request, local, reuse};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum View {
    Cards,
    Creatures,
    ManaCosts,
    Filters,
    Issues,
    Collection,
    Set,
}

/// The flag clears filters without a search. For a new search, `replace`
/// instead keeps the old results intact until the new ones are ready.
pub(crate) fn parse(message: &str, previous: Option<&str>) -> Option<(View, Option<Request>, bool)> {
    let message = message.trim();
    if message.starts_with('/') {
        return Some((View::Cards, Some(Request::parse(message, previous)?), false));
    }
    if message.contains(['\n', '\r']) {
        return None;
    }
    let text =
        message.trim_end_matches(['.', '?', '!']).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let text = text.strip_prefix("now ").unwrap_or(&text);
    let text = text.strip_prefix("can you ").or_else(|| text.strip_prefix("could you ")).unwrap_or(text);
    let text = text.strip_prefix("please ").unwrap_or(text);
    if matches!(text, "clear filters" | "clear all filters" | "clear the filters" | "reset filters") {
        return Some((View::Cards, None, true));
    }
    for prefix in ["open ", "go to ", "switch to ", "take me to "] {
        if let Some(tab) = text.strip_prefix(prefix) {
            return Some((view(tab)?, None, false));
        }
    }
    let show = text.strip_prefix("show me ").or_else(|| text.strip_prefix("show "));
    if let Some(tab) = show
        && tab != "creatures"
        && let Some(view) = view(tab)
    {
        return Some((view, None, false));
    }
    let (target, criteria) = show.map(destination).unwrap_or((View::Cards, text));
    if show.is_some()
        && matches!(
            criteria,
            "them"
                | "these"
                | "those"
                | "the same cards"
                | "the same results"
                | "the results"
                | "these cards"
                | "those cards"
        )
    {
        return Some((target, None, false));
    }
    if show.is_some() && criteria == "all cards" {
        return Some((target, None, true));
    }
    let followup = ["only ", "just ", "include "].iter().any(|p| criteria.starts_with(p));
    let mut request = if show.is_some() && !followup {
        let criteria = criteria.strip_prefix("my ").unwrap_or(criteria);
        Request::parse(&format!("show {criteria}"), previous)?
    } else {
        Request::parse(criteria, previous)?
    };
    let query = reuse::Query::parse(&request.query);
    // Request also accepts open-ended /filter descriptions. Never claim a
    // natural-language shortcut by recognizing just one part of a question.
    if !query.plan.local()
        && !matches!(query.base.as_str(), "burn" | "burn spells" | "varelser")
        && super::role(&query.base).is_none()
    {
        return None;
    }
    // The first search composes with the user's manual filter. Only an
    // explicit replacement or a new subject after a search starts fresh.
    request.replace |= previous.is_some() && !followup;
    Some((target, Some(request), false))
}

fn view(text: &str) -> Option<View> {
    let text = text.strip_prefix("the ").or_else(|| text.strip_prefix("my ")).unwrap_or(text);
    Some(match text.strip_suffix(" tab").unwrap_or(text) {
        "cards" | "card overview" | "cards overview" => View::Cards,
        "creatures" | "creature overview" | "creatures overview" => View::Creatures,
        "mana curve" | "mana cost" | "mana costs" | "mana cost overview" | "mana costs overview" => View::ManaCosts,
        "filter" | "filters" | "card filters" => View::Filters,
        "issues" | "set issues" => View::Issues,
        "collection" | "collection overview" => View::Collection,
        "set" | "set overview" => View::Set,
        _ => return None,
    })
}

fn destination(text: &str) -> (View, &str) {
    for prep in [" in ", " on "] {
        if let Some((criteria, tab)) = text.rsplit_once(prep)
            && let Some(view) = view(tab)
        {
            return (view, criteria);
        }
    }
    for prep in [" of ", " for "] {
        if let Some((tab, criteria)) = text.split_once(prep)
            && let Some(view) = view(tab)
        {
            return (view, criteria);
        }
    }
    (View::Cards, text)
}

/// Broaden only a known color constraint, never a color in the object of
/// a predicate ("creatures that destroy green cards").
pub(super) fn include(previous: &str, phrase: &str) -> Option<String> {
    let added = phrase.strip_suffix(" as well").or_else(|| phrase.strip_suffix(" too")).unwrap_or(phrase);
    let added = added.strip_suffix(" ones").or_else(|| added.strip_suffix(" cards")).unwrap_or(added);
    local::color(added)?;
    let previous = reuse::canonical(previous);
    let (base, colors) = if let Some((base, phrase)) = previous.rsplit_once("; only ") {
        let colors = phrase.strip_suffix(" ones").or_else(|| phrase.strip_suffix(" cards")).unwrap_or(phrase);
        local::Plan::any_color(colors)?;
        (base, colors)
    } else {
        let (color, base) = previous.split_once(' ')?;
        local::color(color)?;
        if !local::Plan::parse(base).local() && !matches!(base, "burn" | "burn spells") && super::role(base).is_none() {
            return None;
        }
        (base, color)
    };
    if base.is_empty() || colors.split(" or ").any(|c| c == added) {
        return None;
    }
    Some(format!("{base}; only {colors} or {added}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::Card;

    fn card(cost: &str, kind: &str, rules: &str) -> Card {
        let mut card = Card::named("Scout");
        card.mana_cost = Some(cost.to_owned());
        card.type_line = Some(kind.to_owned());
        card.rules_text = Some(rules.to_owned());
        card
    }

    fn search(message: &str, previous: Option<&str>, target: View) -> Request {
        let (view, request, clear) = parse(message, previous).unwrap_or_else(|| panic!("{message}"));
        assert_eq!(view, target, "{message}");
        assert!(!clear);
        request.unwrap()
    }

    #[test]
    fn new_search_replaces_on_success_and_a_destination_does_not_change_its_key() {
        for (message, view) in [
            ("show green hexproof", View::Cards),
            ("filter for green hexproof", View::Cards),
            ("Could you please show me green hexproof?", View::Cards),
            ("Show me all green hexproof cards!", View::Cards),
            ("show green hexproof in creature overview", View::Creatures),
            ("show green cards that have hexproof in the filters tab", View::Filters),
            ("show green hexproof in my collection", View::Collection),
            ("Visa gröna hexproof i filter", View::Cards),
        ] {
            let request = search(message, Some("burn spells"), view);
            assert!(request.replace && !request.refresh);
            assert_eq!(reuse::canonical(&request.query), "green cards with hexproof", "{message}");
        }
        assert_eq!(search("show me another filter with all burn spells", None, View::Cards).query, "burn spells");
        assert_eq!(search("show hexproof", None, View::Cards).query, "hexproof");
        assert_eq!(search("show creatures", None, View::Cards).query, "creatures");
        let request = search("/refresh-filter Green Hexproof", None, View::Cards);
        assert!(request.refresh && !request.replace);
        assert_eq!(request.query, "Green Hexproof");
    }

    #[test]
    fn switching_views_does_not_clear_or_rerun_the_search() {
        for (message, expected) in [
            ("now show them in creature overview", View::Creatures),
            ("show the same cards in cards overview", View::Cards),
            ("show the mana curve of the same cards", View::ManaCosts),
            ("switch to the mana cost overview", View::ManaCosts),
            ("open filters", View::Filters),
            ("show issues", View::Issues),
            ("show my collection", View::Collection),
            ("go to set overview", View::Set),
        ] {
            let (view, request, clear) = parse(message, Some("green hexproof")).unwrap();
            assert_eq!(view, expected, "{message}");
            assert!(request.is_none() && !clear);
        }
        assert!(matches!(parse("clear filters", None), Some((View::Cards, None, true))));
        assert_eq!(serde_json::to_string(&View::ManaCosts).unwrap(), r#""mana_costs""#);
    }

    #[test]
    fn mana_curve_of_spells_is_not_all_cards_or_just_instants_and_sorceries() {
        let request = search("show the mana curve of my red spells", None, View::ManaCosts);
        assert_eq!(request.query, "red spells");
        let query = reuse::Query::parse(&request.query);
        assert!(query.plan.local());
        assert!(query.plan.matches(&card("{R}", "Instant", "")));
        assert!(query.plan.matches(&card("{R}{G}", "Creature", "")));
        assert!(!query.plan.matches(&card("{G}", "Creature", "")));
        assert!(!query.plan.matches(&card("{R}", "Land", "")));
        assert!(!query.plan.matches(&card("{R}", "Token Creature", "")));
    }

    #[test]
    fn followups_keep_the_subject_and_broaden_just_the_color() {
        let green = search("only green ones", Some("creatures with flying"), View::Cards);
        assert!(!green.replace);
        assert_eq!(green.query, "creatures with flying; only green ones");
        let blue = card("{U}", "Creature", "Flying");
        assert!(!reuse::Query::parse(&green.query).accepts(&blue));
        for previous in [green.query.as_str(), "green creatures with flying"] {
            let request = search("include blue as well", Some(previous), View::Cards);
            assert!(!request.replace);
            let query = reuse::Query::parse(&request.query);
            assert_eq!(query.base, "creatures with flying");
            assert!(query.plan.local());
            let matches = |card: &Card| query.accepts(card) && query.plan.matches(card);
            assert!(matches(&blue));
            assert!(matches(&card("{G}", "Creature", "Flying")));
            assert!(matches(&card("{U}{R}", "Creature", "Flying")));
            assert!(!matches(&card("{R}", "Creature", "Flying")));
            assert!(!matches(&card("{U}", "Creature", "Hexproof")));
            assert!(!matches(&card("{G}", "Artifact", "Flying")));
        }
    }

    #[test]
    fn no_partial_search_or_navigation_for_edits_explanations_or_ambiguous_subjects() {
        for message in [
            "show green hexproof and add a creature",
            "show me green cards with hexproof then delete one",
            "show how cards with hexproof work",
            "explain green hexproof",
            "show me why creatures have hexproof",
            "show green hexproof in my deck",
            "show cards granting hexproof in creature overview",
            "show green cards without hexproof",
            "show green hexproof or creatures with flying",
            "show green hexproof from black",
            "show the same cards in cards overview and rename them",
            "only green ones or blue lands",
            "include blue spells as well",
            "show issues\nremove a card",
        ] {
            assert!(parse(message, Some("creatures with flying; only green ones")).is_none(), "{message}");
        }
        assert!(parse("only green ones", None).is_none());
        assert!(parse("include blue as well", Some("cards that destroy green creatures")).is_none());
    }
}
