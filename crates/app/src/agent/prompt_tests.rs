use super::*;
use card::Card;
use std::path::PathBuf;

#[test]
fn prompt_lists_cards_and_the_open_card() {
    let mut card = Card::named("Ember Hound");
    card.mana_cost = Some("{1}{R}".into());
    card.power = Some("2".into());
    card.toughness = Some("1".into());
    let context = AgentContext {
        root: PathBuf::from("/set"),
        cards: vec![(PathBuf::from("/set/card/ember_hound.toml"), card.clone())],
        active: Some((PathBuf::from("/set/card/ember_hound.toml"), card.to_toml())),
        ..Default::default()
    };
    let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
    let prompt = user_prompt(&context, &history, "make it better");
    assert!(prompt.contains("ember_hound.toml | Ember Hound | {1}{R}"));
    assert!(prompt.contains("2/1"));
    assert!(prompt.contains("NO art_prompt"));
    assert!(prompt.contains("# The open card: ember_hound.toml"));
    assert!(prompt.contains("User: hi\nYou: hello"));
    assert!(prompt.ends_with("make it better\n"));
    assert!(prompt.contains("# Lints for the open card\nwarn missing-art-prompt"));
    assert!(!prompt.contains("# Biggest gaps"));
    assert!(!prompt.contains("[cut:"), "nothing cut");
}

#[test]
fn the_thread_goes_whole_within_its_budget() {
    use crate::agent::threads::HISTORY_CHARS;
    // A pasted lore text of ~4,000 characters and a long answer.
    let paste = format!("# Folk\n{}### Klädsel\n\nEn lång, mörk mantel.\n", "Lore that goes on and on. ".repeat(150));
    let answer = format!("Here it is.\n{}", "Ångest. ".repeat(500));
    assert!(paste.chars().count() > 3900 && answer.chars().count() > 3900);
    let history = vec![(Role::User, paste.clone()), (Role::Agent, answer.clone())];
    let prompt = user_prompt(&AgentContext::default(), &history, "copy the clothing from above");
    assert!(prompt.contains(&format!("User: {paste}\nYou: {answer}\n")), "both whole");
    assert!(!prompt.contains("[cut:") && !prompt.contains("(Summary of"));
    // No count cap: 30 short messages all go.
    let history: Vec<_> = (0..30)
        .map(|i| if i % 2 == 0 { (Role::User, format!("ask {i}")) } else { (Role::Agent, format!("answer {i}")) })
        .collect();
    let prompt = user_prompt(&AgentContext::default(), &history, "hi");
    let all: String =
        history.iter().map(|(role, text)| format!("{}: {text}\n", crate::agent::threads::speaker(*role))).collect();
    assert!(prompt.contains(&format!("# The conversation so far\n{all}\n# The user's message")), "{prompt}");
    // Over the budget: the oldest summarized, the newest whole.
    let big = |i: usize| format!("{i:02} {}", "x".repeat(HISTORY_CHARS / 4 - 3));
    let history: Vec<_> = (0..6).map(|i| (Role::User, big(i))).collect();
    let prompt = user_prompt(&AgentContext::default(), &history, "hi");
    assert!(prompt.contains("# The conversation so far\nYou: (Summary of the 2 earlier messages"), "oldest summarized");
    let newest: String = (2..6).map(|i| format!("User: {}\n", big(i))).collect();
    assert!(prompt.contains(&format!("\n{newest}\n# The user's message")), "newest whole");
    assert!(!prompt.contains(&format!("User: {}", big(1))));
}

#[test]
fn the_apps_errors_go_in_the_thread_so_the_agent_can_put_them_right() {
    let missing = "There is no card file the_leaning_tower_of_norrbake.toml. \
                   Did you mean the_leaning_tower_of_norrbarke.toml?";
    let history = vec![
        (Role::User, "Give the tower Bolt's art".to_string()),
        (Role::Agent, "Done.".to_string()),
        (Role::Error, missing.to_string()),
    ];
    let prompt = user_prompt(&AgentContext::default(), &history, "try again");
    let thread = format!(
        "# The conversation so far\nUser: Give the tower Bolt's art\nYou: Done.\nApp (error): {missing}\n\n\
         # The user's message\ntry again\n"
    );
    assert!(prompt.ends_with(&thread), "{prompt}");
}

