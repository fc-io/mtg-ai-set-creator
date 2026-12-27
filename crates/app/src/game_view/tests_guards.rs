//! The guards on paid requests: no request a person didn't ask for.
//! Bots playing each other stop and wait for Resume; a dropped request is
//! never paid for again without a click; Replay of a game still on shows
//! only the viewer's view. All against a scripted transport.
use super::scripted::Scripted;
use super::tests::sample_copy;
use super::tests_llm::{MODEL, PLAN, game_with, settle, until_asked};
use super::*;
use card::game::bot::{self, Role};
use gpui_kit::TestAppContext;
use std::rc::Rc;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

/// A move that only ends the turn: a plan (at its first move in a turn)
/// and one proposal, no judge.
const END_TURN: &str = r#"{"actions":[{"do":"turn"}],"reason":"Nothing to play yet."}"#;
const LEGAL: &str = r#"{"legal":true,"at":null,"rule":"Fine.","fix":""}"#;

/// A transport that answers every bot request with a plan or an end of
/// turn, as a cheap model might.
fn always_ends_turns() -> Rc<Scripted> {
    Rc::new(Scripted::answering(MODEL, |r| {
        Ok(match r.role {
            Role::Strategist => PLAN.into(),
            Role::Tactician => END_TURN.into(),
            _ => LEGAL.into(),
        })
    }))
}

/// The bots' hand-overs in the log: one per move.
fn bot_moves(v: &GameView) -> usize {
    let game = v.game.as_ref().unwrap();
    game.log
        .iter()
        .filter(|e| e.source != Source::Human && matches!(e.action, Action::Pass | Action::Turn | Action::Concede))
        .filter(|e| game.players[e.seat].control != Control::Human)
        .count()
}

#[gpui_kit::test]
fn two_llm_bots_stop_after_five_moves_and_wait_for_resume(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = always_ends_turns();
    let view = game_with(cx, dir.path(), [Who::Llm, Who::Llm], 0, &t);
    for _ in 0..8 {
        settle(cx);
    }
    let asked = view.update(cx, |v, cx| {
        assert_eq!(bot_moves(v), 5, "five moves, then the bots wait");
        assert!(!v.busy);
        let asked = t.roles().len();
        assert!(asked <= 5 * bot::MAX_REQUESTS);
        let status = v.opponent_status(false).unwrap_or_default();
        assert!(status.starts_with("The bots have played 5 moves without you"), "{status}");
        assert!(status.contains(&format!("{asked} requests this game")), "{status}");
        v.drive(cx);
        asked
    });
    for _ in 0..4 {
        settle(cx);
    }
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), asked, "nothing more without a click");
        v.resume_llm(cx);
    });
    for _ in 0..8 {
        settle(cx);
    }
    view.update(cx, |v, _| assert_eq!(bot_moves(v), 10, "Resume lets them play five more"));
}

#[gpui_kit::test]
fn an_llm_bot_against_the_non_llm_bot_stops_after_five_moves_too(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = always_ends_turns();
    let view = game_with(cx, dir.path(), [Who::Llm, Who::Local], 0, &t);
    for _ in 0..8 {
        settle(cx);
    }
    let asked = view.update(cx, |v, _| {
        assert_eq!(bot_moves(v), 5, "both bots' moves count");
        assert!(v.ai.failure.is_none(), "a pause, not a failure: {:?}", v.ai.failure);
        let status = v.opponent_status(false).unwrap_or_default();
        assert!(status.starts_with("The bots have played 5 moves without you"), "{status}");
        t.roles().len()
    });
    for _ in 0..4 {
        settle(cx);
    }
    assert_eq!(t.roles().len(), asked);
}

