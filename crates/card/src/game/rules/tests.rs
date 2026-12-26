use super::super::rng::Rng;
use super::*;

mod takebacks;

pub(in crate::game) fn card(name: &str, types: &str, cost: &str, text: &str, pt: &str) -> Card {
    let (power, toughness) = pt.split_once('/').map_or((None, None), |(p, t)| (Some(p.into()), Some(t.into())));
    Card {
        type_line: Some(types.into()),
        mana_cost: (!cost.is_empty()).then(|| cost.into()),
        rules_text: (!text.is_empty()).then(|| text.into()),
        power,
        toughness,
        ..Card::named(name)
    }
}

pub(in crate::game) fn cards() -> BTreeMap<String, Card> {
    let all = [
        ("forest", card("Forest", "Basic Land — Forest", "", "", "")),
        ("mountain", card("Mountain", "Basic Land — Mountain", "", "", "")),
        ("bear", card("Bear", "Creature — Bear", "{1}{G}", "", "2/2")),
        ("elf", card("Elf", "Creature — Elf Druid", "{G}", "{T}: Add {G}.", "1/1")),
        ("goblin", card("Goblin", "Creature — Goblin", "{R}", "Haste", "1/1")),
        ("ogre", card("Ogre", "Creature — Ogre", "{2}{R}", "", "3/3")),
        ("bird", card("Bird", "Creature — Bird", "{G}", "Flying", "1/1")),
        ("wall", card("Wall", "Creature — Wall", "{1}{G}", "Defender", "0/4")),
        ("shock", card("Shock", "Instant", "{R}", "Shock deals 2 damage to any target.", "")),
        ("growth", card("Growth", "Sorcery", "{G}", "Search your library for a basic land card.", "")),
    ];
    all.into_iter().map(|(stem, c)| (stem.to_owned(), c)).collect()
}

/// A table with stacked decks: each seat's opening hand, then its next
/// draws in order, over ten forests. Seat 0 (Ann) goes first.
pub(in crate::game) fn table(hands: [&[&str]; SEATS], draws: [&[&str]; SEATS]) -> Game {
    let deck = |seat: usize| {
        let mut deck = vec!["forest".to_owned(); 10];
        deck.extend(draws[seat].iter().rev().map(|s| s.to_string()));
        deck.extend(hands[seat].iter().rev().map(|s| s.to_string()));
        deck
    };
    let player = |seat: usize, name: &str| Player { name: name.into(), deck: deck(seat), ..Player::default() };
    let mut game = Game {
        id: store::new_id(),
        seed: 1,
        players: vec![player(0, "Ann"), player(1, "Bo")],
        cards: cards(),
        ..Game::default()
    };
    for seat in 0..SEATS {
        game.log.push(Entry::new(seat, Source::Local, Action::Say { text: "Stacked deck.".into() }, 0));
    }
    for (seat, hand) in hands.iter().enumerate() {
        game.log.push(Entry::new(seat, Source::Local, Action::Draw { count: hand.len() }, 0));
    }
    validate(&game).unwrap();
    game
}

/// The first object of `seat`'s `zone` named `name`.
pub(in crate::game) fn find(g: &Game, seat: usize, zone: Zone, name: &str) -> Id {
    let s = g.state().unwrap();
    *s.zone(seat, zone).iter().find(|&&id| s.card(g, id).unwrap().name == name).unwrap()
}

pub(in crate::game) fn to(ids: &[Id], zone: Zone) -> Action {
    Action::Move { ids: ids.to_vec(), to: zone, place: Place::Top, face_down: false, controller: None }
}

/// Checks a batch, records it, and gives the checks' codes.
fn play(g: &mut Game, seat: usize, actions: Vec<Action>) -> Vec<&'static str> {
    let hints = check(g, seat, &actions);
    let entries = actions.into_iter().map(|a| Entry::new(seat, Source::Human, a, 0)).collect();
    g.record_all(entries).unwrap();
    hints.into_iter().map(|h| h.code).collect()
}

fn codes(hints: &[Hint]) -> Vec<&'static str> {
    hints.iter().map(|h| h.code).collect()
}

fn start() -> Vec<Action> {
    vec![Action::UntapAll, Action::Draw { count: 1 }, Action::Phase { phase: Phase::Main }]
}

