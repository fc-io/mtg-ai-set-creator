use super::*;
use card::Card;
use std::path::PathBuf;

fn card(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

/// A set of a few cards of each color, in `/set/card/`.
fn cards() -> Vec<(PathBuf, Card)> {
    let mut out = vec![
        ("bolt", "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrarity = \"common\"\nrules_text = \"Bolt deals 3 damage to any target.\""),
        ("goblin_raider", "name = \"Goblin Raider\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature — Goblin Warrior\"\nrarity = \"common\"\nrules_text = \"Haste\""),
        ("tide_seer", "name = \"Tide Seer\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Creature — Merfolk Wizard\"\nrarity = \"common\"\nrules_text = \"Tidecall 2\""),
        ("reef_scout", "name = \"Reef Scout\"\nmana_cost = \"{U}\"\ntype_line = \"Creature — Merfolk Scout\"\nrarity = \"common\"\nrules_text = \"Flying\\nTidecall 1\""),
        ("deep_archivist", "name = \"Deep Archivist\"\nmana_cost = \"{2}{U}{U}\"\ntype_line = \"Creature — Merfolk Wizard\"\nrarity = \"rare\"\nrules_text = \"Whenever you cast an instant or sorcery spell, draw a card.\""),
        ("moss_kami", "name = \"Moss Kami\"\nmana_cost = \"{5}{G}\"\ntype_line = \"Creature — Spirit\"\nrarity = \"common\"\nrules_text = \"Trample\""),
        ("kumo", "name = \"Venerable Kumo\"\nmana_cost = \"{4}{G}\"\ntype_line = \"Creature — Spirit\"\nrarity = \"common\"\nrules_text = \"Reach\\nSoulshift 4\""),
        ("knight_maker", "name = \"Banner Hall\"\nmana_cost = \"{2}{W}\"\ntype_line = \"Enchantment\"\nrarity = \"uncommon\"\nrules_text = \"When this enchantment enters, create a 2/2 white Knight creature token.\""),
        ("knight_token", "name = \"Knight\"\ntype_line = \"Token Creature — Knight\"\ncolor = \"white\"\npower = \"2\"\ntoughness = \"2\""),
        ("tale", "name = \"Tale of Banners\"\nmana_cost = \"{1}{W}\"\ntype_line = \"Enchantment — Saga\"\nrarity = \"rare\"\nrules_text = \"I — Draw a card.\""),
    ]
    .into_iter()
    .map(|(file, toml)| (PathBuf::from(format!("/set/card/{file}.toml")), card(toml)))
    .collect::<Vec<_>>();
    // Filler, so a word on a few cards is rare.
    for i in 0..20 {
        let toml = format!(
            "name = \"Filler {i}\"\nmana_cost = \"{{3}}\"\ntype_line = \"Artifact\"\nrarity = \"common\"\nrules_text = \"{{T}}: Add {{C}}.\""
        );
        out.push((PathBuf::from(format!("/set/card/filler_{i}.toml")), card(&toml)));
    }
    out
}

fn context() -> AgentContext {
    let keyword =
        card::keywords::Keyword { name: "Tidecall".into(), pattern: "Tidecall {N}".into(), ..Default::default() };
    let set = card::SetMeta { keywords: vec![keyword], ..Default::default() };
    AgentContext { root: PathBuf::from("/set"), set, cards: cards(), ..Default::default() }
}

fn files(ranked: &[Ranked]) -> Vec<String> {
    ranked.iter().map(|ranked| ranked.path.file_stem().unwrap().to_string_lossy().into_owned()).collect()
}

fn open(context: &mut AgentContext, file: &str) {
    let (path, card) = context.cards.iter().find(|(path, _)| path.ends_with(format!("{file}.toml"))).unwrap().clone();
    context.active = Some((path, card.to_toml()));
}

#[test]
fn a_card_named_in_the_message_comes_first() {
    let context = context();
    let top = top_cards(&context, "Make the activated ability of Deep Archivist cheaper");
    assert_eq!(files(&top)[0], "deep_archivist");
    assert_eq!(top[0].why[0], "named in the message");
    // By its file too; a one-word name only as written.
    let top = top_cards(&context, "look at tide_seer.toml");
    assert_eq!(files(&top)[0], "tide_seer");
    assert_eq!(files(&top_cards(&context, "Make Bolt cheaper"))[0], "bolt");
    assert!(!files(&top_cards(&context, "a bolt of lightning")).contains(&"bolt".to_string()));
}

#[test]
fn cards_open_in_tabs_are_the_ones_being_worked_on() {
    let mut context = context();
    open(&mut context, "bolt");
    context.open_tabs = vec![PathBuf::from("/set/card/moss_kami.toml"), PathBuf::from("/set/card/tale.toml")];
    let top = top_cards(&context, "Write flavor text for the cards I'm working on.");
    let top = files(&top);
    assert!(top.contains(&"moss_kami".to_string()) && top.contains(&"tale".to_string()), "{top:?}");
    assert!(!top.contains(&"bolt".to_string()), "the open card is whole already");
}

#[test]
fn the_open_cards_token_and_like_cards_come_with_it() {
    let mut context = context();
    open(&mut context, "knight_maker");
    let top = top_cards(&context, "make this better");
    assert_eq!(files(&top)[0], "knight_token");
    assert!(top[0].why.contains(&"a token of the open card's"));
    // Like the open card: blue common Tidecall Merfolk for a blue one.
    open(&mut context, "tide_seer");
    let top = files(&top_cards(&context, "Make two more commons that match the existing cards of this color."));
    assert_eq!(top[0], "reef_scout", "{top:?}");
    assert!(top.contains(&"deep_archivist".to_string()), "{top:?}");
    assert!(!top.iter().any(|file| file.starts_with("filler") || file == "bolt"), "{top:?}");
}

#[test]
fn colors_types_and_creature_types_the_message_names() {
    let context = context();
    let top =
        files(&top_cards(&context, "Rename the creature type Spirit to Wisp on every card, Spirits in rules text too"));
    assert_eq!(top[..2], ["kumo", "moss_kami"], "{top:?}");
    let top = files(&top_cards(&context, "Make a white rare Saga about the founding of an order"));
    assert_eq!(top[0], "tale", "{top:?}");
    let top = files(&top_cards(&context, "Design a blue common creature with Tidecall"));
    assert_eq!(top[..2], ["reef_scout", "tide_seer"], "{top:?}");
    // A request about nothing in particular picks nothing.
    assert!(top_cards(&context, "hello").is_empty());
}

#[test]
fn referenced_cards_are_whole_already_and_the_count_scales() {
    let mut context = context();
    context.references =
        vec![crate::agent::refs::Attachment { rel: "card/kumo.toml".into(), body: crate::agent::refs::Body::Missing }];
    let top = files(&top_cards(&context, "Spirits"));
    assert_eq!(top, ["moss_kami"]);
    assert_eq!(top_k(30), 6);
    assert_eq!(top_k(168), 14);
    assert_eq!(top_k(5000), 16);
    // Named cards go beyond k.
    let names: Vec<String> = (0..10).map(|i| format!("Filler {i}")).collect();
    let top = top_cards(&context, &format!("Fix {}", names.join(", ")));
    assert_eq!(top.len(), 10);
    assert!(top.len() > top_k(context.cards.len()));
}

#[test]
fn lore_pages_named_linked_or_of_a_type_in_play() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, text: &str| {
        let path = root.join("lore").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("characters/maren.md", "# Maren Vell\n\nAlso known as: the Lantern Warden\n\nA merfolk druid of the reef.\n");
    write("places/reef.md", "# The Glass Reef\n\nWhere the tide leaves glass.\n");
    write("creature types/spirit.md", "# Spirits\n\nCreature type: Spirit\n\nThey drift.\n");
    write("rules.md", "# Rules\n\nAgent: always\n\nWrite short.\n");
    let pages = card::lore::pages(root);
    let mut context = context();
    context.root = root.to_path_buf();
    let ids = |context: &AgentContext, message: &str| {
        let cards = top_cards(context, message);
        rank_lore(context, message, &cards, &pages)
    };
    assert_eq!(ids(&context, "Make a legendary card for the Lantern Warden"), ["characters/maren"]);
    assert_eq!(ids(&context, "Make a card for Maren Vell")[0], "characters/maren");
    assert_eq!(ids(&context, "More Spirits please"), ["creature types/spirit"]);
    // The open card's types and links.
    let kumo = context.cards.iter_mut().find(|(path, _)| path.ends_with("kumo.toml")).unwrap();
    kumo.1.lore = vec!["places/reef".into()];
    open(&mut context, "kumo");
    assert_eq!(ids(&context, "make this better"), ["places/reef", "creature types/spirit"]);
    // Pages marked always go anyway, not here.
    assert!(!ids(&context, "Rules").contains(&"rules".to_string()));
}