#[gpui_kit::test]
fn pause_a_failure_and_the_non_llm_bot_work_for_the_second_of_two_llm_seats(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let view = game_with(cx, root, [Who::Llm, Who::Llm], 0, &Rc::new(Scripted::new(MODEL)));
    // The second seat on a model of its own: edit the saved game, reopen.
    let id = view.update(cx, |v, _| {
        let id = v.game.as_ref().unwrap().id.clone();
        v.show_home();
        id
    });
    let path = root.join(file(&id));
    let mut saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    saved["game"]["players"][1]["control"] = serde_json::json!({"Llm": "second-model"});
    std::fs::write(&path, serde_json::to_string(&saved).unwrap()).unwrap();
    let t = Rc::new(Scripted::new(MODEL));
    t.reply(PLAN);
    t.reply(END_TURN);
    let held = t.hold();
    view.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.open(store::read(root, &id).unwrap(), cx).unwrap();
        v.resume_llm(cx);
    });
    until_asked(cx, &t, 3);
    view.update(cx, |v, _| {
        assert_eq!(v.state.priority, 1);
        assert_eq!(t.models.borrow()[2], "second-model", "each seat asks its own model");
        v.pause_llm();
        assert_eq!(v.opponent_status(false).as_deref(), Some("Pausing after this reply…"));
    });
    held.send(Ok(PLAN.into())).ok();
    settle(cx);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), 3, "Pause stops the second seat's move after the reply in flight");
        assert!(v.ai.held && !v.busy);
        t.fail("Timed out.");
        v.resume_llm(cx);
    });
    settle(cx);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), 4, "Resume goes on with the parked move");
        assert!(v.ai.failure.is_some());
        v.local_move(cx).expect("the Non-LLM bot takes the second seat's move");
    });
    settle(cx);
    view.update(cx, |v, _| {
        let game = v.game.as_ref().unwrap();
        assert!(game.log.iter().any(|e| e.seat == 1 && e.source == Source::Local));
        assert_eq!(t.roles().len(), 4);
    });
}

/// The reply to a request held in flight: dropping it fails the request.
type Held = futures::channel::oneshot::Sender<anyhow::Result<String>>;

/// An LLM bot that moves first, its plan request held in flight.
fn thinking(cx: &mut TestAppContext, root: &std::path::Path) -> (Entity<GameView>, Rc<Scripted>, Held) {
    let t = Rc::new(Scripted::new(MODEL));
    let held = t.hold();
    let view = game_with(cx, root, [Who::You, Who::Llm], 1, &t);
    until_asked(cx, &t, 1);
    view.update(cx, |v, _| assert!(v.busy && v.ai.thinking.is_some()));
    (view, t, held)
}

#[gpui_kit::test]
fn replay_while_the_bot_thinks_and_back_holds_it_until_resume(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let (view, t, _held) = thinking(cx, dir.path());
    view.update(cx, |v, cx| {
        v.show_replay(None);
        assert!(!v.busy, "the request in flight is dropped");
        assert!(v.replay_key("escape", cx), "back to the table");
    });
    settle(cx);
    view.update(cx, |v, cx| {
        assert_eq!(t.roles().len(), 1, "coming back doesn't pay for the move again");
        let status = v.opponent_status(false).unwrap_or_default();
        assert_eq!(status, "The opponent’s move was interrupted · Resume");
        v.resume_llm(cx);
    });
    settle(cx);
    assert_eq!(t.roles().len(), 2, "Resume is the click that goes on");
}

#[gpui_kit::test]
fn a_persons_move_while_the_bot_thinks_holds_it_until_resume(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let (view, t, _held) = thinking(cx, dir.path());
    view.update(cx, |v, cx| {
        v.act(Action::Life { seat: 0, delta: -1 }, cx).unwrap();
        assert!(v.ai.held);
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert_eq!(t.roles().len(), 1, "the bot doesn't start its move again by itself");
        assert_eq!(v.opponent_status(false).as_deref(), Some("The opponent’s move was interrupted · Resume"));
    });
}

#[gpui_kit::test]
fn leaving_while_a_new_game_is_dealt_lists_it_and_sends_nothing(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    let view = cx.new(|cx| GameView::new(dir.path().to_owned(), cx));
    view.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.deal_in_background();
        v.setup.who = [Who::You, Who::Llm];
        v.setup.first = Some(1);
        v.start(cx).unwrap();
        assert!(v.dealing());
        // Leaving the Games page stops the table (`DraftView::leave_games`).
        v.stop();
    });
    settle(cx);
    view.update(cx, |v, _| {
        assert!(v.game.is_none(), "the dealt game isn't opened behind the person's back");
        assert_eq!(v.games.len(), 1, "it is listed");
        assert!(!v.dealing());
    });
    assert!(t.roles().is_empty(), "and its bot sends nothing");
}