const ANN: [&str; 7] = ["forest", "elf", "forest", "bear", "mountain", "goblin", "forest"];
const BO: [&str; 7] = ["forest", "forest", "bear", "bear", "wall", "shock", "mountain"];

#[test]
fn an_ordinary_game_gives_no_hints() {
    let mut g = table([&ANN, &BO], [&["forest", "ogre"], &["forest", "bird"]]);
    let land = |g: &Game, seat, name| to(&[find(g, seat, Zone::Hand, name)], Zone::Battlefield);
    // Ann, turn 1: a land and an Elf, no draw.
    let forest = find(&g, 0, Zone::Hand, "Forest");
    let elf = find(&g, 0, Zone::Hand, "Elf");
    let turn = vec![
        Action::Phase { phase: Phase::Main },
        land(&g, 0, "Forest"),
        Action::Tap { ids: vec![forest] },
        to(&[elf], Zone::Stack),
        to(&[elf], Zone::Battlefield),
        Action::Turn,
    ];
    assert_eq!(play(&mut g, 0, turn), Vec::<&str>::new());
    // Bo, turn 2: untap, draw, a land, pass.
    let mut turn = start();
    turn.extend([land(&g, 1, "Forest"), Action::Turn]);
    assert_eq!(play(&mut g, 1, turn), Vec::<&str>::new());
    // Ann, turn 3: a Bear off a Forest and the Elf, then attack with nothing
    // sick, and Bo doesn't block.
    let mut turn = start();
    turn.push(land(&g, 0, "Mountain"));
    assert_eq!(play(&mut g, 0, turn), Vec::<&str>::new());
    let bear = find(&g, 0, Zone::Hand, "Bear");
    let goblin = find(&g, 0, Zone::Hand, "Goblin");
    let mountain = find(&g, 0, Zone::Battlefield, "Mountain");
    let cast = vec![
        Action::Tap { ids: vec![forest, elf] },
        to(&[bear], Zone::Stack),
        to(&[bear], Zone::Battlefield),
        // Tapped after showing the card, as paper players do.
        to(&[goblin], Zone::Stack),
        Action::Tap { ids: vec![mountain] },
        to(&[goblin], Zone::Battlefield),
        Action::Phase { phase: Phase::Combat },
        Action::Attack { ids: vec![goblin] },
        Action::Tap { ids: vec![goblin] },
        Action::Pass,
    ];
    assert_eq!(play(&mut g, 0, cast), Vec::<&str>::new());
    assert_eq!(play(&mut g, 1, vec![Action::Pass]), Vec::<&str>::new());
    let end = vec![Action::Life { seat: 1, delta: -1 }, Action::Phase { phase: Phase::Main2 }, Action::Turn];
    assert_eq!(play(&mut g, 0, end), Vec::<&str>::new());
    // Bo, turn 4: a Bear, and Ann's Goblin and Bear block nothing.
    let mut turn = start();
    let (old, new) = (g.state().unwrap().sides[1].battlefield[0], find(&g, 1, Zone::Hand, "Forest"));
    let bear = find(&g, 1, Zone::Hand, "Bear");
    turn.extend([to(&[new], Zone::Battlefield), to(&[bear], Zone::Stack), Action::Tap { ids: vec![old, new] }]);
    turn.extend([to(&[bear], Zone::Battlefield), Action::Turn]);
    assert_eq!(play(&mut g, 1, turn), Vec::<&str>::new());
    assert_eq!(check_log(&g), [], "the log agrees with the batches");
}

