use super::*;

fn table() -> Draft {
    let mut d = Draft { model: "Codex · test".into(), ..Draft::default() };
    for id in 0..6 * SEATS {
        let stem = format!("secret_filename_{id}");
        d.deal.cards.insert(stem.clone(), Card::named(format!("Card #{id}.")));
        d.deal.copies.push(stem);
    }
    d.deal.packs = (0..3 * SEATS).map(|p| vec![2 * p, 2 * p + 1]).collect();
    d
}

/// Pick the first copy for every seat, then let the table pass.
fn step(d: &mut Draft) {
    for seat in 0..SEATS {
        let turn = d.turn(seat).unwrap();
        let id = turn.offered[0];
        let source = if seat == 0 { Source::Human } else { Source::Llm(d.model.clone()) };
        d.lock(seat, turn, id, source, "reason".into(), format!("Plan #{id}.")).unwrap();
    }
}

#[test]
fn private_view_whitelists_gameplay_on_all_faces_and_only_visible_keywords_and_rankings() {
    let mut d = table();
    d.deal.cards.insert(
        d.deal.copies[2].clone(),
        Card::from_toml(
            r#"
name = "Little Mage"
mana_cost = "{W}"
type_line = "Creature — Wizard"
rules_text = "Pack 2"
archetype = ["secret_archetype"]
flag = "secret_flag"
art_prompt = "secret_art"
notes = "secret_notes"
layout = "transform"
[lang.sv]
name = "secret_translation"
[[faces]]
name = "Big Mage"
rules_text = "When this enters, forage."
power = 4
toughness = 5
flavor_text = "secret_flavor"
notes = "secret_back_notes"
[faces.lang.sv]
rules_text = "secret_back_translation"
"#,
        )
        .unwrap(),
    );
    d.deal.keywords.insert("Forage".into(), "Make a Food.".into());
    d.deal.keywords.insert("Pack".into(), "Pack {N}: make wolves.".into());
    d.deal.keywords.insert("Age".into(), "secret_unrelated".into());
    d.guide = [8, 3, 0, 2].map(|i| d.deal.copies[i].clone()).into();
    let s = prompt(&d, 1, Some(&[2, 3])).unwrap();
    let view: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(view["offered"][0]["faces"][1]["power"], "4");
    assert_eq!(view["offered"][0]["faces"][0]["mana_cost"], "{W}");
    assert_eq!(view["guide"], json!([3, 2]));
    assert_eq!(view["guide_context"], "first pick");
    assert_eq!(view["keywords"]["Forage"], "Make a Food.");
    assert_eq!(view["keywords"]["Pack"], "Pack {N}: make wolves.");
    assert!(!s.contains("secret_") && !s.contains("Card #0."));
    assert!(prompt(&d, 1, Some(&[0, 1])).is_err());
    assert!(prompt(&d, 0, Some(&[0, 1])).is_err());
    assert!(prompt(&d, 1, None).is_err());
    step(&mut d);
    let s = prompt(&d, 1, Some(&[1])).unwrap();
    let view: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(view["pool"][0]["id"], 2);
    assert_eq!(view["strategy"], "Plan #2.");
    assert!(view.get("forced").is_none(), "a forced pick is never asked, so no pick says forced");
    let forced = futures::executor::block_on(pick(&d, 1, &[1], None)).unwrap_err();
    assert_eq!(forced.to_string(), "A forced pick sends no request.");
    assert_eq!(view["pick"], 2);
    assert!(view.get("guide").is_none());
    assert!(view.get("guide_context").is_none());
    assert!(!s.contains("Plan #0.") && !s.contains("Card #0.") && !s.contains("Card #3."));
    assert_ne!(view["style"], STYLES[1]);
}