#[gpui_kit::test]
fn ask_judge_on_the_bots_move_uses_the_askers_view_and_seat(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    for reply in [PLAN, END_TURN] {
        t.reply(reply);
    }
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    settle(cx);
    view.update(cx, |v, cx| {
        let game = v.game.clone().unwrap();
        // The bot's first move of the game.
        let index = (game.setup_len()..game.log.len())
            .find(|&i| game.log[i].seat == 1 && !game.log[i].action.is_talk())
            .expect("the bot moved");
        t.reply(LEGAL);
        v.ask_judge(index, cx).unwrap();
    });
    settle(cx);
    view.update(cx, |v, _| {
        let request = t.asked.borrow().last().cloned().unwrap();
        assert_eq!(request.role, Role::Judge);
        let input: serde_json::Value = serde_json::from_str(&request.input).unwrap();
        assert_eq!(input["you"]["seat"], 0, "the judge sees what the person asking saw, not the bot's hand");
        let bot_hand = &input["view"]["sides"][1]["hand_known"];
        assert!(bot_hand.as_array().is_none_or(|h| h.is_empty()), "{bot_hand}");
        let last = v.game.as_ref().unwrap().log.last().unwrap();
        assert!(matches!(last.action, Action::Ruling { private: false, .. }), "a public ruling");
        assert_eq!(last.seat, 0, "recorded by the seat that asked");
    });
}

#[gpui_kit::test]
fn a_review_hides_again_when_the_concession_is_taken_back(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    t.reply(r#"{"decided":"Player 2 conceded.","decisions":"None.","design":"Seat 2's hand held Secret Sword."}"#);
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        v.answer(Prompt::Concede, "", cx).unwrap();
        v.ask_for(assist::Ask::Review, cx).unwrap();
    });
    settle(cx);
    view.update(cx, |v, cx| {
        let game = v.game.clone().unwrap();
        assert_eq!(game.reviews.len(), 1);
        assert!(v.review_button(&game, cx).is_some(), "a finished game shows its review");
        v.undo(cx).unwrap();
        assert!(v.state.loser.is_none(), "the concession is taken back");
        let game = v.game.clone().unwrap();
        assert!(v.review_button(&game, cx).is_none(), "the review names both hands: hidden while the game is on");
        assert!(pages::listed_reviews(&game, game.state().ok().as_ref()).is_empty(), "on the Games page too");
        assert!(v.ask_for(assist::Ask::Review, cx).is_err(), "and no review is asked for mid-game");
    });
}

#[gpui_kit::test]
fn replay_of_a_game_still_on_shows_only_the_viewers_view(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::none());
    // The Non-LLM bot moves first and explains its moves.
    let view = game_with(cx, dir.path(), [Who::You, Who::Local], 1, &t);
    for _ in 0..4 {
        settle(cx);
    }
    view.update(cx, |v, cx| {
        assert_eq!(v.state.priority, 0, "the bot handed the table to the person");
        let game = v.game.clone().unwrap();
        // The bot's cards the person can't see: its hand (whatever it
        // played) and its library's top, which a deal always has.
        let side = &v.state.sides[1];
        let hidden: Vec<Id> = side.hand.iter().copied().chain(side.library.last().copied()).collect();
        let explained = (0..game.log.len()).find(|&i| game.log[i].seat == 1 && !game.log[i].reason.is_empty());
        let explained = explained.expect("the bot explained a move");
        v.show_replay(None);
        assert_eq!(v.replay_lines, v.narrate(&game, Some(0)), "narrated as the person saw it");
        for &id in &hidden {
            assert!(!v.sees(&v.replay_state.objects[id], object::Mode::Replay), "the bot's cards stay hidden");
        }
        assert!(v.reasoning(&game, explained, true).is_none(), "its reasons only with Show bot reasoning");
        v.reasoning = true;
        assert!(v.reasoning(&game, explained, true).is_some());
        v.reasoning = false;

        // Once the game is over, the replay shows everything.
        v.replay_key("escape", cx);
        v.answer(Prompt::Concede, "", cx).unwrap();
        let game = v.game.clone().unwrap();
        v.show_replay(None);
        assert_eq!(v.replay_lines, v.narrate(&game, None));
        assert!(hidden.iter().all(|&id| v.sees(&v.replay_state.objects[id], object::Mode::Replay)));
        assert!(v.reasoning(&game, explained, true).is_some());
    });
}

#[gpui_kit::test]
fn a_note_on_a_card_the_viewer_cant_see_stays_hidden(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &Rc::new(Scripted::none()));
    view.update(cx, |v, cx| {
        // The other player notes a card in their own hand.
        let theirs = v.state.sides[1].hand[0];
        v.game.as_mut().unwrap().act(1, Source::Human, Action::Note { id: theirs, text: "Bluff".into() }, 0).unwrap();
        v.state = v.game.as_ref().unwrap().state().unwrap();
        let o = v.state.objects[theirs].clone();
        assert!(!v.sees(&o, object::Mode::Live));
        assert_eq!(v.note_shown(&o, object::Mode::Live), None, "a note on a card back would tell what it is");
        // On the battlefield the note is the table's.
        let mine = v.state.sides[0].hand[0];
        let to = card::game::Place::Top;
        v.act(
            Action::Move { ids: vec![mine], to: Zone::Battlefield, place: to, face_down: true, controller: None },
            cx,
        )
        .unwrap();
        v.act(Action::Note { id: mine, text: "Morph".into() }, cx).unwrap();
        v.flip();
        let o = v.state.objects[mine].clone();
        assert_eq!(v.note_shown(&o, object::Mode::Live), Some("Morph"), "a public card's note shows to both");
    });
}