#[test]
fn a_second_land_or_one_on_the_other_seats_turn_is_wrong() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let forests: Vec<Id> = [0, 2, 6].map(|i| g.state().unwrap().sides[0].hand[i]).to_vec();
    let hints = check(&g, 0, &[to(&[forests[0]], Zone::Battlefield), to(&[forests[1]], Zone::Battlefield)]);
    assert_eq!(hints, [Hint { at: 1, level: Level::Wrong, code: "land-drop", text: hints[0].text.clone() }]);
    assert!(hints[0].text.contains("already played a land"));
    let bo = find(&g, 1, Zone::Hand, "Forest");
    let hints = check(&g, 1, &[to(&[bo], Zone::Battlefield)]);
    assert_eq!((codes(&hints), hints[0].level), (vec!["land-drop"], Level::Wrong));
    // Something that allows more lands makes it a question.
    g.cards.get_mut("ogre").unwrap().rules_text = Some("You may play an additional land on each of your turns.".into());
    play(&mut g, 0, vec![Action::Token { stem: Some("ogre".into()), card: None, count: 1 }]);
    let hints = check(&g, 0, &[to(&[forests[0]], Zone::Battlefield), to(&[forests[1]], Zone::Battlefield)]);
    assert_eq!((codes(&hints), hints[0].level), (vec!["land-drop"], Level::Check));
}

#[test]
fn a_spell_its_tapped_mana_doesnt_cover_is_a_mana_question() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let (forest, mountain) = (find(&g, 0, Zone::Hand, "Forest"), find(&g, 0, Zone::Hand, "Mountain"));
    let (elf, bear) = (find(&g, 0, Zone::Hand, "Elf"), find(&g, 0, Zone::Hand, "Bear"));
    play(&mut g, 0, vec![to(&[forest, mountain], Zone::Battlefield)]);
    let hints = check(&g, 0, &[to(&[elf], Zone::Stack)]);
    assert_eq!((codes(&hints), hints[0].level), (vec!["mana"], Level::Check));
    assert_eq!(hints[0].text, "Ann casts Elf ({G}) with nothing tapped for it.");
    // The wrong color, then the right one before or right after the card.
    let hints = check(&g, 0, &[Action::Tap { ids: vec![mountain] }, to(&[elf], Zone::Stack)]);
    assert_eq!(codes(&hints), ["mana"]);
    assert!(check(&g, 0, &[Action::Tap { ids: vec![forest] }, to(&[elf], Zone::Battlefield)]).is_empty());
    assert!(check(&g, 0, &[to(&[elf], Zone::Stack), Action::Tap { ids: vec![forest] }]).is_empty());
    let late = [to(&[elf], Zone::Stack), Action::Say { text: "Hm.".into() }, Action::Draw { count: 1 }];
    assert_eq!(codes(&check(&g, 0, &late))[..1], ["mana"], "a tap after another action is too late");
    // Two mana tapped at once pay for two spells in a row.
    let both = [Action::Tap { ids: vec![forest, mountain] }, to(&[elf], Zone::Battlefield), to(&[bear], Zone::Stack)];
    assert_eq!(codes(&check(&g, 0, &both)), ["mana"], "the Bear needs a second green or third mana");
    let goblin = find(&g, 0, Zone::Hand, "Goblin");
    let both = [Action::Tap { ids: vec![forest, mountain] }, to(&[elf], Zone::Battlefield), to(&[goblin], Zone::Stack)];
    assert!(check(&g, 0, &both).is_empty());
    let over = [Action::Tap { ids: vec![forest, mountain] }, to(&[elf], Zone::Stack), to(&[goblin], Zone::Stack)];
    assert_eq!(codes(&check(&g, 0, &over)), ["timing"], "a creature over a spell on the stack");
    // Logged entries are judged the same, taps after the cast included.
    play(&mut g, 0, vec![to(&[elf], Zone::Stack), Action::Tap { ids: vec![forest] }]);
    let at = g.log.len() - 2;
    assert_eq!(check_entry(&g, at), []);
    assert_eq!(check_entry(&g, at + 1), []);
}