#[test]
fn a_set_in_swedish_shows_translated_names_and_the_glossary() {
    let mut fire = Card::from_toml(
        "name = \"Fire\"\nlayout = \"split\"\ntype_line = \"Creature — Human Devotee\"\n\n[lang.sv]\nname = \"Eld\"\n\n\
         [[faces]]\nname = \"Ice\"\n\n[faces.lang.sv]\nname = \"Is\"\n",
    )
    .unwrap();
    let bolt = Card::named("Bolt");
    let set = card::SetMeta { language: "sv".into(), locale: card::lang::Locale::built_in("sv"), ..Default::default() };
    let cards =
        vec![(PathBuf::from("/set/card/fire.toml"), fire.clone()), (PathBuf::from("/set/card/bolt.toml"), bolt)];
    let context = AgentContext { cards: cards.clone(), set, ..Default::default() };
    let prompt = user_prompt(&context, &[], "translate the set");
    assert!(prompt.contains("fire.toml | Fire // Ice (sv: Eld // Is) |"), "{prompt}");
    assert!(prompt.contains("bolt.toml | Bolt |"));
    assert!(prompt.contains("# Language: Swedish (sv; 1 of 2 cards have [lang.sv])"));
    assert!(prompt.contains("Flying = Flygande"));
    assert!(prompt.contains("The set's subtypes: Devotee = Anhängare; Human = Människa"), "{prompt}");
    assert!(SYSTEM_PROMPT.contains("\"lang.sv.name\""));
    assert!(SYSTEM_PROMPT.contains("never write lang.*.art_prompt"));
    assert!(
        SYSTEM_PROMPT.contains(
            "art_prompt is for the image model: always write it in English, even in a set in another language"
        )
    );
    assert!(SYSTEM_PROMPT.contains("translating the set leaves art_prompt as it is"));
    // Art prompts and styles add no cast of their own.
    assert!(SYSTEM_PROMPT.contains("Name only the characters and creatures the card is about"));
    assert!(SYSTEM_PROMPT.contains("give no example people, creatures, animals or scenes"));
    assert!(SYSTEM_PROMPT.contains("A style describes the look only"));
    assert!(SYSTEM_PROMPT.contains("belongs in that card's own art_prompt, extra characters included"));
    assert!(super::super::art_style::FROM_LORE_PROMPT.contains("no example people,"));
    assert!(super::super::art_style::FROM_LORE_PROMPT.contains("belongs in each card's own art prompt"));
    // English: neither.
    fire.lang.clear();
    let context = AgentContext { cards, ..Default::default() };
    let prompt = user_prompt(&context, &[], "hi");
    assert!(prompt.contains("fire.toml | Fire // Ice |") && !prompt.contains("# Language"));
}

#[test]
fn art_prompts_describe_the_content_and_see_the_cards_style_as_context() {
    assert!(SYSTEM_PROMPT.contains(ART_PROMPT_CONTENT));
    assert!(ART_PROMPT_CONTENT.contains("describes only the content"));
    assert!(ART_PROMPT_CONTENT.contains("no medium, technique, palette"));
    assert!(!SYSTEM_PROMPT.contains("mood, style, and how it's framed"));
    assert!(!SYSTEM_PROMPT.contains("oil painting"));
    assert!(SYSTEM_PROMPT.contains("as context only: don't repeat or contradict it"));
    let text = "name = \"Hook\"\nart_style = \"ukiyo-e\"\nart_prompt = \"A giant hurls a boulder\"\n";
    let context =
        AgentContext { active: Some((PathBuf::from("/set/card/hook.toml"), text.into())), ..Default::default() };
    let prompt = user_prompt(&context, &[], "suggest an art prompt");
    let style = format!("Art style ({}): ", crate::art::prompt::STYLE_CONTEXT);
    let line = prompt.lines().find(|line| line.starts_with(&style)).unwrap_or_else(|| panic!("{prompt}"));
    assert!(line.contains("(ukiyo-e) — "), "{line}");
    assert!(prompt.find("# The open card").unwrap() < prompt.find(&style).unwrap());
}

