use super::*;
use crate::targets::Archetype;

fn card(name: &str, cost: &str, types: &str, rarity: &str, rules: &str, pt: Option<(&str, &str)>) -> Card {
    let mut card = Card::named(name);
    card.mana_cost = (!cost.is_empty()).then(|| cost.into());
    card.type_line = Some(types.into());
    card.rarity = Some(rarity.into());
    card.rules_text = (!rules.is_empty()).then(|| rules.into());
    if let Some((power, toughness)) = pt {
        card.power = Some(power.into());
        card.toughness = Some(toughness.into());
    }
    card
}

fn pack() -> Keyword {
    Keyword::from_toml("name = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"x\"\n").unwrap()
}

fn set() -> SetMeta {
    SetMeta {
        keywords: vec![pack()],
        archetypes: vec![
            Archetype { pair: "WU".into(), name: "Skies".into(), ..Default::default() },
            Archetype { pair: "RG".into(), name: "Stompy".into(), ..Default::default() },
        ],
        ..Default::default()
    }
}

/// Eight cards: two white fliers, a blue one, two green Wolves with the
/// set's Pack, a red instant, a WU signpost and a basic land; the second
/// Wolf has the first's name, and some lack flavor text and art prompts.
fn cards() -> Vec<Card> {
    let mut gull = card("Sky Gull", "{W}", "Creature — Bird", "common", "Flying", Some(("1", "1")));
    gull.archetype = vec!["WU".into()];
    gull.flavor_text = Some("Gulls.".into());
    gull.art_prompt = Some(crate::art_prompts::ArtPrompts::new(vec!["A gull.".into()]));
    let mut knight =
        card("Dawn Knight", "{1}{W}", "Creature — Human Knight", "common", "Flying, vigilance", Some(("2", "2")));
    knight.flavor_text = Some("Dawn.".into());
    knight.art_prompt = Some(crate::art_prompts::ArtPrompts::new(vec!["A knight.".into()]));
    vec![
        gull,
        knight,
        card("Mist Drake", "{2}{U}", "Creature — Drake", "uncommon", "Flying", Some(("2", "3"))),
        card("Pack Wolf", "{1}{G}", "Creature — Wolf", "common", "Pack 2", Some(("2", "2"))),
        card("pack wolf", "{2}{G}{G}", "Creature — Wolf", "rare", "Pack 3, trample", Some(("4", "4"))),
        card("Bolt", "{R}", "Instant", "common", "Bolt deals 3 damage to any target.", None),
        card("Sky Signpost", "{W}{U}", "Creature — Human Spirit", "uncommon", "Ward {2}", Some(("2", "3"))),
        card("Plains", "", "Basic Land — Plains", "common", "", None),
    ]
}

fn report() -> Report {
    let cards = cards();
    Report::of(&set(), &cards)
}

#[test]
fn counts_leave_basic_lands_apart() {
    assert_eq!(counts(&report()), "- 8 cards (1 basic land apart): 4 common, 2 uncommon, 1 rare, 0 mythic");
}

#[test]
fn color_rarity_lists_groups_with_cards() {
    assert_eq!(
        color_rarity(&report()).unwrap(),
        "- Color (common/uncommon/rare/mythic): White 2 (2/0/0/0), Blue 1 (0/1/0/0), Red 1 (1/0/0/0), \
         Green 2 (1/0/1/0), Multicolor 1 (0/1/0/0)"
    );
}

#[test]
fn types_and_curve() {
    let report = report();
    assert_eq!(types(&report).unwrap(), "- Types (an artifact creature counts in both): 6 creature, 1 instant");
    assert_eq!(curve(&report).unwrap(), "- Nonland curve, mana value 0 to 7+: 0 / 2 / 3 / 1 / 1 / 0 / 0 / 0");
}

#[test]
fn creature_stats_average_by_mana_value() {
    let cards = cards();
    let cards: Vec<&Card> = cards.iter().collect();
    assert_eq!(
        creature_stats(&cards).unwrap(),
        "- Creatures by mana value (count, average P/T): 1: 1 (1.0/1.0), 2: 3 (2.0/2.3), 3: 1 (2.0/3.0), \
         4: 1 (4.0/4.0)"
    );
}

#[test]
fn creature_types_most_first_and_cut_to_the_top() {
    let cards = cards();
    let cards: Vec<&Card> = cards.iter().collect();
    assert_eq!(
        creature_types(&cards, 10).unwrap(),
        "- Creature types: Human 2, Wolf 2, Bird 1, Drake 1, Knight 1, Spirit 1"
    );
    assert_eq!(creature_types(&cards, 2).unwrap(), "- Creature types (top 2 of 6): Human 2, Wolf 2");
}

#[test]
fn keyword_uses_count_set_and_evergreen_keywords_by_color() {
    let cards = cards();
    let cards: Vec<&Card> = cards.iter().collect();
    assert_eq!(
        keyword_uses(&cards, &[pack()], 10).unwrap(),
        "- Keywords: Flying 3 (W2 U1), Pack 2 (G2; set keyword), Trample 1 (G1), Vigilance 1 (W1), Ward 1 (M1) \
         (cards, by color group W U B R G M C L)"
    );
    assert!(keyword_uses(&cards[5..6], &[], 10).is_none(), "no keyword: no line");
}

#[test]
fn archetypes_show_tagged_cards_and_signposts() {
    assert_eq!(
        archetypes(&report()).unwrap(),
        "- Archetypes (tagged cards; signpost uncommons): WU Skies 1 (1 common; signpost Sky Signpost), \
         RG Stompy 0 (no signpost)"
    );
}

#[test]
fn duplicate_names_ignore_case_and_basic_lands() {
    let mut cards = cards();
    cards.push(card("Plains", "", "Basic Land — Plains", "common", "", None));
    let cards: Vec<&Card> = cards.iter().collect();
    assert_eq!(duplicate_names(&cards).unwrap(), "- Duplicate names: Pack Wolf ×2");
    assert!(duplicate_names(&cards[..3]).is_none());
}

#[test]
fn text_status_names_the_first_cards_without_an_art_prompt() {
    let cards = cards();
    let cards: Vec<&Card> = cards.iter().collect();
    assert_eq!(
        text_status(&cards, 3),
        "- Flavor text on 2 of 8 cards; art_prompt on 2 of 8 (missing: Mist Drake, Pack Wolf, pack wolf, +3 more)"
    );
}

#[test]
fn summary_has_every_line_and_nothing_for_no_cards() {
    let cards = cards();
    let refs: Vec<&Card> = cards.iter().collect();
    let summary = summary(&set(), &refs);
    assert_eq!(summary.lines().count(), 10, "{summary}");
    assert!(summary.lines().all(|line| line.starts_with("- ")));
    assert_eq!(super::summary(&set(), &[]), "");
}
