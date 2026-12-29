use super::super::{DraftView, Page, draft};
use super::{demo_models, effort_entries, speed_entries};
use crate::agent::model_options::{self, Speed};
use crate::agent::models::Choice;
use crate::agent::models::Engine;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn the_menus_list_default_and_standard_first_and_tick_the_pick() {
    let available = demo_models();
    let choice = Choice::new(Engine::Codex, "gpt-quick");
    let offer = model_options::offer(&available, &choice);
    let efforts = effort_entries(&choice, &available, &offer, "high");
    let ids: Vec<&str> = efforts.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["", "low", "high"]);
    assert!(efforts[0].label.starts_with("Default: "), "{}", efforts[0].label);
    assert_eq!(efforts.iter().filter(|e| e.checked).map(|e| e.id.as_str()).collect::<Vec<_>>(), ["high"]);
    let speeds = speed_entries(&offer, Speed::Standard);
    assert_eq!(speeds.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["Standard", "Fast"]);
    assert!(speeds[0].checked);
    // Claude's fast mode says it may cost extra, right in the menu.
    let opus = model_options::offer(&available, &Choice::new(Engine::Claude, "claude-opus-5-5"));
    assert_eq!(speed_entries(&opus, Speed::Fast)[1].label, "Fast (may use extra usage credits)");
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    draw(cx);
}

#[gpui_kit::test]
fn new_event_picks_a_thinking_level_and_speed_and_the_draft_keeps_them(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let set = super::super::tests::sample_copy(&["draft-night"]);
    let root = set.path().to_owned();
    let window = cx.add_window(|_, cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root, None, cx));
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    let view = |cx: &mut VisualTestContext, f: &dyn Fn(&mut DraftView)| {
        window.update(cx, |v, _, cx| {
            f(v);
            cx.notify();
        })
    };
    view(cx, &|v| {
        v.navigate(Page::Lobby);
        v.models = Some(demo_models());
        v.set_bots(Some(Choice::new(Engine::Codex, "gpt-quick")));
    })
    .unwrap();
    draw(cx);
    // Untouched: Default and Standard, and the draft says nothing of either.
    let d = window.update(cx, |v, _, _| v.new_draft().unwrap()).unwrap();
    assert_eq!((d.effort.as_deref(), d.speed.as_deref()), (None, None));

    click("bots-thinking", cx);
    assert!(cx.debug_bounds("bots-thinking-medium").is_none(), "gpt-quick has no medium");
    click("bots-thinking-high", cx);
    click("bots-speed", cx);
    click("bots-speed-fast", cx);
    let d = window.update(cx, |v, _, _| v.new_draft().unwrap()).unwrap();
    assert_eq!((d.effort.as_deref(), d.speed.as_deref()), (Some("high"), Some("fast")));
    assert_eq!(d.model_key.as_deref(), Some("codex:gpt-quick"));

    // A model without that level or a faster speed: back to the defaults,
    // and its speed picker doesn't open.
    view(cx, &|v| {
        v.bots = Some(Choice::new(Engine::Codex, "gpt-slow"));
        v.fit_bot_options();
    })
    .unwrap();
    draw(cx);
    let picked = window.update(cx, |v, _, _| (v.bot_effort.clone(), v.bot_speed)).unwrap();
    assert_eq!(picked, (String::new(), Speed::Standard));
    click("bots-speed", cx);
    assert!(cx.debug_bounds("bots-speed-fast").is_none());
    // Non-LLM bots keep neither.
    view(cx, &|v| {
        v.bot_effort = "low".into();
        v.local = true;
    })
    .unwrap();
    let d = window.update(cx, |v, _, _| v.new_draft().unwrap()).unwrap();
    assert_eq!((d.effort, d.speed), (None, None));
}

#[test]
fn a_drafts_file_keeps_the_thinking_level_and_speed_and_older_ones_have_none() {
    let dir = tempfile::tempdir().unwrap();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, Some(5), 15).unwrap();
    let d = draft::Draft {
        id: draft::store::new_id(),
        deal: deal.clone(),
        model: "Codex · gpt-quick".into(),
        model_key: Some("codex:gpt-quick".into()),
        effort: Some("high".into()),
        speed: Some("fast".into()),
        ..Default::default()
    };
    draft::store::save(dir.path(), &d).unwrap();
    let read = draft::store::read(dir.path(), &d.id).unwrap();
    assert_eq!((read.effort.as_deref(), read.speed.as_deref()), (Some("high"), Some("fast")));
    // The defaults write nothing: a file as before there was a choice.
    let plain = draft::Draft { id: draft::store::new_id(), deal, local: true, ..Default::default() };
    draft::store::save(dir.path(), &plain).unwrap();
    let text = std::fs::read_to_string(dir.path().join(format!("drafts/{}.json", plain.id))).unwrap();
    assert!(!text.contains("\"effort\"") && !text.contains("\"speed\""), "{text}");
}
