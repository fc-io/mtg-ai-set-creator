use super::object::{Mode, is_land, is_permanent};
use super::*;
use card::game::Phase;
use gpui_kit::{Modifiers, TestAppContext};
use std::path::Path;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

/// The sample set's cards in a folder of its own: games are written
/// beside them, never into the repository's sample.
pub(crate) fn sample_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    std::fs::copy(sample.join("set.toml"), dir.path().join("set.toml")).unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    for entry in std::fs::read_dir(sample.join("card")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "toml") {
            std::fs::copy(&path, dir.path().join("card").join(path.file_name().unwrap())).unwrap();
        }
    }
    dir
}

fn start(cx: &mut TestAppContext, root: &Path, who: [Who; SEATS]) -> Entity<GameView> {
    let view = cx.new(|cx| GameView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.setup.who = who;
        v.setup.first = Some(0);
        v.start(cx).unwrap();
        assert_eq!(v.page, Page::Table);
    });
    view
}

fn key(v: &mut GameView, key: &str, cx: &mut Context<GameView>) {
    assert!(v.table_key(key, None, Modifiers::default(), cx), "{key} did nothing");
    assert!(v.error.is_none(), "{key}: {:?}", v.error);
}

/// The top-most non-land card of `seat`'s library. A test that needs a
/// non-land card takes it from there, never from a dealt hand: a game's
/// seed comes from the clock, and a hand may hold none, while a quick
/// deck's 23 non-land spells leave at least 16 in its library whatever
/// the shuffle.
pub(super) fn library_spell(v: &GameView, seat: usize) -> Id {
    let game = v.game.as_ref().unwrap();
    let library = &v.state.sides[seat].library;
    *library.iter().rev().find(|&&id| !is_land(v.state.card(game, id))).expect("a quick deck's library holds spells")
}

fn find(v: &GameView, seat: usize, zone: Zone, land: bool) -> Option<Id> {
    let game = v.game.as_ref().unwrap();
    v.state.zone(seat, zone).iter().copied().find(|&id| is_land(v.state.card(game, id)) == land)
}

fn on_disk(v: &GameView, root: &Path) -> Game {
    store::read(root, &v.game.as_ref().unwrap().id).unwrap()
}

#[gpui_kit::test]
fn a_quick_game_draws_plays_taps_casts_resolves_passes_and_takes_back(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let view = start(cx, root, [Who::You, Who::You]);
    view.update(cx, |v, cx| plays_a_turn(v, root, cx));
}

fn plays_a_turn(v: &mut GameView, root: &Path, cx: &mut Context<GameView>) {
    {
        let opening = v.game.as_ref().unwrap().log.len();
        assert_eq!(v.state.sides[0].hand.len(), 7);
        key(v, "d", cx);
        assert_eq!(v.state.sides[0].hand.len(), 8);
        // Draw until a land and a spell are in hand (a quick deck has both).
        while find(v, 0, Zone::Hand, true).is_none() || find(v, 0, Zone::Hand, false).is_none() {
            key(v, "d", cx);
        }
        let land = find(v, 0, Zone::Hand, true).unwrap();
        v.click(land, 2, Modifiers::default(), cx);
        assert_eq!(v.state.objects[land].zone, Some(Zone::Battlefield));
        v.click(land, 1, Modifiers::default(), cx);
        key(v, "t", cx);
        assert!(v.state.objects[land].tapped);
        key(v, "t", cx);
        assert!(!v.state.objects[land].tapped, "T untaps a tapped selection");
        v.click(land, 2, Modifiers::default(), cx);
        assert!(v.state.objects[land].tapped, "double-click taps a permanent");

        let spell = find(v, 0, Zone::Hand, false).unwrap();
        v.click(spell, 2, Modifiers::default(), cx);
        assert_eq!(v.state.stack, [spell]);
        let permanent = is_permanent(v.state.card(v.game.as_ref().unwrap(), spell));
        v.click(spell, 2, Modifiers::default(), cx);
        let resolved = if permanent { Zone::Battlefield } else { Zone::Graveyard };
        assert_eq!(v.state.objects[spell].zone, Some(resolved));
        assert!(v.state.stack.is_empty());

        v.click(spell, 1, Modifiers::default(), cx);
        key(v, "+", cx);
        assert_eq!(v.state.objects[spell].counters.get("+1/+1"), Some(&1));
        v.act(Action::Phase { phase: Phase::Combat }, cx).unwrap();
        key(v, "space", cx);
        assert_eq!(v.state.priority, 1);
        key(v, "enter", cx);
        assert_eq!((v.state.turn, v.state.active, v.state.phase), (2, 1, Phase::Beginning));
        assert!(v.state.objects[land].tapped, "ending the turn untaps nothing by itself");
        assert_eq!(on_disk(v, root), *v.game.as_ref().unwrap());

        // ⌘Z takes back the viewer's last action; the log keeps it, dead.
        assert!(v.table_key("z", None, Modifiers { platform: true, ..Default::default() }, cx));
        assert_eq!(v.state.turn, 1);
        let game = v.game.clone().unwrap();
        assert!(matches!(game.log.last().unwrap().action, Action::TakeBack { .. }));
        assert!(!game::live(&game.log)[game.log.len() - 2]);
        v.take_back(opening, cx).unwrap();
        assert_eq!(v.state.sides[0].hand.len(), 7);
        assert!(v.take_back(0, cx).is_err(), "the opening hands stay dealt");
        assert!(v.lines.iter().any(|l| !l.live), "taken-back entries stay in the log");

        // A bad action leaves everything as it was.
        let before = v.game.clone();
        assert!(v.act(Action::Draw { count: 999 }, cx).is_err());
        assert_eq!(v.game, before);
        assert_eq!(on_disk(v, root), *v.game.as_ref().unwrap());
    }
}