/// A play of seat 0's the judge comments on: a non-land card from its
/// library onto the battlefield by way of the graveyard, which no free
/// hint settles (the hints on a move look at cards leaving a hand, and
/// at the other seat's hidden ones). From the library, never the dealt
/// hand, which may hold no non-land card ([`super::tests::library_spell`]).
/// Its log index.
fn commented_play(v: &mut GameView, cx: &mut Context<GameView>) -> usize {
    let card = super::tests::library_spell(v, 0);
    let to = |zone| Action::Move {
        ids: vec![card],
        to: zone,
        place: card::game::Place::Top,
        face_down: false,
        controller: None,
    };
    v.act(to(Zone::Graveyard), cx).unwrap();
    v.act(to(Zone::Battlefield), cx).unwrap();
    v.game.as_ref().unwrap().log.len() - 1
}

/// A transport whose first judge request waits; the rest answer at once.
fn first_judge_held() -> (Rc<Scripted>, Held) {
    let t = Rc::new(Scripted::answering(MODEL, |_| Ok(LEGAL.into())));
    let held = t.hold();
    (t, held)
}

#[gpui_kit::test]
fn turning_judge_comments_off_drops_the_ones_still_queued(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let (t, held) = first_judge_held();
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        v.set_judge_comments(true);
        for _ in 0..3 {
            commented_play(v, cx);
        }
        assert_eq!((t.roles().len(), v.assist.queue.len()), (1, 2), "one in flight, two queued");
        v.set_judge_comments(false);
        assert!(v.assist.queue.is_empty(), "off: the queued comments go");
        assert_eq!(v.prefs.comments, 1, "and aren't counted");
    });
    held.send(Ok(LEGAL.into())).ok();
    settle(cx);
    assert_eq!(t.roles(), [Role::Judge], "nothing more is sent");
}

#[gpui_kit::test]
fn a_queued_comment_on_a_play_since_taken_back_isnt_sent(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let (t, held) = first_judge_held();
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        v.set_judge_comments(true);
        commented_play(v, cx);
        let second = commented_play(v, cx);
        assert_eq!(v.assist.queue.len(), 1);
        v.take_back(second, cx).unwrap();
    });
    held.send(Ok(LEGAL.into())).ok();
    settle(cx);
    assert_eq!(t.roles(), [Role::Judge], "the taken-back play is never put to the judge");
}

#[gpui_kit::test]
fn opening_another_game_turns_show_bot_reasoning_off(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::none());
    let first = game_with(cx, root, [Who::You, Who::Local], 0, &t);
    let id = first.update(cx, |v, _| v.game.as_ref().unwrap().id.clone());
    let view = game_with(cx, root, [Who::You, Who::Local], 0, &t);
    view.update(cx, |v, cx| {
        v.reasoning = true;
        v.open(store::read(root, &id).unwrap(), cx).unwrap();
        assert!(!v.reasoning, "each game starts with the bots' reasons hidden");
    });
}

#[gpui_kit::test]
fn the_play_librarys_games_page_says_where_its_games_are_kept(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let library = card::play::Library::open(dir.path()).unwrap();
    let view = cx.new(|cx| GameView::constructed(library, cx));
    view.update(cx, |v, _| {
        assert_eq!(v.games_title(), "Constructed");
        assert!(v.saved_where().contains("in the Play library"), "{}", v.saved_where());
    });
    let set = sample_copy();
    let view = cx.new(|cx| GameView::new(set.path().to_owned(), cx));
    view.update(cx, |v, _| {
        assert_eq!(v.games_title(), v.set.name);
        assert!(v.saved_where().contains("games/ in the set repository"));
    });
}

