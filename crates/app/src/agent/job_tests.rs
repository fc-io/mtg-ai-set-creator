use std::path::{Path, PathBuf};

use super::*;

fn reply(remaining: Option<u32>, more: Option<&str>) -> AgentReply {
    AgentReply { remaining, more: more.map(String::from), ..Default::default() }
}

fn update(file: &str, text: &str) -> AgentAction {
    AgentAction::UpdateCard { path: PathBuf::from("/set/card").join(file), text: text.into() }
}

fn items(actions: &[AgentAction]) -> Vec<Done> {
    done_items(actions, Path::new("/set"), "")
}

#[test]
fn a_run_goes_on_while_something_is_left_and_ends_when_nothing_is() {
    let mut job = Job::new("Translate every card".into(), Vec::new(), String::new());
    for (round, left) in [(1, 30), (2, 20), (3, 10)] {
        let new = job.record(items(&[update(&format!("c{round}.toml"), "name = \"X\"\n")]));
        assert_eq!(new, 1);
        assert_eq!(job.answered(new, &reply(Some(left), None), None, 40), Next::Round);
        assert_eq!(job.round, round);
    }
    assert_eq!(job.status(false), "Round 4 · 3 done · about 10 left");
    let new = job.record(items(&[update("c4.toml", "x")]));
    assert_eq!(job.answered(new, &reply(None, None), None, 40), Next::Done);
    // "remaining": 0 ends it too, whatever "more" says.
    let mut job = Job::default();
    assert_eq!(job.answered(1, &reply(Some(0), Some("nothing")), None, 40), Next::Done);
}

#[test]
fn two_rounds_without_a_new_change_stop_the_run() {
    let mut job = Job::default();
    let first = [update("a.toml", "power = \"2\"\n")];
    let new = job.record(items(&first));
    assert_eq!(job.answered(new, &reply(Some(9), None), None, 40), Next::Round);
    // The same change again, alike: no progress; then no actions at all.
    let new = job.record(items(&first));
    assert_eq!(new, 0);
    assert_eq!(job.answered(new, &reply(Some(8), None), None, 40), Next::Round);
    let Next::Stop(note) = job.answered(0, &reply(Some(7), None), None, 40) else { panic!() };
    assert_eq!(note, "Stopped: the last 2 rounds made no progress. Still left: about 7. Continue ▸ to try again.");
    assert_eq!(job.stopped, Some(Stop::Stalled));
    // The same file changed another way is progress.
    let mut job = Job::default();
    job.record(items(&first));
    assert_eq!(job.record(items(&[update("a.toml", "power = \"3\"\n")])), 1);
    assert_eq!(job.count(), 1, "one file, changed twice");
}

#[test]
fn a_remaining_count_that_doesnt_go_down_for_three_rounds_stops_the_run() {
    let mut job = Job::default();
    let mut round = 0;
    let mut answer = |job: &mut Job, left: u32| {
        round += 1;
        let new = job.record(items(&[update(&format!("c{round}.toml"), "x")]));
        job.answered(new, &reply(Some(left), Some(&format!("{left} cards left"))), None, 40)
    };
    assert_eq!(answer(&mut job, 300), Next::Round);
    assert_eq!(answer(&mut job, 290), Next::Round);
    assert_eq!(answer(&mut job, 295), Next::Round, "up once");
    assert_eq!(answer(&mut job, 290), Next::Round, "level twice");
    let Next::Stop(note) = answer(&mut job, 291) else { panic!() };
    assert_eq!(
        note,
        "Stopped: what is left hasn't gone down in 3 rounds. Still left: 291 cards left. Continue ▸ to try again."
    );
}

#[test]
fn the_round_limit_counts_from_the_start_or_the_last_continue() {
    let mut job = Job::default();
    for round in 1..=3 {
        let new = job.record(items(&[update(&format!("c{round}.toml"), "x")]));
        let next = job.answered(new, &reply(Some(100 - round), None), None, 3);
        match round {
            3 => assert_eq!(
                next,
                Next::Stop(
                    "Stopped after 3 rounds, the limit (Settings ▸ Agent ▸ Rounds per run). Still left: about 97. \
                     Continue ▸ to go on."
                        .into()
                )
            ),
            _ => assert_eq!(next, Next::Round),
        }
    }
    job.resume();
    assert_eq!((job.stopped, job.stint), (None, 3));
    let new = job.record(items(&[update("c4.toml", "x")]));
    assert_eq!(job.answered(new, &reply(Some(96), None), None, 3), Next::Round, "round 4 is the stint's first");
}

