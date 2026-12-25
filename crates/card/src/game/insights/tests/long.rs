//! What a report costs on long games full of takebacks, rules hints
//! included.
use super::*;
use std::time::{Duration, Instant};

fn push(g: &mut Game, s: &mut State, seat: usize, action: Action) {
    let e = Entry::new(seat, Source::Human, action, 0);
    s.apply(g, g.log.len(), &e).unwrap();
    g.log.push(e);
}

/// `turns` turns of two people playing lands and creatures, with a second
/// land every fifth turn (a land-drop hint) and a takeback every tenth.
/// Built entry by entry, as recording each would replay the whole log.
fn long_game(id: &str, turns: usize) -> Game {
    let decks = [deck(&[("bear", 60), ("~basic/forest", 190)]), deck(&[("bear", 60), ("~basic/mountain", 190)])];
    let mut g = table(id, 0, human(), decks);
    let mut s = g.state().unwrap();
    for turn in 0..turns {
        let seat = s.active;
        if turn > 0 {
            push(&mut g, &mut s, seat, Action::UntapAll);
            push(&mut g, &mut s, seat, Action::Draw { count: 1 });
        }
        let hand = |s: &State, land: bool| -> Vec<Id> {
            let hand = s.sides[seat].hand.iter().copied();
            hand.filter(|&id| s.objects[id].card.starts_with("~basic/") == land).collect()
        };
        for id in hand(&s, true).into_iter().take(if turn % 5 == 0 { 2 } else { 1 }) {
            push(&mut g, &mut s, seat, to(id, Zone::Battlefield));
            push(&mut g, &mut s, seat, Action::Tap { ids: vec![id] });
        }
        if let Some(&bear) = hand(&s, false).first() {
            push(&mut g, &mut s, seat, to(bear, Zone::Stack));
            push(&mut g, &mut s, seat, to(bear, Zone::Battlefield));
        }
        if turn % 10 == 3 {
            let at = g.log.len();
            push(&mut g, &mut s, seat, Action::Life { seat: Game::opponent(seat), delta: -1 });
            push(&mut g, &mut s, seat, Action::Say { text: "Oops.".into() });
            push(&mut g, &mut s, seat, Action::TakeBack { to: at });
            s = g.state().unwrap();
        }
        let hand = s.sides[seat].hand.clone();
        if hand.len() > HAND {
            let discard = hand[..hand.len() - HAND].to_vec();
            let action = Action::Move {
                ids: discard,
                to: Zone::Graveyard,
                place: Place::Top,
                face_down: false,
                controller: None,
            };
            push(&mut g, &mut s, seat, action);
        }
        push(&mut g, &mut s, seat, Action::Turn);
    }
    push(&mut g, &mut s, 1, Action::Concede);
    validate(&g).unwrap();
    g
}

/// The fastest of three runs, against noise from tests running beside it.
fn fastest(mut run: impl FnMut()) -> Duration {
    (0..3)
        .map(|_| {
            let started = Instant::now();
            run();
            started.elapsed()
        })
        .min()
        .unwrap_or_default()
}

#[test]
fn a_report_on_long_games_with_takebacks_costs_about_one_replay() {
    let one = long_game("long0", 400);
    let games: Vec<Game> = (0..10).map(|i| Game { id: format!("long{i}"), ..one.clone() }).collect();
    let r = report(&games);
    assert!(r.skipped.is_empty() && r.games.iter().all(GameResult::finished));
    assert!(r.friction.hints.iter().any(|h| h.code == "land-drop" && h.stem.starts_with("~basic/")));
    let undone: Vec<_> = r.friction.undone_actions.iter().map(|g| (g.code.as_str(), g.moments.len())).collect();
    assert_eq!(undone, [("life", 40 * games.len())]);
    // Loading a game already replays it once to validate it. The rules
    // hints walk it once more, not once per takeback.
    let report = fastest(|| drop(report(&games)));
    let replay = fastest(|| games.iter().for_each(|g| validate(g).unwrap()));
    eprintln!(
        "{} games of {} entries ({} takebacks): report {report:?}, validation {replay:?}",
        games.len(),
        one.log.len(),
        r.games[0].takebacks,
    );
    assert!(report < 5 * replay, "report {report:?}, validation {replay:?}");
}

#[test]
fn hints_are_each_entry_judged_against_its_own_moment() {
    let g = long_game("a", 40);
    let alive = live(&g.log);
    let expected: Vec<(usize, &str, String)> = (0..g.log.len())
        .filter(|&i| alive[i] && g.log[i].source == Source::Human)
        .flat_map(|i| rules::check_entry(&g, i).into_iter().map(move |h| (i, h.code, h.text)))
        .collect();
    assert!(expected.iter().any(|h| h.1 == "land-drop"));
    assert!(g.log.iter().any(|e| matches!(e.action, Action::TakeBack { .. })));
    assert_eq!(tally::hints(&g, &alive), expected);
}
