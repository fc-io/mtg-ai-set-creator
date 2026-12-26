use super::*;

const CATALOG: &str = r#"{"models": [
    {"slug": "gpt-quick", "visibility": "list",
     "supported_reasoning_levels": [{"effort": "low"}, {"effort": "medium"}, {"effort": "ultra"}, {"effort": "xhigh"}],
     "service_tiers": [{"id": "priority", "name": "Fast", "description": "2x speed, increased usage"},
                       {"id": "flex", "name": "Flex"}]},
    {"slug": "gpt-zoom", "visibility": "list",
     "supported_reasoning_levels": [{"effort": "high"}],
     "service_tiers": [{"id": "ultrafast", "name": "Ultrafast", "description": "The fastest"},
                       {"id": "priority", "name": "Fast"}]},
    {"slug": "gpt-plain", "service_tiers": []},
    {"display_name": "No slug"}]}"#;

fn available() -> Available {
    let mut available = Available::fallback(true, true);
    available.options = codex_catalog_options(CATALOG).into_iter().map(|(id, o)| (Engine::Codex, id, o)).collect();
    available.claude_version = Some(CLAUDE_FAST_MODE_SINCE);
    available.claude_fast = vec!["claude-opus-5-5".into()];
    available
}

#[test]
fn codexs_catalog_says_each_models_efforts_and_speeds() {
    let options = codex_catalog_options(CATALOG);
    let slugs: Vec<&str> = options.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(slugs, ["gpt-quick", "gpt-zoom", "gpt-plain"]);
    let quick = &options[0].1;
    // Only efforts the app passes, in their order; never Codex's ultra.
    assert_eq!(quick.efforts.as_deref(), Some(&["low".to_string(), "medium".into(), "xhigh".into()][..]));
    assert_eq!(
        quick.tiers,
        [Tier { speed: Speed::Fast, value: "priority".into(), description: "2x speed, increased usage".into() }]
    );
    let zoom = &options[1].1;
    assert_eq!(
        zoom.tiers.iter().map(|t| (t.speed, t.value.as_str())).collect::<Vec<_>>(),
        [(Speed::Fast, "priority"), (Speed::Ultrafast, "ultrafast")]
    );
    assert_eq!(options[2].1, ModelOptions { efforts: None, tiers: vec![] });
    assert!(codex_catalog_options("not json").is_empty());
}

#[test]
fn claudes_fast_models_and_version_are_read_from_what_it_keeps() {
    let json = r#"{"additionalModelCostsCache": {
        "claude-opus-5-5": {"inputTokens": 5, "fast": {"inputTokens": 10}},
        "claude-haiku-5-5": {"inputTokens": 1}}, "other": 1}"#;
    assert_eq!(claude_fast_models(json), ["claude-opus-5-5"]);
    assert!(claude_fast_models("{}").is_empty());
    assert!(claude_fast_models("nope").is_empty());
    assert_eq!(claude_version("2.1.352 (Claude Code)\n"), Some((2, 1, 352)));
    assert_eq!(claude_version("unknown"), None);
}

#[test]
fn speeds_are_ids_in_a_drafts_file() {
    for speed in Speed::ALL {
        assert_eq!(Speed::from_id(speed.id()), Some(speed));
    }
    assert_eq!(Speed::from_id("Fast"), Some(Speed::Fast));
    assert_eq!(Speed::from_id("warp"), None);
    assert_eq!(Speed::default(), Speed::Standard);
}

#[test]
fn each_backend_gets_its_own_speed_flags_and_standard_gets_none() {
    let options = codex_catalog_options(CATALOG);
    let quick = Some(&options[0].1);
    let codex = |speed| Choice::new(Engine::Codex, "gpt-quick").with_speed(speed);
    assert!(speed_args(&codex(Speed::Standard), quick).is_empty());
    assert_eq!(speed_args(&codex(Speed::Fast), quick), ["-c", "service_tier=\"priority\""]);
    // The catalog's id for the tier, else the one Codex uses today.
    assert_eq!(speed_args(&codex(Speed::Ultrafast), Some(&options[1].1)), ["-c", "service_tier=\"ultrafast\""]);
    assert_eq!(speed_args(&codex(Speed::Fast), None), ["-c", "service_tier=\"priority\""]);
    let claude = |speed| Choice::new(Engine::Claude, "claude-opus-5-5").with_speed(speed);
    assert!(speed_args(&claude(Speed::Standard), None).is_empty());
    assert_eq!(speed_args(&claude(Speed::Fast), None), ["--fast-mode", "on"]);
    assert!(speed_args(&claude(Speed::Ultrafast), None).is_empty());
}

#[test]
fn the_pickers_offer_only_what_the_model_says_it_has() {
    let available = available();
    let quick = offer(&available, &Choice::new(Engine::Codex, "gpt-quick"));
    assert_eq!(quick.efforts, ["low", "medium", "xhigh"]);
    assert_eq!(quick.tiers.iter().map(|t| t.speed).collect::<Vec<_>>(), [Speed::Fast]);
    assert!(quick.speed_note.contains("Fast: 2x speed, increased usage."), "{}", quick.speed_note);
    assert!(quick.speed_note.contains("Ultrafast: Codex's model catalog doesn't offer it for gpt-quick."));
    let zoom = offer(&available, &Choice::new(Engine::Codex, "gpt-zoom"));
    assert_eq!(zoom.tiers.iter().map(|t| t.speed).collect::<Vec<_>>(), [Speed::Fast, Speed::Ultrafast]);
    // A model the catalog doesn't describe: every effort, no faster speed.
    let custom = offer(&available, &Choice::new(Engine::Codex, "my-model"));
    assert_eq!(custom.efforts.len(), EFFORTS.len());
    assert!(custom.tiers.is_empty() && custom.speed_note.contains("doesn't list my-model's speeds"));
    // Codex's default: the model its config names, else unknown.
    assert!(offer(&available, &Choice::new(Engine::Codex, "")).tiers.is_empty());
    let mut named = available.clone();
    named.codex_default = Some("gpt-quick".into());
    assert_eq!(offer(&named, &Choice::new(Engine::Codex, "")).tiers, quick.tiers);

    // Claude: fast mode only for a full id it reports it for, with the note.
    let opus = offer(&available, &Choice::new(Engine::Claude, "claude-opus-5-5"));
    assert_eq!(opus.efforts.len(), EFFORTS.len());
    assert_eq!(opus.tiers, [claude_fast_tier()]);
    assert!(opus.speed_note.contains(EXTRA_USAGE) && opus.speed_note.contains("Ultrafast: Claude has none."));
    assert!(offer(&available, &Choice::new(Engine::Claude, "claude-haiku-5-5")).tiers.is_empty());
    let alias = offer(&available, &Choice::new(Engine::Claude, "opus"));
    assert!(alias.tiers.is_empty() && alias.speed_note.contains("alias opus"));
    let mut old = available.clone();
    old.claude_version = Some((2, 1, 300));
    let too_old = offer(&old, &Choice::new(Engine::Claude, "claude-opus-5-5"));
    assert!(too_old.tiers.is_empty() && too_old.speed_note.contains("this is 2.1.300"), "{}", too_old.speed_note);
    old.claude_version = None;
    assert!(offer(&old, &Choice::new(Engine::Claude, "claude-opus-5-5")).tiers.is_empty());
    // A Claude CLI without --effort: no thinking levels, and why.
    old.claude_effort = false;
    let no_effort = offer(&old, &Choice::new(Engine::Claude, "opus"));
    assert!(no_effort.efforts.is_empty() && no_effort.effort_note.is_some());
}
