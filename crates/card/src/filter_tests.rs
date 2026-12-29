use super::*;

fn card(name: &str, cost: &str, type_line: &str, rarity: &str) -> Card {
    let mut card = Card::named(name);
    if !cost.is_empty() {
        card.mana_cost = Some(cost.into());
    }
    card.type_line = Some(type_line.into());
    card.rarity = Some(rarity.into());
    card
}

fn cards() -> Vec<Card> {
    vec![
        card("Serra Angel", "{3}{W}{W}", "Creature — Angel", "uncommon"),
        card("Counterspell", "{U}{U}", "Instant", "common"),
        card("Jace, the Mind Sculptor", "{2}{U}{U}", "Legendary Planeswalker — Jace", "mythic"),
        card("Niv-Mizzet, Parun", "{U}{U}{U}{R}{R}{R}", "Legendary Creature — Dragon Wizard", "rare"),
        card("Sol Ring", "{1}", "Artifact", "uncommon"),
        card("Island", "", "Basic Land — Island", "common"),
        card("Spirit", "", "Token Creature — Spirit", "common"),
        card("The Eldest Reborn", "{4}{B}", "Enchantment — Saga", "uncommon"),
    ]
}

/// Including and Each face, set out loud: what the tests about those two
/// choices judge by, whatever the defaults are.
fn by_face() -> CardFilter {
    CardFilter { color_mode: ColorMode::Including, costs: CostMode::EachFace, ..Default::default() }
}

fn names(filter: &CardFilter) -> Vec<String> {
    cards().iter().filter(|card| filter.matches(card, Facts::default())).map(|card| card.name.clone()).collect()
}

#[test]
fn an_empty_filter_lets_everything_through() {
    let filter = CardFilter::default();
    assert!(filter.is_empty());
    assert_eq!(names(&filter).len(), cards().len());
    let blank = CardFilter { text: "  ".into(), ..Default::default() };
    assert!(blank.is_empty());
    assert!(!CardFilter { text: "angel".into(), ..Default::default() }.is_empty());
}

#[test]
fn colours_including_or_exactly() {
    let blue = CardFilter { colors: "U".into(), ..by_face() };
    assert_eq!(names(&blue), ["Counterspell", "Jace, the Mind Sculptor", "Niv-Mizzet, Parun"]);
    let mono_blue = CardFilter { color_mode: ColorMode::Exactly, ..blue.clone() };
    assert_eq!(names(&mono_blue), ["Counterspell", "Jace, the Mind Sculptor"]);
    let izzet = CardFilter { colors: "UR".into(), color_mode: ColorMode::Exactly, ..by_face() };
    assert_eq!(names(&izzet), ["Niv-Mizzet, Parun"]);
    let groups = CardFilter { multicolor: true, land: true, ..by_face() };
    assert_eq!(names(&groups), ["Niv-Mizzet, Parun", "Island"]);
    let colorless = CardFilter { colorless: true, ..by_face() };
    assert_eq!(names(&colorless), ["Sol Ring", "Spirit"]);
}

#[test]
fn rarity_and_type_words_or_within_and_across() {
    let blue_rare = CardFilter { colors: "U".into(), rarities: vec!["rare".into(), "mythic".into()], ..by_face() };
    assert_eq!(names(&blue_rare), ["Jace, the Mind Sculptor", "Niv-Mizzet, Parun"]);
    let creatures = CardFilter { types: vec!["creature".into()], ..by_face() };
    assert_eq!(names(&creatures), ["Serra Angel", "Niv-Mizzet, Parun", "Spirit"]);
    let tokens_sagas = CardFilter { types: vec!["token".into(), "saga".into()], ..by_face() };
    assert_eq!(names(&tokens_sagas), ["Spirit", "The Eldest Reborn"]);
    // A word, not a substring: "art" isn't "artifact".
    assert!(names(&CardFilter { types: vec!["art".into()], ..by_face() }).is_empty());
}