#[test]
fn summoning_sick_and_tapped_creatures_are_noticed_in_combat() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let token = |stem: &str| Action::Token { stem: Some(stem.into()), card: None, count: 1 };
    play(&mut g, 0, vec![token("bear"), token("goblin"), token("elf")]);
    let s = g.state().unwrap();
    let (bear, goblin, elf) = (s.sides[0].battlefield[0], s.sides[0].battlefield[1], s.sides[0].battlefield[2]);
    let hints = check(&g, 0, &[Action::Attack { ids: vec![bear, goblin] }]);
    assert_eq!(
        (codes(&hints), hints[0].text.as_str()),
        (vec!["sick"], "Bear can't attack yet: summoning sick, without haste.")
    );
    assert_eq!(codes(&check(&g, 0, &[Action::Tap { ids: vec![elf] }])), ["sick"], "the Elf taps for mana");
    assert!(check(&g, 0, &[Action::Tap { ids: vec![bear] }]).is_empty(), "the Bear may be tapped by a cost");
    let f = facts(&g, &g.state().unwrap());
    assert_eq!(f.seats[0].sick, [bear, elf]);
    assert_eq!(f.seats[0].mana, [0, 0, 0, 0, 0, 0], "a sick Elf makes no mana yet");
    // Next turn they may attack, but not once tapped before combat.
    play(&mut g, 0, vec![Action::Turn]);
    play(&mut g, 1, vec![Action::Draw { count: 1 }, Action::Turn]);
    play(&mut g, 0, start());
    assert!(check(&g, 0, &[Action::Tap { ids: vec![bear] }, Action::Attack { ids: vec![bear] }]).is_empty());
    let early = [Action::Tap { ids: vec![bear] }, Action::Draw { count: 1 }, Action::Attack { ids: vec![bear] }];
    assert!(codes(&check(&g, 0, &early)).contains(&"tapped-attacker"));
    // Bo blocks with a tapped creature, with Ann's, and blocks his own.
    play(&mut g, 1, vec![token("bear"), token("wall")]);
    let s = g.state().unwrap();
    let (theirs, wall) = (s.sides[1].battlefield[0], s.sides[1].battlefield[1]);
    play(&mut g, 0, vec![Action::Attack { ids: vec![bear, goblin] }, Action::Tap { ids: vec![bear, goblin] }]);
    play(&mut g, 1, vec![Action::Tap { ids: vec![theirs] }]);
    let block = |id, attacker| Action::Block { id, attacker };
    assert_eq!(codes(&check(&g, 1, &[block(theirs, bear)])), ["tapped-blocker"]);
    assert_eq!(codes(&check(&g, 1, &[block(elf, bear)])), ["control"]);
    assert_eq!(codes(&check(&g, 0, &[block(elf, bear)])), ["control"], "Ann blocks her own attacker");
    assert!(check(&g, 1, &[block(wall, bear)]).is_empty());
    assert_eq!(codes(&check(&g, 0, &[Action::Attack { ids: vec![wall] }])), ["control"]);
}

#[test]
fn flying_defender_and_noncreatures_are_combat_questions() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let token = |stem: &str| Action::Token { stem: Some(stem.into()), card: None, count: 1 };
    play(&mut g, 1, vec![token("wall"), token("bird")]);
    let forest = find(&g, 0, Zone::Hand, "Forest");
    play(&mut g, 0, vec![token("bird"), token("bear"), to(&[forest], Zone::Battlefield)]);
    play(&mut g, 0, vec![Action::Turn]);
    play(&mut g, 1, vec![Action::Draw { count: 1 }, Action::Turn]);
    let s = g.state().unwrap();
    let (bird, bear, land) = (s.sides[0].battlefield[0], s.sides[0].battlefield[1], s.sides[0].battlefield[2]);
    let (wall, theirs) = (s.sides[1].battlefield[0], s.sides[1].battlefield[1]);
    play(&mut g, 0, start());
    assert_eq!(codes(&check(&g, 0, &[Action::Attack { ids: vec![land] }])), ["not-creature"]);
    play(&mut g, 0, vec![Action::Attack { ids: vec![bird, bear] }, Action::Pass]);
    let block = |id, attacker| Action::Block { id, attacker };
    assert_eq!(codes(&check(&g, 1, &[block(wall, bird)])), ["evasion"]);
    assert!(check(&g, 1, &[block(theirs, bird), block(wall, bear)]).is_empty());
    play(&mut g, 1, vec![Action::Pass]);
    play(&mut g, 0, vec![Action::Turn]);
    play(&mut g, 1, start());
    assert_eq!(codes(&check(&g, 1, &[Action::Attack { ids: vec![wall] }])), ["defender"]);
    assert_eq!(codes(&check(&g, 0, &[Action::Attack { ids: vec![bird] }])), ["turn"]);
}

