use super::*;

mod files;
mod fuzz;
mod golden;
mod hidden;

fn card(name: &str, types: &str) -> Card {
    Card { type_line: Some(types.into()), ..Card::named(name) }
}

pub(super) fn game() -> Game {
    let mut cards = BTreeMap::new();
    cards.insert("card/bear".to_owned(), card("Bear", "Creature — Bear"));
    cards.insert("card/shock".to_owned(), card("Shock", "Instant"));
    cards.insert("~basic/forest".to_owned(), card("Forest", "Basic Land — Forest"));
    let deck: Vec<String> =
        (0..20).map(|i| ["card/bear", "card/shock", "~basic/forest", "~basic/forest"][i % 4].to_owned()).collect();
    let player = |name: &str| Player { name: name.into(), deck: deck.clone(), ..Player::default() };
    let game =
        Game { id: store::new_id(), seed: 7, players: vec![player("Ann"), player("Bo")], cards, ..Game::default() };
    Game::start(game, 0).unwrap()
}

fn act(g: &mut Game, seat: usize, action: Action) -> State {
    g.act(seat, Source::Human, action, 0).unwrap()
}

fn names(g: &Game, s: &State, ids: &[Id]) -> Vec<String> {
    ids.iter().map(|&id| s.card(g, id).unwrap().name.clone()).collect()
}

#[test]
fn a_new_table_has_shuffled_libraries_and_seven_cards_each() {
    let g = game();
    let s = g.state().unwrap();
    for seat in 0..SEATS {
        assert_eq!((s.sides[seat].hand.len(), s.sides[seat].library.len(), s.sides[seat].life), (7, 13, LIFE));
        assert!(s.sides[seat].hand.iter().all(|&id| s.objects[id].known == [seat == 0, seat == 1]));
        assert!(s.sides[seat].library.iter().all(|&id| s.objects[id].known == [false; SEATS]));
    }
    let library: Vec<&String> = s.sides[0].library.iter().map(|&id| &s.objects[id].card).collect();
    assert_ne!(library, g.players[0].deck[..13].iter().collect::<Vec<_>>(), "the library kept its deck order");
    assert!(!s.sides[0].library.is_sorted(), "the library kept its ID order");
    assert_eq!((s.turn, s.active, s.priority, s.loser), (1, 0, 0, None));
    assert_eq!(g.state().unwrap(), s, "a replay deals the same cards");
    let mut other = g.clone();
    other.seed = 8;
    assert_ne!(other.state().unwrap().sides[0].hand, s.sides[0].hand);
}

#[test]
fn a_card_moves_through_the_zones_and_forgets_its_status_when_it_leaves_play() {
    let mut g = game();
    let s = g.state().unwrap();
    let bear = *s.sides[0].hand.iter().find(|&&id| s.card(&g, id).unwrap().name == "Bear").unwrap();
    let play = |to| Action::Move { ids: vec![bear], to, place: Place::Top, face_down: false, controller: None };
    let s = act(&mut g, 0, play(Zone::Stack));
    assert_eq!((s.stack.as_slice(), s.objects[bear].known), ([bear].as_slice(), [true; SEATS]));
    act(&mut g, 0, play(Zone::Battlefield));
    act(&mut g, 0, Action::Tap { ids: vec![bear] });
    act(&mut g, 0, Action::Counter { id: bear, kind: "+1/+1".into(), delta: 2 });
    let s = act(&mut g, 0, Action::Attack { ids: vec![bear] });
    let o = &s.objects[bear];
    assert!(o.tapped && o.attacking && o.counters["+1/+1"] == 2 && s.sides[0].battlefield == [bear]);
    // The other seat takes control, then it dies: back to its owner's graveyard.
    let steal = Action::Move {
        ids: vec![bear],
        to: Zone::Battlefield,
        place: Place::Top,
        face_down: false,
        controller: Some(1),
    };
    let s = act(&mut g, 1, steal);
    assert!(s.objects[bear].tapped && s.sides[1].battlefield == [bear] && s.sides[0].battlefield.is_empty());
    let s = act(&mut g, 1, play(Zone::Graveyard));
    let o = &s.objects[bear];
    assert_eq!((o.controller, o.tapped, o.attacking, o.counters.len()), (0, false, false, 0));
    assert_eq!(s.sides[0].graveyard, [bear]);
    assert!(g.act(0, Source::Human, Action::Counter { id: bear, kind: "+1/+1".into(), delta: -1 }, 0).is_err());
    assert!(g.act(0, Source::Human, Action::Tap { ids: vec![bear] }, 0).is_err(), "only permanents tap");
    assert_eq!(g.log.len(), 11, "a refused action leaves no entry");
}