#[test]
fn layout_counts_as_a_type() {
    let mut adventure = card("Bonecrusher Giant", "{2}{R}", "Creature — Giant", "rare");
    adventure.layout = Some("adventure".into());
    let filter = CardFilter { types: vec!["adventure".into()], ..Default::default() };
    assert!(filter.matches(&adventure, Facts::default()));
    assert_eq!(&type_words([&adventure])[MAIN_TYPES.len()..], ["adventure"]);
    assert_eq!(&type_words(&cards())[MAIN_TYPES.len()..], ["legendary", "token", "saga"]);
}

#[test]
fn mana_value_range() {
    let filter = CardFilter { mana_min: Some(4), ..Default::default() };
    assert_eq!(names(&filter), ["Serra Angel", "Jace, the Mind Sculptor", "Niv-Mizzet, Parun", "The Eldest Reborn"]);
    let filter = CardFilter { mana_min: Some(1), mana_max: Some(2), ..Default::default() };
    assert_eq!(names(&filter), ["Counterspell", "Sol Ring"]);
}

#[test]
fn lints_and_art_use_the_facts() {
    let angel = &cards()[0];
    let error = Facts { worst: Some(Severity::Error), warnings: true, needs_art: true, rules: None };
    let info = Facts { worst: Some(Severity::Info), warnings: false, needs_art: false, rules: None };
    let errors = CardFilter { lints: LintFilter::Errors, ..Default::default() };
    let warnings = CardFilter { lints: LintFilter::Warnings, ..Default::default() };
    let clean = CardFilter { lints: LintFilter::Clean, ..Default::default() };
    assert!(errors.matches(angel, error) && !errors.matches(angel, info));
    assert!(warnings.matches(angel, error) && !warnings.matches(angel, info));
    assert!(clean.matches(angel, info) && clean.matches(angel, Facts::default()) && !clean.matches(angel, error));
    let missing = CardFilter { art: ArtFilter::Missing, ..Default::default() };
    let has = CardFilter { art: ArtFilter::Has, ..Default::default() };
    assert!(missing.matches(angel, error) && !missing.matches(angel, info));
    assert!(has.matches(angel, info) && !has.matches(angel, error));
}

#[test]
fn text_matches_every_word_as_typed_or_as_a_name_key() {
    let filter = CardFilter { text: "niv mizzet".into(), ..Default::default() };
    assert_eq!(names(&filter), ["Niv-Mizzet, Parun"]);
    let filter = CardFilter { text: "LEGENDARY dragon".into(), ..Default::default() };
    assert_eq!(names(&filter), ["Niv-Mizzet, Parun"]);
    let filter = CardFilter { text: "angel goblin".into(), ..Default::default() };
    assert!(names(&filter).is_empty());
}

#[test]
fn text_matches_a_translation_too() {
    let card = Card::from_toml("name = \"Bird\"\n\n[lang.sv]\nname = \"Fågel\"\nrules_text = \"Flygande\"\n").unwrap();
    let matches = |text: &str| CardFilter { text: text.into(), ..Default::default() }.matches(&card, Facts::default());
    assert!(matches("fågel") && matches("bird") && matches("flygande"));
    assert!(!matches("angel"));
}

#[test]
fn round_trips_through_toml_leaving_defaults_and_text_out() {
    assert_eq!(toml::to_string(&CardFilter::default()).unwrap(), "");
    let filter = CardFilter {
        colors: "U".into(),
        rarities: vec!["rare".into()],
        art: ArtFilter::Missing,
        mana_max: Some(3),
        text: "angel".into(),
        ..Default::default()
    };
    let text = toml::to_string(&filter).unwrap();
    assert!(text.contains("art = \"missing\"") && !text.contains("angel"), "{text}");
    assert_eq!(toml::from_str::<CardFilter>(&text).unwrap(), CardFilter { text: String::new(), ..filter.clone() });
    // An old overview filter's archetype, sort and text are left behind.
    let old: CardFilter =
        toml::from_str("colors = \"W\"\narchetype = \"WU\"\nsort = \"name\"\ntext = \"x\"\n").unwrap();
    assert_eq!(old, CardFilter { colors: "W".into(), ..Default::default() });
    let mut cleared = filter;
    cleared.clear();
    assert!(cleared.is_empty());
}

