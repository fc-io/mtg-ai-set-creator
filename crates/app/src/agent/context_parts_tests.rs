//! The request's parts added for a better context: the set map, what
//! you're working on, real cards as examples, the set's voice, the setup
//! per kind of request and a big job's round (`docs/agent.md`).

use std::path::PathBuf;

use card::Card;

use super::prompt::{Plan, plan, user_prompt};
use super::scryfall::RealCard;
use super::{AgentContext, Role};

/// The sample set as the evals load it, with `open` open.
fn sample(open: Option<&str>) -> AgentContext {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    crate::agent_eval::context(&root, open, &[]).unwrap()
}

fn section<'a>(plan: &'a Plan, key: &str) -> &'a super::prompt::Section {
    plan.sections.iter().find(|section| section.key == key).unwrap_or_else(|| panic!("no {key}"))
}

fn real(name: &str) -> RealCard {
    RealCard {
        name: name.into(),
        mana_cost: "{1}{R}".into(),
        type_line: "Creature — Goblin".into(),
        oracle_text: "Haste\nWhen this creature enters, it deals 1 damage to any target.".into(),
        power: Some("2".into()),
        toughness: Some("1".into()),
        rarity: "common".into(),
        ..Default::default()
    }
}

#[test]
fn the_set_map_goes_with_the_sets_parts_after_the_facts() {
    let context = sample(None);
    let prompt = user_prompt(&context, &[], "Design a red common 2-drop creature");
    let facts = prompt.find("# Set facts").unwrap();
    let map = prompt.find("# Set map (computed by the app").expect("the set map");
    let cards = prompt.find("# Cards (").unwrap();
    assert!(facts < map && map < cards, "facts, map, card list");
    assert!(prompt.contains("\n- Red "), "a line per color");
    assert!(
        prompt.contains("- Archetype cards (tagged)") || !context.cards.iter().any(|(_, c)| !c.archetype.is_empty())
    );
    // Within its budget; trimmed with the goals, before the card list's smaller forms run out.
    let plan = plan(&context, &[], "Design a red common 2-drop creature");
    let map = section(&plan, "set map");
    assert!(map.chars() <= card::set_map::MAP_CHARS + 120, "{}", map.chars());
    assert_eq!(map.priority, super::prompt::Priority::Goals);
}

#[test]
fn a_translation_leaves_out_what_it_doesnt_need_and_keeps_the_dictionary() {
    let mut context = sample(None);
    context.set.language = "sv".into();
    context.set.locale = card::lang::Locale::built_in("sv");
    let plan = plan(&context, &[], "Serra Angel, Shivan Dragon and Sol Ring: Swedish please.");
    assert_eq!(plan.kind, "translate");
    assert_eq!(plan.effort, Some("high"));
    for key in ["set map", "facts", "goals", "voice", "lore"] {
        assert_eq!(section(&plan, key).skipped, Some("translate"), "{key}");
        assert!(section(&plan, key).text.is_empty(), "{key}");
    }
    assert_eq!(section(&plan, "language").priority, super::prompt::Priority::Relevant, "never trimmed");
    let summary = plan.summary();
    assert!(summary.contains("kind: translate (effort high)"), "{summary}");
    assert!(summary.contains("set map [goals and gaps]: skipped (translate)"), "{summary}");
    let prompt = user_prompt(&context, &[], "Serra Angel, Shivan Dragon and Sol Ring: Swedish please.");
    assert!(!prompt.contains("# Set map") && !prompt.contains("# Set facts") && prompt.contains("# Language: Swedish"));
    // A design request gets every part.
    let design = super::prompt::plan(&sample(None), &[], "Design a red common 2-drop creature");
    assert_eq!(design.kind, "design");
    assert!(design.sections.iter().all(|section| section.skipped.is_none()), "{}", design.summary());
}

#[test]
fn the_sets_voice_has_the_flavor_of_the_cards_the_request_is_about() {
    let context = sample(Some("card/serra_angel.toml"));
    let plan = plan(&context, &[], "Make a new red dragon like Shivan Dragon, with flavor text");
    let voice = &section(&plan, "voice").text;
    assert!(voice.starts_with("\n# The set's voice"), "{voice}");
    let first = voice.lines().nth(2).unwrap_or("");
    assert!(first.starts_with("- Shivan Dragon ("), "the named card's first: {voice}");
    assert!(voice.contains("The undisputed master of the mountains of Shiv."));
    // Not the open card's, which is whole already.
    assert!(!voice.contains("- Serra Angel ("), "{voice}");
    assert!(voice.lines().filter(|line| line.starts_with("- ")).count() <= super::voice::FLAVOR_TEXTS);
    assert!(voice.contains("\nNames: "));
    assert!(voice.chars().count() <= super::voice::VOICE_CHARS + 200);
    // The same choice every time.
    assert_eq!(
        super::voice::section(&context, "Make a new red dragon"),
        super::voice::section(&context, "Make a new red dragon")
    );
    // After the set's parts, before the cards chosen in full.
    let prompt = user_prompt(&context, &[], "Make a new red dragon like Shivan Dragon, with flavor text");
    let at = |needle: &str| prompt.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    assert!(at("# Lore pages (lore/<id>.md") < at("# The set's voice"));
    assert!(at("# The set's voice") < at("# The cards this request is most about"));
    // Fixing lints doesn't need it.
    let lints = super::prompt::plan(&context, &[], "Fix the lints on this card.");
    assert_eq!(section(&lints, "voice").skipped, Some("fix lints"));
}

