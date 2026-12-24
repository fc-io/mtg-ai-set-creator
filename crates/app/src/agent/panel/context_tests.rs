//! The context inspector under an answer (`context.rs`).

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::context::{headline, rows, status, thousands};
use super::tests::{panel_with, send, texts};
use crate::agent::prompt::{Plan, Priority, Section};
use crate::agent::prompt_parts::Trimmed;

fn click(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn context_under_an_answer_opens_what_its_request_carried(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let (panel, cx) = panel_with(Arc::new(crate::agent::stub::StubBackend), dir.path(), cx);
    send(&panel, "help", cx);
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx).len(), 2, "the message and its answer");
    let answer = panel.read_with(cx, |panel, _| panel.chat.messages.len() - 1);
    let plan = panel.read_with(cx, |panel, _| panel.chat.messages[answer].plan.clone()).expect("the answer's plan");
    assert_eq!(plan.kind, "general");
    assert!(plan.sections.iter().any(|section| section.key == "set" && !section.text.is_empty()));
    // The user's message has none.
    panel.read_with(cx, |panel, _| assert!(panel.chat.messages[answer - 1].plan.is_none()));

    // Shut at first; a click opens it, a row opens its part's text.
    let open = |key: &str, cx: &mut VisualTestContext| panel.read_with(cx, |panel, _| panel.open_diffs.contains(key));
    assert!(!open(&format!("context:{answer}"), cx));
    click(("context-toggle", answer), cx);
    assert!(open(&format!("context:{answer}"), cx));
    let set_row = super::context::rows(&plan).iter().position(|section| section.key == "set").unwrap();
    let drawn = cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(("context-row", answer * 100 + set_row)).is_some()
    });
    assert!(drawn, "its rows are drawn");
    click(("context-row", answer * 100 + set_row), cx);
    assert!(open(&format!("context:{answer}:set"), cx));
    // Again: shut.
    click(("context-toggle", answer), cx);
    assert!(!open(&format!("context:{answer}"), cx));
}

fn plan() -> Plan {
    let mut cards = Section::new("cards", "The card list", "x".repeat(10)).priority(Priority::SetMap);
    cards.trimmed = Some(Trimmed { from: 30_255, left_out: false });
    let mut facts = Section::new("facts", "The set's facts", String::new()).priority(Priority::SetFacts);
    facts.skip("translate");
    let mut set = Section::new("set", "set.toml", "y".repeat(5));
    set.unchanged = true;
    Plan {
        sections: vec![set, facts, cards, Section::new("print", "The print runs", String::new())],
        request_chars: 100,
        budget: 142_000,
        kind: "translate",
        effort: Some("high"),
        resumed: false,
    }
}

#[test]
fn the_inspector_says_the_size_kind_and_what_became_of_each_part() {
    let plan = plan();
    assert_eq!(headline(&plan), "115 of 142,000 characters (about 28 tokens) · translate · effort high unless picked");
    let rows = rows(&plan);
    assert_eq!(rows.iter().map(|s| s.key).collect::<Vec<_>>(), ["set", "facts", "cards"], "empty parts aren't rows");
    assert_eq!(
        rows.iter().map(|s| status(s)).collect::<Vec<_>>(),
        ["unchanged: sent as one line", "skipped for translate", "smaller to fit (was 30,255)"]
    );
    assert_eq!(thousands(1_234_567), "1,234,567");
    assert_eq!(thousands(999), "999");
}
