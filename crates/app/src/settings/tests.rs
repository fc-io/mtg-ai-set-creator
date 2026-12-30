use super::secrets::{self, Secret};
use super::*;

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn defaults_when_nothing_is_set() {
    let settings = Settings::parse("");
    assert_eq!(settings.error, None);
    for key in Key::ALL {
        let value = resolve_in(key, &settings, no_env);
        assert_eq!(value.source, Source::Default, "{key:?}");
        assert_eq!(value.value, key.default());
    }
    assert_eq!(resolve_in(Key::AgentBackend, &settings, no_env).value, "auto");
    assert_eq!(resolve_in(Key::ClaudeModel, &settings, no_env).value, "sonnet");
}

#[test]
fn env_beats_the_file_beats_the_default() {
    let settings = Settings::parse("[agent]\nbackend = \"claude\"\nclaude_model = \"opus\"\n");
    let env = |name: &str| (name == "MTG_AGENT").then(|| "stub".to_string());
    assert_eq!(resolve_in(Key::AgentBackend, &settings, env), Value { value: "stub".into(), source: Source::Env });
    assert_eq!(resolve_in(Key::ClaudeModel, &settings, env), Value { value: "opus".into(), source: Source::File });
    assert_eq!(resolve_in(Key::CodexModel, &settings, env).source, Source::Default);
    // An empty variable doesn't override.
    let empty = |_: &str| Some("  ".to_string());
    assert_eq!(resolve_in(Key::AgentBackend, &settings, empty).value, "claude");
}

#[test]
fn every_key_has_its_own_place() {
    let mut paths: Vec<_> = Key::ALL.iter().map(|key| key.path()).collect();
    let mut envs: Vec<_> = Key::ALL.iter().map(|key| key.env()).collect();
    paths.sort();
    paths.dedup();
    envs.sort();
    envs.dedup();
    assert_eq!(paths.len(), Key::ALL.len());
    assert_eq!(envs.len(), Key::ALL.len());
}

#[test]
fn edits_round_trip_and_keep_comments() {
    let text = "# mine\n[art]\n# the fast one\nfal_model = \"fal-ai/flux/schnell\"\n";
    let text = Settings::edit(text, Key::AgentBackend, Some("codex")).unwrap();
    let text = Settings::edit(&text, Key::ArtParallel, Some("3")).unwrap();
    let text = Settings::edit(&text, Key::RenderLog, Some("1")).unwrap();
    assert!(text.contains("# mine") && text.contains("# the fast one"), "{text}");
    assert!(text.contains("parallel = 3") && text.contains("render_log = true"), "{text}");
    let settings = Settings::parse(&text);
    assert_eq!(settings.get(Key::AgentBackend), Some("codex"));
    assert_eq!(settings.get(Key::ArtParallel), Some("3"));
    assert_eq!(settings.get(Key::RenderLog), Some("true"));
    assert_eq!(settings.get(Key::FalModel), Some("fal-ai/flux/schnell"));
    // Back to the default: the key goes, and its table when it's empty.
    let text = Settings::edit(&text, Key::AgentBackend, None).unwrap();
    assert!(!text.contains("[agent]"), "{text}");
    assert_eq!(Settings::parse(&text).get(Key::AgentBackend), None);
}

