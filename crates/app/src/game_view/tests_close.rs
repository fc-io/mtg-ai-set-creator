//! Closing an unfinished game without a result, and reopening it.
use super::scripted::Scripted;
use super::tests::sample_copy;
use super::tests_llm::{MODEL, PLAN, game_with, settle, until_asked};
use super::*;
use card::game::bot::Role;
use gpui_kit::{Modifiers, TestAppContext};
use std::path::Path;
use std::rc::Rc;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

fn on_disk(root: &Path, id: &str) -> Game {
    store::read(root, id).unwrap()
}

#[gpui_kit::test]
fn closing_stops_the_llm_opponent_and_its_late_reply_records_nothing(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::new(MODEL));
    let held = t.hold();
    let view = game_with(cx, root, [Who::You, Who::Llm], 1, &t);
    until_asked(cx, &t, 1);
    let (id, len) = view.update(cx, |v, cx| {
        assert!(v.busy && v.ai.thinking.is_some());
        let id = v.game.as_ref().unwrap().id.clone();
        v.close_game(&id, cx).unwrap();
        assert!(!v.busy && v.ai.thinking.is_none(), "closing stops the opponent at once");
        assert!(v.closed() && on_disk(root, &id).closed);
        (id, v.game.as_ref().unwrap().log.len())
    });
    held.send(Ok(PLAN.into())).ok();
    settle(cx);
    view.update(cx, |v, cx| {
        v.drive(cx);
        assert!(!v.busy, "nothing drives a closed game");
    });
    settle(cx);
    let game = on_disk(root, &id);
    assert_eq!(game.log.len(), len, "the late reply recorded nothing");
    assert!(game.log.iter().all(|e| e.strategy.is_empty()));
    assert_eq!(t.roles(), [Role::Strategist], "and nothing more was asked");
}

#[gpui_kit::test]
fn closed_games_are_grouped_read_only_and_reopen_exactly_as_they_were(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::none());
    let other = game_with(cx, root, [Who::You, Who::Person], 0, &t);
    let kept = other.update(cx, |v, _| v.game.as_ref().unwrap().id.clone());
    let view = game_with(cx, root, [Who::You, Who::Person], 0, &t);
    let (id, before) = view.update(cx, |v, cx| {
        v.act(Action::Draw { count: 1 }, cx).unwrap();
        let game = v.game.clone().unwrap();
        v.show_home();
        v.close_game(&game.id, cx).unwrap();
        let (open, closed) = v.listed();
        assert!(open.iter().all(|g| g.id != game.id) && open.iter().any(|g| g.id == kept));
        assert_eq!(closed.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), [game.id.as_str()]);
        assert!(pages::summary(closed[0], None).ends_with("Closed without a result"));
        (game.id.clone(), game)
    });
    view.update(cx, |v, cx| {
        v.open(on_disk(root, &id), cx).unwrap();
        assert!(v.closed() && v.page == Page::Table);
        assert!(v.act(Action::Draw { count: 1 }, cx).is_err(), "a closed table records nothing");
        assert!(!v.table_key("d", None, Modifiers::default(), cx), "and its keys do nothing");
        let last = v.game.as_ref().unwrap().log.len() - 1;
        let items: Vec<String> =
            v.menu_items(menus::Target::Line(last)).into_iter().flatten().map(|i| i.label).collect();
        assert_eq!(items, ["Replay from Here"]);
        let card = v.state.sides[0].hand[0];
        assert!(v.menu_items(menus::Target::Card(card)).is_empty());
        assert!(v.ask_for(assist::Ask::Coach(0), cx).is_err());
        assert_eq!(on_disk(root, &id).log, before.log);

        v.reopen_game(&id, cx).unwrap();
        assert!(!v.closed());
        assert_eq!(on_disk(root, &id), before, "back exactly as it was");
        assert_eq!(v.state, before.state().unwrap());
        v.act(Action::Draw { count: 1 }, cx).unwrap();
        assert!(v.listed().1.is_empty());
    });
}

#[gpui_kit::test]
fn a_reopened_llm_game_waits_for_resume(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let t = Rc::new(Scripted::new(MODEL));
    let _held = t.hold();
    let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &t);
    until_asked(cx, &t, 1);
    view.update(cx, |v, cx| {
        let id = v.game.as_ref().unwrap().id.clone();
        v.close_game(&id, cx).unwrap();
        v.reopen_game(&id, cx).unwrap();
        assert!(v.ai.held && !v.busy);
        assert_eq!(v.opponent_status(false).as_deref(), Some("Opponent is paused"));
    });
    settle(cx);
    assert_eq!(t.roles().len(), 1, "reopening sends nothing");
}

#[gpui_kit::test]
fn a_finished_game_offers_no_close_and_statistics_count_closed_games_apart(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let t = Rc::new(Scripted::none());
    let finished = game_with(cx, root, [Who::You, Who::Person], 0, &t);
    finished.update(cx, |v, cx| {
        v.answer(Prompt::Concede, "", cx).unwrap();
        let game = v.game.clone().unwrap();
        assert!(!GameView::can_close(&game));
        assert!(v.close_game(&game.id, cx).is_err());
        assert!(!on_disk(root, &game.id).closed);
    });
    let view = game_with(cx, root, [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        let id = v.game.as_ref().unwrap().id.clone();
        assert!(GameView::can_close(v.game.as_ref().unwrap()));
        v.close_game(&id, cx).unwrap();
        v.show_home();
        v.show_stats();
        let s = &v.report.as_ref().unwrap().summary;
        assert_eq!((s.finished.without_local, s.unfinished.without_local, s.closed.without_local), (1, 0, 1));
        assert_eq!(v.listed().0.len(), 1, "the finished game stays in the list");
    });
}

#[gpui_kit::test]
fn a_conceded_game_only_looks_says_who_won_and_undo_takes_it_back(cx: &mut TestAppContext) {
    use super::object::Mode;
    let dir = sample_copy();
    let t = Rc::new(Scripted::none());
    let view = game_with(cx, dir.path(), [Who::You, Who::Person], 0, &t);
    view.update(cx, |v, cx| {
        assert!(!v.over());
        assert_eq!(v.table_mode(), Mode::Live);
        v.answer(Prompt::Concede, "", cx).unwrap();
        assert!(v.over() && !v.closed());
        assert_eq!(v.table_mode(), Mode::Closed, "the table only looks, as a closed game's does");
        let game = v.game.clone().unwrap();
        let (me, other) = (&game.players[0].name, &game.players[1].name);
        let result = closing::result_line(&game, &v.state).unwrap();
        assert_eq!(result, format!("{other} won   ·   {me} conceded on turn {}", v.state.turn));
        let len = game.log.len();
        assert!(!v.table_key("d", None, Modifiers::default(), cx), "D draws nothing once it's over");
        assert_eq!(v.game.as_ref().unwrap().log.len(), len);
        v.undo(cx).unwrap();
        assert!(!v.over() && v.state.loser.is_none(), "taking the concession back reopens play");
        assert_eq!(v.table_mode(), Mode::Live);
        assert!(closing::result_line(v.game.as_ref().unwrap(), &v.state).is_none());
    });
}