#[test]
fn cards_without_flash_wait_for_their_main_phase_and_an_empty_stack() {
    let mut g = table([&ANN, &BO], [&[], &["growth"]]);
    let forest = find(&g, 0, Zone::Hand, "Forest");
    play(&mut g, 0, vec![to(&[forest], Zone::Battlefield), Action::Turn]);
    let (mountain, shock) = (find(&g, 1, Zone::Hand, "Mountain"), find(&g, 1, Zone::Hand, "Shock"));
    play(&mut g, 1, vec![Action::Draw { count: 1 }, to(&[mountain], Zone::Battlefield), Action::Turn]);
    play(&mut g, 0, start());
    let growth = find(&g, 1, Zone::Hand, "Growth");
    let hints = check(&g, 1, &[Action::Tap { ids: vec![mountain] }, to(&[shock], Zone::Stack)]);
    assert!(hints.is_empty(), "an instant on the other turn: {hints:?}");
    let hints = check(&g, 1, &[to(&[growth], Zone::Stack)]);
    assert_eq!(codes(&hints), ["timing", "mana"]);
    assert!(hints[0].text.starts_with("Growth is cast on Ann's turn"));
    // Ann casts a creature over Bo's Shock, then in combat.
    play(&mut g, 1, vec![Action::Tap { ids: vec![mountain] }, to(&[shock], Zone::Stack), Action::Pass]);
    let bear = find(&g, 0, Zone::Hand, "Bear");
    let cast = [Action::Tap { ids: vec![forest] }, to(&[bear], Zone::Stack)];
    assert_eq!(codes(&check(&g, 0, &cast)), ["timing", "mana"]);
    play(&mut g, 0, vec![to(&[shock], Zone::Graveyard), Action::Phase { phase: Phase::Combat }]);
    let hints = check(&g, 0, &[to(&[bear], Zone::Battlefield)]);
    assert!(hints[0].text.contains("in the combat phase"), "{hints:?}");
}

#[test]
fn untap_and_draw_steps_are_noticed_once_a_turn() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let (forest, elf) = (find(&g, 0, Zone::Hand, "Forest"), find(&g, 0, Zone::Hand, "Elf"));
    let hints = check(&g, 0, &[Action::Draw { count: 1 }]);
    let first = "The player who goes first skips the draw on their first turn.";
    assert_eq!((codes(&hints), hints[0].text.as_str()), (vec!["extra-draw"], first));
    let turn = vec![to(&[forest], Zone::Battlefield), Action::Tap { ids: vec![forest] }, to(&[elf], Zone::Battlefield)];
    assert_eq!(play(&mut g, 0, turn), Vec::<&str>::new());
    play(&mut g, 0, vec![Action::Turn]);
    // Bo forgets to draw.
    assert_eq!(codes(&check(&g, 1, &[Action::Turn])), ["draw-step"]);
    let shock = find(&g, 1, Zone::Hand, "Shock");
    let hints = check(&g, 1, &[to(&[shock], Zone::Stack), to(&[shock], Zone::Graveyard), Action::Turn]);
    assert_eq!(codes(&hints), ["draw-step", "mana"], "{hints:?}");
    assert_eq!(codes(&check(&g, 1, &[Action::Draw { count: 1 }, Action::Draw { count: 1 }])), ["extra-draw"]);
    assert_eq!(codes(&check(&g, 1, &[Action::Draw { count: 2 }])), ["extra-draw"]);
    assert_eq!(codes(&check(&g, 0, &[Action::Draw { count: 1 }])), ["extra-draw"], "Ann draws on Bo's turn");
    play(&mut g, 1, vec![Action::Draw { count: 1 }, Action::Turn]);
    // Ann's Forest is still tapped: she should untap first.
    let main = [
        Action::Draw { count: 1 },
        Action::Phase { phase: Phase::Main },
        to(&[find(&g, 0, Zone::Hand, "Forest")], Zone::Battlefield),
    ];
    let hints = check(&g, 0, &main);
    assert_eq!((codes(&hints), hints[0].at), (vec!["untap"], 1));
    assert!(check(&g, 0, &[Action::Untap { ids: vec![forest] }, main[1].clone()]).is_empty());
}