#[test]
fn guide_context_follows_only_this_seats_color_commitment() {
    let mut d = table();
    for (i, cost) in [(2, "{W}"), (1, "{U}"), (18, "{W}"), (21, "{U}")] {
        d.deal.cards.get_mut(&d.deal.copies[i]).unwrap().mana_cost = Some(cost.into());
    }
    let context = |d: &mut Draft| {
        let offered = d.turn(1).unwrap().offered;
        d.guide = vec![d.deal.copies[offered[0]].clone()];
        let view: Value = serde_json::from_str(&prompt(d, 1, Some(&offered)).unwrap()).unwrap();
        view["guide_context"].clone()
    };
    step(&mut d);
    step(&mut d);
    assert_eq!(context(&mut d), "choosing or changing colors");
    step(&mut d);
    step(&mut d);
    assert_eq!(context(&mut d), "colors look settled");
}

#[test]
fn build_has_only_this_players_picks_and_strategy_history() {
    let mut d = table();
    while !d.complete() {
        step(&mut d);
    }
    let s = prompt(&d, 1, None).unwrap();
    let view: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(view["task"], "build");
    assert!(view.get("guide").is_none() && view.get("offered").is_none());
    assert_eq!(view["pool"][0]["strategy_after_pick"], "Plan #2.");
    assert_eq!(view["pool"][1]["forced"], true);
    for id in 0..d.deal.copies.len() {
        let ours = d.pool(1).contains(&id);
        assert_eq!(s.contains(&format!("Card #{id}.")), ours);
        assert_eq!(s.contains(&format!("Plan #{id}.")), ours);
    }
}

#[test]
fn a_pick_needs_a_reason_and_an_updated_plan() {
    let pick = r#"{"chosen":2,"reason":"Good curve.","strategy":"Stay open."}"#;
    assert_eq!(parse_pick(pick, &[2, 3]).unwrap(), (2, "Good curve.".into(), "Stay open.".into()));
    assert!(parse_pick(pick, &[3, 4]).is_err());
    for bad in [
        pick.replace("Stay open.", " "),
        pick.replace("Good curve.", ""),
        pick.replace("Good curve.", &"x".repeat(301)),
        pick.replace("{", "{\"actions\":[],"),
        "[2,\"ok\",\"plan\"]".to_string(),
        "{\"chosen\":2}".to_string(),
    ] {
        assert!(parse_pick(&bad, &[2, 3]).is_err());
    }
}

#[test]
fn build_needs_legal_copies_land_counts_and_both_reviews() {
    let mut d = table();
    while !d.complete() {
        step(&mut d);
    }
    let good = json!({"main": [2,1], "basics": [18,20,0,0,0], "assessment": "Too few threats.", "strategy_review": "I pivoted too late."});
    let b = parse_build(&good.to_string(), &d, 1).unwrap();
    assert_eq!(b.source, Source::Llm(d.model.clone()));
    assert_eq!(b.main, [2, 1]);
    assert_eq!(b.strategy_review, "I pivoted too late.");
    for (field, wrong) in [
        ("main", json!([2, 2])),
        ("main", json!([2, 0])),
        ("main", json!([1, 1000])),
        ("basics", json!([18, 19, 0, 0, 0])),
        ("basics", json!([20, 20])),
        ("basics", json!([usize::MAX, 20, 0, 0, 0])),
        ("assessment", json!(" ")),
        ("strategy_review", json!("")),
        ("seat", json!(1)),
    ] {
        let mut bad = good.clone();
        bad[field] = wrong;
        assert!(parse_build(&bad.to_string(), &d, 1).is_err());
    }
}