#[test]
fn a_cut_off_answer_is_tried_again_with_half_the_batch_three_times_at_most() {
    let mut job = Job::default();
    assert_eq!(job.cut_off(24), Next::Round);
    assert_eq!((job.batch, job.round), (Some(12), 0), "not counted as a round");
    assert_eq!(job.status(false), "Round 1 (again, at most 12 items)");
    assert_eq!(job.cut_off(12), Next::Round);
    assert_eq!(job.batch, Some(6));
    let Next::Stop(note) = job.cut_off(6) else { panic!() };
    assert!(note.starts_with("Stopped: the last 3 answers were cut off, even with smaller batches."), "{note}");
    // A whole answer in between starts the count again, and keeps the batch.
    let mut job = Job::default();
    job.cut_off(0);
    assert_eq!(job.batch, Some(CUT_OFF_BATCH), "nothing to go by: a batch of ten");
    job.cut_off(0);
    let new = job.record(items(&[update("a.toml", "x")]));
    assert_eq!(job.answered(new, &reply(Some(5), None), None, 40), Next::Round);
    assert_eq!((job.cut_offs, job.batch, job.was_cut), (0, Some(5), false));
    // Over the cap: its first 200 were made; the next round asks for half.
    let new = job.record(items(&[update("b.toml", "x")]));
    assert_eq!(
        job.answered(new, &reply(None, None), Some(230), 40),
        Next::Round,
        "goes on though nothing is said left"
    );
    assert_eq!((job.batch, job.was_cut), (Some(2), true));
}

fn bad(kept: usize) -> BadJson {
    BadJson { error: "expected `,` or `}` at line 17 column 67".into(), near: "x".into(), kept }
}

#[test]
fn an_invalid_answer_is_tried_again_saying_where_it_broke_three_times_at_most() {
    let mut job = Job::default();
    job.answered(1, &reply(Some(60), Some("60 more creatures")), None, 40);
    assert_eq!(job.bad_answer(&bad(0)), Next::Round);
    assert_eq!((job.round, job.bad_answers, job.bad_json.clone()), (1, 1, Some(bad(0))), "not counted as a round");
    assert_eq!(job.status(false), "Round 2 (after an answer that wasn't valid JSON) · about 60 left");
    assert_eq!(job.bad_answer(&bad(0)), Next::Round);
    let Next::Stop(note) = job.bad_answer(&bad(0)) else { panic!() };
    assert_eq!(
        note,
        "Stopped: the last 3 answers' actions weren't valid JSON, so nothing came of them. Still left: 60 more \
         creatures. Continue ▸ to try again."
    );
    assert_eq!(job.stopped, Some(Stop::BadJson));
    // Continue starts the count again; the next round still says where it broke.
    job.resume();
    assert_eq!((job.bad_answers, job.bad_json.is_some()), (0, true));
    // A whole answer clears it.
    job.answered(1, &reply(Some(50), None), None, 40);
    assert_eq!((job.bad_answers, job.bad_json.clone()), (0, None));
}

#[test]
fn an_answer_that_broke_after_some_actions_goes_on_without_its_count() {
    let mut job = Job::default();
    job.answered(1, &reply(Some(60), Some("60 more creatures")), None, 40);
    // It says nothing is left, after the break: not believed.
    let broken = AgentReply { remaining: Some(0), bad_json: Some(bad(41)), ..Default::default() };
    assert_eq!(job.answered(41, &broken, None, 40), Next::Round);
    assert_eq!((job.remaining, job.more.as_deref()), (Some(60), Some("60 more creatures")), "the count before");
    assert_eq!((job.round, job.bad_answers, job.flat), (2, 0, 0), "progress: a round, and no strike");
    assert_eq!(job.status(false), "Round 3 (after an answer that wasn't valid JSON) · about 60 left");
    // Broken with nothing new: a strike, and no progress.
    let none = AgentReply { bad_json: Some(bad(41)), ..Default::default() };
    assert_eq!(job.answered(0, &none, None, 40), Next::Round);
    assert_eq!((job.bad_answers, job.stalled), (1, 1));
    // Saved and read back with the chat.
    let back: Job = serde_json::from_str(&serde_json::to_string(&job).unwrap()).unwrap();
    assert_eq!((back.bad_answers, back.bad_json), (1, Some(bad(41))));
}