#[test]
fn ending_a_turn_checks_hand_size_and_the_stack() {
    let mut g = table([&ANN, &BO], [&["bird"; 3], &[]]);
    play(&mut g, 0, vec![Action::Turn]);
    play(&mut g, 1, vec![Action::Draw { count: 1 }, Action::Turn]);
    play(&mut g, 0, vec![Action::Draw { count: 1 }]);
    let hints = check(&g, 0, &[Action::Turn]);
    assert_eq!(
        (codes(&hints), hints[0].text.as_str()),
        (vec!["hand-size"], "Ann ends the turn with 8 cards in hand: discard down to seven.")
    );
    let bird = find(&g, 0, Zone::Hand, "Bird");
    let hints = check(
        &g,
        0,
        &[
            Action::Move {
                ids: vec![bird],
                to: Zone::Graveyard,
                place: Place::Top,
                face_down: false,
                controller: None,
            },
            Action::Turn,
        ],
    );
    assert!(hints.is_empty());
    let hints = check(&g, 1, &[Action::Turn]);
    assert_eq!(codes(&hints), ["turn", "hand-size"]);
    play(&mut g, 0, vec![Action::Token { stem: Some("shock".into()), card: None, count: 1 }]);
    let token = *g.state().unwrap().sides[0].battlefield.last().unwrap();
    play(&mut g, 0, vec![to(&[token], Zone::Stack), to(&[bird], Zone::Graveyard)]);
    assert_eq!(codes(&check(&g, 0, &[Action::Turn])), ["stack"]);
}

#[test]
fn cards_the_other_seat_keeps_hidden_are_noticed() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let theirs = find(&g, 1, Zone::Hand, "Shock");
    assert_eq!(codes(&check(&g, 0, &[Action::Look { seat: 1, count: 1 }])), ["hidden"]);
    assert!(check(&g, 0, &[Action::Look { seat: 0, count: 2 }]).is_empty());
    assert_eq!(codes(&check(&g, 0, &[to(&[theirs], Zone::Graveyard)])), ["hidden"]);
    assert_eq!(codes(&check(&g, 0, &[Action::Reveal { ids: vec![theirs] }])), ["hidden"]);
    // Shown first, it may be discarded by Ann's spell.
    play(&mut g, 1, vec![Action::Reveal { ids: vec![theirs] }]);
    assert!(check(&g, 0, &[to(&[theirs], Zone::Graveyard)]).is_empty());
    let hints = check(&g, 0, &[Action::Mulligan]);
    assert!(hints.is_empty(), "nothing has happened yet: {hints:?}");
    play(&mut g, 0, vec![Action::Turn]);
    assert_eq!(codes(&check(&g, 0, &[Action::Mulligan])), ["mulligan"]);
}

#[test]
fn a_logged_entry_is_judged_against_its_own_moment() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let forests: Vec<Id> = [0, 2, 6].map(|i| g.state().unwrap().sides[0].hand[i]).to_vec();
    play(&mut g, 0, vec![to(&[forests[0]], Zone::Battlefield)]);
    let second = to(&[forests[1]], Zone::Battlefield);
    let expected = check(&g, 0, std::slice::from_ref(&second));
    play(&mut g, 0, vec![second]);
    let at = g.log.len() - 1;
    assert_eq!(check_entry(&g, at), expected);
    assert_eq!(check_entry(&g, at - 1), []);
    // Taken back, it was still wrong when it was played. The first land
    // still counts.
    play(&mut g, 0, vec![Action::TakeBack { to: at }]);
    assert_eq!(check_entry(&g, at), expected);
    assert!(check(&g, 0, &[Action::Draw { count: 1 }, Action::TakeBack { to: g.log.len() }]).len() == 1);
    play(&mut g, 0, vec![to(&[forests[2]], Zone::Battlefield)]);
    assert_eq!(codes(&check_log(&g)), ["land-drop", "land-drop"]);
    assert_eq!(check_log(&g).iter().map(|h| h.at).collect::<Vec<_>>(), [at, g.log.len() - 1]);
    assert_eq!(check_entry(&g, 0), []);
    assert_eq!(check_entry(&g, 999), []);
}

