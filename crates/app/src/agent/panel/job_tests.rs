//! Big jobs in the panel ([`super::rounds`]), with the scripted stub
//! ([`crate::agent::stub_script`]): rounds until done, the safeguards,
//! Continue, each round written as it comes and a run interrupted by
//! quitting.

use std::path::Path;
use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::tests::{panel_with, send, texts, titles};
use crate::agent::job::{self, Stop};
use crate::agent::review::ReviewStatus;
use crate::agent::stub_script::{ScriptStub, Step};
use crate::agent::{prompt, threads};

/// The panel with `script`, in a set with a card folder, its rounds
/// capped at `limit`.
fn job_panel<'a>(
    script: &Arc<ScriptStub>,
    root: &Path,
    limit: u32,
    cx: &'a mut TestAppContext,
) -> (Entity<AgentPanel>, &'a mut VisualTestContext) {
    std::fs::create_dir_all(root.join("card")).unwrap();
    let (panel, cx) = panel_with(script.clone(), root, cx);
    panel.update(cx, |panel, _| panel.round_limit = Some(limit));
    (panel, cx)
}

fn job(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Option<job::Job> {
    panel.read_with(cx, |panel, _| panel.chat.job.clone())
}

/// Whether the element `id` is drawn.
fn shows(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| window.try_find(id).is_some())
}

fn click_continue(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.click("agent-job-continue", cx));
}

/// Every review item's status in the chat, message by message.
fn statuses(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<Vec<ReviewStatus>> {
    panel.read_with(cx, |panel, _| {
        let messages = panel.chat.messages.iter().filter(|message| !message.review.is_empty());
        messages.map(|message| message.review.iter().map(|item| item.status).collect()).collect()
    })
}

/// The titles of every answer's changes in the chat, in order.
fn all_titles(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| {
        panel.chat.messages.iter().flat_map(|message| &message.review).map(|item| item.title.clone()).collect()
    })
}

fn cards(from: usize, to: usize) -> Vec<String> {
    (from..=to).map(|i| format!("Test Card {i}")).collect()
}

#[gpui_kit::test]
fn a_twelve_round_job_runs_to_the_end_by_itself(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(ScriptStub::new(120, [Step::Cards(10); 12]));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    let id = send(&panel, "Translate all 120 cards to Swedish", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 12, "the request and 11 rounds, without a word from the user");
    // An answer a round, each written; no note.
    assert_eq!(all_titles(&panel, cx), cards(1, 120));
    assert_eq!(texts(&panel, cx).len(), 13);
    assert!(statuses(&panel, cx).concat().iter().all(|status| *status == ReviewStatus::Accepted));
    assert!(job(&panel, cx).is_none(), "done");
    assert!(!shows("agent-job", cx));
    // Each round carries the request, what is left and what was done,
    // and stays short however far the run is.
    let last = &got[11];
    assert!(last.contains("What is left, as your last answer said: 10 more test cards: Test Card 111 to"));
    assert!(last.contains("Done for it so far (110: 110 new cards); the last 50, after 60 more:"), "{last}");
    assert!(last.contains("- Test Card 110 (card/test_card_110.toml): new card, applied"), "{last}");
    assert!(!last.contains("Test Card 60 (card"), "only the last 50 are named");
    assert!(last.ends_with("The user's request, in full:\nTranslate all 120 cards to Swedish\n"), "{last}");
    assert!(last.len() < got[6].len() + 200, "round 12's message is no longer than round 7's");
    assert_eq!(threads::load(dir.path(), &id).unwrap().job, None);
}

#[gpui_kit::test]
fn two_rounds_without_progress_stop_the_run_and_continue_goes_on(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::Again, Step::Nothing, Step::Cards(10), Step::Cards(10)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    let id = send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    assert_eq!(script.got().len(), 3, "the same cards again, then nothing: stopped");
    assert_eq!(
        texts(&panel, cx).last().unwrap(),
        "Stopped: the last 2 rounds made no progress. Still left: 20 more test cards: Test Card 11 to Test Card 30. \
         Continue ▸ to try again."
    );
    assert_eq!(job(&panel, cx).unwrap().stopped, Some(Stop::Stalled));
    assert_eq!(threads::load(dir.path(), &id).unwrap().job.unwrap().stopped, Some(Stop::Stalled), "saved");
    assert!(shows("agent-job-continue", cx));

    click_continue(cx);
    cx.run_until_parked();
    assert_eq!(script.got().len(), 5);
    assert!(job(&panel, cx).is_none(), "done");
    assert!(!shows("agent-job-continue", cx));
    let titles = all_titles(&panel, cx);
    assert_eq!(titles[20..], cards(11, 30)[..], "the rest after the ten sent twice");
}