#[test]
fn tokens_enter_the_battlefield_and_vanish_when_they_leave() {
    let mut g = game();
    let token = Action::Token { stem: None, card: Some(Box::new(card("Goblin", "Creature — Goblin"))), count: 2 };
    let s = act(&mut g, 1, token);
    let ids = s.sides[1].battlefield.clone();
    assert_eq!(names(&g, &s, &ids), ["Goblin", "Goblin"]);
    let copy = Action::Token { stem: Some("card/bear".into()), card: None, count: 1 };
    assert_eq!(act(&mut g, 1, copy).sides[1].battlefield.len(), 3);
    let die =
        Action::Move { ids: vec![ids[0]], to: Zone::Graveyard, place: Place::Top, face_down: false, controller: None };
    let s = act(&mut g, 1, die);
    assert!(s.sides[1].graveyard.is_empty() && s.objects[ids[0]].zone.is_none() && s.sides[1].battlefield.len() == 2);
    assert!(g.act(1, Source::Human, Action::Tap { ids: vec![ids[0]] }, 0).is_err());
    assert!(g.act(1, Source::Human, Action::Token { stem: None, card: None, count: 1 }, 0).is_err());
}

#[test]
fn a_takeback_kills_moves_but_keeps_the_talk_and_the_log() {
    let mut g = game();
    let before = g.state().unwrap();
    let at = g.log.len();
    act(&mut g, 0, Action::Draw { count: 2 });
    act(&mut g, 0, Action::Say { text: "Oops".into() });
    act(&mut g, 0, Action::Life { seat: 1, delta: -3 });
    let s = act(&mut g, 1, Action::TakeBack { to: at });
    assert_eq!(s, before);
    assert_eq!(live(&g.log)[at..], [false, true, false, true]);
    assert_eq!(g.log.len(), at + 4, "nothing is erased");
    assert!(g.act(0, Source::Human, Action::TakeBack { to: 0 }, 0).is_err(), "the opening hands stay dealt");
    let end = g.log.len();
    assert!(g.act(0, Source::Human, Action::TakeBack { to: end }, 0).is_err());
    // Play goes on from the restored table, and a later replay agrees.
    let s = act(&mut g, 0, Action::Draw { count: 1 });
    assert_eq!(s.sides[0].hand.len(), 8);
    assert_eq!(g.state().unwrap(), s);
}

#[test]
fn turns_passes_and_concessions_move_the_markers() {
    let mut g = game();
    assert_eq!(act(&mut g, 0, Action::Pass).priority, 1);
    assert_eq!(act(&mut g, 1, Action::Pass).priority, 0);
    act(&mut g, 0, Action::Phase { phase: Phase::Combat });
    let s = act(&mut g, 0, Action::Turn);
    assert_eq!((s.turn, s.active, s.priority, s.phase), (2, 1, 1, Phase::Beginning));
    let s = act(&mut g, 1, Action::Concede);
    assert_eq!(s.loser, Some(1));
    assert!(g.act(0, Source::Human, Action::Draw { count: 1 }, 0).is_err(), "the game is over");
    act(&mut g, 0, Action::Say { text: "Good game".into() });
    let to = g.log.len() - 2;
    let s = act(&mut g, 1, Action::TakeBack { to });
    assert_eq!(s.loser, None, "a concession can be taken back");
}