#[test]
fn an_art_prompt_may_be_a_list_whose_first_is_the_default() {
    assert!(
        SYSTEM_PROMPT
            .contains("An art_prompt can also be a list, art_prompt = [\"…\", \"…\"], whose first is the default")
    );
    assert!(SYSTEM_PROMPT.contains("It replaces the entire previous value, even a list"));
    assert!(SYSTEM_PROMPT.contains("Only create or add alternatives when the user explicitly asks"));
    assert!(SYSTEM_PROMPT.contains("History keeps them"));
    for (_, request) in &crate::card_tab::sidebar::AGENT_PROMPTS[2..=3] {
        assert!(request.contains("Replace the entire art_prompt with one string"), "{request}");
    }
    let card = Card::from_toml("name = \"Hook\"\nart_prompt = [\"A giant\", \"A boulder\"]\n").unwrap();
    let context = AgentContext { cards: vec![(PathBuf::from("/set/card/hook.toml"), card)], ..Default::default() };
    assert!(user_prompt(&context, &[], "hi").contains("| no flavor | 2 art_prompts"));
}

#[test]
fn missing_fields_request_names_exactly_the_missing_fields() {
    let delver = Card::from_toml(
        "name = \"Delver of Secrets\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\nrarity = \"uncommon\"\n\
         type_line = \"Creature\"\nrules_text = \"r\"\npower = 1\ntoughness = 1\nart_prompt = \"a\"\n\n\
         [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature — Human Insect\"\n\
         rules_text = \"Flying\"\npower = 3\ntoughness = 2\nflavor_text = \"f\"\n",
    )
    .unwrap();
    let missing = card::missing::missing_fields(&delver);
    let request = missing_fields_request("delver_of_secrets.toml", &delver, &missing);
    let lines: Vec<&str> = request.lines().filter(|line| line.starts_with("- face")).collect();
    assert_eq!(
        lines,
        [
            "- face 1 (Delver of Secrets): type_line (keep “Creature” and add its subtypes after an em dash), \
             flavor_text",
            "- face 2 (Insectile Aberration): art_prompt",
        ]
    );
    assert!(request.starts_with("Suggest text for the missing fields of delver_of_secrets.toml"));
    assert!(request.contains("(blue)") && request.contains("(uncommon)"));
    assert!(request.contains("set_fields"));
    // No other field is named.
    for field in ["mana_cost", "rules_text", "power", "toughness", "loyalty", "defense", "name:"] {
        assert!(!lines.iter().any(|line| line.contains(field)), "{field} in {lines:?}");
    }
}