#[test]
fn real_cards_are_looked_for_by_the_requests_colors_type_rarity_and_cost() {
    use super::examples::{Wanted, query, wanted};
    let context = sample(None);
    let found = wanted(&context, "Design a red common 2-drop creature").unwrap();
    assert_eq!(
        found,
        Wanted {
            colors: "r".into(),
            main_type: "creature",
            rarity: Some("common".into()),
            mana_value: Some(2),
            not_named: None
        }
    );
    assert_eq!(query(&found), "c=r t:creature r:common mv=2 game:paper -is:funny -t:token");
    let found = wanted(&context, "two black uncommon instants costing three mana").unwrap();
    assert_eq!((found.colors.as_str(), found.main_type, found.mana_value), ("b", "instant", Some(3)));
    assert_eq!(wanted(&context, "a sorcery for {2}{U}").map(|w| w.mana_value), None, "no color word: no lookup");
    let found = wanted(&context, "Give me a blue sorcery for {2}{U}").unwrap();
    assert_eq!((found.main_type, found.mana_value), ("sorcery", Some(3)));
    // A rework: the card it is about, without itself.
    let open = sample(Some("card/shivan_dragon.toml"));
    let found = wanted(&open, "Rework this card so it's playable at common").unwrap();
    assert_eq!(
        (found.colors.as_str(), found.mana_value, found.not_named.as_deref()),
        ("r", Some(6), Some("Shivan Dragon"))
    );
    // Nothing to go by.
    assert_eq!(wanted(&context, "Design a card"), None);
}

#[test]
fn real_cards_go_in_compactly_for_design_requests_only() {
    use super::examples::{Wanted, pick};
    let wanted = Wanted {
        colors: "r".into(),
        main_type: "creature",
        rarity: None,
        mana_value: None,
        not_named: Some("Bolt".into()),
    };
    let cards: Vec<RealCard> =
        ["Bolt", "Goblin A", "Goblin B", "Goblin C", "Goblin D", "Goblin E", "Goblin F"].map(real).into();
    let picked = pick(&wanted, cards);
    assert_eq!(
        picked.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Goblin A", "Goblin B", "Goblin C", "Goblin D", "Goblin E"]
    );
    assert!(pick(&wanted, ["Goblin A", "Goblin B"].map(real).into()).is_empty(), "too few: none");
    let mut context = sample(None);
    context.examples = picked;
    let prompt = user_prompt(&context, &[], "Design a red common 2-drop creature");
    let line = "- Goblin A {1}{R} — Creature — Goblin — 2/1 — common — Haste / When this creature enters, it deals 1 damage to any target.";
    assert!(prompt.contains(line), "{prompt}");
    assert!(prompt.contains("design an original card, don't copy them"));
    // Before the cards chosen in full, after the set's parts.
    assert!(
        prompt.find("# Real Magic cards").unwrap() < prompt.find("# The cards this request is most about").unwrap()
    );
    // Not for a translation, even when the context has them.
    let plan = plan(&context, &[], "Translate Serra Angel to Swedish");
    assert_eq!(section(&plan, "examples").skipped, Some("translate"));
    // Offline, or nothing found: no part at all.
    assert_eq!(super::examples::section(&[]), "");
}

#[test]
fn what_you_are_working_on_has_the_selection_and_recent_cards() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let mut context = sample(Some("card/shivan_dragon.toml"));
    context.selection = Some("{R}: Shivan Dragon gets +1/+0 until end of turn.".into());
    context.recent = vec![root.join("card/sol_ring.toml"), root.join("card/shivan_dragon.toml")];
    context.edited = vec![root.join("card/counterspell.toml")];
    let plan = plan(&context, &[], "Make this cheaper");
    let working = &section(&plan, "working on").text;
    assert!(working.contains("Selected in the open card (shivan_dragon.toml)"), "{working}");
    assert!(working.contains("{R}: Shivan Dragon gets +1/+0"), "{working}");
    assert!(working.contains("Opened lately (newest first):\n- sol_ring.toml | Sol Ring |"), "{working}");
    assert!(working.contains("Edited lately (newest first):\n- counterspell.toml | Counterspell |"), "{working}");
    // The open card isn't repeated.
    assert!(!working.contains("- shivan_dragon.toml"), "{working}");
    // Pointed at, the recent cards go whole.
    let plan = super::prompt::plan(&context, &[], "Write flavor text for the cards I just edited");
    let working = &section(&plan, "working on").text;
    assert!(working.contains("- counterspell.toml:\n```toml\nname = \"Counterspell\""), "{working}");
    assert_eq!(section(&plan, "working on").priority, super::prompt::Priority::Relevant, "never trimmed");
    // Just before the cards chosen in full.
    let prompt = user_prompt(&context, &[], "Make this cheaper");
    let working = prompt.find("# What you're working on").unwrap();
    assert!(working < prompt.find("# The open card").unwrap());
    // Nothing recent and nothing selected: no part.
    assert_eq!(super::working_on::section(&sample(None), "hi", &[]), "");
}

