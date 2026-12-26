use super::*;
use crate::game::rules::tests::{card, find, table, to};
use crate::game::setup;

/// Cards in every color, with the keywords combat knows, and some the
/// scripted player leaves alone (instants, sorceries, an Aura, `{X}`).
fn pool() -> BTreeMap<String, Card> {
    let all = [
        ("squire", card("Squire", "Creature — Human", "{W}", "", "1/2")),
        ("knight", card("Knight", "Creature — Human Knight", "{1}{W}", "First strike", "2/2")),
        ("angel", card("Angel", "Creature — Angel", "{3}{W}{W}", "Flying, vigilance", "4/4")),
        ("bonds", card("Bonds", "Enchantment — Aura", "{1}{W}", "Enchant creature", "")),
        ("sage", card("Sage", "Legendary Planeswalker — Sage", "{2}{W}{U}", "+1: Draw a card.", "")),
        ("sprite", card("Sprite", "Creature — Faerie", "{U}", "Flying", "1/1")),
        ("drake", card("Drake", "Creature — Drake", "{2}{U}", "Flying", "2/2")),
        ("mist", card("Mist", "Creature — Wall", "{1}{U}", "Defender", "0/5")),
        ("negate", card("Negate", "Instant", "{U}{U}", "Counter target spell.", "")),
        ("rat", card("Rat", "Creature — Rat", "{B}", "Deathtouch", "1/1")),
        ("zombie", card("Zombie", "Creature — Zombie", "{1}{B}", "", "2/2")),
        ("horror", card("Horror", "Creature — Horror", "{3}{B}{B}", "Lifelink", "5/4")),
        ("doom", card("Doom", "Sorcery", "{1}{B}", "Destroy target creature.", "")),
        ("goblin", card("Goblin", "Creature — Goblin", "{R}", "Haste", "1/1")),
        ("ogre", card("Ogre", "Creature — Ogre", "{2}{R}", "", "3/3")),
        ("dragon", card("Dragon", "Creature — Dragon", "{4}{R}{R}", "Flying, trample", "5/5")),
        ("shock", card("Shock", "Instant", "{R}", "Shock deals 2 damage to any target.", "")),
        ("elf", card("Elf", "Creature — Elf Druid", "{G}", "{T}: Add {G}.", "1/1")),
        ("bear", card("Bear", "Creature — Bear", "{1}{G}", "", "2/2")),
        ("spider", card("Spider", "Creature — Spider", "{2}{G}", "Reach", "1/4")),
        ("wurm", card("Wurm", "Creature — Wurm", "{4}{G}{G}", "Trample", "6/6")),
        ("hydra", card("Hydra", "Creature — Hydra", "{X}{G}", "This enters with X +1/+1 counters.", "0/0")),
        ("growth", card("Growth", "Sorcery", "{G}", "Search your library for a basic land card.", "")),
        ("centaur", card("Centaur", "Creature — Centaur", "{1}{G}{W}", "", "3/3")),
        ("imp", card("Imp", "Creature — Imp", "{B/R}{B/R}", "Menace", "2/2")),
        ("rock", card("Rock", "Artifact", "{2}", "{T}: Add {C}.", "")),
        ("golem", card("Golem", "Artifact Creature — Golem", "{4}", "", "3/3")),
    ];
    all.into_iter().map(|(stem, c)| (stem.to_owned(), c)).collect()
}

fn local_game(seed: u64) -> Game {
    let decks = setup::quick(&pool(), seed).unwrap();
    let seats = decks.map(|deck| setup::Seat { name: deck.name.clone(), control: Control::Local, deck });
    setup::new_game(seed, (seed % 2) as usize, seats, BTreeMap::new(), BTreeMap::new(), None, 0).unwrap()
}

fn hand_over(action: &Action) -> bool {
    matches!(action, Action::Pass | Action::Turn | Action::Concede)
}

/// One call for whoever has the move: its entries, checked and recorded.
fn step(g: &mut Game, at: i64) -> Vec<Entry> {
    let seat = g.state().unwrap().priority;
    let entries = turn(g, seat, at).unwrap();
    assert!(!entries.is_empty(), "an empty batch");
    assert!(hand_over(&entries.last().unwrap().action), "no hand-over: {entries:?}");
    assert_eq!(entries.iter().filter(|e| hand_over(&e.action)).count(), 1, "{entries:?}");
    assert!(entries.iter().all(|e| e.seat == seat && e.source == Source::Local && !e.reason.is_empty()));
    let actions: Vec<Action> = entries.iter().map(|e| e.action.clone()).collect();
    let hints = rules::check(g, seat, &actions);
    assert!(hints.is_empty(), "turn {}: {hints:?}\n{entries:#?}", g.state().unwrap().turn);
    g.record_all(entries.clone()).unwrap();
    entries
}

