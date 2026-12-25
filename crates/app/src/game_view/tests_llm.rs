//! The LLM opponent, the judge, the coach and the review, against a
//! scripted transport: no test ever reaches a provider.
use super::object::is_land;
use super::scripted::Scripted;
use super::tests::sample_copy;
use super::*;
use card::game::bot::Role;
use gpui_kit::{Modifiers, TestAppContext};
use std::path::Path;
use std::rc::Rc;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

pub(super) const MODEL: &str = "test-model";
pub(super) const PLAN: &str = r#"{"plan":"Play a land each turn and attack."}"#;
const LEGAL: &str = r#"{"legal":true,"at":null,"rule":"Fine.","fix":""}"#;
/// The bot's whole move: untap and end its turn.
const MOVE: &str = r#"{"actions":[{"do":"untap_all"},{"do":"turn"}],"reason":"Nothing to play yet."}"#;

pub(super) fn game_with(
    cx: &mut TestAppContext,
    root: &Path,
    who: [Who; SEATS],
    first: usize,
    t: &Rc<Scripted>,
) -> Entity<GameView> {
    let view = cx.new(|cx| GameView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.setup.who = who;
        v.setup.first = Some(first);
        v.start(cx).unwrap();
    });
    view
}

/// Let timers and replies run.
pub(super) fn settle(cx: &mut TestAppContext) {
    for _ in 0..12 {
        cx.executor().advance_clock(jobs::STEP);
        cx.run_until_parked();
    }
}

/// Let timers run until `n` requests have gone out: the bot's free
/// untap and draw come first, a step apart.
pub(super) fn until_asked(cx: &mut TestAppContext, t: &Scripted, n: usize) {
    for _ in 0..12 {
        cx.run_until_parked();
        if t.roles().len() >= n {
            return;
        }
        cx.executor().advance_clock(jobs::STEP);
    }
    panic!("only {:?} were asked", t.roles());
}

fn llm_entries(v: &GameView) -> Vec<Entry> {
    let game = v.game.as_ref().unwrap();
    game.log.iter().filter(|e| e.source == Source::Llm(MODEL.into()) && !e.action.is_talk()).cloned().collect()
}

fn on_disk(v: &GameView, root: &Path) -> Game {
    store::read(root, &v.game.as_ref().unwrap().id).unwrap()
}

#[gpui_kit::test]
fn an_llm_seat_plays_its_move_end_to_end_and_saves_it_as_its_own(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    for reply in [PLAN, MOVE, LEGAL] {
        t.reply(reply);
    }
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    view.update(cx, |v, _| assert!(v.busy, "a new game's opponent starts at once: its cost was shown"));
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Strategist, Role::Tactician, Role::Judge]);
        assert!(v.ai.failure.is_none(), "{:?}", v.ai.failure);
        let moves: Vec<Action> = llm_entries(v).into_iter().map(|e| e.action).collect();
        // The untap at the start of its turn is a free batch of its own.
        assert_eq!(moves, [Action::UntapAll, Action::UntapAll, Action::Turn]);
        assert!(llm_entries(v).iter().all(|e| e.seat == 1));
        assert_eq!(on_disk(v, dir.path()), *v.game.as_ref().unwrap());
        assert_eq!((v.state.active, v.state.priority), (0, 0));
        assert_eq!(v.prefs.requests, 3);
        assert_eq!(prefs::load(dir.path(), &v.game.as_ref().unwrap().id).requests, 3, "the count is remembered");
        assert!(!v.busy);
    });
}

#[gpui_kit::test]
fn a_takeback_while_the_opponent_thinks_records_nothing_of_its_reply(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    let held = t.hold();
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 0, &t);
    view.update(cx, |v, cx| {
        assert!(v.table_key("enter", None, Modifiers::default(), cx));
        assert!(v.busy);
    });
    until_asked(cx, &t, 1);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles(), [Role::Strategist]);
        assert!(v.ai.thinking.is_some());
        assert!(v.opponent_status(false).unwrap().starts_with("Opponent is thinking · strategist"));
        // Chat changes nothing on the table: the opponent thinks on.
        v.act(Action::Say { text: "Take your time.".into() }, cx).unwrap();
        assert!(v.busy);
        v.undo(cx).unwrap();
        assert!(!v.busy);
        assert_eq!(v.state.priority, 0);
    });
    held.send(Ok(PLAN.into())).ok();
    settle(cx);
    view.update(cx, |v, _| {
        assert!(
            llm_entries(v).iter().all(|e| !game::live(&v.game.as_ref().unwrap().log)
                [v.game.as_ref().unwrap().log.iter().position(|x| x == e).unwrap()]),
            "only the free untap and draw, taken back with the turn"
        );
        assert!(
            v.game.as_ref().unwrap().log.iter().all(|e| e.strategy.is_empty()),
            "nothing of the dropped reply was recorded"
        );
        assert_eq!(t.roles().len(), 1, "and nothing more was sent");
        assert_eq!(v.prefs.requests, 1);
    });
}