#[gpui_kit::test]
fn drops_give_control_and_keys_move_the_selection(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = start(cx, dir.path(), [Who::You, Who::Person]);
    view.update(cx, |v, cx| {
        let card = v.state.sides[0].hand[0];
        let id = v.game.as_ref().unwrap().id.clone();
        let drag = object::Drag { game: id.clone(), ids: vec![card], name: String::new() };
        v.drop_on(&drag, 1, Zone::Battlefield, false, cx);
        let o = &v.state.objects[card];
        assert_eq!((o.zone, o.controller, o.owner), (Some(Zone::Battlefield), 1, 0));
        v.drop_on(&drag, 0, Zone::Library, true, cx);
        assert_eq!(v.state.sides[0].library[0], card, "Shift-drop puts it on the bottom");
        let two = v.state.sides[0].hand[..2].to_vec();
        v.click(two[0], 1, Modifiers::default(), cx);
        v.click(two[1], 1, Modifiers { shift: true, ..Default::default() }, cx);
        assert_eq!(v.selected, two);
        key(v, "x", cx);
        assert_eq!(v.state.sides[0].exile, two);
        assert!(v.selected.is_empty());
        v.answer(Prompt::Life(1), "-3", cx).unwrap();
        v.answer(Prompt::Life(1), "12", cx).unwrap();
        assert_eq!(v.state.sides[1].life, 12);
        v.answer(Prompt::PlayerCounter(0), "poison 2", cx).unwrap();
        assert_eq!(v.state.sides[0].counters.get("poison"), Some(&2));
        v.answer(Prompt::Token, "Goblin, Token Creature — Goblin, 1/1", cx).unwrap();
        let token = *v.state.sides[0].battlefield.last().unwrap();
        assert!(v.state.objects[token].token);
        let made = v.state.card(v.game.as_ref().unwrap(), token).unwrap();
        assert_eq!((made.name.as_str(), made.power.as_deref()), ("Goblin", Some("1")));
        assert!(v.answer(Prompt::Life(0), "lots", cx).is_err());
    });
}

#[gpui_kit::test]
fn turning_the_table_hides_the_other_hand(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = start(cx, dir.path(), [Who::You, Who::Person]);
    view.update(cx, |v, cx| {
        assert!(v.two_humans() && v.hide_hands && !v.show_both);
        let mine = v.state.sides[0].hand[0];
        let theirs = v.state.sides[1].hand[0];
        let sees = |v: &GameView, id: Id| v.sees(&v.state.objects[id], Mode::Live);
        assert!(sees(v, mine) && !sees(v, theirs));
        key(v, "tab", cx);
        assert_eq!(v.viewer, 1);
        assert!(v.covered, "hot-seat covers the table between players");
        assert!(v.table_key("d", None, Modifiers::default(), cx));
        assert_eq!(v.state.sides[1].hand.len(), 7, "keys wait until the cover is gone");
        key(v, "space", cx);
        assert!(!v.covered);
        assert!(sees(v, theirs) && !sees(v, mine));
        key(v, "d", cx);
        assert_eq!(v.game.as_ref().unwrap().log.last().unwrap().seat, 1, "a person acts for the seat shown");
        v.show_both = true;
        assert!(sees(v, theirs) && sees(v, mine));
    });
    // Against a bot the table never turns.
    let view = start(cx, dir.path(), [Who::You, Who::Local]);
    view.update(cx, |v, cx| {
        v.table_key("tab", None, Modifiers::default(), cx);
        assert_eq!(v.viewer, 0);
    });
}