#[test]
fn active_groups_name_each_part_that_filters() {
    assert!(CardFilter::default().active_groups().is_empty());
    let filter = CardFilter {
        colors: "UR".into(),
        multicolor: true,
        rarities: vec!["rare".into(), "mythic".into()],
        types: vec!["modal_dfc".into()],
        mana_min: Some(2),
        lints: LintFilter::Errors,
        art: ArtFilter::Has,
        text: "ignored".into(),
        ..by_face()
    };
    assert_eq!(
        filter.active_groups(),
        [
            "Color: U, R, multicolor",
            "Rarity: rare, mythic",
            "Card type: modal dfc",
            "Mana value: 2+",
            "Lints: errors",
            "Art: has art"
        ]
    );
    let exactly = CardFilter { colors: "WU".into(), color_mode: ColorMode::Exactly, mana_max: Some(3), ..by_face() };
    assert_eq!(exactly.active_groups(), ["Color: exactly WU", "Mana value: 0–3"]);
}

#[test]
fn filters_by_flagged() {
    let flagged = Card::from_toml("name = \"A\"\nflag = \"Too strong?\"").unwrap();
    let bare = Card::from_toml("name = \"B\"\nflag = true").unwrap();
    let plain = Card::from_toml("name = \"C\"").unwrap();
    let filter = CardFilter { flagged: true, ..Default::default() };
    let shown: Vec<&str> = [&flagged, &bare, &plain]
        .into_iter()
        .filter(|card| filter.matches(card, Facts::default()))
        .map(|card| card.name.as_str())
        .collect();
    assert_eq!(shown, ["A", "B"]);
    assert_eq!(filter.active_groups(), ["Review: flagged"]);
    assert!(CardFilter::default().matches(&plain, Facts::default()));
    // Kept for the set like the other parts.
    let text = toml::to_string(&filter).unwrap();
    assert_eq!(text.trim(), "flagged = true");
    assert_eq!(toml::from_str::<CardFilter>(&text).unwrap(), filter);
}

#[test]
fn other_is_a_card_with_no_main_type_and_no_battle() {
    let mut card = Card::named("X");
    let filter = CardFilter { types: vec![OTHER_TYPE.into()], ..Default::default() };
    for (line, other) in
        [("Kindred — Elf", true), ("Battle — Siege", false), ("Artifact Creature — Golem", false), ("", true)]
    {
        card.type_line = Some(line.into());
        assert_eq!(filter.matches(&card, Facts::default()), other, "{line}");
    }
}

/// A card whose instant face is MV 2 but colorless and whose creature
/// face is red: no one face is an instant, MV 2 and red.
const SPLIT_FACES: &str = "name = \"Trinket\"\nlayout = \"adventure\"\nmana_cost = \"{3}{R}\"\n\
    type_line = \"Creature — Giant\"\nrarity = \"common\"\npower = \"3\"\ntoughness = \"3\"\n\
    [[faces]]\nname = \"Tinker\"\nmana_cost = \"{2}\"\ntype_line = \"Instant — Adventure\"\n";