#[gpui_kit::test]
fn a_cut_off_answer_is_tried_again_with_a_smaller_batch(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::CutOff, Step::Cards(12), Step::Cards(12)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 4, "the cut-off round again, then the last");
    assert!(got[2].contains("Your last answer was cut off"), "{}", got[2]);
    assert!(got[2].contains(&format!("{}10 items this round.", prompt::FOLLOW_UP_AT_MOST)), "{}", got[2]);
    assert!(got[3].contains("Do at most 10 items a round (bigger answers were cut off)."), "{}", got[3]);
    // Not a failed round: no error, no note, all 30 made, an answer a round.
    assert_eq!(texts(&panel, cx).len(), 4, "{:?}", texts(&panel, cx));
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
    assert!(job(&panel, cx).is_none());
}

#[gpui_kit::test]
fn three_cut_off_answers_in_a_row_stop_the_run(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::CutOff, Step::CutOff, Step::CutOff, Step::Cards(20)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 4);
    assert!(got[3].contains("Do at most 5 items this round."), "halved again: {}", got[3]);
    let texts = texts(&panel, cx);
    assert!(texts[texts.len() - 2].starts_with("The agent's answer looks cut off"), "{texts:?}");
    assert!(texts.last().unwrap().starts_with("Stopped: the last 3 answers were cut off, even with smaller batches."));
    assert_eq!(job(&panel, cx).unwrap().stopped, Some(Stop::CutOff));
    click_continue(cx);
    cx.run_until_parked();
    let got = script.got();
    assert!(got[4].contains("Do at most 5 items this round."), "the smaller batch stays: {}", got[4]);
    assert!(got[5].contains("Do at most 5 items a round"), "{}", got[5]);
    assert!(job(&panel, cx).is_none(), "5 a round to the end");
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
}

/// The answers kept in the set because their actions didn't parse.
fn failed_answers(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(crate::agent::failed::dir(root)) else { return Vec::new() };
    entries.map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap()).collect()
}

#[gpui_kit::test]
fn an_answer_whose_json_breaks_keeps_what_came_before_and_the_next_round_asks_for_the_rest(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::Broken(5), Step::Cards(15)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 3, "the broken answer's \"remaining\": 0 isn't believed");
    assert!(got[2].contains(prompt::FOLLOW_UP_BAD_JSON), "{}", got[2]);
    assert!(got[2].contains("(expected `,` or `}` at line 7 column "), "{}", got[2]);
    assert!(got[2].contains("Only its first 5 actions, before the break, were read"), "{}", got[2]);
    assert!(got[2].contains("escape every \" as \\\""), "{}", got[2]);
    assert!(got[2].contains("What was left before your last answer: 20 more test cards"), "the count before it");
    assert!(got[2].contains("- Test Card 15 (card/test_card_15.toml): new card"), "{}", got[2]);
    // The five, then the rest: all 30.
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
    assert!(job(&panel, cx).is_none(), "done");
    let texts = texts(&panel, cx);
    let error = texts.iter().find(|text| text.starts_with("The agent's actions aren't valid JSON")).expect("shown");
    assert!(error.contains("Only the 5 before the break were read; action 6"), "{error}");
    assert!(error.contains("The whole answer is kept in .mtg/agent/failed/"), "{error}");
    let [kept] = failed_answers(dir.path()).try_into().unwrap();
    assert!(kept.starts_with("All 30 have a card now.\n```actions\n"), "{kept}");
}