#[test]
fn two_local_players_play_a_whole_game_to_a_concession() {
    for seed in 0..6 {
        let mut g = local_game(seed);
        let mut calls = 0;
        while g.state().unwrap().loser.is_none() {
            assert!(calls < 1_000, "seed {seed}: no end after {calls} calls");
            step(&mut g, calls);
            calls += 1;
        }
        validate(&g).unwrap();
        assert_eq!(rules::check_log(&g), [], "seed {seed}");
        let s = g.state().unwrap();
        let reason = &g.log.last().unwrap().reason;
        assert!(reason.starts_with("Conceding") || reason == "No cards left to draw.", "{reason}");
        let attacked = g.log.iter().any(|e| matches!(e.action, Action::Attack { .. }));
        let cast = g.log.iter().filter(|e| e.reason.starts_with("Cast ")).count();
        assert!(attacked && cast > 4, "seed {seed}: {cast} spells, attacked: {attacked}");
        for e in g.log.iter().filter(|e| e.reason.starts_with("Cast ")) {
            let Action::Move { ids, .. } = &e.action else { panic!("{e:?}") };
            let c = s.card(&g, ids[0]).unwrap();
            assert!(castable(c), "seed {seed}: cast {}", c.name);
        }
    }
}

#[test]
fn the_local_player_plays_a_land_and_casts_what_it_can_pay_for() {
    let hand = ["forest", "elf", "forest", "bear", "mountain", "shock", "forest"];
    let mut g = table([&hand, &hand], [&[], &[]]);
    let entries = step(&mut g, 0);
    let elf = find(&g, 0, Zone::Battlefield, "Elf");
    let forest = find(&g, 0, Zone::Battlefield, "Forest");
    let actions: Vec<Action> = entries.into_iter().map(|e| e.action).collect();
    assert_eq!(
        actions,
        [
            Action::Phase { phase: Phase::Main },
            to(&[forest], Zone::Battlefield),
            Action::Tap { ids: vec![forest] },
            to(&[elf], Zone::Stack),
            to(&[elf], Zone::Battlefield),
            Action::Turn,
        ]
    );
    // Bo untaps nothing, draws, and casts the Elf; Ann then untaps and
    // casts the Bear off the Elf and a land, keeping the Shock.
    step(&mut g, 1);
    let entries = step(&mut g, 2);
    assert_eq!(entries[0].action, Action::UntapAll);
    assert_eq!(entries[1].action, Action::Draw { count: 1 });
    let s = g.state().unwrap();
    assert!(s.sides[0].battlefield.iter().any(|&id| s.card(&g, id).unwrap().name == "Bear"));
    assert!(s.sides[0].hand.iter().any(|&id| s.card(&g, id).unwrap().name == "Shock"));
}

fn act(g: &mut Game, seat: usize, actions: Vec<Action>) {
    let entries = actions.into_iter().map(|a| Entry::new(seat, Source::Human, a, 0)).collect();
    g.record_all(entries).unwrap();
}

fn token(stem: &str) -> Action {
    Action::Token { stem: Some(stem.into()), card: None, count: 1 }
}

/// Ann (seat 0) attacks with a Goblin and an Ogre made on turn 1; Bo
/// (seat 1), at `life`, has an Ogre and a Wall, and the move.
fn combat(life: i32) -> (Game, [Id; 4]) {
    let hand = ["forest"; 6];
    let mut g = table([&hand, &hand], [&[], &[]]);
    act(&mut g, 0, vec![token("goblin"), token("ogre"), Action::Turn]);
    act(&mut g, 1, vec![Action::Draw { count: 1 }, token("ogre"), token("wall"), Action::Turn]);
    let s = g.state().unwrap();
    let ids =
        [s.sides[0].battlefield[0], s.sides[0].battlefield[1], s.sides[1].battlefield[0], s.sides[1].battlefield[1]];
    let attack = vec![
        Action::Draw { count: 1 },
        Action::Life { seat: 1, delta: life - LIFE },
        Action::Phase { phase: Phase::Combat },
        Action::Attack { ids: ids[..2].to_vec() },
        Action::Pass,
    ];
    act(&mut g, 0, attack);
    (g, ids)
}

#[test]
fn the_local_player_blocks_to_kill_and_survive_or_when_lethal_is_coming() {
    let (mut g, [goblin, ogre, theirs, wall]) = combat(LIFE);
    let blocks: Vec<Action> = step(&mut g, 0).into_iter().map(|e| e.action).collect();
    assert_eq!(blocks, [Action::Block { id: theirs, attacker: goblin }, Action::Pass]);
    // At three life the Ogre's damage is lethal: the Wall blocks it too.
    let (mut g, _) = combat(3);
    let blocks: Vec<Action> = step(&mut g, 0).into_iter().map(|e| e.action).collect();
    assert_eq!(
        blocks,
        [Action::Block { id: theirs, attacker: goblin }, Action::Block { id: wall, attacker: ogre }, Action::Pass]
    );
}