#[test]
fn isolation_is_in_cli_flags_not_just_the_instructions() {
    let a = Scratch::new().unwrap();
    let b = Scratch::new().unwrap();
    assert_ne!(a.0, b.0);
    for engine in [Engine::Codex, Engine::Claude] {
        let choice = Choice::new(engine, "test-model").with_effort("low");
        let cmd = command(Path::new("fake"), &choice, &a.0).unwrap();
        assert_eq!(cmd.get_current_dir(), Some(a.0.as_path()));
        let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert!(args.windows(2).any(|p| p == ["--model", "test-model"]));
        if engine == Engine::Codex {
            assert!(args.contains(&"--ignore-user-config") && args.contains(&"--ephemeral"));
            assert!(args.windows(2).any(|p| p == ["--sandbox", "read-only"]));
            for feature in ["shell_tool", "plugins", "view_image", "image_generation", "multi_agent"] {
                assert!(args.windows(2).any(|p| p == ["--disable", feature]));
            }
            assert!(args.contains(&"web_search=\"disabled\""));
        } else {
            assert!(args.contains(&"--strict-mcp-config") && args.contains(&"--no-session-persistence"));
            assert!(args.windows(2).any(|p| p == ["--tools", ""]));
            assert!(args.contains(&"--safe-mode"));
        }
    }
}

