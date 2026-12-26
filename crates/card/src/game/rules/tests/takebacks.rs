//! Takebacks in a long log: [`check_log`] goes back to a table it kept
//! instead of replaying from the start, and still judges every entry as
//! [`check_entry`] does.
use super::*;
use std::time::{Duration, Instant};

/// [`check_entry`] on every entry, the slow way.
fn each(g: &Game) -> Vec<Hint> {
    (0..g.log.len()).flat_map(|i| check_entry(g, i).into_iter().map(move |h| Hint { at: i, ..h })).collect()
}

/// Ann (who goes first) and Bo with these hands over ten forests each,
/// and a 4/4 for `{3}{G}` among the cards.
fn game(hands: [&[&str]; SEATS]) -> Game {
    let mut cards = cards();
    cards.insert("giant".into(), card("Giant", "Creature — Giant", "{3}{G}", "", "4/4"));
    let deck = |seat: usize| {
        let mut deck = vec!["forest".to_owned(); 10];
        deck.extend(hands[seat].iter().rev().map(|s| s.to_string()));
        deck
    };
    let player = |seat: usize, name: &str| Player { name: name.into(), deck: deck(seat), ..Player::default() };
    let mut g = Game {
        id: store::new_id(),
        seed: 3,
        players: vec![player(0, "Ann"), player(1, "Bo")],
        cards,
        ..Game::default()
    };
    for seat in 0..SEATS {
        g.log.push(Entry::new(seat, Source::Local, Action::Say { text: "Stacked deck.".into() }, 0));
    }
    for (seat, hand) in hands.iter().enumerate() {
        g.log.push(Entry::new(seat, Source::Local, Action::Draw { count: hand.len() }, 0));
    }
    validate(&g).unwrap();
    g
}

/// Ann does it; its log index.
fn ann(g: &mut Game, action: Action) -> usize {
    g.act(0, Source::Human, action, 0).unwrap();
    g.log.len() - 1
}

fn hand(g: &Game, name: &str) -> Vec<Id> {
    let s = g.state().unwrap();
    s.sides[0].hand.iter().copied().filter(|&id| s.card(g, id).unwrap().name == name).collect()
}

#[test]
fn a_takeback_into_the_taps_that_paid_for_a_spell_leaves_less_mana_floating() {
    let mut g = game([&["bear", "giant", "giant"], &["bear"]]);
    ann(&mut g, Action::Token { stem: Some("forest".into()), card: None, count: 40 });
    let forests = g.state().unwrap().sides[0].battlefield.clone();
    for _ in 0..25 {
        ann(&mut g, Action::Phase { phase: Phase::Main });
    }
    let (bear, giants) = (hand(&g, "Bear")[0], hand(&g, "Giant"));
    // Standing moves: the two opening draws, the tokens, 25 phases, then
    // the Bear (the 29th) and its 40 taps: 40 mana, 38 floating after it.
    // The tables kept after 32 and 64 moves fall among those taps.
    ann(&mut g, to(&[bear], Zone::Stack));
    let taps: Vec<usize> = forests.iter().map(|&id| ann(&mut g, Action::Tap { ids: vec![id] })).collect();
    // Four taps stay: the Bear leaves 2 mana, not 38, so the Giant is
    // short. The table kept after 32 moves stays, with the mana it has now.
    ann(&mut g, Action::TakeBack { to: taps[4] });
    let first = ann(&mut g, to(&[giants[0]], Zone::Stack));
    // One tap stays: the Bear was short too, and nothing floats. Every
    // table kept since the Bear is gone; it is paid again.
    ann(&mut g, Action::TakeBack { to: taps[1] });
    let second = ann(&mut g, to(&[giants[1]], Zone::Stack));
    let hints = check_log(&g);
    assert_eq!(hints, each(&g));
    let mana: Vec<usize> = hints.iter().filter(|h| h.code == "mana").map(|h| h.at).collect();
    assert_eq!(mana, [first, second], "{hints:?}");
}

/// Twenty thousand entries, nearly half of them takebacks.
fn long_log() -> Game {
    let mut g = game([&["bear"], &["bear"]]);
    let bear = hand(&g, "Bear")[0];
    let mut log = std::mem::take(&mut g.log);
    let push = |log: &mut Vec<Entry>, action: Action| {
        log.push(Entry::new(0, Source::Human, action, 0));
        log.len() - 1
    };
    for _ in 0..10 {
        push(&mut log, Action::Token { stem: Some("forest".into()), card: None, count: 100 });
    }
    // Objects: 11 cards each, then the forests.
    let forests: Vec<Id> = (2 * 11..2 * 11 + 1_000).collect();
    // Undo, undo, undo: each takeback one step further back.
    let start = log.len();
    for _ in 0..3_000 {
        push(&mut log, Action::Phase { phase: Phase::Main });
    }
    for i in 0..3_000 {
        push(&mut log, Action::TakeBack { to: start + 2_999 - i });
    }
    // A spell paid by a long run of taps, then those taps undone one by one.
    push(&mut log, to(&[bear], Zone::Stack));
    let taps: Vec<usize> =
        (0..2_000).map(|i| push(&mut log, Action::Tap { ids: vec![forests[i % forests.len()]] })).collect();
    for &tap in taps.iter().rev() {
        push(&mut log, Action::TakeBack { to: tap });
    }
    // Do and undo, with the whole battlefield in every move.
    while log.len() + 2 <= MAX_LOG {
        let i = log.len();
        let action = if i.is_multiple_of(4) {
            Action::Tap { ids: forests.clone() }
        } else {
            Action::Phase { phase: Phase::End }
        };
        push(&mut log, action);
        push(&mut log, Action::TakeBack { to: i });
    }
    g.log = log;
    g
}

#[test]
fn checking_a_long_log_with_many_takebacks_costs_about_one_replay() {
    let g = long_log();
    let clock = Instant::now();
    validate(&g).unwrap();
    let replay = clock.elapsed();
    let clock = Instant::now();
    let hints = check_log(&g);
    let checked = clock.elapsed();
    eprintln!("{} entries: check_log {checked:?}, validation {replay:?}", g.log.len());
    assert!(hints.iter().all(|h| h.code != "table"), "{:?}", hints.iter().find(|h| h.code == "table"));
    // Debug builds are slow; replaying at every takeback took far longer.
    assert!(checked < Duration::from_secs(60), "took {checked:?}");
    assert!(checked < 10 * replay + Duration::from_secs(2), "check_log {checked:?}, validation {replay:?}");
}