/// Only the models OpenAI has shut down are replaced, once; any other
/// name, and the environment's, stays.
#[test]
fn shut_down_image_models_are_replaced_once() {
    let key = Key::OpenAiImageModel;
    assert_eq!(key.default(), "gpt-image-2.6-sunburst");
    for (old, new) in [
        ("gpt-image-1", "gpt-image-2.6-sunburst"),
        ("gpt-image-1-mini", "gpt-image-2.6-flare"),
        ("gpt-image-1.5", "gpt-image-2.6-sunburst"),
    ] {
        let text = format!("# mine\n[art]\nbackend = \"openai\"\n# the model\nopenai_model = \"{old}\"\n");
        // Used from the first request on, whether or not the file changes.
        let value = resolve_in(key, &Settings::parse(&text), no_env);
        assert_eq!(value, Value { value: new.into(), source: Source::File });
        let (text, note) = migrated_image_model(&text).unwrap();
        assert_eq!(text, format!("# mine\n[art]\nbackend = \"openai\"\n# the model\nopenai_model = \"{new}\"\n"));
        assert!(note.contains(&format!("shut down {old}:")) && note.contains(new), "{note}");
        assert_eq!(migrated_image_model(&text), None, "told once");
    }
    for kept in ["gpt-image-2", "gpt-image-2.5-flare", "gpt-image-2.6-flare", "gpt-image-3", "my-proxy/gpt-image-1"] {
        let text = format!("[art]\nopenai_model = \"{kept}\"\n");
        assert_eq!(migrated_image_model(&text), None, "{kept}");
        assert_eq!(resolve_in(key, &Settings::parse(&text), no_env).value, kept);
    }
    assert_eq!(migrated_image_model(""), None);
    assert_eq!(migrated_image_model("[art\nopenai_model = \"gpt-image-1\""), None, "a broken file is left alone");
    let env = |name: &str| (name == "MTG_OPENAI_IMAGE_MODEL").then(|| "gpt-image-1".to_string());
    assert_eq!(resolve_in(key, &Settings::default(), env).value, "gpt-image-1");
}

#[test]
fn bad_values_are_refused() {
    assert!(Settings::edit("", Key::AgentBackend, Some("gpt")).is_err());
    assert!(Settings::edit("", Key::ArtParallel, Some("many")).is_err());
    // Numbers are kept in range.
    let text = Settings::edit("", Key::ArtParallel, Some("99")).unwrap();
    assert_eq!(Settings::parse(&text).get(Key::ArtParallel), Some("8"));
}

#[test]
fn keys_of_removed_settings_are_ignored() {
    // `changes` (Review first / Apply directly) and `max_rounds` are gone.
    let settings = Settings::parse("[agent]\nchanges = \"review\"\nmax_rounds = 40\nclaude_model = \"opus\"\n");
    assert_eq!(settings.error, None);
    assert_eq!(settings.get(Key::ClaudeModel), Some("opus"));
}

#[test]
fn a_broken_file_counts_for_nothing() {
    let settings = Settings::parse("[agent\nbackend = ");
    assert!(settings.error.is_some());
    assert_eq!(settings.get(Key::AgentBackend), None);
}

#[test]
fn load_and_save_through_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    assert_eq!(Settings::load_from(&path), Settings::default());
    let text = Settings::edit(values::NEW_FILE, Key::ClaudeModel, Some("haiku")).unwrap();
    std::fs::write(&path, text).unwrap();
    let settings = Settings::load_from(&path);
    assert_eq!(settings.get(Key::ClaudeModel), Some("haiku"));
    assert_eq!(resolve_in(Key::ClaudeModel, &settings, no_env).source, Source::File);
}

/// The installer's offer (`updates::notice_view::offer_installer`): on
/// until "Don't Ask Again" writes it off, which a new launch reads back.
#[test]
fn dont_ask_again_is_kept() {
    let on = |settings: &Settings| parse_bool(&resolve_in(Key::OfferInstaller, settings, no_env).value);
    assert!(on(&Settings::default()));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, Settings::edit("", Key::OfferInstaller, Some("false")).unwrap()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[updates]") && text.contains("offer_installer = false"), "{text}");
    assert!(!on(&Settings::load_from(&path)));
    // Checking stays on.
    assert!(parse_bool(&resolve_in(Key::CheckUpdates, &Settings::load_from(&path), no_env).value));
}

#[test]
fn large_card_searches_ask_by_default_and_after_reset() {
    let key = Key::AskLargeFilters;
    let asks = |text: &str| parse_bool(&resolve_in(key, &Settings::parse(text), no_env).value);
    assert!(asks(""));
    let text = Settings::edit("", key, Some("false")).unwrap();
    assert!(text.contains("[agent]") && text.contains("ask_large_filters = false"), "{text}");
    assert!(!asks(&text));
    assert!(asks(&Settings::edit(&text, key, None).unwrap()));
}

