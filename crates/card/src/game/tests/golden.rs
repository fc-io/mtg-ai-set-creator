//! A saved game is a file format: `golden.json` is one small game with
//! every action, so a change to its shape shows up here. If you change
//! the format on purpose, bump `store::VERSION` (old files must still
//! load, or fail closed) and run with `UPDATE_GOLDEN=1`.
use super::*;
use std::path::Path;

fn golden() -> Result<Game> {
    let mut cards = BTreeMap::new();
    cards.insert("card/bear".to_owned(), Card { type_line: Some("Creature — Bear".into()), ..Card::named("Bear") });
    let (forest, card) = setup::basic(4);
    cards.insert(forest.clone(), card);
    let deck: Vec<String> = (0..8).map(|i| if i % 2 == 0 { "card/bear".to_owned() } else { forest.clone() }).collect();
    let ann = Player { name: "Ann".into(), deck: deck.clone(), brief: "Beats down.".into(), ..Player::default() };
    let bo = Player { name: "Bo".into(), control: Control::Llm("test-model".into()), deck, ..Player::default() };
    let game = Game {
        id: "golden".into(),
        seed: 1,
        first: 0,
        players: vec![ann, bo],
        cards,
        keywords: BTreeMap::from([("flying".to_owned(), "Can't be blocked except by flyers.".to_owned())]),
        origin: Some(Origin { draft: "draft-night".into(), seats: [0, 3], ..Origin::default() }),
        ..Game::default()
    };
    let mut g = Game::start(game, 1_000)?;
    let s = g.state()?;
    let (hand, theirs) = (s.sides[0].hand.clone(), s.sides[1].hand.clone());
    let (a, b) = (hand[0], theirs[0]);
    let to = |ids: &[Id], zone| Action::Move {
        ids: ids.to_vec(),
        to: zone,
        place: Place::Top,
        face_down: false,
        controller: None,
    };
    let goblin = Card { type_line: Some("Token Creature — Goblin".into()), ..Card::named("Goblin") };
    let tokens = s.objects.len();
    let mut at = 1_000;
    let mut act = |g: &mut Game, seat: usize, action: Action| {
        at += 1;
        g.act(seat, Source::Human, action, at).map(|_| ())
    };
    act(&mut g, 0, to(&[a], Zone::Battlefield))?;
    let exile = Action::Move {
        ids: vec![hand[1]],
        to: Zone::Exile,
        place: Place::Bottom,
        face_down: true,
        controller: Some(0),
    };
    act(&mut g, 0, exile)?;
    act(&mut g, 0, Action::Tap { ids: vec![a] })?;
    act(&mut g, 0, Action::Untap { ids: vec![a] })?;
    act(&mut g, 0, Action::UntapAll)?;
    act(&mut g, 0, Action::Face { id: a, down: true, side: 0 })?;
    act(&mut g, 0, Action::Face { id: a, down: false, side: 0 })?;
    act(&mut g, 0, Action::Counter { id: a, kind: "+1/+1".into(), delta: 2 })?;
    act(&mut g, 0, Action::Life { seat: 1, delta: -3 })?;
    act(&mut g, 0, Action::PlayerCounter { seat: 1, kind: "poison".into(), delta: 1 })?;
    act(&mut g, 0, Action::Token { stem: None, card: Some(Box::new(goblin)), count: 2 })?;
    act(&mut g, 0, Action::Token { stem: Some("card/bear".into()), card: None, count: 1 })?;
    act(&mut g, 0, Action::Attach { id: tokens, to: Some(a) })?;
    act(&mut g, 0, Action::Attach { id: tokens, to: None })?;
    act(&mut g, 0, Action::Note { id: a, text: "red".into() })?;
    act(&mut g, 0, Action::Reveal { ids: vec![hand[2]] })?;
    act(&mut g, 0, Action::Look { seat: 1, count: 1 })?;
    act(&mut g, 0, Action::Roll { sides: 6 })?;
    act(&mut g, 0, Action::Roll { sides: 2 })?;
    act(&mut g, 0, Action::Phase { phase: Phase::Combat })?;
    act(&mut g, 0, Action::Attack { ids: vec![a] })?;
    act(&mut g, 1, to(&[b], Zone::Battlefield))?;
    act(&mut g, 1, Action::Block { id: b, attacker: a })?;
    let attack = g.log.len() - 3;
    let mut say = Entry::new(1, Source::Llm("test-model".into()), Action::Say { text: "Nice".into() }, 1_100);
    say.reason = "Being polite.".into();
    say.strategy = "Race.".into();
    g.record(say)?;
    g.record(Entry::new(0, Source::Llm("coach-model".into()), Action::Advice { text: "Hold back.".into() }, 1_101))?;
    let fine = Action::Ruling { on: attack, legal: true, rule: "Fine.".into(), fix: String::new(), private: false };
    g.record(Entry::new(0, Source::Local, fine, 1_102))?;
    let wrong =
        Action::Ruling { on: attack + 2, legal: false, rule: "No.".into(), fix: "Undo it.".into(), private: false };
    g.record(Entry::new(0, Source::Llm("judge-model".into()), wrong, 1_103))?;
    act(&mut g, 0, Action::Pass)?;
    act(&mut g, 0, Action::Turn)?;
    act(&mut g, 1, Action::Draw { count: 1 })?;
    act(&mut g, 1, Action::Shuffle)?;
    let mulligan = g.log.len();
    act(&mut g, 1, Action::Mulligan)?;
    act(&mut g, 1, Action::TakeBack { to: mulligan })?;
    act(&mut g, 1, Action::Concede)?;
    g.reviews.push(Review {
        source: Source::Llm("review-model".into()),
        at: 2_000,
        text: "Ann raced.".into(),
        ..Review::default()
    });
    Ok(g)
}