#[test]
fn a_round_of_a_big_job_gets_only_its_own_items() {
    let mut context = sample(None);
    context.round = Some(super::round_scope::Round {
        done: vec!["card/lightning_bolt.toml".into(), "card/counterspell.toml".into()],
    });
    let follow = super::prompt::FollowUp { remaining: Some(20), ..Default::default() };
    let message = super::prompt::follow_up_request("Write flavor text for every card.", &follow);
    let plan = plan(&context, &[], &message);
    for key in ["facts", "set map", "goals", "lore", "voice", "examples"] {
        assert!(section(&plan, key).skipped.is_some(), "{key}: {}", plan.summary());
    }
    let cards = &section(&plan, "cards").text;
    assert!(cards.contains("the 2 cards it did already are left out"), "{cards}");
    assert!(!cards.contains("lightning_bolt.toml |") && !cards.contains("counterspell.toml |"), "{cards}");
    assert!(cards.contains("serra_angel.toml |"));
    // The chosen cards are among those left.
    let chosen = super::relevance::top_cards(&context, &message);
    assert!(chosen.iter().all(|ranked| !ranked.path.ends_with("lightning_bolt.toml")));
    // The rules and the dictionary stay.
    assert!(section(&plan, "set").skipped.is_none() && section(&plan, "dictionary").skipped.is_none());
    // Outside a round, the whole set.
    context.round = None;
    let whole = super::prompt::plan(&context, &[], &message);
    assert!(section(&whole, "cards").text.contains("lightning_bolt.toml |"));
    assert!(plan.used() < whole.used(), "{} < {}", plan.used(), whole.used());
}

#[test]
fn a_resumed_session_keeps_the_parts_a_round_leaves_out() {
    use crate::agent::session::{ChatSession, diff};
    let mut context = sample(None);
    let (sections, notes) = diff::record(&context, &[], "Make 30 new commons for the set.");
    assert!(sections.contains_key("facts"));
    let session = ChatSession { id: "s".into(), sections: sections.clone(), notes, seen: 1, ..Default::default() };
    context.round = Some(super::round_scope::Round { done: vec!["card/lightning_bolt.toml".into()] });
    let follow = super::prompt::FollowUp { remaining: Some(20), ..Default::default() };
    let message = super::prompt::follow_up_request("Make 30 new commons for the set.", &follow);
    let history = [(Role::User, "Make 30 new commons for the set.".to_string())];
    let resumed = diff::resumed(&context, &history, &message, &session);
    // Left out without a word, and its copy kept for later.
    assert!(!resumed.input.contains("The set's facts: none now"), "{}", resumed.input);
    assert!(!resumed.input.contains("# Set facts"));
    assert_eq!(resumed.sections.get("facts"), sections.get("facts"));
    assert!(!resumed.unchanged.contains(&"facts"));
}

#[test]
fn the_system_prompt_asks_for_the_reminder_text_the_app_doesnt_draw() {
    let prompt = super::prompt::SYSTEM_PROMPT;
    assert!(prompt.contains("Reminder text the app doesn't draw goes in rules_text"));
    assert!(prompt.contains("a Saga's \"(As this Saga enters"));
    assert!(prompt.contains("a Class's \"(Gain the next level"));
    assert!(prompt.contains("such as a Rune's"));
}

#[test]
fn a_reply_says_what_its_request_carried() {
    let context = sample(None);
    let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
    let plan = super::session::plan_of(&context, &history, "Design a red common", None).unwrap();
    assert_eq!(plan.kind, "design");
    assert!(!plan.resumed && plan.request_chars > 0);
    let resumed = super::session::plan_of(&context, &history, "Design a red common", Some(&["facts"])).unwrap();
    assert!(resumed.resumed && section(&resumed, "facts").unchanged && !section(&resumed, "cards").unchanged);
    // A fresh value has a prompt of its own.
    let fresh =
        AgentContext { fresh: Some(card::fresh::FreshRequest::new(card::fresh::FreshField::Name, 0)), ..context };
    assert!(super::session::plan_of(&fresh, &[], "name", None).is_none());
    let _ = Card::named("unused");
}