#[test]
fn follow_up_request_has_the_whole_request_what_is_left_and_what_was_done() {
    let notes: String =
        (1..=21).map(|i| format!("{i}. Card {i}: {}\n", "a long design note that goes on. ".repeat(3))).collect();
    let request = format!("Add all these cards:\n{notes}");
    let done = "Done for it so far (2: 2 new cards):\n- Ember Hound (card/ember_hound.toml): new card, applied\n\
                - Wick Moth (card/wick_moth.toml): new card, undone by the user";
    let follow = FollowUp {
        remaining: Some(9),
        more: "9 more cards from the notes: A Sip of Lampblack, …",
        done,
        ..Default::default()
    };
    let message = follow_up_request(&request, &follow);
    assert!(message.starts_with(FOLLOW_UP_REQUEST), "{message}");
    assert!(
        message
            .contains("What is left, as your last answer said: 9 more cards from the notes: A Sip of Lampblack, …\n")
    );
    assert!(message.contains(&format!("\n\n{done}\n")), "{message}");
    assert!(!message.contains(FOLLOW_UP_AT_MOST), "no batch asked for");
    assert!(message.ends_with(&format!("The user's request, in full:\n{}\n", request.trim())), "{message}");
    assert!(message.contains("21. Card 21: a long design note"), "nothing cut");
    let left = |remaining, more| follow_up_request("x", &FollowUp { remaining, more, ..Default::default() });
    assert!(left(Some(4), "").contains("your last answer said: 4 more\n"));
    assert!(left(Some(4), "the blue ones").contains("your last answer said: the blue ones (4 left)\n"));
    // After a cut-off answer: a smaller batch, and why.
    let cut = FollowUp { remaining: Some(30), batch: Some(6), cut_off: true, ..Default::default() };
    let message = follow_up_request("x", &cut);
    assert!(message.contains("Your last answer was cut off"), "{message}");
    assert!(message.contains("Do at most 6 items this round."), "{message}");
    let later = follow_up_request("x", &FollowUp { batch: Some(6), ..Default::default() });
    assert!(later.contains("Do at most 6 items a round (bigger answers were cut off)."), "{later}");
    assert!(!later.contains(FOLLOW_UP_BAD_JSON));
    // After invalid JSON: where it broke, what of it was made, and to escape.
    let bad = super::super::answer_json::BadJson {
        error: "expected `,` or `}` at line 17 column 67".into(),
        near: "name = \"<<HERE>>Ash Hound".into(),
        kept: 41,
    };
    let message = follow_up_request("x", &FollowUp { bad_json: Some(&bad), ..Default::default() });
    assert!(
        message.contains(
            "Your last answer's actions block wasn't valid JSON (expected `,` or `}` at line 17 column 67), here \
             (marked <<HERE>>): name = \"<<HERE>>Ash Hound\nOnly its first 41 actions, before the break, were read"
        ),
        "{message}"
    );
    assert!(message.contains("escape every \" as \\\" and every \\ as \\\\, in the toml of create_card"), "{message}");
    assert!(message.contains(&format!("\n{FOLLOW_UP_LEFT_BEFORE}(not said yet)\n")), "{message}");
    assert!(!message.contains(FOLLOW_UP_LEFT), "its count isn't its own: {message}");
    let none = super::super::answer_json::BadJson { kept: 0, near: String::new(), ..bad };
    let message = follow_up_request("x", &FollowUp { bad_json: Some(&none), ..Default::default() });
    assert!(message.contains("column 67)\nNone of its actions were made: do them again."), "{message}");
    // The whole message goes to the model, however long, after the thread.
    let message = follow_up_request(&request, &follow);
    let prompt = user_prompt(&AgentContext::default(), &[(Role::User, request.clone())], &message);
    assert!(prompt.contains(&format!("User: {request}\n")), "whole in the thread too");
    assert!(prompt.ends_with(&format!("# The user's message\n{message}\n")));
}