#[test]
fn facts_count_lands_mana_and_who_should_lose() {
    let mut g = table([&ANN, &BO], [&[], &[]]);
    let forest = find(&g, 0, Zone::Hand, "Forest");
    play(&mut g, 0, vec![to(&[forest], Zone::Battlefield)]);
    play(&mut g, 0, vec![Action::Token { stem: Some("mountain".into()), card: None, count: 1 }]);
    let f = facts(&g, &g.state().unwrap());
    assert_eq!((f.turn, f.active, f.lands_played, f.untapped), (1, 0, 1, false));
    assert_eq!((f.seats[0].untapped_lands, f.seats[0].mana, f.seats[0].mana_total), (2, [0, 0, 0, 1, 1, 0], 2));
    assert!(f.seats[0].can_respond && !f.seats[1].can_respond);
    assert_eq!(f.should_lose, [None, None]);
    play(&mut g, 0, vec![Action::Tap { ids: vec![forest] }, Action::Life { seat: 1, delta: -20 }]);
    play(&mut g, 0, vec![Action::PlayerCounter { seat: 0, kind: "Poison".into(), delta: 10 }]);
    let f = facts(&g, &g.state().unwrap());
    assert_eq!((f.seats[0].untapped_lands, f.seats[0].mana_total), (1, 1));
    assert_eq!(f.should_lose, [Some("ten poison counters"), Some("no life left")]);
}

#[test]
fn mana_sources_read_basic_types_and_add_abilities() {
    let c = Colors::of;
    use crate::mana::ManaColor::*;
    let source = |types: &str, text: &str| mana_sources(&card("X", types, "", text, ""));
    assert_eq!(source("Basic Land — Forest", ""), [c(Green)]);
    assert_eq!(source("Land — Mountain Forest", ""), [c(Red).union(c(Green))]);
    assert_eq!(
        source("Land", "{T}: Add {C}.\n{T}: Add {R} or {G}."),
        [Colors::COLORLESS.union(c(Red)).union(c(Green))]
    );
    assert_eq!(source("Land", "{T}: Add {W}, {U}, or {B}."), [c(White).union(c(Blue)).union(c(Black))]);
    assert_eq!(source("Artifact", "{T}: Add {C}{C}."), [Colors::COLORLESS; 2]);
    assert_eq!(source("Artifact", "{T}, Sacrifice this: Add two mana of any one color."), [Colors::ANY_COLOR; 2]);
    assert_eq!(source("Creature — Elf", "{T}: Add {G}{G}."), [c(Green); 2]);
    assert_eq!(source("Creature — Elf", "When this enters, add {G}."), []);
    assert_eq!(source("Enchantment", "Add a +1/+1 counter. {T}: Draw a card."), []);
    assert_eq!(Colors::ANY_COLOR.symbol(), "{any}");
    assert_eq!(c(Red).union(c(Green)).symbol(), "{R/G}");
}

#[test]
fn costs_are_paid_by_color_hybrid_and_generic() {
    use crate::mana::ManaColor::*;
    let (g, r, w, any, colorless) =
        (Colors::of(Green), Colors::of(Red), Colors::of(White), Colors::ANY_COLOR, Colors::COLORLESS);
    assert_eq!(pay("{1}{G}", &[g, r]), Some(vec![]));
    assert_eq!(pay("{1}{G}", &[r, r]), None);
    assert_eq!(pay("{G}{G}", &[g, any]), Some(vec![]));
    assert_eq!(pay("{R/G}{R/G}", &[g, r]), Some(vec![]));
    assert_eq!(pay("{R/G}", &[w]), None);
    assert_eq!(pay("{X}{R}", &[r]), Some(vec![]), "X is zero");
    assert_eq!(pay("{C}", &[g]), None);
    assert_eq!(pay("{2}", &[colorless, g, any]), Some(vec![any]), "the most flexible mana is left");
    assert_eq!(pay("{2/W}{G/P}", &[r]), Some(vec![]));
    assert_eq!(pay("{1000000000}", &[g]), None);
    assert_eq!(tap_for("{1}{G}", &[(1, vec![any]), (2, vec![g]), (3, vec![r])]), Some(vec![2, 3]));
    assert_eq!(tap_for("{G}{G}", &[(1, vec![g, g]), (2, vec![g])]), Some(vec![2, 1]));
    assert_eq!(tap_for("{W}", &[(1, vec![g])]), None);
    assert_eq!(tap_for("{0}", &[(1, vec![g])]), Some(vec![]));
}

