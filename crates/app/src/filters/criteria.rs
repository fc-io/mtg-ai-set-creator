//! The parts of the card filter, once, for every filter UI: the Filters
//! tab draws a section per [`Criterion`] ([`super::view`]) and the compact
//! filter bar a control or a row per criterion ([`crate::filter_bar`]), so
//! a criterion added here shows in both (the matches on it are
//! exhaustive). Each has its title, what it does ([`Criterion::help`],
//! for the Filters tab only: the compact bar shows labels, never help),
//! whether it filters, its reset, a line for a hover list
//! ([`Criterion::summary`]) and, for the plain ones, its [`Choice`]s.
//! Color, card type and mana value have controls of their own.

use card::filter::{ArtFilter, CardFilter, ColorMode, CostMode, LintFilter, RulesFilter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Criterion {
    Colour,
    Rarity,
    CardType,
    ManaValue,
    Costs,
    RulesText,
    Lints,
    Art,
    Review,
}

/// One choice of a plain criterion: a chip.
pub struct Choice {
    /// What the Filters tab's chip says.
    pub label: &'static str,
    /// What the compact bar's chip says.
    pub short: &'static str,
    /// The Filters tab's tooltip on the chip, if it needs explaining (never
    /// the compact bar's).
    pub tip: Option<&'static str>,
    pub on: fn(&CardFilter) -> bool,
    /// Picks it (or, for a toggle, turns it on or off).
    pub pick: fn(&mut CardFilter),
}

const fn choice(
    label: &'static str,
    short: &'static str,
    on: fn(&CardFilter) -> bool,
    pick: fn(&mut CardFilter),
) -> Choice {
    Choice { label, short, tip: None, on, pick }
}

fn toggle(list: &mut Vec<String>, key: &str) {
    if let Some(ix) = list.iter().position(|item| item == key) {
        list.remove(ix);
    } else {
        list.push(key.to_string());
    }
}

fn has_rarity(filter: &CardFilter, key: &str) -> bool {
    filter.rarities.iter().any(|r| r == key)
}

const RARITY: [Choice; 5] = [
    choice("Common", "Common", |f| has_rarity(f, "common"), |f| toggle(&mut f.rarities, "common")),
    choice("Uncommon", "Uncommon", |f| has_rarity(f, "uncommon"), |f| toggle(&mut f.rarities, "uncommon")),
    choice("Rare", "Rare", |f| has_rarity(f, "rare"), |f| toggle(&mut f.rarities, "rare")),
    choice("Mythic", "Mythic", |f| has_rarity(f, "mythic"), |f| toggle(&mut f.rarities, "mythic")),
    choice("Special", "Special", |f| has_rarity(f, "special"), |f| toggle(&mut f.rarities, "special")),
];

const COSTS: [Choice; 2] = [
    choice("Each face", "Each face", |f| f.costs == CostMode::EachFace, |f| f.costs = CostMode::EachFace),
    choice("Card's mana cost only", "Card cost", |f| f.costs == CostMode::Card, |f| f.costs = CostMode::Card),
];

const RULES: [Choice; 4] = [
    choice("Any", "Any", |f| f.rules_text == RulesFilter::Any, |f| f.rules_text = RulesFilter::Any),
    Choice {
        tip: Some("Rules text beyond flavor text, on any face"),
        ..choice(
            "Has rules text",
            "Has rules text",
            |f| f.rules_text == RulesFilter::Has,
            |f| f.rules_text = RulesFilter::Has,
        )
    },
    Choice {
        tip: Some("No rules text, only flavor text if any"),
        ..choice(
            "Vanilla (none)",
            "Vanilla",
            |f| f.rules_text == RulesFilter::Vanilla,
            |f| f.rules_text = RulesFilter::Vanilla,
        )
    },
    Choice {
        tip: Some("Only keyword abilities like Flying"),
        ..choice(
            "French vanilla (keywords only)",
            "French vanilla",
            |f| f.rules_text == RulesFilter::FrenchVanilla,
            |f| f.rules_text = RulesFilter::FrenchVanilla,
        )
    },
];

const LINTS: [Choice; 4] = [
    choice("Any", "Any", |f| f.lints == LintFilter::Any, |f| f.lints = LintFilter::Any),
    choice("Has errors", "Errors", |f| f.lints == LintFilter::Errors, |f| f.lints = LintFilter::Errors),
    choice("Has warnings", "Warnings", |f| f.lints == LintFilter::Warnings, |f| f.lints = LintFilter::Warnings),
    choice("No issues", "No issues", |f| f.lints == LintFilter::Clean, |f| f.lints = LintFilter::Clean),
];

const ART: [Choice; 3] = [
    choice("Any", "Any", |f| f.art == ArtFilter::Any, |f| f.art = ArtFilter::Any),
    choice("Has art", "Has art", |f| f.art == ArtFilter::Has, |f| f.art = ArtFilter::Has),
    choice("Missing art", "Missing art", |f| f.art == ArtFilter::Missing, |f| f.art = ArtFilter::Missing),
];

const REVIEW: [Choice; 2] = [
    choice("Any", "Any", |f| !f.flagged, |f| f.flagged = false),
    choice("Flagged", "Flagged", |f| f.flagged, |f| f.flagged = true),
];

/// The highest mana value the range steps to before "any".
pub const MANA_MAX: u32 = 16;

/// A step of the mana value range: "−" or "+", whether it can, the step.
pub struct Step {
    pub label: &'static str,
    pub can: fn(&CardFilter) -> bool,
    pub step: fn(&mut CardFilter),
}

/// The range's low end's steps, − and +.
pub const MIN_STEPS: [Step; 2] = [
    Step {
        label: "−",
        can: |f| f.mana_min.unwrap_or(0) > 0,
        step: |f| f.mana_min = f.mana_min.and_then(|n| n.checked_sub(1)).filter(|&n| n > 0),
    },
    Step {
        label: "+",
        can: |f| f.mana_min.unwrap_or(0) < f.mana_max.unwrap_or(MANA_MAX),
        step: |f| f.mana_min = Some(f.mana_min.unwrap_or(0) + 1),
    },
];

/// The range's high end's steps, − and + (past [`MANA_MAX`] is "any").
pub const MAX_STEPS: [Step; 2] = [
    Step {
        label: "−",
        can: |f| f.mana_max.unwrap_or(MANA_MAX) > f.mana_min.unwrap_or(0),
        step: |f| f.mana_max = Some(f.mana_max.unwrap_or(MANA_MAX).saturating_sub(1)),
    },
    Step {
        label: "+",
        can: |f| f.mana_max.is_some(),
        step: |f| f.mana_max = f.mana_max.map(|n| n + 1).filter(|&n| n < MANA_MAX),
    },
];

/// The values the compact bar's mana value selects offer (and Any for
/// the high end).
pub const MANA_CHOICES: std::ops::RangeInclusive<u32> = 0..=6;

/// Sets the range's low end (0 or `None`: none). A low end above the
/// high end takes the high end along, so the range never empties.
pub fn set_mana_min(f: &mut CardFilter, min: Option<u32>) {
    f.mana_min = min.filter(|&n| n > 0);
    if let (Some(min), Some(max)) = (f.mana_min, f.mana_max)
        && min > max
    {
        f.mana_max = Some(min);
    }
}

/// Sets the range's high end (`None`: any). A high end below the low end
/// takes the low end along.
pub fn set_mana_max(f: &mut CardFilter, max: Option<u32>) {
    f.mana_max = max;
    if let (Some(min), Some(max)) = (f.mana_min, f.mana_max)
        && max < min
    {
        f.mana_min = Some(max).filter(|&n| n > 0);
    }
}

impl Criterion {
    /// In the Filters tab's order.
    pub const ALL: [Criterion; 9] = [
        Criterion::Colour,
        Criterion::Rarity,
        Criterion::CardType,
        Criterion::ManaValue,
        Criterion::Costs,
        Criterion::RulesText,
        Criterion::Lints,
        Criterion::Art,
        Criterion::Review,
    ];

    /// Its key in element ids and debug selectors: "rules", "art".
    pub fn id(self) -> &'static str {
        match self {
            Criterion::Colour => "color",
            Criterion::Rarity => "rarity",
            Criterion::CardType => "type",
            Criterion::ManaValue => "mana",
            Criterion::Costs => "costs",
            Criterion::RulesText => "rules",
            Criterion::Lints => "lints",
            Criterion::Art => "art",
            Criterion::Review => "flag",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Criterion::Colour => "Color",
            Criterion::Rarity => "Rarity",
            Criterion::CardType => "Card type",
            Criterion::ManaValue => "Mana value",
            Criterion::Costs => "Costs",
            Criterion::RulesText => "Rules text",
            Criterion::Lints => "Lints",
            Criterion::Art => "Art",
            Criterion::Review => "Review",
        }
    }

    /// What it does: the Filters tab's line under the title. Never in
    /// the compact bar.
    pub fn help(self) -> String {
        match self {
            Criterion::Colour => "By the mana cost. Exactly: all of the chosen colors and no others (W and U: only \
                                  white-blue cards); including: any of the chosen colors. Multicolor, colorless and land add those cards."
                .into(),
            Criterion::Rarity => "Cards of any chosen rarity.".into(),
            Criterion::CardType => "Cards with any chosen word in their type line (a face's too), or with that \
                                    layout (split, adventure, …; a frame, as a planeswalker's, isn't a type). \
                                    Tokens, sagas, double-faced cards and the like show once the set has one."
                .into(),
            Criterion::ManaValue => "Cards whose mana value is in the range (lands and tokens count as 0).".into(),
            Criterion::Costs => "What card type, color and mana value judge, and the overviews count. Each face: \
                                 with a card type chosen, an adventure, each half of a split card and each face of \
                                 a modal double-faced card by its own type and cost (one face must match them \
                                 all). Card's mana cost only: each card once, by its front's type and its own mana \
                                 cost and mana value."
                .into(),
            Criterion::RulesText => "By the card's rules text (not flavor text, type line or P/T). Vanilla: none \
                                     on any face. French vanilla: only keyword abilities, Magic's or the set's, \
                                     reminder text included. Has rules text: any face has some."
                .into(),
            Criterion::Lints => {
                "By the card's lint issues (rules, art and format checks). No issues allows suggestions.".into()
            }
            Criterion::Art => "Whether the card has real art yet (a placeholder counts as missing).".into(),
            Criterion::Review => format!(
                "Only the cards flagged for review (Card ▸ Flag for Review…, {}; `flag:` in the search box too).",
                crate::keys::label("secondary-shift-l")
            ),
        }
    }

    /// Whether it filters (not at its default).
    pub fn active(self, f: &CardFilter) -> bool {
        match self {
            Criterion::Colour => !f.colors.is_empty() || f.multicolor || f.colorless || f.land,
            Criterion::Rarity => !f.rarities.is_empty(),
            Criterion::CardType => !f.types.is_empty(),
            Criterion::ManaValue => f.mana_min.is_some() || f.mana_max.is_some(),
            Criterion::Costs => f.costs != CostMode::default(),
            Criterion::RulesText => f.rules_text != RulesFilter::Any,
            Criterion::Lints => f.lints != LintFilter::Any,
            Criterion::Art => f.art != ArtFilter::Any,
            Criterion::Review => f.flagged,
        }
    }

    /// Back to its default.
    pub fn reset(self, f: &mut CardFilter) {
        match self {
            Criterion::Colour => {
                f.colors.clear();
                f.color_mode = ColorMode::default();
                f.multicolor = false;
                f.colorless = false;
                f.land = false;
            }
            Criterion::Rarity => f.rarities.clear(),
            Criterion::CardType => f.types.clear(),
            Criterion::ManaValue => (f.mana_min, f.mana_max) = (None, None),
            Criterion::Costs => f.costs = CostMode::default(),
            Criterion::RulesText => f.rules_text = RulesFilter::Any,
            Criterion::Lints => f.lints = LintFilter::Any,
            Criterion::Art => f.art = ArtFilter::Any,
            Criterion::Review => f.flagged = false,
        }
    }

    /// The plain criteria's choices, as chips; none for Color, Card type
    /// and Mana value, which have controls of their own.
    pub fn choices(self) -> &'static [Choice] {
        match self {
            Criterion::Colour | Criterion::CardType | Criterion::ManaValue => &[],
            Criterion::Rarity => &RARITY,
            Criterion::Costs => &COSTS,
            Criterion::RulesText => &RULES,
            Criterion::Lints => &LINTS,
            Criterion::Art => &ART,
            Criterion::Review => &REVIEW,
        }
    }

    /// "Rules text: Vanilla", "Art: Missing art": what it filters by, for a
    /// hover list; none at its default.
    pub fn summary(self, f: &CardFilter) -> Option<String> {
        if !self.active(f) {
            return None;
        }
        let value = match self {
            // As the search box's funnel lists them.
            Criterion::Colour | Criterion::CardType | Criterion::ManaValue => {
                let prefix = format!("{}: ", self.title());
                let groups = f.active_groups();
                return groups.into_iter().find(|g| g.starts_with(&prefix));
            }
            // A toggle's chosen choices; a pick's one.
            _ => self.choices().iter().filter(|c| (c.on)(f)).map(|c| c.short).collect::<Vec<_>>().join(", "),
        };
        Some(format!("{}: {value}", self.title()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A filter with every part away from its default.
    fn everything() -> CardFilter {
        CardFilter {
            colors: "WU".into(),
            color_mode: ColorMode::Including,
            costs: CostMode::EachFace,
            multicolor: true,
            colorless: true,
            land: true,
            rarities: vec!["rare".into()],
            types: vec!["creature".into()],
            mana_min: Some(2),
            mana_max: Some(4),
            rules_text: RulesFilter::Vanilla,
            lints: LintFilter::Errors,
            art: ArtFilter::Missing,
            flagged: true,
            text: String::new(),
        }
    }

    #[test]
    fn the_criteria_cover_every_part_of_the_filter() {
        let mut filter = everything();
        assert_eq!(filter.active_groups().len(), 8, "a group per part but Costs");
        for criterion in Criterion::ALL {
            assert!(criterion.active(&filter), "{criterion:?}");
            assert!(criterion.summary(&filter).is_some(), "{criterion:?}");
            criterion.reset(&mut filter);
            assert!(!criterion.active(&filter), "{criterion:?}");
        }
        assert_eq!(filter, CardFilter::default(), "a part no criterion resets");
    }

    #[test]
    fn choices_pick_and_summaries_read_as_labels() {
        let mut filter = CardFilter::default();
        (Criterion::RulesText.choices()[2].pick)(&mut filter);
        (Criterion::Art.choices()[2].pick)(&mut filter);
        (Criterion::Rarity.choices()[2].pick)(&mut filter);
        (Criterion::Rarity.choices()[3].pick)(&mut filter);
        assert_eq!(Criterion::RulesText.summary(&filter).as_deref(), Some("Rules text: Vanilla"));
        assert_eq!(Criterion::Art.summary(&filter).as_deref(), Some("Art: Missing art"));
        assert_eq!(Criterion::Rarity.summary(&filter).as_deref(), Some("Rarity: Rare, Mythic"));
        assert_eq!(Criterion::Lints.summary(&filter), None);
        // A toggle turns off again.
        (Criterion::Rarity.choices()[2].pick)(&mut filter);
        assert_eq!(filter.rarities, ["mythic"]);
        filter.land = true;
        assert_eq!(Criterion::Colour.summary(&filter).as_deref(), Some("Color: land"));
    }
}