#[test]
fn a_failed_round_is_tried_again_once() {
    let mut job = Job::default();
    assert_eq!(job.failed(), Next::Round);
    assert_eq!(job.status(false), "Round 1 (trying again after an error)");
    assert_eq!(job.failed(), Next::Stop("Stopped: the round failed twice. Continue ▸ to try again.".into()));
    assert_eq!(job.stopped, Some(Stop::Failed));
    // A round that answers clears it for the next.
    let mut job = Job::default();
    job.failed();
    job.answered(1, &reply(Some(3), None), None, 40);
    assert_eq!(job.failed(), Next::Round);
}

#[test]
fn what_was_done_stays_short_however_big_the_run() {
    let mut job = Job::default();
    let updates: Vec<AgentAction> =
        (0..380).map(|i| update(&format!("c{i:03}.toml"), &format!("name = \"Card {i}\"\n"))).collect();
    job.record(items(&updates));
    let lore = AgentAction::WriteLore { path: "/set/lore/world.md".into(), text: "# World\n".into() };
    job.record(items(&[lore]));
    let note = job.done_note(|done| (done.file == "card/c379.toml").then_some("waiting for review"));
    let lines: Vec<&str> = note.lines().collect();
    assert_eq!(lines[0], "Done for it so far (381: 380 cards changed, 1 lore page); the last 50, after 331 more:");
    assert_eq!(lines.len(), 1 + DONE_LISTED);
    assert_eq!(lines[49], "- Card 379 (card/c379.toml): card changed, waiting for review");
    assert_eq!(lines[50], "- lore/world.md: lore page");
    assert!(note.chars().count() < 4_000, "{} characters", note.chars().count());
    assert_eq!(Job::default().done_note(|_| None), "Nothing was made for it yet.");

    // The record itself is capped.
    let more: Vec<AgentAction> = (0..DONE_KEPT).map(|i| update(&format!("x{i}.toml"), "x")).collect();
    job.record(items(&more));
    assert_eq!(job.done.len(), DONE_KEPT);
    assert_eq!(job.count(), DONE_KEPT + 381);
}

#[test]
fn new_cards_are_recorded_by_the_file_they_get() {
    let card = card::Card::named("Ember Hound");
    let actions = [
        AgentAction::CreateCard { card: card.clone(), art: Vec::new(), folder: String::new() },
        AgentAction::CreateCard { card, art: vec![1], folder: "red".into() },
        AgentAction::Open(PathBuf::from("/set/card/x.toml")),
    ];
    let done = done_items(&actions, Path::new("/set"), "blue");
    let files: Vec<&str> = done.iter().map(|done| done.file.as_str()).collect();
    assert_eq!(files, ["card/blue/ember_hound.toml", "card/red/ember_hound.toml"]);
    assert_eq!(done[0].name, "Ember Hound");
}

#[test]
fn a_job_round_trips_through_json_without_its_moment() {
    let mut job = Job::new("Translate".into(), vec!["card/a.toml".into()], "red".into());
    job.record(items(&[update("a.toml", "x")]));
    job.answered(1, &reply(Some(3), Some("3 cards left")), None, 40);
    job.stopped = Some(Stop::Interrupted);
    let text = serde_json::to_string(&job).unwrap();
    let back: Job = serde_json::from_str(&text).unwrap();
    assert_eq!(back.started, None);
    assert_eq!(Job { started: None, ..job }, back);
    assert!(text.contains("\"stopped\":\"interrupted\""), "{text}");
}