#[test]
fn switches_read_like_the_old_variables() {
    assert!(parse_bool("1") && parse_bool("true") && parse_bool("yes"));
    assert!(!parse_bool("0") && !parse_bool("false") && !parse_bool(""));
}

#[test]
fn reads_key_lines() {
    let text = "# keys\nexport OPENAI_API_KEY=\"sk-test\"\nFAL_KEY = abc:def\nEMPTY=\n#FAL_KEY=old\n";
    assert_eq!(secrets::parse(text, "OPENAI_API_KEY").as_deref(), Some("sk-test"));
    assert_eq!(secrets::parse(text, "FAL_KEY").as_deref(), Some("abc:def"));
    assert_eq!(secrets::parse(text, "EMPTY"), None);
    assert_eq!(secrets::parse(text, "MISSING"), None);
}

#[test]
fn key_lines_are_replaced_and_removed() {
    let text = "# keys\nexport FAL_KEY=old\nOTHER=1\n";
    let text = secrets::set_line(text, "FAL_KEY", Some("new"));
    assert_eq!(text, "# keys\nOTHER=1\nFAL_KEY=new\n");
    assert_eq!(secrets::set_line(&text, "FAL_KEY", None), "# keys\nOTHER=1\n");
}

#[test]
fn keys_move_from_keys_env_into_the_store() {
    use std::cell::RefCell;
    use std::collections::HashMap;
    let store = RefCell::new(HashMap::from([(Secret::Fal, "kept".to_string())]));
    let text = "# my keys\nOPENAI_API_KEY=sk-1\nFAL_KEY=other\nexport HOME_ASSISTANT=x\n";
    let (rest, moved) = secrets::migrate_text(
        text,
        |secret| store.borrow().get(&secret).cloned(),
        |secret, value| {
            store.borrow_mut().insert(secret, value.to_string());
        },
    );
    assert_eq!(moved, ["OPENAI_API_KEY", "FAL_KEY"]);
    assert_eq!(rest, "# my keys\nexport HOME_ASSISTANT=x\n");
    assert_eq!(store.borrow()[&Secret::OpenAi], "sk-1");
    // A key already stored isn't overwritten by the old file's.
    assert_eq!(store.borrow()[&Secret::Fal], "kept");

    // When the store can't keep it, the line stays.
    let (rest, moved) = secrets::migrate_text("OPENAI_API_KEY=sk-2\n", |_| None, |_, _| {});
    assert!(moved.is_empty());
    assert_eq!(rest, "OPENAI_API_KEY=sk-2\n");
}

#[test]
fn a_screenshot_run_keeps_keys_out_of_the_keychain() {
    use secrets::{Store, store_for};
    use std::path::PathBuf;
    let shots = store_for(None, None, true);
    assert_eq!(shots, Store::File(secrets::screenshot_keys_file()));
    assert!(secrets::screenshot_keys_file().starts_with(std::env::temp_dir()));
    // Nor is the old keys file read or moved into it.
    assert_eq!(secrets::legacy_file_for(&shots), None);
    // A keys file or settings file named still wins.
    let keys = PathBuf::from("/tmp/k/keys.env");
    assert_eq!(store_for(Some(keys.clone()), None, true), Store::File(keys));
    assert_eq!(store_for(None, Some("/tmp/s".into()), true), Store::File("/tmp/s/keys.env".into()));
    // Only a run without any of them uses the Keychain.
    assert_eq!(store_for(None, None, false), Store::Keychain);
    assert!(secrets::legacy_file_for(&Store::Keychain).is_some());
}

#[test]
fn versions_are_found_in_version_lines() {
    assert_eq!(detect::version_in("codex-cli 0.170.0\n").as_deref(), Some("0.170.0"));
    assert_eq!(detect::version_in("2.1.3 (Claude Code)").as_deref(), Some("2.1.3"));
    assert_eq!(detect::version_in("nothing"), None);
}
