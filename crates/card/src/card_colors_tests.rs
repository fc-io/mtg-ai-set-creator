use crate::Card;
use crate::filter::{CardFilter, ColorMode, Facts};
use crate::mana::ManaColor::{self, *};
use crate::numbering::Section;
use crate::stats::ColorGroup;

fn card(toml: &str) -> Card {
    Card::from_toml(&format!("name = \"Ember Whelp\"\n{toml}")).unwrap()
}

fn colors(toml: &str) -> Vec<ManaColor> {
    card(toml).colors()
}

const RED_ZERO: &str = "mana_cost = \"{0}\"\ncolor = \"red\"\ntype_line = \"Creature — Dragon\"\npower = \"1\"\n\
    toughness = \"1\"\nrarity = \"common\"";

#[test]
fn the_mana_cost_comes_first() {
    assert_eq!(colors("mana_cost = \"{1}{G/W}\""), [White, Green]);
    // The frame drawn doesn't change what the cost says.
    assert_eq!(colors("mana_cost = \"{U}\"\ncolor = \"red\"\nrules_text = \"This card is black.\""), [Blue]);
    assert_eq!(colors("mana_cost = \"{2}{R}\"\ncolor = \"artifact\""), [Red]);
}

#[test]
fn the_color_field_tells_when_the_cost_doesnt() {
    assert_eq!(colors(RED_ZERO), [Red]);
    assert_eq!(colors("color = \"red\"\ntype_line = \"Sorcery\""), [Red]);
    assert_eq!(colors("mana_cost = \"{3}\"\ncolor = \"red, white, multicolor\""), [White, Red]);
    assert_eq!(colors("mana_cost = \"{X}\"\ncolor = \"artifact, blue\"\ntype_line = \"Artifact\""), [Blue]);
}

#[test]
fn a_frame_that_names_no_color_gives_none() {
    for color in ["artifact", "colorless", "multicolor", "gold", "land", "land, multicolor", "plaid", ""] {
        assert_eq!(colors(&format!("mana_cost = \"{{0}}\"\ncolor = \"{color}\"")), [], "{color}");
    }
    assert_eq!(colors("mana_cost = \"{0}\"\ntype_line = \"Artifact Creature — Golem\""), []);
    // Then the text can still say it.
    assert_eq!(
        colors("mana_cost = \"{0}\"\ncolor = \"multicolor\"\nrules_text = \"This card is red and white.\""),
        [White, Red]
    );
}

#[test]
fn the_rules_text_tells_last() {
    let of = |text: &str| card(&format!("mana_cost = \"{{4}}\"\nrules_text = '''{text}'''")).colors();
    let all = [White, Blue, Black, Red, Green];
    assert_eq!(of("This card is red."), [Red]);
    assert_eq!(of("Flying\nEmber Whelp is all colors."), all);
    assert_eq!(of("(This creature is all colors.)\nHaste"), all);
    assert_eq!(of("~ is white, blue, and black."), [White, Blue, Black]);
    assert_eq!(of("This spell is green and red. Draw a card."), [Red, Green]);
    // Not what the card always is, or not about it.
    for text in [
        "This creature is red as long as you control a Mountain.",
        "Target creature is red.",
        "If this card is red, draw a card.",
        "This card is colorless.",
        "This card is red or green.",
        "Another creature named Ember Whelp is red.",
        "This card is tapped.",
    ] {
        assert_eq!(of(text), [], "{text}");
    }
}

#[test]
fn lands_are_colorless_unless_their_file_says_otherwise() {
    assert_eq!(colors("type_line = \"Basic Land — Forest\"\nrules_text = \"{T}: Add {G}.\""), []);
    // A tint is the mana it makes, not its color.
    assert_eq!(colors("type_line = \"Land\"\ncolor = \"land, green\""), []);
    assert_eq!(colors("type_line = \"Land\"\ncolor = \"green\""), [Green]);
    // Dryad Arbor, as the app writes it.
    assert_eq!(colors("type_line = \"Land Creature — Forest Dryad\"\ncolor = \"land, green\""), [Green]);
}

#[test]
fn faces_count_as_their_layout_does() {
    let two = |layout: &str, front: &str, back: &str| {
        card(&format!("layout = \"{layout}\"\n{front}\n[[faces]]\nname = \"Other\"\n{back}"))
    };
    let (zero, red) = ("mana_cost = \"{0}\"\ncolor = \"blue\"", "mana_cost = \"{R}\"");
    for layout in ["split", "adventure"] {
        assert_eq!(two(layout, red, zero).colors(), [Blue, Red], "{layout}");
        assert_eq!(two(layout, red, "mana_cost = \"{0}\"").colors(), [Red], "{layout}");
        assert_eq!(two(layout, red, zero).front_colors(), [Red], "{layout}");
    }
    // A back's color never makes its front's.
    for layout in ["transform", "modal_dfc"] {
        assert_eq!(two(layout, "mana_cost = \"{0}\"", "color = \"red\"").colors(), [], "{layout}");
        assert_eq!(two(layout, zero, red).colors(), [Blue], "{layout}");
    }
}

#[test]
fn a_red_zero_cost_creature_is_red_to_everything() {
    let card = card(RED_ZERO);
    let pass = |filter: CardFilter| filter.matches(&card, Facts::default());
    assert!(pass(CardFilter { colors: "R".into(), ..Default::default() }));
    assert!(pass(CardFilter { colors: "R".into(), color_mode: ColorMode::Exactly, ..Default::default() }));
    assert!(!pass(CardFilter { colors: "G".into(), ..Default::default() }));
    assert!(!pass(CardFilter { colorless: true, ..Default::default() }));
    assert_eq!(ColorGroup::of(&card), ColorGroup::Red);
    assert_eq!(Section::of(&card), Section::Red);
    // Its cost stays what it is.
    assert_eq!((card.mana_value(), card.colour_costs().as_str()), (0, "{0}"));
}

#[test]
fn colors_the_cost_doesnt_tell_in_words() {
    let of = |toml: &str| card(toml).untold_colors();
    assert_eq!(of(RED_ZERO).as_deref(), Some("red"));
    assert_eq!(of("color = \"blue, white\"").as_deref(), Some("white and blue"));
    assert_eq!(of("rules_text = \"This card is red, white, and blue.\"").as_deref(), Some("white, blue and red"));
    assert_eq!(of("mana_cost = \"{R}\"\ncolor = \"red\""), None);
    assert_eq!(of("mana_cost = \"{2}\""), None);
}

#[test]
fn a_two_color_zero_cost_uncommon_is_a_signpost() {
    let set: crate::SetMeta =
        toml::from_str("name = \"T\"\ncode = \"T\"\n[[archetypes]]\npair = \"WR\"\nname = \"Aggro\"").unwrap();
    let both = card("mana_cost = \"{0}\"\nrarity = \"uncommon\"\ncolor = \"red, white, multicolor\"");
    let report = crate::design::Report::of(&set, [&both]);
    assert_eq!(report.archetypes[0].signposts, ["Ember Whelp"]);
    assert_eq!(report.colors[5], 1);
}