#[test]
fn keywords_are_read_from_lines_of_keywords() {
    let with = |text: &str| card("X", "Creature", "", text, "1/1");
    assert!(has_keyword(&with("Flying, vigilance"), "vigilance"));
    assert!(has_keyword(&with("First strike (This deals combat damage first.)"), "first strike"));
    assert!(has_keyword(&with("Ward {2}\nWhen this enters, draw a card."), "ward"));
    assert!(has_keyword(&with("Protection from red"), "protection"));
    assert!(!has_keyword(&with("Creatures with flying can't block this."), "flying"));
    assert!(!has_keyword(&with("Flying creatures you control get +1/+1."), "flying"));
    assert!(!has_keyword(&with("Flashback {2}{R}"), "flash"));
    assert!(is_permanent(&with("")) && !is_permanent(&card("X", "Tribal Instant — Elf", "", "", "")));
    let mut g = table([&ANN, &BO], [&[], &[]]);
    g.keywords.insert("Rush".into(), "Rush (This creature has haste.)".into());
    assert!(mentions(&g, &with("Rush"), "haste") && !mentions(&g, &with("Rushing"), "haste"));
}

fn random_action(rng: &mut Rng, objects: usize) -> Action {
    let id = |rng: &mut Rng| rng.below(objects as u64 + 3) as usize;
    let ids = |rng: &mut Rng| (0..rng.below(3)).map(|_| id(rng)).collect::<Vec<_>>();
    let zone = |rng: &mut Rng| Zone::ALL[rng.below(6) as usize];
    let n = |rng: &mut Rng| rng.below(4) as usize;
    match rng.below(22) {
        0 => Action::Shuffle,
        1 => Action::Draw { count: n(rng) },
        2 => Action::Mulligan,
        3..=6 => Action::Move {
            ids: ids(rng),
            to: zone(rng),
            place: Place::Top,
            face_down: rng.below(5) == 0,
            controller: None,
        },
        7 => Action::Tap { ids: ids(rng) },
        8 => Action::Untap { ids: ids(rng) },
        9 => Action::UntapAll,
        10 => Action::Attack { ids: ids(rng) },
        11 => Action::Block { id: id(rng), attacker: id(rng) },
        12 => Action::Phase { phase: Phase::ALL[rng.below(5) as usize] },
        13 => Action::Pass,
        14 => Action::Turn,
        15 => Action::Look { seat: n(rng) % 3, count: n(rng) },
        16 => Action::Reveal { ids: ids(rng) },
        17 => Action::Face { id: id(rng), down: rng.below(2) == 0, side: n(rng) },
        18 => Action::Counter { id: id(rng), kind: "+1/+1".into(), delta: n(rng) as i32 - 1 },
        19 => Action::Token { stem: Some(["bear", "elf", "nope"][n(rng) % 3].into()), card: None, count: n(rng) },
        20 => Action::TakeBack { to: rng.below(80) as usize },
        _ => Action::Concede,
    }
}

#[test]
fn check_never_panics_on_arbitrary_actions() {
    let mut rng = Rng::new(42, 0);
    for round in 0..40 {
        let mut g = table([&ANN, &BO], [&["bird"; 5], &["ogre"; 5]]);
        for _ in 0..30 {
            let seat = rng.below(3) as usize;
            let objects = g.state().map_or(0, |s| s.objects.len());
            let actions: Vec<Action> = (0..1 + rng.below(5)).map(|_| random_action(&mut rng, objects)).collect();
            let hints = check(&g, seat, &actions);
            let table = hints.iter().any(|h| h.code == "table");
            let entries: Vec<Entry> = actions.into_iter().map(|a| Entry::new(seat, Source::Human, a, 0)).collect();
            let recorded = g.record_all(entries).is_ok();
            assert!(table != recorded, "round {round}: check and the table disagree: {hints:?}");
        }
        let all = check_log(&g);
        assert!(all.iter().all(|h| h.code != "table"), "{all:?}");
        for index in 0..g.log.len() {
            check_entry(&g, index);
        }
        facts(&g, &g.state().unwrap());
    }
}