#[test]
fn a_closed_game_replays_records_nothing_and_plays_on_once_reopened() {
    let mut g = game();
    let at = g.log.len();
    act(&mut g, 0, Action::Draw { count: 1 });
    let before = g.state().unwrap();
    g.close().unwrap();
    assert!(g.closed && g.close().is_err(), "closing twice");
    assert_eq!(g.state().unwrap(), before, "closing changes nothing on the table");
    validate(&g).unwrap();
    let log = g.log.clone();
    for action in [Action::Say { text: "Hi".into() }, Action::Pass, Action::TakeBack { to: at }] {
        let err = g.act(0, Source::Human, action, 0).unwrap_err();
        assert!(err.to_string().contains("closed"), "{err}");
    }
    assert!(g.record_all(vec![Entry::new(1, Source::Human, Action::Concede, 0)]).is_err());
    assert_eq!(g.log, log, "a closed game records nothing");
    // Neither bot acts in it.
    let err = bot::Turn::begin(&g, 0, "m").err().unwrap();
    assert!(err.to_string().contains("closed"), "{err}");
    assert!(local::turn(&g, 0, 0).unwrap_err().to_string().contains("closed"));
    // Reopened, it takes back and plays on as before.
    g.reopen().unwrap();
    assert!(!g.closed && g.reopen().is_err(), "reopening an open game");
    act(&mut g, 0, Action::TakeBack { to: at });
    assert_eq!(act(&mut g, 0, Action::Draw { count: 2 }).sides[0].hand.len(), 9);
    // A concession ends it: it can't be closed then, not even by hand.
    act(&mut g, 1, Action::Concede);
    assert!(g.close().unwrap_err().to_string().contains("concession"));
    g.closed = true;
    assert!(validate(&g).is_err());
    // Taken back, the game goes on and may be closed again.
    g.closed = false;
    let to = g.log.len() - 1;
    act(&mut g, 1, Action::TakeBack { to });
    g.close().unwrap();
    validate(&g).unwrap();
}

#[test]
fn a_seat_sees_its_own_hand_and_only_counts_of_the_other() {
    let mut g = game();
    act(&mut g, 0, Action::Look { seat: 0, count: 2 });
    let s = g.state().unwrap();
    let (mine, theirs) = (s.view(0), s.view(1));
    assert_eq!((mine.sides[0].hand, mine.sides[0].hand_known.len()), (7, 7));
    assert_eq!((mine.sides[1].hand, mine.sides[1].hand_known.len()), (7, 0));
    assert_eq!(mine.sides[0].library_known.iter().map(|(depth, _)| *depth).collect::<Vec<_>>(), [0, 1]);
    assert!(theirs.sides[0].library_known.is_empty() && theirs.sides[0].hand_known.is_empty());
    let json = serde_json::to_string(&theirs).unwrap();
    for &id in &s.sides[0].hand {
        assert!(!json.contains(&format!("\"id\":{id},")), "a hidden card's ID leaked");
    }
    // Shuffling forgets what was seen. A revealed card is known to both.
    let shown = s.sides[0].hand[0];
    act(&mut g, 0, Action::Reveal { ids: vec![shown] });
    let s = act(&mut g, 0, Action::Shuffle);
    assert!(s.view(0).sides[0].library_known.is_empty());
    assert_eq!(s.view(1).sides[0].hand_known.iter().map(|c| c.id).collect::<Vec<_>>(), [shown]);
}

#[test]
fn the_log_reads_differently_for_each_seat() {
    let mut g = game();
    let s = g.state().unwrap();
    let top = *s.sides[0].library.last().unwrap();
    let drawn = s.card(&g, top).unwrap().name.clone();
    let at = g.log.len();
    act(&mut g, 0, Action::Draw { count: 1 });
    act(
        &mut g,
        0,
        Action::Move { ids: vec![top], to: Zone::Battlefield, place: Place::Top, face_down: false, controller: None },
    );
    act(&mut g, 0, Action::Roll { sides: 6 });
    act(&mut g, 1, Action::TakeBack { to: at + 1 });
    let name = |c: &Card| c.name.clone();
    let text = |viewer| narrate(&g, viewer, &name).unwrap()[at..].iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert_eq!(text(Some(0))[0], format!("Ann draws {drawn}."));
    assert_eq!(text(Some(1))[0], "Ann draws 1 card.");
    assert_eq!(text(Some(1))[1], format!("Ann moves {drawn} from the hand to the battlefield."));
    let rolled = roll(g.seed, at + 2, 6);
    assert!((1..=6).contains(&rolled));
    assert_eq!(text(None)[2], format!("Ann rolls a d6: {rolled}."));
    assert_eq!(text(None)[3], "Bo takes back 2 actions.");
    let lines = narrate(&g, None, &name).unwrap();
    assert_eq!(lines[at..].iter().map(|l| l.live).collect::<Vec<_>>(), [true, false, false, true]);
}