#[test]
fn one_face_must_meet_type_colour_and_mana_value() {
    let card = Card::from_toml(SPLIT_FACES).unwrap();
    let pass = |filter: &CardFilter| filter.matches(&card, Facts::default());
    let instant = CardFilter { types: vec!["instant".into()], mana_min: Some(2), mana_max: Some(2), ..by_face() };
    assert!(pass(&instant));
    assert_eq!(instant.passing_parts(&card), [Some(1)]);
    // Red comes from the creature face, MV 2 from the instant one.
    assert!(!pass(&CardFilter { colors: "R".into(), ..instant.clone() }));
    // Colorless is the instant face's own color.
    assert!(pass(&CardFilter { colorless: true, ..instant.clone() }));
    // Instant or creature, red, MV 2: still no one face is all three.
    let either = CardFilter { types: vec!["creature".into(), "instant".into()], colors: "R".into(), ..instant.clone() };
    assert!(!pass(&either));
    assert!(pass(&CardFilter { mana_min: Some(4), mana_max: Some(4), ..either }));
    // Card's mana cost only: no instant at all.
    assert!(!pass(&CardFilter { costs: CostMode::Card, ..instant }));
    // Type: All judges the whole card: red, MV 4, in both modes.
    for costs in [CostMode::EachFace, CostMode::Card] {
        let all = CardFilter { costs, colors: "R".into(), mana_min: Some(4), ..by_face() };
        assert_eq!(all.passing_parts(&card), [None]);
        assert!(!pass(&CardFilter { mana_max: Some(2), ..all }));
    }
}

#[test]
fn the_defaults_are_exactly_and_card_cost_and_hide_nothing() {
    let filter = CardFilter::default();
    assert_eq!((filter.color_mode, filter.costs), (ColorMode::Exactly, CostMode::Card));
    assert_eq!(names(&filter).len(), cards().len());
    for card in [SPLIT_FACES, "name = \"Blank\""].map(|text| Card::from_toml(text).unwrap()) {
        assert!(filter.matches(&card, Facts::default()), "{}", card.name);
    }
    // A mode alone, either way, is no filter: no badge, no Clear all.
    for filter in [filter, by_face()] {
        assert!(filter.is_empty() && filter.active_groups().is_empty(), "{filter:?}");
    }
    // Exactly from the first color picked; with two, cards of both and no other.
    let blue = CardFilter { colors: "U".into(), ..Default::default() };
    assert_eq!(names(&blue), ["Counterspell", "Jace, the Mind Sculptor"]);
    let izzet = CardFilter { colors: "UR".into(), ..Default::default() };
    assert_eq!(names(&izzet), ["Niv-Mizzet, Parun"], "no mono-blue card, no mono-red one");
    assert_eq!(izzet.active_groups(), ["Color: exactly UR"]);
}

#[test]
fn a_file_without_the_modes_opens_with_the_new_defaults() {
    // As every filter saved while Including and Each face were left out.
    let old: CardFilter = toml::from_str("colors = \"WU\"\ntypes = [\"instant\"]\n").unwrap();
    assert_eq!((old.color_mode, old.costs), (ColorMode::Exactly, CostMode::Card));
    // One that names the modes keeps them.
    let named: CardFilter = toml::from_str("color_mode = \"exactly\"\ncosts = \"card\"\n").unwrap();
    assert_eq!(named, CardFilter::default());
    let named: CardFilter = toml::from_str("color_mode = \"including\"\ncosts = \"each_face\"\n").unwrap();
    assert_eq!(named, by_face());
}

#[test]
fn including_and_each_face_are_written_out_and_come_back() {
    assert_eq!(toml::to_string(&CardFilter::default()).unwrap(), "");
    let text = toml::to_string(&by_face()).unwrap();
    assert_eq!(text, "color_mode = \"including\"\ncosts = \"each_face\"\n");
    assert_eq!(toml::from_str::<CardFilter>(&text).unwrap(), by_face());
    // Clear all: back to the defaults, the modes too.
    let mut cleared = CardFilter { colors: "U".into(), ..by_face() };
    cleared.clear();
    assert_eq!((cleared.color_mode, cleared.costs), (ColorMode::Exactly, CostMode::Card));
}

