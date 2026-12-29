use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext};

use super::{AiOption, Report, SetupPage, SetupView, TAB_FILE, Welcome, ai_line, show_agent_banner, welcome_state};
use crate::settings::Key;
use crate::settings::detect::Found as Line;

fn report(codex_ok: Option<bool>) -> Report {
    Report {
        codex: codex_ok.map(|ok| Line { ok, text: "Codex CLI found".into() }),
        claude: Some(Line { ok: false, text: "Claude CLI not found".into() }),
        mflux: None,
    }
}

#[test]
fn welcome_is_full_until_both_are_connected() {
    assert_eq!(welcome_state(false, false, false), Welcome::Full);
    assert_eq!(welcome_state(false, true, false), Welcome::Full, "no AI: always shown");
    assert_eq!(welcome_state(true, false, false), Welcome::Full);
    assert_eq!(welcome_state(true, true, false), Welcome::Collapsed);
}

#[test]
fn welcome_is_full_on_the_first_launch() {
    assert_eq!(welcome_state(true, true, true), Welcome::Full);
    assert_eq!(welcome_state(false, false, true), Welcome::Full);
}

#[test]
fn the_stub_is_no_ai() {
    assert_eq!(ai_line(Some(crate::agent::stub::NAME), None), None);
    assert_eq!(ai_line(None, None), None);
    assert!(show_agent_banner(crate::agent::stub::NAME));
    assert!(!show_agent_banner("Codex CLI · default"));
    assert!(!show_agent_banner("Claude CLI · sonnet"));
}

#[test]
fn ai_line_names_the_tool_and_codex_sign_in() {
    assert_eq!(ai_line(Some("Claude CLI · sonnet"), None).as_deref(), Some("Claude CLI"));
    assert_eq!(ai_line(Some("Codex CLI · default"), None).as_deref(), Some("Codex CLI"));
    let signed_in = report(Some(true));
    assert_eq!(ai_line(Some("Codex CLI · default"), Some(&signed_in)).as_deref(), Some("Codex CLI · signed in"));
    // Codex installed but not signed in can't answer: not connected.
    assert_eq!(ai_line(Some("Codex CLI · default"), Some(&report(Some(false)))), None);
}

#[gpui_kit::test]
fn a_live_codex_failure_clears_the_cached_signed_in_tick(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let signed_in = report(Some(true));
        cx.set_global(super::Found { report: Some(signed_in.clone()), checking: false });
        super::codex_needs_login(cx);
        let found = super::found(cx).report.unwrap();
        assert_eq!(found.claude, signed_in.claude);
        assert!(ai_line(Some("Codex CLI · default"), Some(&found)).is_none());
    });
}

#[test]
fn options_have_steps_and_settings() {
    for option in AiOption::ALL {
        assert!(!option.steps().is_empty(), "{option:?}");
        assert!(!option.use_settings((false, false)).is_empty(), "{option:?}");
    }
    for (keys, art) in [((false, false), "openai"), ((true, true), "openai"), ((false, true), "fal")] {
        assert_eq!(AiOption::ApiKeys.use_settings(keys), vec![(Key::ArtBackend, art)], "{keys:?}");
    }
    // The ChatGPT sign-in comes first, and draws the art whatever keys
    // there are.
    assert_eq!(AiOption::ALL[0], AiOption::Codex);
    let codex = vec![(Key::AgentBackend, "codex"), (Key::ArtBackend, "codex")];
    assert_eq!(AiOption::Codex.use_settings((true, true)), codex);
    assert_eq!(AiOption::ApiKeys.status(None, (false, false)), Some((false, "No key set".into())));
    assert_eq!(AiOption::ApiKeys.status(None, (true, true)), Some((true, "OpenAI and fal.ai key set".into())));
    assert_eq!(AiOption::Codex.status(None, (false, false)), None, "unknown until looked up");
    assert_eq!(AiOption::Claude.status(Some(&report(None)), (false, false)).map(|s| s.0), Some(false));
}

/// Both pages draw in a headless window with nothing looked up, no
/// account and no network.
#[gpui_kit::test]
fn pages_render_without_network(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let dir = tempfile::tempdir().unwrap();
    let mut view = None;
    let window = cx.add_window(|window, cx| {
        let setup = cx.new(|cx| SetupView::new(dir.path(), SetupPage::Ai, cx));
        view = Some(setup.clone());
        gpui_kit::base::Root::new(setup, window, cx)
    });
    let view = view.unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
    for (page, id, button) in [
        (SetupPage::Ai, "setup-check", "setup-use-Codex"),
        (SetupPage::GitHub, "setup-github-sign-in", "setup-github-docs"),
    ] {
        view.update(cx, |view, cx| view.set_page(page, cx));
        cx.update(|window, cx| window.render_frame(cx));
        assert!(shown(cx, id) && shown(cx, button), "{page:?}");
    }
    assert!(shown(cx, "setup-github-share"));
    assert!(!shown(cx, "setup-use-Codex"), "one page at a time");
    assert!(view.read_with(cx, |view, _| view.path().ends_with(TAB_FILE)));
}