#[test]
fn a_game_round_trips_through_its_file_and_the_log_only_grows() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut g = game();
    store::save(dir.path(), &g)?;
    act(&mut g, 0, Action::Draw { count: 1 });
    store::save(dir.path(), &g)?;
    assert_eq!(store::read(dir.path(), &g.id)?, g);
    assert_eq!(store::load(dir.path())?, [g.clone()]);
    let mut shorter = g.clone();
    shorter.log.pop();
    assert!(store::save(dir.path(), &shorter).is_err(), "a save dropped a recorded action");
    let mut forged = g.clone();
    forged.log.push(Entry::new(0, Source::Human, Action::Draw { count: 99 }, 0));
    assert!(store::save(dir.path(), &forged).is_err(), "an impossible log was saved");
    let mut outside = g.clone();
    outside.id = store::new_id();
    outside.cards.insert("../secrets".into(), Card::named("Leak"));
    assert!(store::save(dir.path(), &outside).is_err());
    Ok(())
}

#[test]
fn actions_keep_a_small_stable_json_shape() {
    let json = |a: &Action| serde_json::to_string(a).unwrap();
    assert_eq!(json(&Action::Draw { count: 1 }), r#"{"do":"draw","count":1}"#);
    let play =
        Action::Move { ids: vec![3], to: Zone::Battlefield, place: Place::Top, face_down: false, controller: None };
    assert_eq!(json(&play), r#"{"do":"move","ids":[3],"to":"battlefield"}"#);
    assert_eq!(serde_json::from_str::<Action>(r#"{"do":"draw"}"#).unwrap(), Action::Draw { count: 1 });
    assert_eq!(serde_json::from_str::<Action>(r#"{"do":"untap_all"}"#).unwrap(), Action::UntapAll);
    assert_eq!(serde_json::from_str::<Action>(&json(&play)).unwrap(), play);
}

#[test]
fn a_build_becomes_a_deck_and_two_decks_a_table() -> Result<()> {
    use crate::draft::{Build, Deal, Draft};
    let mut deal = Deal::default();
    deal.cards.insert("bear".into(), card("Bear", "Creature — Bear"));
    deal.copies = vec!["bear".into(); 3];
    let d = Draft { deal, ..Draft::default() };
    let b = Build { main: vec![0, 2], basics: [0, 0, 0, 0, 2], assessment: "Beats down.".into(), ..Build::default() };
    let deck = setup::from_build(&d, &b, "Ann")?;
    assert_eq!(deck.stems, ["bear", "bear", "~basic/forest", "~basic/forest"]);
    assert_eq!((deck.cards.len(), deck.brief.as_str()), (2, "Beats down."));
    // The other seat drafted an older Bear: each deck keeps its own.
    let mut older = deck.clone();
    older.cards.insert("bear".into(), card("Bear", "Creature — Bear Cub"));
    let seat = |name: &str, deck| setup::Seat { name: name.into(), control: Control::Human, deck };
    let token = BTreeMap::from([("goblin".to_owned(), card("Goblin", "Token Creature — Goblin"))]);
    let g = setup::new_game(1, 1, [seat("Ann", deck), seat("Bo", older)], token, BTreeMap::new(), None, 0)?;
    assert_eq!(g.players[1].deck[0], "~seat1/bear");
    assert_eq!(g.cards["~seat1/bear"].type_line.as_deref(), Some("Creature — Bear Cub"));
    assert_eq!(g.cards["bear"].type_line.as_deref(), Some("Creature — Bear"));
    assert!(g.cards.contains_key("goblin") && setup::is_token(&g.cards["goblin"]));
    let s = g.state()?;
    assert_eq!((s.active, s.sides[0].hand.len(), s.sides[1].hand.len()), (1, 4, 4));

    let mut cards = BTreeMap::new();
    for (i, cost) in ["{W}", "{U}", "{B}", "{R}", "{G}", "{2}"].into_iter().enumerate() {
        let spell = Card { mana_cost: Some(cost.into()), ..card(&format!("Spell {i}"), "Sorcery") };
        cards.insert(format!("spell{i}"), spell);
    }
    let decks = setup::quick(&cards, 3)?;
    assert!(decks.iter().all(|d| d.stems.len() == 40 && d.stems.iter().all(|s| d.cards.contains_key(s))));
    assert_ne!(decks[0].name, decks[1].name);
    assert_eq!(setup::quick(&cards, 3)?, decks, "the same seed deals the same decks");
    Ok(())
}

#[test]
fn quick_decks_come_from_tiny_sets_and_shared_stems_stay_one_card() -> Result<()> {
    let one = BTreeMap::from([("bolt".to_owned(), Card { mana_cost: Some("{R}".into()), ..card("Bolt", "Instant") })]);
    let colorless =
        BTreeMap::from([("rock".to_owned(), Card { mana_cost: Some("{2}".into()), ..card("Rock", "Artifact") })]);
    for cards in [one, colorless] {
        let decks = setup::quick(&cards, 9)?;
        for deck in &decks {
            assert_eq!(deck.stems.len(), 40);
            assert_eq!(deck.stems.iter().filter(|s| cards.contains_key(*s)).count(), 23);
        }
        let seat = |deck: setup::Deck| setup::Seat { name: "Ann".into(), control: Control::Local, deck };
        let [a, b] = decks;
        // The same card in both decks and among the extras is one stem.
        let g = setup::new_game(9, 0, [seat(a), seat(b)], cards.clone(), BTreeMap::new(), None, 0)?;
        assert_eq!(g.cards.len(), cards.len() + g.cards.keys().filter(|s| s.starts_with(SYNTHETIC)).count());
        assert!(!g.cards.keys().any(|s| s.starts_with("~seat")));
    }
    let lands = BTreeMap::from([("forest".to_owned(), card("Forest", "Basic Land — Forest"))]);
    let tokens = BTreeMap::from([("goblin".to_owned(), card("Goblin", "Token Creature — Goblin"))]);
    assert!(
        setup::quick(&lands, 1).is_err()
            && setup::quick(&tokens, 1).is_err()
            && setup::quick(&BTreeMap::new(), 1).is_err()
    );
    Ok(())
}

#[test]
fn a_bots_plan_is_its_latest_standing_note() {
    let mut g = game();
    g.players[1].brief = "Go wide.".into();
    assert_eq!(g.strategy(1), "Go wide.");
    let note =
        |action, plan: &str| Entry { strategy: plan.into(), ..Entry::new(1, Source::Llm("m".into()), action, 0) };
    g.record(note(Action::Say { text: "Hi".into() }, "Race.")).unwrap();
    let at = g.log.len();
    g.record(note(Action::Pass, "Hold back.")).unwrap();
    assert_eq!(g.strategy(1), "Hold back.");
    act(&mut g, 0, Action::TakeBack { to: at });
    assert_eq!(g.strategy(1), "Race.", "a plan taken back with its move is no plan");
    assert_eq!((g.strategy(0), g.strategy(9)), ("", ""));
}

/// A frozen card keeps what is drawn and played, every translation and
/// face included, and none of the design notes or unknown fields; it
/// holds no spare room, as a pool holds tens of thousands.
#[test]
fn a_frozen_card_keeps_what_is_drawn_in_no_more_room_than_it_needs() {
    let mut rules = String::with_capacity(256);
    rules.push_str("Flying");
    let mut card =
        Card { rules_text: Some(rules), archetype: vec!["WU".into()], ..card("Drake", "Creature — Drake") };
    card.extra.insert("scryfall_rulings".into(), toml::Value::Array(vec!["2020-01-01: A ruling.".into()]));
    let sv = crate::lang::Translation { name: Some("Drake på svenska".into()), ..Default::default() };
    card.lang.insert("sv".into(), crate::lang::Translation { extra: card.extra.clone().into(), ..sv.clone() });
    card.faces.push(crate::faces::Face { name: "Back".into(), lang: card.lang.clone(), ..Default::default() });
    let frozen = setup::freeze(card.clone());
    assert!(frozen.extra.is_empty() && frozen.archetype.is_empty());
    assert_eq!(frozen.lang["sv"], sv);
    assert_eq!(frozen.faces[0].lang["sv"], sv);
    assert_eq!((frozen.name.as_str(), frozen.type_line.as_deref()), ("Drake", Some("Creature — Drake")));
    let rules = frozen.rules_text.as_ref().unwrap();
    assert_eq!((rules.as_str(), rules.capacity()), ("Flying", 6));
}