#[gpui_kit::test]
fn a_failure_waits_for_retry_or_the_non_llm_bot_and_neither_happens_by_itself(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    t.fail("The AI CLI isn't installed.");
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    settle(cx);
    view.update(cx, |v, cx| {
        assert!(v.ai.failure.as_ref().unwrap().contains("isn't installed"));
        assert!(!v.busy);
        // A person's move doesn't retry while the opponent holds priority.
        v.act(Action::Life { seat: 0, delta: -1 }, cx).unwrap();
        assert!(v.ai.failure.is_some());
    });
    settle(cx);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), 1, "never retried by itself");
        for reply in [PLAN, MOVE, LEGAL] {
            t.reply(reply);
        }
        v.resume_llm(cx);
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles().len(), 4);
        assert_eq!(llm_entries(v).len(), 3);
        assert!(v.ai.failure.is_none());
    });

    // The Non-LLM bot takes one move instead, recorded as its own.
    let t = Rc::new(Scripted::new(MODEL));
    t.fail("Timed out.");
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    settle(cx);
    view.update(cx, |v, cx| {
        assert!(v.ai.failure.is_some());
        v.local_move(cx).unwrap();
        assert!(v.ai.failure.is_none());
    });
    settle(cx);
    view.update(cx, |v, _| {
        let game = v.game.as_ref().unwrap();
        assert!(game.log.iter().any(|e| e.seat == 1 && e.source == Source::Local));
        assert_eq!(llm_entries(v).len(), 1, "only its free untap");
        assert_eq!(t.roles().len(), 1);
        assert_eq!(v.state.priority, 0, "the Non-LLM bot handed over");
    });
}

#[gpui_kit::test]
fn a_reopened_game_sends_nothing_until_resume_and_pause_keeps_the_move(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::new(MODEL));
    let _held = t.hold();
    let view = game_with(cx, root, [Who::You, Who::Llm], 1, &t);
    until_asked(cx, &t, 1);
    let id = view.update(cx, |v, _| {
        assert_eq!(t.roles().len(), 1);
        v.show_home();
        v.games[0].id.clone()
    });
    let t = Rc::new(Scripted::new(MODEL));
    view.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.open(store::read(root, &id).unwrap(), cx).unwrap();
        assert!(v.ai.held);
        assert_eq!(v.opponent_status(false).as_deref(), Some("Opponent is paused"));
    });
    settle(cx);
    let held = view.update(cx, |v, cx| {
        assert!(t.roles().is_empty(), "a reopened game waits for Resume");
        let held = t.hold();
        v.resume_llm(cx);
        held
    });
    until_asked(cx, &t, 1);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Strategist]);
        v.pause_llm();
        assert!(v.ai.pausing);
        assert_eq!(v.opponent_status(false).as_deref(), Some("Pausing after this reply…"));
    });
    held.send(Ok(PLAN.into())).ok();
    settle(cx);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), 1, "Pause stops after the reply in flight");
        assert!(v.ai.held && !v.busy);
        t.reply(MOVE);
        t.reply(LEGAL);
        v.resume_llm(cx);
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Strategist, Role::Tactician, Role::Judge], "the plan wasn't asked for again");
        assert_eq!(llm_entries(v).len(), 3);
        assert_eq!(llm_entries(v)[1].strategy, "Play a land each turn and attack.");
    });
}