#[test]
fn a_saved_game_keeps_its_file_format() -> Result<()> {
    let g = golden()?;
    let dir = tempfile::tempdir()?;
    store::save(dir.path(), &g)?;
    let actual = std::fs::read_to_string(dir.path().join("games/golden.json"))?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/game/tests/golden.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v != "0") {
        std::fs::write(&path, &actual)?;
    }
    let expected = std::fs::read_to_string(&path)?;
    assert!(actual == expected, "The game file format changed. Diff src/game/tests/golden.json:\n{actual}");
    // And the file reads back as the same game.
    std::fs::write(dir.path().join("games/golden.json"), &expected)?;
    assert_eq!(store::read(dir.path(), "golden")?, g);
    Ok(())
}

#[test]
fn every_action_round_trips_through_json_and_defaults_stay_small() -> Result<()> {
    let g = golden()?;
    let kinds: std::collections::BTreeSet<String> =
        g.log.iter().map(|e| serde_json::to_value(&e.action).unwrap()["do"].as_str().unwrap().to_owned()).collect();
    assert_eq!(kinds.len(), 27, "the golden game shows every action: {kinds:?}");
    for e in &g.log {
        let json = serde_json::to_string(e)?;
        assert_eq!(&serde_json::from_str::<Entry>(&json)?, e, "{json}");
        assert!(!json.contains("null") && !json.contains("\"reason\":\"\""), "{json}");
    }
    for (json, action) in [
        (r#"{"do":"draw"}"#, Action::Draw { count: 1 }),
        (
            r#"{"do":"token","stem":"card/bear"}"#,
            Action::Token { stem: Some("card/bear".into()), card: None, count: 1 },
        ),
        (r#"{"do":"face","id":3}"#, Action::Face { id: 3, down: false, side: 0 }),
        (r#"{"do":"attach","id":3}"#, Action::Attach { id: 3, to: None }),
        (
            r#"{"do":"ruling","on":4,"legal":true,"rule":"Fine."}"#,
            Action::Ruling { on: 4, legal: true, rule: "Fine.".into(), fix: String::new(), private: false },
        ),
        (
            r#"{"do":"ruling","on":4,"legal":false,"rule":"No.","private":true}"#,
            Action::Ruling { on: 4, legal: false, rule: "No.".into(), fix: String::new(), private: true },
        ),
    ] {
        assert_eq!(serde_json::from_str::<Action>(json)?, action);
    }
    for bad in [r#"{"do":"teleport"}"#, r#"{"do":"draw","count":-1}"#, r#"{"count":1}"#, r#"{"do":"move","ids":[1]}"#] {
        assert!(serde_json::from_str::<Action>(bad).is_err(), "{bad}");
    }
    Ok(())
}
