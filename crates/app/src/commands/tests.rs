use super::{COMMANDS, CardFacts};
use card::Card;
use card::fresh::FreshField;

#[test]
fn names_are_unique_and_have_a_context() {
    let mut seen = std::collections::HashSet::new();
    for command in COMMANDS {
        assert!(seen.insert(command.name), "{} twice", command.name);
        let (context, name) = command.name.split_once(": ").expect(command.name);
        assert!(!context.is_empty() && !name.is_empty());
    }
}

#[test]
fn card_facts_follow_the_sidebar() {
    let angel = Card::from_toml(
        "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\n\
         rules_text = \"Flying\"\nflavor_text = \"Wings.\"\nrarity = \"uncommon\"\nart_prompt = \"An angel.\"\npower = \"4\"\ntoughness = \"4\"\n",
    )
    .unwrap();
    let facts = CardFacts::of(Some(&angel), 0, false, false);
    assert!(facts.suggests(FreshField::PowerToughness));
    assert!(!facts.suggests(FreshField::Loyalty) && !facts.suggests(FreshField::Defense));
    assert!(!facts.missing_fields, "{:?}", card::missing::missing_fields(&angel));

    let bolt = Card::from_toml("name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n").unwrap();
    let facts = CardFacts::of(Some(&bolt), 0, false, false);
    assert!(!facts.suggests(FreshField::PowerToughness));
    assert!(facts.suggests(FreshField::Name) && facts.suggests(FreshField::ManaCost));
    assert!(facts.missing_fields, "rules text, at least");

    // A card that doesn't parse allows nothing.
    let none = CardFacts::of(None, 0, false, false);
    assert!(!none.suggests(FreshField::Name) && !none.missing_fields);
}