#[gpui_kit::test]
fn an_invalid_answer_is_asked_again_and_three_in_a_row_stop_the_run(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::Broken(0), Step::Broken(0), Step::Broken(0), Step::Cards(20)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 4, "asked again twice, then stopped");
    assert!(got[2].contains("None of its actions were made: do them again."), "{}", got[2]);
    let texts = texts(&panel, cx);
    let errors: Vec<&String> = texts.iter().filter(|text| text.starts_with("The agent's actions aren't")).collect();
    assert_eq!(errors.len(), 3, "{texts:?}");
    assert!(errors[0].ends_with(". Asking the agent again."), "{}", errors[0]);
    assert!(!errors[2].contains("Asking the agent again"), "{}", errors[2]);
    assert_eq!(
        texts.last().unwrap(),
        "Stopped: the last 3 answers' actions weren't valid JSON, so nothing came of them. Still left: 20 more test \
         cards: Test Card 11 to Test Card 30. Continue ▸ to try again."
    );
    let stopped = job(&panel, cx).unwrap();
    assert_eq!((stopped.stopped, stopped.round), (Some(Stop::BadJson), 1), "the retries aren't rounds");
    assert_eq!(failed_answers(dir.path()).len(), 3);

    click_continue(cx);
    cx.run_until_parked();
    let got = script.got();
    assert!(got[4].contains(prompt::FOLLOW_UP_BAD_JSON), "Continue says it too: {}", got[4]);
    assert!(job(&panel, cx).is_none(), "done");
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
}

#[gpui_kit::test]
fn a_single_request_whose_json_breaks_is_asked_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(ScriptStub::new(1, [Step::Broken(0), Step::Cards(1)]));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make a card", cx);
    cx.run_until_parked();

    let got = script.got();
    assert_eq!(got.len(), 2);
    assert!(got[1].starts_with(prompt::FOLLOW_UP_REQUEST) && got[1].contains(prompt::FOLLOW_UP_BAD_JSON));
    assert!(got[1].ends_with("The user's request, in full:\nMake a card\n"), "{}", got[1]);
    let texts = texts(&panel, cx);
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert!(texts[1].starts_with("The agent's actions aren't valid JSON, so none were made: expected `,` or `}`"));
    assert_eq!(texts[2], "Made Test Card 1 to Test Card 1 (I'm the stub agent).");
    assert!(job(&panel, cx).is_none());
}

#[gpui_kit::test]
fn the_round_limit_stops_a_run_and_continue_gives_it_as_many_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(ScriptStub::new(100, [Step::Cards(10); 10]));
    let (panel, cx) = job_panel(&script, dir.path(), 3, cx);
    send(&panel, "Make 100 cards", cx);
    cx.run_until_parked();

    assert_eq!(script.got().len(), 3);
    assert_eq!(
        texts(&panel, cx).last().unwrap(),
        "Stopped after 3 rounds, the limit (Settings ▸ Agent ▸ Rounds per run). Still left: 70 more test cards: \
         Test Card 31 to Test Card 100. Continue ▸ to go on."
    );
    assert_eq!(job(&panel, cx).unwrap().status(true), "Round 3 · 30 done · about 70 left");
    click_continue(cx);
    cx.run_until_parked();
    assert_eq!(script.got().len(), 6, "three more rounds");
    assert!(texts(&panel, cx).last().unwrap().starts_with("Stopped after 3 rounds"));
    assert_eq!(job(&panel, cx).unwrap().round, 6);
}

#[gpui_kit::test]
fn each_round_is_applied_as_it_comes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::Pause, Step::Cards(10), Step::Cards(10)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();
    assert_eq!(statuses(&panel, cx), [vec![ReviewStatus::Accepted; 10]], "round 2 waits; round 1's written");
    // No switch to turn it off.
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!shows("agent-job-apply", cx));
    script.go_on();
    cx.run_until_parked();
    assert_eq!(script.got().len(), 3);
    // Each round an answer of its own, written, with its own Undo.
    assert_eq!(statuses(&panel, cx), vec![vec![ReviewStatus::Accepted; 10]; 3]);
    assert_eq!(titles(&panel, 3, cx), cards(11, 20));
    assert_eq!(titles(&panel, 4, cx), cards(21, 30));
    assert!(job(&panel, cx).is_none());
    panel.read_with(cx, |panel, _| assert!(panel.chat.applying.is_none() && panel.chat.deferred.is_none()));
}