#[test]
fn the_local_player_settles_combat_by_power_and_toughness() {
    let (mut g, [goblin, ogre, theirs, _]) = combat(LIFE);
    let block = Entry::new(1, Source::Human, Action::Block { id: theirs, attacker: goblin }, 0);
    g.record_all(vec![block, Entry::new(1, Source::Human, Action::Pass, 0)]).unwrap();
    let actions: Vec<Action> = step(&mut g, 0).into_iter().map(|e| e.action).collect();
    assert_eq!(
        actions,
        [
            Action::Life { seat: 1, delta: -3 },
            to(&[goblin], Zone::Graveyard),
            Action::Phase { phase: Phase::Main2 },
            Action::Turn,
        ]
    );
    let s = g.state().unwrap();
    assert_eq!((s.sides[1].life, s.active), (17, 1));
    assert!(s.objects[goblin].zone.is_none(), "a token that dies is gone");
    assert_eq!(s.objects[ogre].zone, Some(Zone::Battlefield));
}

#[test]
fn first_strike_deathtouch_and_trample_change_a_fight() {
    use combat::{Body, fight};
    let body = |id, power, toughness| Body { id, power, toughness, ..Body::default() };
    let striker = Body { first: true, ..body(1, 2, 2) };
    assert_eq!(fight(&striker, &[body(2, 3, 2)]).dead, [2], "the blocker dies before it strikes back");
    let rat = Body { deathtouch: true, ..body(3, 1, 1) };
    assert_eq!(fight(&body(4, 6, 6), std::slice::from_ref(&rat)).dead, [4, 3]);
    let wurm = Body { trample: true, lifelink: true, ..body(5, 6, 6) };
    let f = fight(&wurm, &[body(6, 1, 2)]);
    assert_eq!((f.dead, f.to_player, f.gained), (vec![6], 4, [6, 0]));
    let wall = Body { indestructible: true, ..body(7, 0, 1) };
    assert!(fight(&body(8, 5, 5), &[wall]).dead.is_empty());
}

#[test]
fn power_and_toughness_add_counters_and_notes() {
    let (mut g, [goblin, ogre, ..]) = combat(LIFE);
    let note = Action::Note { id: ogre, text: "+3/+3 until end of turn".into() };
    let counters = [
        Action::Counter { id: ogre, kind: "+1/+1".into(), delta: 2 },
        Action::Counter { id: ogre, kind: "-1/-1".into(), delta: 1 },
    ];
    let actions: Vec<Entry> = counters.into_iter().chain([note]).map(|a| Entry::new(0, Source::Human, a, 0)).collect();
    let s = g.record_all(actions).unwrap();
    assert_eq!(power_toughness(&g, &s, ogre), (7, 7));
    assert_eq!(power_toughness(&g, &s, goblin), (1, 1));
    g.cards.insert("star".into(), card("Star", "Creature", "{1}", "", "*/1+*"));
    let s = g.record(Entry::new(0, Source::Human, token("star"), 0)).unwrap();
    assert_eq!(power_toughness(&g, &s, s.objects.len() - 1), (0, 0));
}

#[test]
fn the_local_player_concedes_when_it_has_lost_and_waits_for_the_other_seats_spell() {
    let (mut g, _) = combat(LIFE);
    assert!(turn(&g, 0, 0).is_err(), "Bo has the move");
    g.record(Entry::new(0, Source::Human, Action::Life { seat: 1, delta: -20 }, 0)).unwrap();
    let entries = step(&mut g, 0);
    assert_eq!((entries[0].action.clone(), entries[0].reason.as_str()), (Action::Concede, "Conceding: no life left."));
    assert!(turn(&g, 0, 0).is_err(), "the game is over");
    // Bo answers the attack with a spell: Ann waits for him to carry it out.
    let (mut g, _) = combat(LIFE);
    let s = g.record(Entry::new(1, Source::Human, token("shock"), 0)).unwrap();
    let shock = *s.sides[1].battlefield.last().unwrap();
    let respond = [to(&[shock], Zone::Stack), Action::Pass].map(|a| Entry::new(1, Source::Human, a, 0));
    g.record_all(respond.to_vec()).unwrap();
    let actions: Vec<Action> = step(&mut g, 0).into_iter().map(|e| e.action).collect();
    assert_eq!(actions, [Action::Pass]);
}