#[gpui_kit::test]
fn a_batch_that_keeps_the_table_is_followed_by_another(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    let look = r#"{"actions":[{"do":"roll","sides":6},{"do":"continue"}],"reason":"See the roll first."}"#;
    for reply in [PLAN, look, LEGAL, MOVE, LEGAL] {
        t.reply(reply);
    }
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Strategist, Role::Tactician, Role::Judge, Role::Tactician, Role::Judge]);
        let moves: Vec<Action> = llm_entries(v).into_iter().map(|e| e.action).collect();
        assert!(matches!(moves[1], Action::Roll { sides: 6 }), "{moves:?}");
        assert_eq!(moves.last(), Some(&Action::Turn));
        assert_eq!(v.state.priority, 0);
        assert!(v.ai.failure.is_none());
    });
}

#[gpui_kit::test]
fn the_backstop_stops_an_opponent_that_never_hands_over(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 0, &t);
    view.update(cx, |v, cx| {
        v.ai.held = true;
        v.act(Action::Pass, cx).unwrap();
        // As if the opponent had played batch after batch without handing over.
        v.ai.held = false;
        for _ in 0..llm::MAX_BATCHES {
            v.ai.note_batch(1);
        }
        v.drive(cx);
        assert!(v.ai.failure.as_ref().unwrap().contains("in a row"));
        assert!(!v.busy);
    });
    settle(cx);
    assert!(t.roles().is_empty());
}

/// A land from seat 0's hand onto the battlefield, drawing until there
/// is one.
fn play_land(v: &mut GameView, cx: &mut Context<GameView>) -> usize {
    let game = v.game.clone().unwrap();
    while !v.state.sides[0].hand.iter().any(|&id| is_land(v.state.card(&game, id))) {
        v.act(Action::Draw { count: 1 }, cx).unwrap();
    }
    let land = *v.state.sides[0].hand.iter().find(|&&id| is_land(v.state.card(&game, id))).unwrap();
    v.double(land, cx).unwrap();
    v.game.as_ref().unwrap().log.len() - 1
}

#[gpui_kit::test]
fn ask_judge_records_a_public_ruling_under_the_entry(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    t.reply(r#"{"legal":false,"at":0,"rule":"Only one land each turn.","fix":"Return it to your hand."}"#);
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    let index = view.update(cx, |v, cx| {
        let index = play_land(v, cx);
        v.ask_judge(index, cx).unwrap();
        assert!(v.assist_status().unwrap().starts_with(&format!("The judge is looking at #{}", index + 1)));
        index
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Judge]);
        let game = v.game.clone().unwrap();
        let last = game.log.last().unwrap();
        assert!(matches!(&last.action, Action::Ruling { on, legal: false, .. } if *on == index));
        assert_eq!(last.source, Source::Llm(MODEL.into()));
        let theirs = v.narrate(&game, Some(1));
        assert!(theirs.last().unwrap().text.contains("Only one land"), "a ruling is public");
        let nested = v.nested(&game, &v.lines);
        let (_, rulings) = nested.iter().find(|(l, _)| l.index == index).unwrap();
        assert_eq!(rulings.len(), 1, "the ruling sits under the entry it is about");
        assert_eq!(on_disk(v, dir.path()), game);
    });
}

#[gpui_kit::test]
fn judge_comments_send_nothing_when_off_and_one_request_per_unhinted_play_when_on(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::answering(MODEL, |_| Ok(LEGAL.into())));
    let view = game_with(cx, dir.path(), [Who::You, Who::Local], 0, &t);
    view.update(cx, |v, cx| {
        assert!(!v.prefs.judge, "off by default");
        play_land(v, cx);
        v.act(Action::Draw { count: 1 }, cx).unwrap();
    });
    settle(cx);
    view.update(cx, |v, cx| {
        assert!(t.roles().is_empty(), "off: nothing is sent");
        v.prefs.judge = true;
        v.act(Action::Draw { count: 1 }, cx).unwrap();
        assert!(v.assist.queue.is_empty() && v.assist.asking.is_none(), "a draw isn't worth a comment");
        let second = play_land(v, cx);
        assert!(v.hint_map.contains_key(&second), "a second land this turn is the hints' to settle");
        assert!(v.assist.asking.is_none(), "so the judge isn't asked");
        let game = v.game.clone().unwrap();
        let spell = v.state.sides[0]
            .hand
            .iter()
            .copied()
            .find(|&id| !is_land(v.state.card(&game, id)))
            .expect("a spell in hand");
        let to = |zone| Action::Move {
            ids: vec![spell],
            to: zone,
            place: card::game::Place::Top,
            face_down: false,
            controller: None,
        };
        v.act(to(Zone::Graveyard), cx).unwrap();
        v.act(to(Zone::Battlefield), cx).unwrap();
        let index = v.game.as_ref().unwrap().log.len() - 1;
        assert!(!v.hint_map.contains_key(&index), "{:?}", v.hint_map.get(&index));
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Judge], "one request for the one spell");
        assert_eq!((v.prefs.comments, v.prefs.requests), (1, 1));
        assert!(matches!(v.game.as_ref().unwrap().log.last().unwrap().action, Action::Ruling { legal: true, .. }));
    });
}