#[test]
fn the_system_prompt_asks_for_strict_json() {
    let line = SYSTEM_PROMPT.lines().find(|line| line.starts_with("The block must be strict JSON")).unwrap();
    assert!(line.contains(r#"escape each " as \" and each \ as \\"#), "{line}");
}

#[test]
fn the_system_prompt_asks_for_the_whole_request_and_a_remaining_count() {
    assert!(SYSTEM_PROMPT.contains("Finish the whole request in this answer"));
    assert!(SYSTEM_PROMPT.contains("\"remaining\""));
    assert!(!SYSTEM_PROMPT.contains("Continue"));
    assert!(!SYSTEM_PROMPT.contains("At most 12"));
    // Big jobs: in batches, a count with every one, never done early.
    let big = SYSTEM_PROMPT.lines().find(|line| line.starts_with("Big jobs")).expect("its own paragraph");
    assert!(big.contains("batches") && big.contains("\"remaining_count\""), "{big}");
    assert!(big.contains("Never say the job is done"), "{big}");
}

#[test]
fn referenced_files_come_ahead_of_the_open_card() {
    use crate::agent::refs::{Attachment, Body};
    let card = Card::named("Ember Hound");
    let context = AgentContext {
        active: Some((PathBuf::from("/set/card/ember_hound.toml"), card.to_toml())),
        references: vec![Attachment {
            rel: "card/serra_angel.toml".into(),
            body: Body::Text { text: "name = \"Serra Angel\"\n".into(), cut_from: None },
        }],
        ..Default::default()
    };
    let prompt = user_prompt(&context, &[], "@card/serra_angel.toml make a variant");
    let refs = prompt.find("# Files the user referenced with @").expect("the section");
    let open = prompt.find("# The open card").unwrap();
    assert!(refs < open, "{prompt}");
    assert!(prompt.contains("## card/serra_angel.toml\n```toml\nname = \"Serra Angel\"\n```"), "{prompt}");
    assert!(!user_prompt(&AgentContext::default(), &[], "hi").contains("# Files the user referenced"));
}

#[test]
fn prompt_lists_target_gaps() {
    let set = card::SetMeta {
        targets: Some(card::targets::Targets { size: Some(20), ..Default::default() }),
        ..Default::default()
    };
    let context = AgentContext { set, ..Default::default() };
    let prompt = user_prompt(&context, &[], "fill gaps");
    assert!(prompt.contains("# The set's goals\n- 20 cards (goals based on Default), basic lands apart"));
    assert!(prompt.contains("# Biggest gaps against the set's goals"));
    assert!(prompt.contains("common: 0 of"));
}

#[test]
fn prompt_has_the_set_facts_the_app_computed() {
    let mut hound = Card::named("Ember Hound");
    hound.mana_cost = Some("{1}{R}".into());
    hound.type_line = Some("Creature — Elemental Dog".into());
    hound.rarity = Some("common".into());
    hound.power = Some("2".into());
    hound.toughness = Some("1".into());
    hound.rules_text = Some("Haste".into());
    let context = AgentContext {
        root: PathBuf::from("/set"),
        cards: vec![(PathBuf::from("/set/card/ember_hound.toml"), hound)],
        ..Default::default()
    };
    let prompt = user_prompt(&context, &[], "what next?");
    assert!(prompt.contains("ember_hound.toml | Ember Hound | {1}{R} (2) | Creature"), "{prompt}");
    let facts = "\n# Set facts (computed by the app; don't recount)\n\
                 - 1 card: 1 common, 0 uncommon, 0 rare, 0 mythic\n\
                 - Color (common/uncommon/rare/mythic): Red 1 (1/0/0/0)\n";
    assert!(prompt.contains(facts), "{prompt}");
    assert!(prompt.contains("- Creatures by mana value (count, average P/T): 2: 1 (2.0/1.0)"));
    assert!(prompt.contains("- Keywords: Haste 1 (R1)"));
    // An empty set has no facts to give.
    let empty = user_prompt(&AgentContext::default(), &[], "hi");
    assert!(!empty.contains("# Set facts"));
    assert!(SYSTEM_PROMPT.contains("don't count, average or number cards yourself"));
    assert!(SYSTEM_PROMPT.contains("Leave collector_number out"));
}

/// A part for the budget tests.
fn part(key: &'static str, priority: Priority, chars: usize) -> Section {
    Section::new(key, key, "x".repeat(chars)).priority(priority)
}

#[test]
fn the_budget_trims_from_the_lowest_priority_up() {
    use super::super::prompt_parts::fit;
    let parts = || {
        vec![
            part("set", Priority::SetFacts, 1_000),
            part("rules", Priority::LoreAlways, 1_000),
            part("goals", Priority::Goals, 1_000),
            part("cards", Priority::SetMap, 5_000).smaller(vec!["g".repeat(2_000), "n".repeat(500)]),
            part("lore", Priority::LoreDigest, 1_000),
            part("art styles", Priority::Rest, 3_000),
            part("wording", Priority::Rest, 1_000),
            part("relevant", Priority::Relevant, 4_000),
            part("open card", Priority::Relevant, 1_000),
        ]
    };
    let size = |plan: &Plan, key: &str| plan.sections.iter().find(|s| s.key == key).unwrap().chars();
    let trimmed =
        |plan: &Plan| -> Vec<&str> { plan.sections.iter().filter(|s| s.trimmed.is_some()).map(|s| s.key).collect() };
    // Within the budget: nothing changes.
    let plan = fit(&parts(), 500, 20_000);
    assert!(trimmed(&plan).is_empty() && plan.used() == 18_500);
    // A little over: the last of the rest goes first, with a note.
    let plan = fit(&parts(), 500, 18_000);
    assert_eq!(trimmed(&plan), ["wording"]);
    assert!(plan.sections.iter().find(|s| s.key == "wording").unwrap().text.contains("left out to fit"));
    // More: all the rest, then the lore digest, then the card list's
    // grouped form, which fits.
    let plan = fit(&parts(), 500, 12_000);
    assert_eq!(trimmed(&plan), ["cards", "lore", "art styles", "wording"]);
    assert_eq!(size(&plan, "cards"), 2_000);
    // More still: the card list's names only.
    let plan = fit(&parts(), 500, 9_500);
    assert_eq!(size(&plan, "cards"), 500, "{}", plan.summary());
    assert!(!trimmed(&plan).contains(&"goals"));
    // Much more: the card list, the goals and the rules go too; never the
    // request's own cards.
    let plan = fit(&parts(), 500, 7_000);
    assert_eq!(size(&plan, "relevant"), 4_000);
    assert_eq!(size(&plan, "open card"), 1_000);
    assert!(trimmed(&plan).contains(&"rules") && trimmed(&plan).contains(&"goals"), "{}", plan.summary());
    assert!(plan.summary().contains("cards [card list]"), "{}", plan.summary());
}

/// The sample set as the evals load it, with `open` open.
fn sample(open: Option<&str>) -> AgentContext {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    crate::agent_eval::context(&root, open, &[]).unwrap()
}

#[test]
fn stable_parts_come_first_and_the_request_and_its_cards_last() {
    let context = sample(Some("card/shivan_dragon.toml"));
    let prompt = user_prompt(&context, &[], "Make Lightning Bolt cost {1}{R}");
    let at = |needle: &str| prompt.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    let order = [
        "# set.toml",
        "# Card type definitions",
        "# Set facts",
        "# Cards (",
        "# Lore pages (lore/<id>.md",
        "# The cards this request is most about, in full",
        "## lightning_bolt.toml (named in the message",
        "# The open card: shivan_dragon.toml",
        "# The user's message",
    ];
    for pair in order.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} before {}", pair[0], pair[1]);
    }
    // The same prefix for two messages of a kind, up to the parts about
    // the message (another kind leaves out parts of its own).
    let other = user_prompt(&context, &[], "Make a blue flier like Serra Angel");
    let stable = at("# Lore pages (lore/<id>.md");
    let end = stable + prompt[stable..].find("\n# ").unwrap_or(0);
    assert_eq!(prompt[..end], other[..end]);
}

