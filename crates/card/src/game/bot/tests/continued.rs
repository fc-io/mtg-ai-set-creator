//! A bot that plays on: the free start of its turn, `continue`, and the
//! bounds that make it hand the table back.
use super::*;

/// A batch that draws, then asks to see the card before going on.
fn draw_on(reason: &str) -> String {
    format!(r#"{{"actions":[{{"do":"draw","count":1}},{{"do":"continue"}}],"reason":"{reason}"}}"#)
}

/// A judge that turns down a batch's first action.
const NOT_FIRST: &str = r#"{"legal":false,"at":0,"rule":"No.","fix":""}"#;

fn input(request: &Request) -> Value {
    serde_json::from_str(&request.input).unwrap()
}

fn hand_ids(request: &Request) -> Vec<u64> {
    let input = input(request);
    input["view"]["sides"][1]["hand_known"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect()
}

#[test]
fn the_start_of_a_bots_turn_untaps_and_draws_without_a_request() {
    // `game()` began Bo's first turn: it goes first, so it only untapped.
    let mut g = game();
    let routine: Vec<&Action> = g.log[g.setup_len()..].iter().map(|e| &e.action).collect();
    assert_eq!(routine, [&Action::UntapAll], "no draw on the first turn of the seat that started");
    let land = hand(&g, 1)[0];
    let (outcome, _) = drive(&g, &[PLAN, &batch(&[play(land), r#"{"do":"turn"}"#.into()]), LEGAL]).unwrap();
    g.record_all(outcome.entries).unwrap();
    g.act(1, Source::Human, Action::Tap { ids: vec![land] }, 0).unwrap();
    // In Ann's turn Bo answers as usual: no start of turn for it there.
    g.act(0, Source::Human, Action::Pass, 0).unwrap();
    let (_, step) = Turn::begin(&g, 1, MODEL).unwrap();
    assert!(matches!(&step, Step::Ask(r) if r.role == Role::Strategist), "{step:?}");
    g.act(0, Source::Human, Action::Turn, 0).unwrap();
    // Bo's turn 3: untap, draw, keep the table, nothing asked.
    let before = g.state().unwrap();
    let top = *before.sides[1].library.last().unwrap();
    let last = g.log.last().unwrap().at;
    let outcome = start(&mut g);
    assert_eq!(actions(&outcome), [&Action::UntapAll, &Action::Draw { count: 1 }]);
    let bot = Source::Llm(MODEL.into());
    assert!(outcome.entries.iter().all(|e| e.seat == 1 && e.source == bot && e.at == last));
    assert_eq!(outcome.entries[1].reason, "", "one reason for the start of the turn");
    let s = g.state().unwrap();
    assert!(!s.objects[land].tapped && s.sides[1].hand.last() == Some(&top));
    // Begun again, it plans the turn, and its tactician sees the drawn
    // card with its ID.
    let (_, asked) = drive(&g, &[PLAN, &batch(&[play(top)]), LEGAL]).unwrap();
    assert_eq!(roles(&asked), [Role::Strategist, Role::Tactician, Role::Judge]);
    assert!(hand_ids(&asked[1]).contains(&(top as u64)));
    let facts = &input(&asked[1])["facts"];
    assert_eq!(
        (facts["active_player_untapped_this_turn"].as_bool(), facts["you"]["drawn_this_turn"].as_u64()),
        (Some(true), Some(1))
    );
}

#[test]
fn a_bot_draws_continues_and_plays_what_it_drew_in_the_same_move() {
    let mut g = game();
    let top = *g.state().unwrap().sides[1].library.last().unwrap();
    let (outcome, asked) = drive(&g, &[PLAN, &draw_on("A card says draw."), LEGAL]).unwrap();
    assert_eq!(roles(&asked), [Role::Strategist, Role::Tactician, Role::Judge]);
    assert_eq!(input(&asked[1])["can_continue"], true);
    assert_eq!(actions(&outcome), [&Action::Draw { count: 1 }], "no pass after continue");
    assert!(!outcome.handed_over);
    assert_eq!(outcome.entries[0].reason, "A card says draw.");
    let s = g.record_all(outcome.entries).unwrap();
    assert_eq!(s.priority, 1, "Bo keeps the table");
    // The next batch: no new plan, and the card it drew has its ID.
    let (outcome, asked) = drive(&g, &[&batch(&[play(top), r#"{"do":"pass"}"#.into()]), LEGAL]).unwrap();
    assert_eq!(roles(&asked), [Role::Tactician, Role::Judge], "one plan a turn");
    assert!(hand_ids(&asked[0]).contains(&(top as u64)));
    assert_eq!(actions(&outcome), [&moved(top), &Action::Pass]);
    assert!(outcome.handed_over);
    let s = g.record_all(outcome.entries).unwrap();
    assert_eq!((s.priority, s.objects[top].zone), (0, Some(Zone::Battlefield)));
}

#[test]
fn a_bot_hands_over_after_its_last_batch_in_a_row_and_a_move_costs_at_most_max_requests() {
    let mut g = game();
    let mut requests = 0;
    // The worst case each time: the judge can't be read, then turns the
    // play down, and the retry passes.
    for batch in 0..MAX_BATCHES {
        let plan = if batch == 0 { vec![PLAN] } else { Vec::new() };
        let draw = draw_on("Dig.");
        let replies: Vec<&str> = plan.into_iter().chain([draw.as_str(), "?", NOT_FIRST, &draw, LEGAL]).collect();
        let (outcome, asked) = drive(&g, &replies).unwrap();
        let last = batch + 1 == MAX_BATCHES;
        let tactician = asked.iter().find(|r| r.role == Role::Tactician).unwrap();
        assert_eq!(input(tactician)["can_continue"], !last, "batch {batch}");
        assert_eq!(outcome.handed_over, last, "batch {batch}");
        let moves: Vec<&Action> = actions(&outcome).into_iter().filter(|a| !a.is_talk()).collect();
        let draw = Action::Draw { count: 1 };
        assert_eq!(moves, if last { vec![&draw, &Action::Pass] } else { vec![&draw] }, "batch {batch}");
        requests += outcome.requests;
        g.record_all(outcome.entries).unwrap();
    }
    assert_eq!(requests, MAX_REQUESTS);
    assert!(cost_note().contains(&format!("at most {MAX_REQUESTS} requests")));
    // Ann passes back: the count starts over.
    g.act(0, Source::Human, Action::Pass, 0).unwrap();
    let (outcome, asked) = drive(&g, &[&draw_on("Again."), LEGAL]).unwrap();
    assert_eq!(input(&asked[0])["can_continue"], true);
    assert!(!outcome.handed_over);
}

#[test]
fn a_batch_that_changes_nothing_or_is_cut_hands_over_after_all() {
    let g = game();
    let say = r#"{"actions":[{"do":"say","text":"Hmm."},{"do":"continue"}],"reason":"Thinking."}"#;
    let (outcome, asked) = drive(&g, &[PLAN, say]).unwrap();
    assert_eq!(roles(&asked), [Role::Strategist, Role::Tactician], "talk needs no judge");
    assert_eq!(actions(&outcome), [&Action::Say { text: "Hmm.".into() }, &Action::Pass]);
    assert!(outcome.handed_over);
    let nothing = r#"{"actions":[],"continue":true}"#;
    let (outcome, _) = drive(&g, &[PLAN, nothing]).unwrap();
    assert_eq!((actions(&outcome), outcome.handed_over), (vec![&Action::Pass], true));
    assert_eq!(outcome.entries[0].reason, "No reason given.", "every batch says where it starts");
    // Two rejections record what came before the first bad action, then pass.
    let draw = draw_on("Dig.");
    let (outcome, _) = drive(&g, &[PLAN, &draw, NOT_FIRST, &draw, NOT_FIRST]).unwrap();
    assert_eq!(actions(&outcome)[0], &Action::Pass);
    assert!(outcome.handed_over);
}

#[test]
fn continue_is_read_leniently_and_only_at_the_end() {
    let g = game();
    let draw = Action::Draw { count: 1 };
    for reply in [
        r#"{"actions":[{"do":"draw"},{"do":" Continue "}],"reason":"Dig."}"#,
        r#"{"actions":[{"do":"draw"}],"continue":true,"reason":"Dig."}"#,
        r#"Here: [{"do":"draw"},"continue"]"#,
    ] {
        let (outcome, _) = drive(&g, &[PLAN, reply, LEGAL]).unwrap();
        assert_eq!((actions(&outcome), outcome.handed_over), (vec![&draw], false), "{reply}");
    }
    // A hand-over wins over continue.
    let both = r#"{"actions":[{"do":"draw"},{"do":"pass"}],"continue":true}"#;
    let (outcome, _) = drive(&g, &[PLAN, both, LEGAL]).unwrap();
    assert_eq!((actions(&outcome), outcome.handed_over), (vec![&draw, &Action::Pass], true));
    // Nothing may follow it: one retry.
    let early = r#"[{"do":"draw"},{"do":"continue"},{"do":"draw"}]"#;
    let (outcome, asked) = drive(&g, &[PLAN, early, &draw_on("Dig."), LEGAL]).unwrap();
    assert_eq!(roles(&asked), [Role::Strategist, Role::Tactician, Role::Tactician, Role::Judge]);
    let retry = input(&asked[2]);
    assert!(retry["objection"]["rule"].as_str().unwrap().contains("Nothing can follow continue"), "{retry}");
    assert!(!outcome.handed_over);
}
