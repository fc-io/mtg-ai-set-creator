use super::*;

fn vals(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn creature() -> Subject<'static> {
    Subject { name: "Wolf", type_line: "Creature — Wolf" }
}

#[test]
fn numbers_in_words() {
    let fill_n = |template: &str, n: &str| fill(template, &vals(&[("N", n)]), creature());
    assert_eq!(fill_n("{N:words} {N:Words} {N:a} {N:A}", "1"), "one One a A");
    assert_eq!(fill_n("{N:words} {N:Words} {N:a} {N:A}", "2"), "two Two two Two");
    assert_eq!(fill_n("{N:words}", "21"), "twenty-one");
    assert_eq!(fill_n("{N:words}", "40"), "forty");
    assert_eq!(fill_n("{N:ordinal} {N:Ordinal}", "2"), "second Second");
    assert_eq!(fill_n("{N:ordinal}", "12"), "twelfth");
    assert_eq!(fill_n("{N:ordinal}", "20"), "twentieth");
    assert_eq!(fill_n("{N:ordinal}", "23"), "twenty-third");
    assert_eq!(fill_n("top {N:multiple} card{N:s}", "1"), "top card");
    assert_eq!(fill_n("top {N:multiple} card{N:s}", "3"), "top three cards");
    // X stays X.
    assert_eq!(fill_n("{N:words} card{N:s}", "X"), "X cards");
}

#[test]
fn plurals() {
    let fill_n = |template: &str, n: &str| fill(template, &vals(&[("N", n)]), creature());
    assert_eq!(fill_n("{N:a} +1/+1 counter{N:s}", "1"), "a +1/+1 counter");
    assert_eq!(fill_n("{N:a} +1/+1 counter{N:s}", "2"), "two +1/+1 counters");
    assert_eq!(fill_n("{N:words} {N:mouse|mice}", "1"), "one mouse");
    assert_eq!(fill_n("{N:words} {N:mouse|mice}", "4"), "four mice");
    assert_eq!(fill_n("{N:|each of }up to {N:words}", "1"), "up to one");
    assert_eq!(fill_n("{N:|each of }up to {N:words}", "2"), "each of up to two");
}

#[test]
fn costs_mana_or_words() {
    let fill_c = |cost: &str| {
        fill("You may {cost:+pay an additional } as you cast this spell.", &vals(&[("cost", cost)]), creature())
    };
    assert_eq!(fill_c("{2}{G}"), "You may pay an additional {2}{G} as you cast this spell.");
    assert_eq!(fill_c("Discard a card"), "You may discard a card as you cast this spell.");
    assert_eq!(
        fill_c("Sacrifice a creature, Pay 2 life"),
        "You may sacrifice a creature and pay 2 life as you cast this spell."
    );
    assert!(is_mana_cost("{2}{G}") && !is_mana_cost("Discard a card") && !is_mana_cost(""));
}

#[test]
fn a_or_an() {
    let fill_t = |template: &str, value: &str| fill(template, &vals(&[("text", value)]), creature());
    assert_eq!(fill_t("Sacrifice a {text}.", "Elf"), "Sacrifice an Elf.");
    assert_eq!(fill_t("Sacrifice a {text}.", "Goblin"), "Sacrifice a Goblin.");
    assert_eq!(fill_t("Sacrifice a {text}.", "Unicorn"), "Sacrifice a Unicorn.");
    assert_eq!(fill_t("Choose {text:a}.", "Island"), "Choose an Island.");
    assert_eq!(fill_t("{text:A} enters.", "Ox"), "An Ox enters.");
    assert_eq!(fill_t("Name a {text:lower}.", "Artifact"), "Name an artifact.");
    // "a" inside another word isn't an article.
    assert_eq!(fill_t("Gamma {text}", "Elf"), "Gamma Elf");
}

#[test]
fn this_or_that_follows_the_card() {
    let on = |type_line: &str, template: &str| fill(template, &[], Subject { name: "X", type_line });
    assert_eq!(on("Creature — Wolf", "{This:creature} can't block."), "This creature can't block.");
    assert_eq!(on("Enchantment — Aura", "{This:creature} can't block."), "That creature can't block.");
    assert_eq!(on("Instant", "Whenever {this:creature} attacks"), "Whenever that creature attacks");
    assert_eq!(on("Artifact", "Sacrifice {this:type}"), "Sacrifice this artifact");
    assert_eq!(on("Legendary Artifact Creature — Golem", "{this:type}"), "this creature");
    assert_eq!(on("Sorcery", "Copy {this:type}."), "Copy this spell.");
    assert_eq!(on("Enchantment", "{This:artifact} has crew."), "This permanent has crew.");
    assert_eq!(on("", "{this}"), "this permanent");
}

#[test]
fn this_creature_names_the_cards_own_type() {
    let on = |type_line: &str| fill("{this:creature}", &[], Subject { name: "X", type_line });
    assert_eq!(on("Creature — Wolf"), "this creature");
    assert_eq!(on("Artifact Creature — Golem"), "this creature");
    assert_eq!(on("Artifact — Vehicle"), "this creature");
    assert_eq!(on("Land"), "this land");
    assert_eq!(on("Legendary Land — Desert"), "this land");
    assert_eq!(on("Artifact"), "this artifact");
    assert_eq!(on("Enchantment"), "this enchantment");
    assert_eq!(on("Legendary Planeswalker — Jace"), "this planeswalker");
    assert_eq!(on("Battle — Siege"), "this battle");
    assert_eq!(on("Enchantment — Aura"), "that creature");
    assert_eq!(on("Artifact — Equipment"), "that creature");
    assert_eq!(on("Instant"), "that creature");
    assert_eq!(on("Sorcery"), "that creature");
    assert_eq!(on(""), "this creature");
    assert_eq!(fill("{This:creature}", &[], Subject { name: "X", type_line: "Land" }), "This land");
    // MSE's this_or_that("creature"): "that creature" on any non-creature.
    let mse = |type_line: &str| fill("{this:creature|that}", &[], Subject { name: "X", type_line });
    assert_eq!(mse("Creature — Wolf"), "this creature");
    assert_eq!(mse("Land"), "that creature");
    assert_eq!(mse("Enchantment — Aura"), "that creature");
    assert_eq!(mse("Instant"), "that creature");
}

#[test]
fn names_symbols_and_spacing() {
    let text = fill("{T}: CARDNAME and ~ get +{N}/+{N}. {N:multiple} card{N:s} .", &vals(&[("N", "1")]), creature());
    assert_eq!(text, "{T}: Wolf and Wolf get +1/+1. card.");
}