#[gpui_kit::test]
fn one_unreadable_game_file_doesnt_empty_the_librarys_games(cx: &mut TestAppContext) {
    // A game saved in a set, its file copied into the Play library.
    let set = sample_copy();
    let made = game_with(cx, set.path(), [Who::You, Who::Person], 0, &Rc::new(Scripted::none()));
    let id = made.update(cx, |v, _| v.game.as_ref().unwrap().id.clone());
    let dir = tempfile::tempdir().unwrap();
    let library = card::play::Library::open(dir.path()).unwrap();
    let games = dir.path().join(store::DIR);
    std::fs::create_dir_all(&games).unwrap();
    std::fs::copy(set.path().join(file(&id)), games.join(format!("{id}.json"))).unwrap();
    let broken = format!("{}0", id);
    std::fs::write(games.join(format!("{broken}.json")), "{ half a sync").unwrap();
    let view = cx.new(|cx| GameView::constructed(library, cx));
    view.update(cx, |v, _| {
        assert_eq!(
            v.games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
            [id.as_str()],
            "the game that reads stays listed"
        );
        assert_eq!(v.broken_games.len(), 1, "and the file that doesn't is shown");
        assert!(v.broken_games[0].file.contains(&broken));
    });
}

#[gpui_kit::test]
fn the_games_tab_at_a_constructed_game_holds_the_table_it_hides(cx: &mut TestAppContext) {
    // A Play library with one constructed set and two decks of it.
    let (library_dir, set_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let set = card::platform::canonical(set_dir.path()).unwrap();
    std::fs::write(set.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    std::fs::create_dir(set.join("card")).unwrap();
    std::fs::write(set.join("card/alpha.toml"), "name = 'Alpha'\ntype_line = 'Creature'\nmana_cost = '{G}'\n").unwrap();
    card::history::History::open(&set).unwrap().commit("Snapshot").unwrap();
    let candidate = card::play::Candidate { path: set.clone(), name: "Test".into(), code: "TST".into() };
    let play = crate::draft_view::Play::open(Some(library_dir.path().to_owned()), &[candidate], vec![]);
    let library = play.library.clone().unwrap();
    let collection = library.new_collection(&["TST".to_owned()], None).unwrap().folder;
    for name in ["Ann", "Bo"] {
        let stem = library.new_deck(&collection, name).unwrap();
        let mut deck = library.deck(&stem).unwrap();
        deck.set_count(card::decks::Part::Main, "TST:alpha", 40);
        deck.basics = card::decks::Basics::from_counts([0, 0, 0, 0, 20]);
        library.save_deck_and_commit(&stem, &deck).unwrap();
    }
    // Play Mode with a limited set too, whose page the Games tab opens.
    let limited = sample_copy();
    let view = cx.new(|cx| crate::draft_view::DraftView::play_mode(Some(limited.path().to_owned()), play, cx));
    view.update(cx, |v, cx| v.open_constructed_games(cx));
    let table = view.read_with(cx, |v, _| v.constructed_games().cloned()).unwrap();
    let t = Rc::new(Scripted::new(MODEL));
    let _held = t.hold();
    table.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.refresh();
        v.setup.who = [Who::You, Who::Llm];
        v.setup.first = Some(1);
        v.start(cx).unwrap();
    });
    until_asked(cx, &t, 1);
    table.update(cx, |v, _| assert!(v.busy && v.ai.thinking.is_some()));
    // At the constructed game while its bot thinks, the Games tab shows
    // the limited set's games: the constructed table is out of sight.
    view.update(cx, |v, cx| v.open_games(cx));
    table.update(cx, |v, _| {
        assert!(!v.busy, "the hidden table's move is dropped");
        assert_eq!(v.opponent_status(false).as_deref(), Some("The opponent’s move was interrupted · Resume"));
    });
    settle(cx);
    assert_eq!(t.roles().len(), 1, "and nothing more is asked unseen");
}

#[gpui_kit::test]
fn one_unreadable_game_file_doesnt_empty_a_sets_games(cx: &mut TestAppContext) {
    let set = sample_copy();
    let made = game_with(cx, set.path(), [Who::You, Who::Person], 0, &Rc::new(Scripted::none()));
    let id = made.update(cx, |v, _| v.game.as_ref().unwrap().id.clone());
    let broken = format!("{id}0");
    std::fs::write(set.path().join(store::DIR).join(format!("{broken}.json")), "{ half a sync").unwrap();
    let view = cx.new(|cx| GameView::new(set.path().to_owned(), cx));
    view.update(cx, |v, _| {
        let ids: Vec<&str> = v.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, [id.as_str()], "the game that reads stays listed");
        assert_eq!(v.broken_games.len(), 1, "and the file that doesn't is shown");
        assert_eq!(v.broken_games[0].file, format!("games/{broken}.json"));
        assert_eq!(v.error, None, "not an error for the whole page");
    });
}