#[test]
fn rules_text_picks_vanilla_french_vanilla_or_any_text() {
    let with = |name: &str, rules: &str| {
        let mut card = card(name, "{1}{G}", "Creature — Bear", "common");
        card.rules_text = (!rules.is_empty()).then(|| rules.to_string());
        card.flavor_text = Some("Flavor never counts.".into());
        card
    };
    let cards =
        [with("Bears", ""), with("Hawk", "Flying"), with("Cub", "Pack 1 (Reminder.)"), with("Elder", "{T}: Add {G}.")];
    let pack = vec![crate::keywords::Keyword { name: "Pack".into(), pattern: "Pack {N}".into(), ..Default::default() }];
    let shown = |rules_text: RulesFilter| {
        let filter = CardFilter { rules_text, ..Default::default() };
        cards
            .iter()
            .filter(|card| {
                let facts = Facts { rules: Some(crate::rules_text::kind_of(card, &pack)), ..Facts::default() };
                filter.matches(card, facts)
            })
            .map(|card| card.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(RulesFilter::Any), ["Bears", "Hawk", "Cub", "Elder"]);
    assert_eq!(shown(RulesFilter::Has), ["Hawk", "Cub", "Elder"]);
    assert_eq!(shown(RulesFilter::Vanilla), ["Bears"]);
    assert_eq!(shown(RulesFilter::FrenchVanilla), ["Hawk", "Cub"]);
    // Without the set's facts, Magic's keywords alone: Pack is rules text.
    let french = CardFilter { rules_text: RulesFilter::FrenchVanilla, ..Default::default() };
    assert!(french.matches(&cards[1], Facts::default()) && !french.matches(&cards[2], Facts::default()));
    let vanilla = CardFilter { rules_text: RulesFilter::Vanilla, ..Default::default() };
    assert_eq!(vanilla.active_groups(), ["Rules text: Vanilla"]);
    assert_eq!(vanilla.goal_unfiltered(), ["Rules text"]);
    let saved = toml::to_string(&french).unwrap();
    assert_eq!(saved.trim(), "rules_text = \"french_vanilla\"");
    assert_eq!(toml::from_str::<CardFilter>(&saved).unwrap(), french);
}

/// A layout named as a type decides nothing: the type line does. The
/// layouts that are no type of their own still match by their name.
#[test]
fn a_type_word_is_read_from_the_type_line_never_the_layout() {
    let with = |layout: &str, type_line: &str| {
        let mut card = card("X", "{2}", type_line, "common");
        card.layout = (!layout.is_empty()).then(|| layout.to_string());
        card
    };
    for costs in [CostMode::Card, CostMode::EachFace] {
        let passes = |card: &Card, word: &str| {
            CardFilter { types: vec![word.into()], costs, ..Default::default() }.matches(card, Facts::default())
        };
        for word in ["planeswalker", "battle", "saga", "class"] {
            assert!(!passes(&with(word, "Artifact"), word), "{word} by its frame, {costs:?}");
            // By the type line, with and without the layout written.
            let line = format!("Enchantment {word}");
            assert!(passes(&with("", &line), word) && passes(&with(word, &line), word), "{word}, {costs:?}");
        }
        for word in ["token", "adventure", "transform", "modal_dfc", "split", "flip", "meld", "leveler"] {
            assert!(passes(&with(word, "Creature — Elf"), word), "{word}, {costs:?}");
        }
        assert!(passes(&with("", "Token Creature — Elf"), "token"));
    }
}

#[test]
fn sets_pass_the_cards_of_any_chosen_one() {
    let mut filter = CardFilter::default();
    assert!(filter.in_set("DMU") && filter.in_set("BRO"), "none chosen: all of them");
    filter.toggle_set("DMU");
    assert!(filter.in_set("DMU") && !filter.in_set("BRO"));
    filter.toggle_set("SWE");
    assert!(filter.in_set("DMU") && filter.in_set("SWE") && !filter.in_set("BRO"));
    assert!(!filter.in_set("dmu"), "codes are as the library has them");
    assert_eq!(filter.active_groups(), ["Set: DMU, SWE"], "one part, however many sets");
    // Kept with the others, and left out when none is chosen.
    let text = toml::to_string(&filter).unwrap();
    assert_eq!(toml::from_str::<CardFilter>(&text).unwrap(), filter);
    filter.toggle_set("DMU");
    assert_eq!(filter.sets, ["SWE"]);
    filter.clear();
    assert!(filter.is_empty() && filter.sets.is_empty());
    assert!(!toml::to_string(&filter).unwrap().contains("sets"));
}