#[gpui_kit::test]
fn a_run_interrupted_by_quitting_goes_on_after_a_reload(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let steps = [Step::Cards(10), Step::Pause, Step::Cards(10), Step::Cards(10)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, &root, 40, cx);
    let id = send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();
    // While round 2 runs, the chat's file has the job, not stopped: had
    // the app crashed, it would read as interrupted.
    let saved = threads::load(&root, &id).unwrap().job.unwrap();
    assert_eq!((saved.round, saved.stopped), (1, None));

    // Quitting (or switching sets) stops every answer; then the set is
    // opened again and its chat read from its file.
    panel.update(cx, |panel, cx| panel.set_project(other.path().to_path_buf(), cx));
    panel.update(cx, |panel, cx| panel.set_project(root.clone(), cx));
    cx.run_until_parked();
    assert_eq!(
        texts(&panel, cx),
        ["Make 30 cards", "Made Test Card 1 to Test Card 10 (I'm the stub agent).", "Stopped."]
    );
    assert_eq!(job(&panel, cx).unwrap().stopped, Some(Stop::Interrupted));
    cx.update(|window, cx| window.render_frame(cx));
    assert!(shows("agent-job-continue", cx));

    click_continue(cx);
    cx.run_until_parked();
    let got = script.got();
    assert_eq!(got.len(), 4, "round 2 again, and round 3");
    assert!(got[2].contains("Done for it so far (10: 10 new cards):"), "{}", got[2]);
    assert!(got[2].contains("- Test Card 10 (card/test_card_10.toml): new card, applied"), "{}", got[2]);
    assert!(got[2].contains("What is left, as your last answer said: 20 more test cards: Test Card 11"));
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
    assert!(job(&panel, cx).is_none());
}

#[gpui_kit::test]
fn a_failed_round_is_tried_again_once_then_stops_with_continue(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let steps = [Step::Cards(10), Step::Fail, Step::Cards(10), Step::Fail, Step::Fail, Step::Cards(10)];
    let script = Arc::new(ScriptStub::new(30, steps));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();

    // Round 2 failed: tried again after a short wait, without a message.
    assert_eq!(script.got().len(), 2);
    panel.read_with(cx, |panel, _| {
        let run = panel.chat.run.as_ref().expect("waiting to try again");
        assert_eq!(run.round.as_deref(), Some("Round 2 (trying again after an error) · 10 done · about 20 left"));
    });
    cx.executor().advance_clock(job::RETRY_WAIT);
    cx.run_until_parked();
    // It worked; round 3 failed twice: the error, a note, Continue.
    assert_eq!(script.got().len(), 4);
    cx.executor().advance_clock(job::RETRY_WAIT);
    cx.run_until_parked();
    assert_eq!(script.got().len(), 5);
    let texts = texts(&panel, cx);
    assert_eq!(texts[texts.len() - 2], "The agent failed: the stub failed on purpose");
    assert_eq!(
        texts.last().unwrap(),
        "Stopped: the round failed twice. Still left: 10 more test cards: Test Card 21 to Test Card 30. Continue ▸ \
         to try again."
    );
    assert_eq!(job(&panel, cx).unwrap().stopped, Some(Stop::Failed));
    click_continue(cx);
    cx.run_until_parked();
    assert_eq!(script.got().len(), 6);
    assert!(job(&panel, cx).is_none());
    assert_eq!(all_titles(&panel, cx), cards(1, 30));
}

#[gpui_kit::test]
fn a_message_of_the_users_own_ends_a_stopped_runs_continue(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(ScriptStub::new(30, [Step::Cards(10), Step::Nothing, Step::Nothing]));
    let (panel, cx) = job_panel(&script, dir.path(), 40, cx);
    send(&panel, "Make 30 cards", cx);
    cx.run_until_parked();
    assert!(shows("agent-job-continue", cx));
    panel.update_in(cx, |panel, window, cx| {
        panel.composer.update(cx, |composer, cx| composer.set_value("Something else", window, cx));
        panel.send(window, cx);
    });
    assert!(job(&panel, cx).is_none());
    cx.run_until_parked();
    assert!(!shows("agent-job-continue", cx));
}
