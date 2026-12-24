use super::*;
use card::fresh::FreshField;

fn kind(message: &str) -> Kind {
    classify(message, None)
}

#[test]
fn people_s_requests_are_classified_by_their_words() {
    let cases = [
        ("Give me a red common 2-drop creature for the aggro deck.", Kind::Design),
        ("Design two new black commons in the style of this set's black commons.", Kind::Design),
        ("Make five cards for the BR Sacrifice archetype.", Kind::Design),
        ("Write a lore page about the Ember Court and an uncommon linked to it.", Kind::Design),
        ("Translate these 10 cards to Swedish: Lightning Bolt, Counterspell.", Kind::Translate),
        ("Serra Angel, Shivan Dragon and Sol Ring: Swedish please.", Kind::Translate),
        ("Write flavor text for the cards I'm working on.", Kind::Flavor),
        ("Add flavor text to Serra Angel and Shivan Dragon.", Kind::Flavor),
        ("Make a red creature named Ember Pup with haste and flavor text", Kind::Design),
        ("Give me a black instant with flavor text about the swamp.", Kind::Design),
        ("Fix the lints on these cards.", Kind::FixLints),
        ("This card is badly overcosted for a common. Rework it so it's playable.", Kind::Balance),
        ("Expand the world page with the history of the Ember Court.", Kind::Lore),
        ("Rename Spirit to Wisp on every card.", Kind::Rename),
        ("Rename the card files to the Swedish names.", Kind::Rename),
        ("In this set Spirits are now called Wisps. Change the creature type Spirit to Wisp.", Kind::Rename),
        ("Make a white Saga about the founding of Bellwater and a green transforming card.", Kind::Design),
        ("Print runs for 24 draft boosters, please.", Kind::Print),
        ("What does this set still need?", Kind::General),
    ];
    for (message, want) in cases {
        assert_eq!(kind(message), want, "{message}");
    }
}

#[test]
fn the_apps_commands_are_classified_by_how_they_start() {
    let lint = crate::agent::prompt::fix_lints_request("etb-wording", &[]);
    assert_eq!(kind(&lint), Kind::FixLints);
    assert_eq!(kind(&format!("{} Fix only these problems", crate::agent::check::REPAIR_REQUEST)), Kind::FixLints);
    assert_eq!(kind(&crate::agent::prompt::fill_gaps_request(5, None, "goals", "gaps")), Kind::Design);
    assert_eq!(kind("Balance check of bolt.toml (Bolt), the open card"), Kind::Balance);
    assert_eq!(kind(&crate::art::batch::prompts_request(&["bolt.toml".into()], &[])), Kind::Flavor);
    // The card's quick actions, a back face's too.
    for (label, prompt) in crate::card_tab::sidebar::AGENT_PROMPTS {
        let want = match label {
            "Fix lint issues" => Kind::FixLints,
            "Make a variant" => Kind::Design,
            _ => Kind::Flavor,
        };
        assert_eq!(kind(prompt), want, "{label}");
        assert_eq!(kind(&format!("{prompt} Work on face 2 of the card, Ice.")), want, "{label}");
    }
    for (label, prompt) in crate::agent::lore::CARD_PROMPTS.iter().chain(crate::agent::lore::PAGE_PROMPTS.iter()) {
        assert_eq!(kind(prompt), Kind::Lore, "{label}");
    }
}

#[test]
fn a_fresh_value_is_classified_by_its_field() {
    assert_eq!(classify("anything", Some(FreshField::FlavorText)), Kind::Flavor);
    assert_eq!(classify("anything", Some(FreshField::Name)), Kind::Rename);
    assert_eq!(classify("anything", Some(FreshField::ManaCost)), Kind::Design);
}

#[test]
fn a_round_is_classified_by_the_request_it_carries_on_with() {
    let follow = crate::agent::prompt::FollowUp { remaining: Some(300), ..Default::default() };
    let round = crate::agent::prompt::follow_up_request("Translate every card to Swedish.", &follow);
    assert_eq!(kind(&round), Kind::Translate);
    let round = crate::agent::prompt::follow_up_request("Make 30 test cards.", &follow);
    assert_eq!(kind(&round), Kind::Design);
}

#[test]
fn each_kind_has_a_setup_that_skips_and_keeps_parts() {
    let names: Vec<&str> = Kind::ALL.iter().map(|kind| kind.label()).collect();
    assert_eq!(names, ["design", "translate", "flavor", "fix lints", "balance", "lore", "rename", "print", "general"]);
    // Real cards only for designing and reworking.
    let looks_up: Vec<Kind> = Kind::ALL.into_iter().filter(|kind| setup(*kind).examples).collect();
    assert_eq!(looks_up, [Kind::Design, Kind::Balance]);
    assert!(setup(Kind::Design).skip.is_empty());
    assert!(setup(Kind::Translate).keep.contains(&"dictionary"));
    assert!(setup(Kind::Translate).skip.contains(&"set map"));
    assert_eq!(setup(Kind::FixLints).effort, Some("medium"));
    assert_eq!(setup(Kind::Design).effort, None);
    // Nothing skips what the request is about.
    for kind in Kind::ALL {
        for key in ["open card", "references", "relevant", "versions", "working on"] {
            assert!(!setup(kind).skip.contains(&key), "{kind:?} skips {key}");
        }
    }
}

#[test]
fn shaping_skips_and_raises_parts() {
    let mut sections = vec![
        Section::new("facts", "The set's facts", "facts\n".into()).priority(Priority::SetFacts),
        Section::new("dictionary", "The set's dictionary", "sv\n".into()).priority(Priority::SetFacts),
        Section::new("open card", "The open card", "card\n".into()).priority(Priority::Relevant),
    ];
    shape(&setup(Kind::Translate), &mut sections);
    assert!(sections[0].text.is_empty());
    assert_eq!(sections[0].skipped, Some("translate"));
    assert_eq!(sections[1].priority, Priority::Relevant);
    assert_eq!(sections[2].text, "card\n");
}
