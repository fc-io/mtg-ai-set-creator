use super::*;

fn card(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

/// `face:field` for each missing field.
fn fields(card: &Card) -> Vec<String> {
    missing_fields(card).iter().map(|m| format!("{}:{}", m.face, m.field)).collect()
}

#[test]
fn normal_spell_misses_its_text() {
    let shock = card("name = \"Shock\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n");
    assert_eq!(fields(&shock), ["0:rules_text", "0:flavor_text", "0:art_prompt"]);
    let done = card(
        "name = \"Shock\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"x\"\n\
         flavor_text = \"y\"\nart_prompt = \"z\"\ncollector_number = \"\"\n",
    );
    assert_eq!(fields(&done), Vec::<String>::new());
    // Blank is missing too; set-level fields never are.
    let blank = card(
        "name = \"Shock\"\nmana_cost = \" \"\ntype_line = \"Instant\"\nrules_text = \"x\"\nflavor_text = \"\"\nart_prompt = \"z\"\n",
    );
    assert_eq!(fields(&blank), ["0:mana_cost", "0:flavor_text"]);
    assert_eq!(fields(&card("name = \"x\"\n")), ["0:mana_cost", "0:type_line", "0:flavor_text", "0:art_prompt"]);
}

#[test]
fn creature_misses_stats_and_subtypes_but_may_be_vanilla() {
    let bear = card("name = \"Bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature\"\n");
    assert_eq!(fields(&bear), ["0:type_line", "0:power", "0:toughness", "0:flavor_text", "0:art_prompt"]);
    let hint = missing_fields(&bear)[0].hint.clone().unwrap();
    assert!(hint.contains("“Creature”"), "{hint}");
    let typed = card(
        "name = \"Bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\npower = 2\n\
         flavor_text = \"f\"\nart_prompt = \"a\"\n",
    );
    assert_eq!(fields(&typed), ["0:toughness"]);
    let vehicle = card(
        "name = \"Cart\"\nmana_cost = \"{2}\"\ntype_line = \"Artifact — Vehicle\"\nrules_text = \"Crew 1\"\nflavor_text = \"f\"\nart_prompt = \"a\"\n",
    );
    assert_eq!(fields(&vehicle), ["0:power", "0:toughness"]);
}

#[test]
fn planeswalker_misses_loyalty_and_abilities_not_flavor() {
    let jace = card(
        "name = \"Jace\"\nmana_cost = \"{2}{U}{U}\"\ntype_line = \"Legendary Planeswalker — Jace\"\nart_prompt = \"a\"\n",
    );
    assert_eq!(fields(&jace), ["0:rules_text", "0:loyalty"]);
    assert!(missing_fields(&jace)[0].hint.as_deref().unwrap().contains("+1:"));
}

#[test]
fn saga_misses_chapters_not_flavor() {
    let saga = card("name = \"Tale\"\nmana_cost = \"{2}{W}\"\ntype_line = \"Enchantment — Saga\"\n");
    assert_eq!(fields(&saga), ["0:rules_text", "0:art_prompt"]);
    assert!(missing_fields(&saga)[0].hint.as_deref().unwrap().contains("II —"));
}

#[test]
fn transform_back_misses_its_own_fields_not_a_cost() {
    let delver = card(
        "name = \"Delver of Secrets\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\n\
         type_line = \"Creature — Human Wizard\"\nrules_text = \"r\"\npower = 1\ntoughness = 1\n\
         flavor_text = \"f\"\nart_prompt = \"a\"\n\n[[faces]]\nname = \"Insectile Aberration\"\n\
         type_line = \"Creature — Human Insect\"\nrules_text = \"Flying\"\npower = 3\ntoughness = 2\n",
    );
    assert_eq!(fields(&delver), ["1:flavor_text", "1:art_prompt"]);
    let unnamed = card("name = \"Front\"\nlayout = \"modal_dfc\"\n\n[[faces]]\nname = \"\"\n");
    let back: Vec<_> = fields(&unnamed).into_iter().filter(|f| f.starts_with("1:")).collect();
    assert_eq!(back, ["1:name", "1:mana_cost", "1:type_line", "1:flavor_text", "1:art_prompt"]);
}

#[test]
fn adventure_and_split_halves_have_no_flavor_or_own_art() {
    let adventure = card(
        "name = \"Giant\"\nlayout = \"adventure\"\nmana_cost = \"{4}{G}\"\ntype_line = \"Creature — Giant\"\n\
         power = 5\ntoughness = 5\nflavor_text = \"f\"\nart_prompt = \"a\"\n\n[[faces]]\nname = \"Stomp\"\n\
         type_line = \"Instant — Adventure\"\n",
    );
    assert_eq!(fields(&adventure), ["1:mana_cost", "1:rules_text"]);
}

#[test]
fn battle_misses_defense_and_its_back_no_cost() {
    let battle = card(
        "name = \"Invasion\"\nmana_cost = \"{2}{R}\"\ntype_line = \"Battle — Siege\"\nrules_text = \"r\"\n\
         flavor_text = \"f\"\nart_prompt = \"a\"\n\n[[faces]]\nname = \"Hero\"\ntype_line = \"Creature — Human\"\n",
    );
    assert_eq!(fields(&battle), ["0:defense", "1:power", "1:toughness", "1:flavor_text", "1:art_prompt"]);
    let bare = card(
        "name = \"Invasion\"\nmana_cost = \"{2}{R}\"\ntype_line = \"Battle\"\nrules_text = \"r\"\ndefense = 5\nflavor_text = \"f\"\nart_prompt = \"a\"\n",
    );
    assert_eq!(fields(&bare), ["0:type_line"]);
}

#[test]
fn token_misses_no_cost_or_flavor() {
    let soldier = card("name = \"Soldier\"\ntype_line = \"Token Creature — Soldier\"\n");
    assert_eq!(fields(&soldier), ["0:power", "0:toughness", "0:art_prompt"]);
    let treasure = card("name = \"Treasure\"\ntype_line = \"Token Artifact — Treasure\"\nart_prompt = \"a\"\n");
    assert_eq!(fields(&treasure), ["0:rules_text"]);
}

#[test]
fn lands_and_finished_images() {
    let forest = card("name = \"Forest\"\ntype_line = \"Basic Land — Forest\"\nart_prompt = \"a\"\n");
    assert_eq!(fields(&forest), Vec::<String>::new());
    let land = card("name = \"Grove\"\ntype_line = \"Land\"\nflavor_text = \"f\"\ncard_image = \"scan.png\"\n");
    assert_eq!(fields(&land), ["0:rules_text"]);
}