#[test]
fn a_small_set_still_gets_everything() {
    let context = sample(None);
    let plan = plan(&context, &[], "Design a red common 2-drop creature");
    assert!(plan.used() < plan.budget / 2, "{}", plan.summary());
    assert!(plan.sections.iter().all(|s| s.trimmed.is_none()), "{}", plan.summary());
    let prompt = user_prompt(&context, &[], "Design a red common 2-drop creature");
    for (path, card) in &context.cards {
        assert!(prompt.contains(&format!("{} | {}", file_name(path), card.full_name())), "{}", card.name);
    }
    assert!(!prompt.contains("left out to fit"));
}

#[test]
fn a_huge_set_gets_its_card_list_grouped() {
    let colors = ["W", "U", "B", "R", "G"];
    let cards: Vec<(PathBuf, Card)> = (0..3_000)
        .map(|i| {
            let mut card = Card::named(format!("Generated Card Number {i}"));
            card.mana_cost = Some(format!("{{2}}{{{}}}", colors[i % 5]));
            card.type_line = Some("Creature — Elemental Warrior".into());
            card.rarity = Some(["common", "uncommon", "rare"][i % 3].into());
            card.rules_text = Some("When this creature enters, look at the top three cards of your library.".into());
            card.power = Some("2".into());
            card.toughness = Some("2".into());
            (PathBuf::from(format!("/set/card/generated_card_number_{i}.toml")), card)
        })
        .collect();
    let context = AgentContext { root: PathBuf::from("/set"), cards, ..Default::default() };
    let plan = plan(&context, &[], "Make a red rare dragon");
    let cards = plan.sections.iter().find(|s| s.key == "cards").unwrap();
    assert!(cards.trimmed.is_some_and(|t| !t.left_out), "{}", plan.summary());
    assert!(cards.text.contains("grouped by color and rarity"), "{}", &cards.text[..200]);
    assert!(cards.text.contains("Red rare (200): "), "{}", &cards.text[..300]);
    assert!(plan.used() <= plan.budget, "{}", plan.summary());
    let prompt = user_prompt(&context, &[], "Make a red rare dragon");
    assert!(prompt.contains("generated_card_number_2999.toml Generated Card Number 2999 {2}{G}"));
}