#[gpui_kit::test]
fn the_coach_answers_only_the_seat_that_asked(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    t.reply(r#"{"advice":"Play your land, then hold up the trick."}"#);
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| v.ask_for(assist::Ask::Coach(0), cx).unwrap());
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles(), [Role::Coach]);
        let game = v.game.clone().unwrap();
        let last = game.log.last().unwrap();
        assert_eq!(last.seat, 0);
        assert!(matches!(last.action, Action::Advice { .. }));
        assert!(v.lines.last().unwrap().text.contains("hold up the trick"));
        let theirs = v.narrate(&game, Some(1));
        assert!(!theirs.last().unwrap().text.contains("trick"), "advice is private while the game is on");
    });
}

#[gpui_kit::test]
fn a_review_is_added_to_a_finished_game_and_survives_reopening(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::new(MODEL));
    t.reply(r#"{"decided":"Seat 2 conceded early.","decisions":"None.","design":"Too short to tell."}"#);
    let view = game_with(cx, root, [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        v.answer(Prompt::Concede, "", cx).unwrap();
        assert!(v.state.loser.is_some());
        v.ask_for(assist::Ask::Review, cx).unwrap();
    });
    settle(cx);
    let id = view.update(cx, |v, _| {
        let game = v.game.clone().unwrap();
        assert_eq!(game.reviews.len(), 1);
        assert!(game.reviews[0].text.contains("conceded early"));
        game.id
    });
    let other = cx.new(|cx| GameView::new(root.to_owned(), cx));
    other.update(cx, |v, _| {
        let game = v.games.iter().find(|g| g.id == id).unwrap();
        assert_eq!(game.reviews.len(), 1, "saved with the game");
    });
}

#[gpui_kit::test]
fn without_an_ai_the_judge_coach_and_review_are_off_and_ask_nothing(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::none());
    let view = game_with(cx, dir.path(), [Who::You, Who::Local], 0, &t);
    view.update(cx, |v, cx| {
        v.prefs.judge = true;
        let index = play_land(v, cx);
        assert!(v.ask_judge(index, cx).is_err());
        assert!(v.ask_for(assist::Ask::Coach(0), cx).is_err());
        assert!(v.assistant_model().is_none());
        assert!(ai_bar::editor_window(&v.root, cx).is_none(), "no editor window: the plain line, no link");
        assert!(v.menu_items(menus::Target::Line(index)).into_iter().flatten().all(|i| i.act != menus::Act::AskJudge));
    });
    settle(cx);
    assert!(t.roles().is_empty());
}

#[test]
fn only_a_persons_plays_onto_the_stack_or_battlefield_attacks_and_blocks_get_comments() {
    let human = |action: Action| Entry::new(0, Source::Human, action, 0);
    let to = |zone| Action::Move {
        ids: vec![1],
        to: zone,
        place: card::game::Place::Top,
        face_down: false,
        controller: None,
    };
    assert!(assist::worth_a_comment(&human(to(Zone::Stack)), false));
    assert!(assist::worth_a_comment(&human(Action::Attack { ids: vec![1] }), false));
    assert!(!assist::worth_a_comment(&human(to(Zone::Stack)), true), "the hints settled it");
    assert!(!assist::worth_a_comment(&human(to(Zone::Graveyard)), false));
    assert!(!assist::worth_a_comment(&human(Action::Draw { count: 1 }), false));
    let bot = Entry::new(1, Source::Local, to(Zone::Battlefield), 0);
    assert!(!assist::worth_a_comment(&bot, false));
}