/// Let the bot play until the turn comes back, passing back to it when it
/// hands over in its own turn (to let the person block).
fn bot_turn(view: &Entity<GameView>, cx: &mut TestAppContext) {
    for _ in 0..200 {
        cx.executor().advance_clock(jobs::STEP);
        cx.run_until_parked();
        let done = view.update(cx, |v, cx| {
            assert!(v.error.is_none(), "{:?}", v.error);
            if v.busy {
                return false;
            }
            if v.state.active == 1 && v.state.priority == 0 {
                key(v, "space", cx);
            }
            v.state.active == 0 && v.state.priority == 0 && !v.busy
        });
        if done {
            return;
        }
    }
    panic!("the bot never handed the turn back");
}

#[gpui_kit::test]
fn a_local_bot_takes_its_turn_after_yours_and_a_takeback_stops_it(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let view = start(cx, root, [Who::You, Who::Local]);
    view.update(cx, |v, cx| {
        assert!(!v.busy, "the bot waits for its turn");
        key(v, "enter", cx);
        assert!(v.busy);
    });
    bot_turn(&view, cx);
    view.update(cx, |v, cx| {
        let game = v.game.clone().unwrap();
        assert_eq!((v.state.turn, v.state.active), (3, 0));
        let bot: Vec<_> = game.log.iter().filter(|e| e.seat == 1 && e.source == Source::Local).collect();
        assert!(bot.len() >= 3, "untap, draw and end the turn at least");
        assert!(bot.iter().any(|e| !e.reason.is_empty()), "the Non-LLM bot explains its moves");
        assert!(matches!(bot.last().unwrap().action, Action::Turn));
        assert!(v.lines.iter().all(|l| !l.text.contains("Why:")));
        assert_eq!(on_disk(v, root), game);
        // The next turn: take back while the bot is between moves.
        key(v, "enter", cx);
        assert!(v.busy);
    });
    cx.executor().advance_clock(jobs::STEP);
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let game = v.game.clone().unwrap();
        let to = game.log.iter().rposition(|e| e.seat == 0 && matches!(e.action, Action::Turn)).unwrap();
        v.take_back(to, cx).unwrap();
        assert_eq!(v.state.active, 0);
    });
    for _ in 0..6 {
        cx.executor().advance_clock(jobs::STEP);
        cx.run_until_parked();
    }
    view.update(cx, |v, _| {
        assert_eq!((v.state.active, v.state.priority), (0, 0), "the bot's remaining moves were dropped");
        assert!(!v.busy);
    });
}

#[gpui_kit::test]
fn a_saved_game_reopens_and_replays_its_earlier_table(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    let view = start(cx, root, [Who::You, Who::You]);
    let id = view.update(cx, |v, cx| {
        key(v, "d", cx);
        key(v, "d", cx);
        v.game.as_ref().unwrap().id.clone()
    });
    let other = cx.new(|cx| GameView::new(root.to_owned(), cx));
    other.update(cx, |v, cx| {
        assert_eq!(v.games.len(), 1);
        assert!(pages::summary(&v.games[0], None).contains("In progress"));
        let game = store::read(root, &id).unwrap();
        let len = game.log.len();
        v.open(game.clone(), cx).unwrap();
        assert_eq!(v.state, game.state().unwrap());
        v.show_replay(Some(len - 1));
        assert_eq!(v.page, Page::Replay);
        assert_eq!(v.replay_state, State::replay_to(&game, len - 1).unwrap());
        assert_eq!(v.replay_state.sides[0].hand.len(), 8);
        assert!(v.replay_key("right", cx));
        assert_eq!(v.replay_state.sides[0].hand.len(), 9);
        v.set_pos(0);
        assert_eq!(v.pos, game.setup_len(), "a replay starts at the opening hands");
        assert_eq!(v.replay_lines.len(), len);
    });
    // Another window's change pauses this one instead of overwriting it.
    view.update(cx, |v, cx| {
        let mut changed = store::read(root, &id).unwrap();
        changed.act(1, Source::Human, Action::Draw { count: 1 }, 0).unwrap();
        store::save(root, &changed).unwrap();
        v.files_changed(&[root.join(file(&id))].into(), None, cx);
        assert!(v.paused);
        assert!(v.act(Action::Draw { count: 1 }, cx).is_err());
        assert_eq!(store::read(root, &id).unwrap(), changed);
    });
}

#[test]
fn prompts_read_life_counters_and_tokens() {
    assert_eq!(input::life_delta("+3", 20).unwrap(), 3);
    assert_eq!(input::life_delta("−2", 20).unwrap(), -2);
    assert_eq!(input::life_delta("17", 20).unwrap(), -3);
    assert_eq!(input::kind_and_count("poison").unwrap(), ("poison".into(), 1));
    assert_eq!(input::kind_and_count("+1/+1 -2").unwrap(), ("+1/+1".into(), -2));
    let token = input::token_card("Spirit, Token Creature — Spirit, 1/1").unwrap();
    assert_eq!(token.type_line.as_deref(), Some("Token Creature — Spirit"));
    assert_eq!(input::token_card("Treasure").unwrap().power, None);
    assert!(input::token_card(" , x").is_err());
}