/// Every request that names a card or writes its art prompt says to go by
/// what the card does, and asks for nothing it isn't about.
#[test]
fn names_and_art_from_the_lore_start_from_what_the_card_does() {
    use super::super::{fresh, guide};
    use card::fresh::{FreshField, FreshRequest};
    const EFFECT_FIRST: &str = "first read what the card does";
    const NAMING: &str = "A card you name is named after that moment";
    const PICTURE: &str = "An art_prompt shows that one moment";
    const SAYS: &str = "Say in one line which moment you chose and why";

    // With the lookup tools and without.
    for instructions in [SYSTEM_PROMPT.to_string(), guide::whole(), guide::shortened()] {
        assert!(instructions.contains(LORE_RULE));
    }
    for part in [EFFECT_FIRST, NAMING, PICTURE, SAYS, "in the set's language too"] {
        assert!(LORE_RULE.contains(part), "{part}");
    }

    let sidebar = |label: &str| {
        let prompts = crate::card_tab::sidebar::AGENT_PROMPTS;
        prompts.iter().find(|(name, _)| *name == label).unwrap().1.to_string()
    };
    let bare = Card::from_toml("name = \"Gift\"\ntype_line = \"Instant\"\n").unwrap();
    let no_art = [card::missing::MissingField { face: 0, field: "art_prompt".into(), hint: None }];
    for request in [
        sidebar("Suggest art prompt"),
        sidebar("Art prompt + art"),
        crate::art::batch::prompts_request(&["card/gift.toml (Gift)".into()], &[]),
        missing_fields_request("gift.toml", &bare, &no_art),
    ] {
        assert!(request.contains(LORE_ART), "{request}");
        assert!([EFFECT_FIRST, PICTURE, SAYS].iter().all(|part| request.contains(part)), "{request}");
        // The card has its name already.
        assert!(!request.contains(NAMING), "{request}");
    }

    let no_name = [card::missing::MissingField { face: 0, field: "name".into(), hint: None }];
    assert!(missing_fields_request("gift.toml", &bare, &no_name).contains(LORE_NAME));
    let name = fresh::request(&bare, FreshRequest { field: FreshField::Name, face: 0 });
    assert!(name.contains(LORE_NAME), "{name}");
    assert!([EFFECT_FIRST, NAMING, SAYS].iter().all(|part| name.contains(part)), "{name}");
    // The answer may set only the name.
    assert!(!name.contains(PICTURE), "{name}");
    let cost = fresh::request(&bare, FreshRequest { field: FreshField::ManaCost, face: 0 });
    assert!(!cost.contains(EFFECT_FIRST), "{cost}");

    let flavor = super::super::lore::CARD_PROMPTS[0].1;
    assert!(flavor.contains("First read what the card does") && flavor.contains("which part you chose and why"));
}
