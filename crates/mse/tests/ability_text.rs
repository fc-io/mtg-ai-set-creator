//! MSE frames that store their rules outside the usual text box.

use card::{Card, CardLayout, SetMeta};
use mse::{ExportOptions, Package, export::set_text, import::convert_card};

fn read(text: &str) -> Card {
    let package = Package::from_files([("set".into(), text.as_bytes().to_vec())].into()).unwrap();
    let entry = package.cards().next().unwrap();
    convert_card(entry, &package).unwrap().card
}

fn round_trip(card: Card) {
    let expected = card.rules_text.clone();
    let mut warnings = Vec::new();
    let text = set_text(&SetMeta::default(), &[card], &ExportOptions::default(), None, &mut warnings, |_, _| None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read(&text).rules_text, expected);
}

#[test]
fn older_leveler_uses_the_second_and_third_rules_boxes_not_extra_faces() {
    let card = read(
        "stylesheet: new-leveler\ncard:\n\tname: The Long Winter\n\tsuper_type: Enchantment\n\
        \tsub_type: Tale\n\trule_text: Freeze.\n\tlevel_1: 2-4\n\tlevel_2: 5+\n\
        \trule_text_2: Add <sym-auto>UU</sym-auto>.\n\trule_text_3: <i>Thaw.</i>",
    );
    assert_eq!(card.card_layout(), CardLayout::Leveler);
    assert!(card.faces.is_empty());
    assert_eq!(card.rules_text.as_deref(), Some("Freeze.\nLEVEL 2-4\nAdd {U}{U}.\nLEVEL 5+\n<i>Thaw.</i>"));
    round_trip(card);
}

#[test]
fn leveler_prefers_each_populated_level_field_independently() {
    let card = read(
        "card:\n\tname: Fledgling\n\tstylesheet: m15-leveler\n\tlevel_1: 1-2\n\tlevel_2: 3+\n\
        \tlevel_2_text: Flying\n\trule_text_2: Stale\n\tpower_2: 2\n\ttoughness_2: 3\n\
        \tlevel_3_text: <soft></soft>\n\trule_text_3: Vigilance",
    );
    assert_eq!(card.rules_text.as_deref(), Some("LEVEL 1-2\n2/3\nFlying\nLEVEL 3+\nVigilance"));
}

#[test]
fn mainframe_planeswalker_recovers_static_and_paid_abilities_once() {
    let card = read(
        "card:\n\tstylesheet: m15-mainframe-planeswalker\n\tname: Watchkeeper\n\
        \tsuper_type: <word-list-type>Legendary Planeswalker</word-list-type>\n\tloyalty: 5\n\
        \tloyalty_cost_2: -2\n\tloyalty_cost_3: -10\n\tlevel_1_text: Keep watch.\n\
        \tlevel_2_text: <margin:130:0:0>Draw.</margin:130:0:0>\n\tlevel_3_text: Rest.\n\
        \tspecial_text:\n\t\tKeep watch.\n\t\t[-2]: <margin:130:0:0>Draw.</margin:130:0:0>\n\t\t[-10]: Rest.",
    );
    assert_eq!(card.loyalty.as_deref(), Some("5"));
    assert_eq!(card.rules_text.as_deref(), Some("Keep watch.\n-2: Draw.\n-10: Rest."));
    round_trip(card);
}

#[test]
fn numbered_planeswalker_abilities_keep_their_own_cost_across_empty_slots() {
    let card = read(
        "card:\n\tname: Sentry\n\tsuper_type: Planeswalker\n\trule_text: \n\
        \tlevel_1_text: <i>Wake.</i>\n\tlevel_2_text: \n\tlevel_3_text: Pay <sym>2</sym>.\n\
        \tloyalty_cost_2: +2\n\tloyalty_cost_3: -3\n\tlevel_4_text: 0: Sleep.\n\tloyalty_cost_4: 0",
    );
    assert_eq!(card.rules_text.as_deref(), Some("<i>Wake.</i>\n-3: Pay {2}.\n0: Sleep."));
}

#[test]
fn printed_planeswalker_text_alone_understands_bracketed_costs() {
    let card = read(
        "card:\n\tname: Wanderer\n\tsuper_type: Planeswalker\n\tloyalty_cost_1: +1\n\
        \tspecial_text:\n\t\t[+1]: Gain 1 life.\n\t\t[−X]: Draw X cards.\n\t\t[Note]: Stay.",
    );
    assert_eq!(card.rules_text.as_deref(), Some("+1: Gain 1 life.\n−X: Draw X cards.\n[Note]: Stay."));
}

#[test]
fn regular_text_wins_and_other_cards_do_not_gain_abilities() {
    let card = read(
        "card:\n\tname: Ember\n\tsuper_type: Planeswalker\n\trule_text: +1: Spark.\n\
        \tloyalty_cost_1: +1\n\tlevel_1_text: Stale\n\tspecial_text: Stale",
    );
    assert_eq!(card.rules_text.as_deref(), Some("+1: Spark."));
    let ordinary = read(
        "card:\n\tname: Plain\n\tsuper_type: Creature\n\tlevel_1_text: Unused\n\
        \tspecial_text: Unused\n\trule_text_2: Unused",
    );
    assert!(ordinary.rules_text.is_none());
}

#[test]
fn brackets_on_an_ordinary_card_are_not_loyalty_costs() {
    let card = read("card:\n\tname: Cipher\n\tsuper_type: Artifact\n\trule_text: [2]: Second mode.");
    assert_eq!(card.rules_text.as_deref(), Some("[2]: Second mode."));
}