#[test]
fn require_final_messages_and_never_echo_provider_errors() {
    let codex = br#"{"type":"item.completed","item":{"type":"agent_message","text":"final"}}
{"type":"turn.completed"}"#;
    assert_eq!(answer(Engine::Codex, codex).unwrap(), "final");
    assert!(answer(Engine::Codex, codex.split(|&b| b == b'\n').next().unwrap()).is_err());
    assert!(answer(Engine::Codex, br#"{"type":"item.started","item":{"type":"command_execution"}}"#).is_err());
    let claude = br#"{"type":"result","is_error":false,"result":"final"}"#;
    assert_eq!(answer(Engine::Claude, claude).unwrap(), "final");
    let err = answer(Engine::Claude, br#"{"type":"result","is_error":true,"result":"secret"}"#).unwrap_err();
    assert!(!format!("{err:#}").contains("secret"));
}

#[cfg(unix)]
#[test]
fn fake_cli_gets_stdin_in_an_empty_directory_and_a_deadline() {
    use crate::cli_process::tests::{GUARDED_CHILDREN, fake_cli};
    let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_cli(
        dir.path(),
        "test-cli",
        r#"
read -r line
[ "$line" = 'from stdin' ] && [ -z "$(ls -A)" ] || exit 1
echo '{"type":"result","is_error":false,"result":"done"}'
"#,
    );
    let choice = Choice::new(Engine::Claude, "test-model");
    assert_eq!(
        futures::executor::block_on(run(&fake, &choice, "from stdin\n".into(), Duration::from_secs(5))).unwrap(),
        "done"
    );
    let slow = fake_cli(dir.path(), "slow", "exec sleep 10");
    let err = futures::executor::block_on(run(&slow, &choice, String::new(), Duration::from_millis(100))).unwrap_err();
    assert!(err.to_string().contains("timed out"));
}

#[test]
fn sealed_build_gets_only_its_pool_and_arena_never_signals_a_pass() {
    // Events dealt for eight seats, before Sealed and Arena were solo:
    // their bots still build and pick when they resume.
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let d = Draft {
        deal: card::draft::supply::sealed_table(&sample, "draft-night", true, None, 15).unwrap(),
        ..Default::default()
    };
    let view: Value = serde_json::from_str(&prompt(&d, 2, None).unwrap()).unwrap();
    let pool = view["pool"].as_array().unwrap();
    assert_eq!(view["format"], "Sealed");
    assert_eq!(pool.len(), 90);
    assert_eq!(pool.iter().map(|c| c["id"].as_u64().unwrap() as usize).collect::<Vec<_>>(), d.pool(2));
    assert!(pool.iter().all(|c| c.get("strategy_after_pick").is_none()));
    let d = Draft {
        deal: card::draft::supply::arena_table(
            &sample,
            "draft-night",
            true,
            Some(99),
            &[],
            card::draft::ranking::Filter::Both,
        )
        .unwrap(),
        ..Default::default()
    };
    let offer = d.turn(3).unwrap();
    let view: Value = serde_json::from_str(&prompt(&d, 3, Some(&offer.offered)).unwrap()).unwrap();
    assert_eq!(view["format"], "Arena");
    assert_eq!(view["offered"].as_array().unwrap().len(), 3);
    assert!(view.get("passing").is_none() && view.get("guide").is_none());
}

#[test]
fn a_draft_asks_the_model_chosen_at_setup_and_an_old_one_resumes_by_label() {
    let default = Choice::new(Engine::Claude, "opus");
    let all = |_: Engine| true;
    // Chosen at setup: that model, whatever the default is now.
    let chosen = Draft { model: "Codex · gpt-test".into(), model_key: Some("codex:gpt-test".into()), ..table() };
    let choice = choose_for(&chosen, Some(default.clone()), all).unwrap();
    assert_eq!((choice.engine, choice.model.as_str()), (Engine::Codex, "gpt-test"));
    assert_eq!(choice.label(None), chosen.model);
    assert_eq!(choice.key(), "codex:gpt-test");
    // Its CLI gone: no model, not the default in its place.
    assert_eq!(choose_for(&chosen, Some(default.clone()), |engine| engine != Engine::Codex), None);
    assert_eq!(choose_for(&Draft { model_key: Some("stub:".into()), ..table() }, None, all), None);
    // A draft from before the key: the default while it has the draft's label.
    let old = Draft { model: default.label(None), model_key: None, ..table() };
    assert_eq!(choose_for(&old, Some(default.clone()), all), Some(default.clone()));
    let changed = Choice::new(Engine::Claude, "sonnet");
    assert_eq!(choose_for(&old, Some(changed), all), None);
    assert_eq!(choose_for(&old, None, all), None);
}

/// The draft bots' whole command line, as it is without a thinking level
/// or speed picked: the defaults must keep sending exactly this.
/// AI prompt: draft-bots
#[test]
fn the_default_draft_command_line_is_pinned() {
    let cwd = Scratch::new().unwrap();
    let args = |choice: &Choice| -> Vec<String> {
        let cmd = command_with(Path::new("fake"), choice, &cwd.0, "INSTRUCTIONS").unwrap();
        cmd.get_args().map(|arg| arg.to_str().unwrap().to_owned()).collect()
    };
    let codex: Vec<&str> = vec![
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "skills.include_instructions=false",
        "-c",
        "skills.bundled.enabled=false",
        "-c",
        "tools.update_plan.enabled=false",
        "--disable",
        "shell_tool",
        "--disable",
        "unified_exec",
        "--disable",
        "view_image",
        "--disable",
        "image_generation",
        "--disable",
        "plugins",
        "--disable",
        "apps",
        "--disable",
        "hooks",
        "--disable",
        "computer_use",
        "--disable",
        "browser_use",
        "--disable",
        "in_app_browser",
        "--disable",
        "multi_agent",
        "--disable",
        "memories",
        "--disable",
        "skill_mcp_dependency_install",
        "-c",
        "developer_instructions=\"INSTRUCTIONS\"",
        "-c",
        "model_reasoning_effort=\"xhigh\"",
        "--model",
        "gpt-test",
        "-",
    ];
    assert_eq!(args(&Choice::new(Engine::Codex, "gpt-test").with_effort("xhigh")), codex);
    // Codex's default model with no effort: neither is passed.
    let plain = args(&Choice::new(Engine::Codex, ""));
    assert!(!plain.iter().any(|arg| arg == "--model" || arg.starts_with("model_reasoning_effort")));
    let claude: Vec<&str> = vec![
        "-p",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--safe-mode",
        "--tools",
        "",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--system-prompt",
        "INSTRUCTIONS",
        "--model",
        "opus",
    ];
    assert_eq!(args(&Choice::new(Engine::Claude, "opus")), claude);
    let mut high = claude.clone();
    high.extend(["--effort", "high"]);
    assert_eq!(args(&Choice::new(Engine::Claude, "opus").with_effort("high")), high);
}

/// A draft asks with the thinking level and speed picked at setup, each
/// backend with its own flags; without them, as before.
#[test]
fn a_draft_asks_with_its_thinking_level_and_speed() {
    let all = |_: Engine| true;
    let d = Draft {
        model: "Claude · claude-opus-5-5".into(),
        model_key: Some("claude:claude-opus-5-5".into()),
        effort: Some("high".into()),
        speed: Some("fast".into()),
        ..table()
    };
    let choice = choose_for(&d, None, all).unwrap();
    assert_eq!((choice.effort.as_str(), choice.speed), ("high", Speed::Fast));
    let cwd = Scratch::new().unwrap();
    let args = |choice: &Choice| -> Vec<String> {
        let cmd = command_with(Path::new("fake"), choice, &cwd.0, "I").unwrap();
        cmd.get_args().map(|arg| arg.to_str().unwrap().to_owned()).collect()
    };
    let claude = args(&choice);
    assert!(claude.windows(2).any(|p| p == ["--effort", "high"]), "{claude:?}");
    assert!(claude.windows(2).any(|p| p == ["--fast-mode", "on"]), "{claude:?}");
    let codex = Draft { model_key: Some("codex:gpt-test".into()), effort: Some("low".into()), ..d.clone() };
    let codex = args(&choose_for(&codex, None, all).unwrap());
    assert!(codex.windows(2).any(|p| p == ["-c", "model_reasoning_effort=\"low\""]), "{codex:?}");
    assert!(codex.windows(2).any(|p| p == ["-c", "service_tier=\"priority\""]), "{codex:?}");
    // Before --model and the prompt's "-", as the other options.
    let tier = codex.iter().position(|a| a == "service_tier=\"priority\"").unwrap();
    assert!(tier < codex.iter().position(|a| a == "--model").unwrap());
    // Picked nothing: no speed flag, the effort as before.
    let plain = Draft { effort: None, speed: None, ..d.clone() };
    let choice = choose_for(&plain, None, all).unwrap();
    assert_eq!(choice.speed, Speed::Standard);
    assert_eq!(choice, picked(Engine::Claude, "claude-opus-5-5").unwrap());
    let claude = args(&choice);
    assert!(!claude.iter().any(|a| a == "--fast-mode" || a.starts_with("service_tier")));
    assert_eq!(opponents_label(&d), "Claude · claude-opus-5-5 · high · Fast");
    assert_eq!(opponents_label(&Draft { local: true, ..d.clone() }), "Non-LLM bots");
    // An unknown speed or level in a file from elsewhere is the default.
    let odd = Draft { effort: Some("galaxy".into()), speed: Some("warp".into()), ..plain };
    assert_eq!(choose_for(&odd, None, all), Some(choice));
}

/// The bots play by the type line: a Rune on the planeswalker frame isn't
/// sent as a planeswalker.
#[test]
fn a_frame_is_not_sent_as_a_type() {
    let card = |text: &str| Card::from_toml(text).unwrap();
    let rune = card("name = \"Stone\"\ntype_line = \"Rune\"\nlayout = \"planeswalker\"\n");
    assert_eq!(visible_card(1, &rune)["layout"], "normal");
    let split = card("name = \"Fire\"\ntype_line = \"Instant\"\nlayout = \"split\"\n");
    assert_eq!(visible_card(1, &split)["layout"], "split");
}

#[test]
fn both_providers_get_only_the_physical_ids_in_this_offer() {
    for engine in [Engine::Codex, Engine::Claude] {
        let cwd = Scratch::new().unwrap();
        let choice = Choice::new(engine, "test");
        let cmd = command_for(Path::new("fake"), &choice, &cwd.0, INSTRUCTIONS, Some(&[0, 7, 42])).unwrap();
        let args: Vec<_> = cmd.get_args().collect();
        let schema = if engine == Engine::Codex {
            let path = Path::new(args.windows(2).find(|p| p[0] == "--output-schema").unwrap()[1]);
            assert_eq!(path.parent(), Some(cwd.0.as_path()));
            assert_eq!(args.last().unwrap().to_str(), Some("-"));
            std::fs::read_to_string(path).unwrap()
        } else {
            args.windows(2).find(|p| p[0] == "--json-schema").unwrap()[1].to_str().unwrap().to_owned()
        };
        let schema: Value = serde_json::from_str(&schema).unwrap();
        assert_eq!(schema["properties"]["chosen"], json!({"type":"integer", "enum":[0,7,42]}));
        assert_eq!(schema["required"], json!(["chosen", "reason", "strategy"]));
        assert_eq!(schema["additionalProperties"], false);
    }
    let output = json!({"type":"result", "is_error":false, "result":"not the pick",
                        "structured_output":{"chosen":0,"reason":"Curve.","strategy":"Stay open."}});
    let reply = answer(Engine::Claude, output.to_string().as_bytes()).unwrap();
    assert_eq!(parse_pick(&reply, &[0, 7, 42]).unwrap().0, 0);
}

#[test]
fn a_bad_pick_can_recover_on_the_third_retry_without_replaying_bad_output() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let script: Script = Arc::new(move |input| {
        let view: Value = serde_json::from_str(input)?;
        assert_eq!(view["offered"][0]["id"], 2);
        assert_eq!(view["offered"][1]["id"], 3);
        assert!(!input.contains("private reply"));
        let n = count.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            assert!(view.get("retry").is_none());
        } else {
            assert_eq!(view["retry"]["allowed_ids"], json!([2, 3]));
        }
        Ok(match n {
            0 => json!({"chosen":1001,"reason":"private reply","strategy":"plan"}).to_string(),
            1 => "not JSON: private reply".into(),
            2 => json!({"chosen":2,"reason":"","strategy":"private reply"}).to_string(),
            3 => json!({"chosen":3,"reason":"Good curve.","strategy":"Stay open."}).to_string(),
            _ => panic!("retried a legal pick"),
        })
    });
    let picked = futures::executor::block_on(pick(&table(), 1, &[2, 3], Some(&script))).unwrap();
    assert_eq!(picked, (3, "Good curve.".into(), "Stay open.".into()));
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[test]
fn retries_are_bounded_and_do_not_repeat_provider_errors_or_stale_offers() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    for provider_error in [true, false] {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let script: Script = Arc::new(move |_| {
            let n = count.fetch_add(1, Ordering::SeqCst);
            assert!(n < 4, "more than three retries");
            ensure!(!provider_error, "provider offline");
            Ok(json!({"chosen":12345, "reason":"private reply", "strategy":"plan"}).to_string())
        });
        let d = table();
        let run = |ids: &[usize]| futures::executor::block_on(pick(&d, 1, ids, Some(&script))).unwrap_err();
        assert!(run(&[1, 2]).to_string().contains("moved"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let err = run(&[2, 3]);
        if provider_error {
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert_eq!(err.to_string(), "provider offline");
        } else {
            assert_eq!(calls.load(Ordering::SeqCst), 4);
            assert_eq!(err.downcast_ref::<OutsideBooster>().unwrap().0, 12345);
            let visible = format!("{err:#}");
            assert!(visible.contains("3 retries") && visible.contains("outside this booster"));
            assert!(!visible.contains("12345") && !visible.contains("private reply"));
        }
    }
}

#[test]
fn a_structured_reply_cannot_hide_a_duplicate_choice_or_a_failed_request() {
    let duplicate = br#"{"type":"result","is_error":false,"structured_output":{"chosen":900,"chosen":2,"reason":"Curve.","strategy":"Stay open."}}"#;
    let reply = answer(Engine::Claude, duplicate).unwrap();
    assert!(parse_pick(&reply, &[2, 3]).is_err());
    let failed =
        br#"{"type":"result","is_error":true,"structured_output":{"chosen":2,"reason":"secret","strategy":"plan"}}"#;
    let err = answer(Engine::Claude, failed).unwrap_err();
    assert!(!format!("{err:#}").contains("secret"));
}
