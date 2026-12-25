use super::*;
use crate::game::{local, setup};

mod long;

fn card(name: &str, types: &str, cost: &str) -> Card {
    Card { type_line: Some(types.into()), mana_cost: (!cost.is_empty()).then(|| cost.into()), ..Card::named(name) }
}

fn cards() -> BTreeMap<String, Card> {
    let all = [
        ("bear", card("Bear", "Creature — Bear", "{1}{G}")),
        ("shock", card("Shock", "Instant", "{R}")),
        ("angel", card("Angel", "Creature — Angel", "{3}{W}{W}")),
        ("~set/OLD/bolt", card("Bolt", "Instant", "{R}")),
        ("goblin", card("Goblin", "Token Creature — Goblin", "")),
        ("~basic/forest", card("Forest", "Basic Land — Forest", "")),
        ("~basic/mountain", card("Mountain", "Basic Land — Mountain", "")),
    ];
    all.into_iter().map(|(stem, c)| (stem.to_owned(), c)).collect()
}

fn deck(parts: &[(&str, usize)]) -> Vec<String> {
    parts.iter().flat_map(|(stem, n)| std::iter::repeat_n(stem.to_string(), *n)).collect()
}

fn human() -> [Control; SEATS] {
    [Control::Human, Control::Human]
}

fn table(id: &str, first: usize, controls: [Control; SEATS], decks: [Vec<String>; SEATS]) -> Game {
    let mut players = Vec::new();
    for (seat, (control, deck)) in controls.into_iter().zip(decks).enumerate() {
        players.push(Player { name: format!("Seat {seat}"), control, deck, ..Player::default() });
    }
    Game::start(Game { id: id.into(), seed: 7, first, players, cards: cards(), ..Game::default() }, 0).unwrap()
}

/// Bears and forests against forests: every card in reach is known.
fn bears(id: &str) -> Game {
    table(id, 0, human(), [deck(&[("bear", 10), ("~basic/forest", 10)]), deck(&[("~basic/forest", 20)])])
}

/// Who acts for a seat, by its control.
fn source(g: &Game, seat: usize) -> Source {
    match &g.players[seat].control {
        Control::Human => Source::Human,
        Control::Llm(model) => Source::Llm(model.clone()),
        Control::Local => Source::Local,
    }
}

fn act(g: &mut Game, seat: usize, action: Action) -> State {
    g.act(seat, source(g, seat), action, 0).unwrap()
}

fn to(id: Id, zone: Zone) -> Action {
    Action::Move { ids: vec![id], to: zone, place: Place::Top, face_down: false, controller: None }
}

/// The first object of `stem` in a seat's hand.
fn in_hand(g: &Game, seat: usize, stem: &str) -> Id {
    let s = g.state().unwrap();
    *s.sides[seat].hand.iter().find(|&&id| s.objects[id].card == stem).expect("no such card in hand")
}

/// A game ended at once: `loser` concedes, if any.
fn ended(id: &str, first: usize, controls: [Control; SEATS], loser: Option<usize>) -> Game {
    let mut g = table(id, first, controls, [deck(&[("bear", 20)]), deck(&[("shock", 20)])]);
    if let Some(seat) = loser {
        act(&mut g, seat, Action::Concede);
    }
    g
}

fn row<'a>(r: &'a Report, stem: &str) -> &'a CardStats {
    r.cards.iter().find(|c| c.stem == stem).unwrap_or_else(|| panic!("no row for {stem}"))
}

#[test]
fn no_games_make_an_empty_report() {
    assert_eq!(report(&[]), Report::default());
}

#[test]
fn a_game_nobody_conceded_is_unfinished_not_a_draw() {
    let open = bears("a");
    let mut undone = bears("b");
    let at = undone.log.len();
    act(&mut undone, 1, Action::Concede);
    act(&mut undone, 1, Action::TakeBack { to: at });
    let won = ended("c", 0, human(), Some(1));
    let r = report(&[open, undone, won]);
    assert_eq!(r.games.iter().map(|g| g.winner).collect::<Vec<_>>(), [None, None, Some(0)]);
    assert_eq!(r.games.iter().map(GameResult::finished).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!((r.summary.finished.total(), r.summary.unfinished.total()), (1, 2));
    assert_eq!(r.summary.on_the_play.without_local, Rate { wins: 1, games: 1 }, "unfinished games have no winner");
    assert_eq!(r.games[2].conceded_at, Some(won_at(&r.games[2])));
    assert_eq!(r.games[1].takebacks, 1);
    // Only the finished game's hand is stuck: seven bears.
    assert_eq!(row(&r, "bear").play.without_local.stuck, 7);
}

#[test]
fn a_closed_game_is_closed_not_in_progress_and_never_won() {
    let open = bears("a");
    let mut closed = bears("b");
    let at = closed.log.len();
    act(&mut closed, 1, Action::Concede);
    act(&mut closed, 1, Action::TakeBack { to: at });
    closed.close().unwrap();
    let won = ended("c", 0, human(), Some(1));
    let r = report(&[open, closed.clone(), won]);
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    let state = |g: &GameResult| (g.winner, g.finished(), g.closed, g.open());
    let states: Vec<_> = r.games.iter().map(state).collect();
    assert_eq!(states, [(None, false, false, true), (None, false, true, false), (Some(0), true, false, false)]);
    let counts = (r.summary.finished.total(), r.summary.unfinished.total(), r.summary.closed.total());
    assert_eq!(counts, (1, 1, 1));
    assert_eq!(r.summary.on_the_play.without_local, Rate { wins: 1, games: 1 }, "a closed game has no winner");
    // A file can't claim both; a game built by hand that does isn't counted as won.
    let mut both = ended("d", 0, human(), Some(1));
    both.closed = true;
    let r = report(&[both]);
    assert!(r.games.is_empty() && r.skipped.len() == 1, "{:?}", r.skipped);
}

fn won_at(g: &GameResult) -> usize {
    g.conceded_at.unwrap()
}

#[test]
fn a_card_drawn_played_taken_back_and_replayed_counts_once() {
    let mut g = table("a", 0, human(), [deck(&[("bear", 20)]), deck(&[("~basic/forest", 20)])]);
    let bear = in_hand(&g, 0, "bear");
    let at = g.log.len();
    act(&mut g, 0, to(bear, Zone::Battlefield));
    act(&mut g, 0, Action::TakeBack { to: at });
    act(&mut g, 0, to(bear, Zone::Battlefield));
    let other = in_hand(&g, 0, "bear");
    act(&mut g, 0, to(other, Zone::Stack));
    act(&mut g, 0, to(other, Zone::Battlefield));
    act(&mut g, 0, Action::Turn);
    act(&mut g, 1, Action::Turn);
    act(&mut g, 0, Action::Draw { count: 1 });
    act(&mut g, 1, Action::Concede);
    let r = report(&[g.clone()]);
    let s = g.state().unwrap();
    let held = |stem: &str| s.sides[0].hand.iter().filter(|&&id| s.objects[id].card == stem).count();
    let bear = &row(&r, "bear").play.without_local;
    assert_eq!((bear.games, bear.decks, bear.copies), (1, 1, 20));
    assert_eq!(bear.drawn, held("bear") + 2, "every bear drawn is in hand or on the battlefield");
    assert_eq!((bear.played, bear.first_played, bear.first_played_decks), (2, Some(1.0), 1));
    assert_eq!(
        (bear.stuck, bear.win, bear.drawn_win),
        (held("bear"), Rate { wins: 1, games: 1 }, Rate { wins: 1, games: 1 })
    );
    assert!(r.cards.iter().all(|c| !c.stem.starts_with("~basic/")), "added basics aren't cards here");
    assert_eq!(r.games[0].turns, 3);
    // The takeback, and the move it undid.
    let f = &r.friction;
    assert_eq!(f.takebacks.iter().map(|m| (m.index, m.live)).collect::<Vec<_>>(), [(at + 1, true)]);
    assert_eq!(f.undone_actions.len(), 1);
    let undone = &f.undone_actions[0];
    assert_eq!((undone.code.as_str(), undone.stem.as_str(), undone.moments.len()), ("move", "", 1));
    let m = &undone.moments[0];
    assert_eq!(
        (m.index, m.live, m.by, m.local, m.text.as_str(), m.id.as_str()),
        (at, false, Kind::Human, false, "hand to battlefield", "a")
    );
    assert_eq!(
        f.undone_cards.iter().map(|g| (g.stem.as_str(), g.name.as_str())).collect::<Vec<_>>(),
        [("bear", "Bear")]
    );
}

#[test]
fn cards_left_in_hand_at_a_concession_are_stuck() {
    let decks = || [deck(&[("shock", 8), ("~basic/mountain", 12)]), deck(&[("shock", 4), ("bear", 16)])];
    let mut g = table("a", 0, human(), decks());
    act(&mut g, 0, Action::Concede);
    let open = table("b", 0, human(), decks());
    let r = report(&[g.clone(), open]);
    let s = g.state().unwrap();
    let shocks = (0..SEATS).flat_map(|seat| &s.sides[seat].hand).filter(|&&id| s.objects[id].card == "shock").count();
    let shock = &row(&r, "shock").play.without_local;
    assert!(shocks > 0);
    assert_eq!((shock.games, shock.decks, shock.copies, shock.played), (2, 4, 24, 0));
    assert_eq!(shock.stuck, shocks, "only the finished game's hands count");
    assert_eq!(shock.drawn, 2 * shocks, "both games deal the same hands");
    // Both decks hold it: one win and one loss.
    assert_eq!(shock.win, Rate { wins: 1, games: 2 });
    assert_eq!(shock.first_played, None);
}

#[test]
fn a_mulligan_forgets_the_hand_it_shuffles_away() {
    let mut g = table("a", 0, human(), [deck(&[("bear", 20)]), deck(&[("~basic/forest", 20)])]);
    act(&mut g, 0, Action::Mulligan);
    let r = report(&[g]);
    assert_eq!(row(&r, "bear").play.without_local.drawn, 7);
    assert_eq!(r.games[0].seats.each_ref().map(|s| s.mulligans), [1, 0]);
}

#[test]
fn win_rates_split_by_controller_and_by_who_went_first() {
    let model = |m: &str| Control::Llm(m.into());
    let games = [
        ended("a", 0, [Control::Human, Control::Local], Some(1)),
        ended("b", 1, [Control::Human, Control::Local], Some(0)),
        ended("c", 0, [Control::Human, Control::Local], Some(1)),
        ended("d", 0, [model("m"), Control::Human], Some(1)),
        ended("e", 1, [model("m"), model("n")], Some(1)),
        ended("f", 0, [Control::Human, Control::Local], None),
    ];
    let r = report(&games);
    let record = |control: Control, against: Control| {
        let c = r.summary.controls.iter().find(|c| c.control == control && c.against == against);
        c.map(|c| (c.record.wins, c.record.games))
    };
    assert_eq!(record(Control::Human, Control::Local), Some((2, 3)));
    assert_eq!(record(Control::Local, Control::Human), Some((1, 3)));
    assert_eq!(record(model("m"), Control::Human), Some((1, 1)));
    assert_eq!(record(Control::Human, model("m")), Some((0, 1)));
    assert_eq!(record(model("m"), model("n")), Some((1, 1)));
    assert_eq!(record(model("n"), model("m")), Some((0, 1)));
    assert_eq!(r.summary.controls.len(), 6, "no row mixes a person with a bot");
    let kinds: Vec<Kind> = r.summary.controls.iter().map(|c| Kind::of(&c.control)).collect();
    assert!(kinds.is_sorted());
    // On the play: the scripted bot's games apart.
    assert_eq!(r.summary.on_the_play.with_local, Rate { wins: 3, games: 3 });
    assert_eq!(r.summary.on_the_play.without_local, Rate { wins: 1, games: 2 });
    assert_eq!(r.summary.finished, Split { without_local: 2, with_local: 3 });
    assert_eq!(r.summary.unfinished, Split { without_local: 0, with_local: 1 });
    assert_eq!(r.summary.length.with_local, Length { games: 3, average: Some(1.0), median: Some(1.0) });
    assert!(r.games[0].local && !r.games[3].local);
    assert_eq!(r.games[3].seats[0].control, model("m"));
    // Bears are green, shocks red: one row per deck color.
    let colors: Vec<_> = r.summary.colors.iter().map(|c| (c.colors.as_str(), c.win.with_local.wins)).collect();
    assert_eq!(colors, [("G", 2), ("R", 1)]);
    let bear = &row(&r, "bear").play;
    assert_eq!((bear.with_local.win, bear.without_local.win), (Rate { wins: 2, games: 3 }, Rate { wins: 2, games: 2 }));
    assert_eq!((bear.with_local.decks, bear.without_local.decks), (4, 2));
}

#[test]
fn a_deck_is_its_main_spell_colors() {
    let g = Game { cards: cards(), ..Game::default() };
    let colors = |parts: &[(&str, usize)]| deck_colors(&g, &deck(parts));
    assert_eq!(colors(&[("bear", 3), ("shock", 4), ("angel", 1), ("~basic/forest", 9)]), "RG");
    assert_eq!(colors(&[("angel", 5), ("shock", 6), ("bear", 3)]), "WR", "the two most");
    assert_eq!(colors(&[("~set/OLD/bolt", 3)]), "R", "another set's card is an ordinary card");
    assert_eq!(colors(&[("bear", 2), ("~basic/forest", 17)]), "", "a splash and lands make no color");
}

#[test]
fn a_judges_not_legal_and_rules_hints_group_by_card() {
    let mut g = bears("a");
    let lands: Vec<Id> = {
        let s = g.state().unwrap();
        s.sides[0].hand.iter().copied().filter(|&id| s.objects[id].card == "~basic/forest").take(2).collect()
    };
    assert_eq!(lands.len(), 2, "the hand has two forests");
    act(&mut g, 0, to(lands[0], Zone::Battlefield));
    let second = g.log.len();
    act(&mut g, 0, to(lands[1], Zone::Battlefield));
    let judge =
        |on, legal| Action::Ruling { on, legal, rule: "One land a turn.".into(), fix: String::new(), private: false };
    g.record(Entry::new(1, Source::Llm("judge".into()), judge(second, false), 0)).unwrap();
    g.record(Entry::new(1, Source::Llm("judge".into()), judge(second - 1, true), 0)).unwrap();
    let turn = g.log.len();
    act(&mut g, 0, Action::Turn);
    g.record(Entry::new(1, Source::Llm("judge".into()), judge(turn, false), 0)).unwrap();
    // A model's double land drop gives no hint: bots are screened before they act.
    let decks = [deck(&[("bear", 10), ("~basic/forest", 10)]), deck(&[("~basic/forest", 20)])];
    let mut bot = table("b", 0, [Control::Llm("m".into()), Control::Human], decks);
    let bot_lands: Vec<Id> = {
        let s = bot.state().unwrap();
        s.sides[0].hand.iter().copied().filter(|&id| s.objects[id].card == "~basic/forest").take(2).collect()
    };
    for id in bot_lands {
        act(&mut bot, 0, to(id, Zone::Battlefield));
    }
    let r = report(&[g, bot]);
    let illegal: Vec<_> = r.friction.illegal.iter().map(|g| (g.stem.as_str(), g.moments.len())).collect();
    assert_eq!(illegal, [("", 1), ("~basic/forest", 1)]);
    let m = &r.friction.illegal[1].moments[0];
    assert_eq!(
        (m.index, m.live, m.text.as_str(), r.friction.illegal[1].name.as_str()),
        (second, true, "One land a turn.", "Forest")
    );
    let drop = r.friction.hints.iter().find(|h| h.code == "land-drop").expect("a land-drop hint");
    assert_eq!((drop.stem.as_str(), drop.moments.len()), ("~basic/forest", 1));
    assert_eq!((drop.moments[0].game, drop.moments[0].index, drop.moments[0].by), (0, second, Kind::Human));
    assert!(r.friction.hints.iter().flat_map(|h| &h.moments).all(|m| m.game == 0));
}

#[test]
fn tokens_count_by_name_and_stay_out_of_the_cards() {
    let mut g = bears("a");
    let spirit =
        Action::Token { stem: None, card: Some(Box::new(card("Spirit", "Token Creature — Spirit", ""))), count: 2 };
    act(&mut g, 0, spirit.clone());
    act(&mut g, 1, Action::Token { stem: Some("goblin".into()), card: None, count: 1 });
    let at = g.log.len();
    act(&mut g, 1, spirit);
    act(&mut g, 1, Action::TakeBack { to: at });
    let mut other = bears("b");
    act(&mut other, 1, Action::Token { stem: Some("goblin".into()), card: None, count: 3 });
    act(&mut other, 0, Action::Concede);
    let r = report(&[g, other]);
    let tokens: Vec<_> = r.tokens.iter().map(|t| (t.name.as_str(), t.created.total(), t.games.total())).collect();
    assert_eq!(tokens, [("Goblin", 4, 2), ("Spirit", 2, 1)]);
    assert!(r.cards.iter().all(|c| c.stem != "goblin"));
}

#[test]
fn a_game_that_wont_replay_is_skipped_and_counted() {
    let good = ended("a", 0, human(), Some(1));
    let mut corrupt = ended("b", 0, human(), None);
    corrupt.log.push(Entry::new(0, Source::Human, Action::Draw { count: 99 }, 0));
    let mut moved = ended("c", 0, human(), None);
    moved.log.push(Entry::new(0, Source::Human, to(9_999, Zone::Battlefield), 0));
    let mut alone = ended("d", 0, human(), None);
    alone.players.pop();
    let mut missing = ended("e", 0, human(), Some(0));
    missing.cards.remove("shock");
    let r = report(&[good.clone(), corrupt, good, moved, alone, missing]);
    assert_eq!(
        r.skipped.iter().map(|s| (s.game, s.id.as_str())).collect::<Vec<_>>(),
        [(1, "b"), (2, "a"), (3, "c"), (4, "d")]
    );
    assert!(r.skipped.iter().all(|s| !s.reason.is_empty()));
    assert_eq!(r.games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["a", "e"], "the rest still count");
    assert_eq!(r.summary.finished.total(), 2);
    assert_eq!((r.game(1), r.game(5).map(|g| g.id.as_str())), (None, Some("e")));
    assert_eq!(row(&r, "shock").play.without_local.decks, 1, "a card the game lacks is left out");
}

#[test]
fn small_samples_are_provisional() {
    assert!(Rate { wins: 5, games: MIN_GAMES - 1 }.provisional());
    assert!(!Rate { wins: 5, games: MIN_GAMES }.provisional());
    assert_eq!((Rate::default().rate(), Rate::default().interval()), (None, None));
    let (low, high) = Rate { wins: 5, games: 10 }.interval().unwrap();
    assert!((0.23..0.24).contains(&low) && (0.76..0.77).contains(&high), "{low} {high}");
    assert_eq!(Rate { wins: 10, games: 10 }.interval().unwrap().1, 1.0);
    let games: Vec<Game> = (0..MIN_DECKS).map(|i| ended(&format!("g{i}"), 0, human(), Some(1))).collect();
    let r = report(&games[..MIN_DECKS - 1]);
    let bear = &row(&r, "bear").play.without_local;
    assert!(bear.provisional() && bear.win.provisional());
    assert!(r.summary.length.without_local.provisional());
    let r = report(&games);
    let bear = &row(&r, "bear").play.without_local;
    assert!(!bear.provisional() && bear.win.provisional(), "{} games are still too few for a rate", MIN_DECKS);
    assert_eq!(bear.win, Rate { wins: MIN_DECKS, games: MIN_DECKS });
}

#[test]
fn a_card_edited_between_games_shows_its_versions() {
    let a = ended("a", 0, human(), Some(1));
    let mut b = ended("b", 0, human(), Some(1));
    b.cards.get_mut("bear").unwrap().rules_text = Some("Trample".into());
    let mut c = ended("c", 0, human(), Some(1));
    c.cards.get_mut("bear").unwrap().art = Some("art/bear.png".into());
    assert_eq!(row(&report(&[a.clone(), c]), "bear").revisions, 1, "new art isn't a new card");
    assert_eq!(row(&report(&[a, b]), "bear").revisions, 2);
}

/// Cards in every color for the scripted players.
fn pool() -> BTreeMap<String, Card> {
    let creature = |name: &str, cost: &str, pt: &str| {
        let (power, toughness) = pt.split_once('/').unwrap();
        Card { power: Some(power.into()), toughness: Some(toughness.into()), ..card(name, "Creature — Beast", cost) }
    };
    let all = [
        ("squire", creature("Squire", "{W}", "1/2")),
        ("knight", creature("Knight", "{1}{W}", "2/2")),
        ("sprite", creature("Sprite", "{U}", "1/1")),
        ("drake", creature("Drake", "{2}{U}", "2/3")),
        ("rat", creature("Rat", "{B}", "1/1")),
        ("zombie", creature("Zombie", "{1}{B}", "2/2")),
        ("goblin", creature("Goblin", "{R}", "1/1")),
        ("ogre", creature("Ogre", "{2}{R}", "3/3")),
        ("elf", creature("Elf", "{G}", "1/1")),
        ("bear", creature("Bear", "{1}{G}", "2/2")),
        ("wurm", creature("Wurm", "{4}{G}", "5/5")),
        ("shock", card("Shock", "Instant", "{R}")),
        ("growth", card("Growth", "Sorcery", "{G}")),
    ];
    all.into_iter().map(|(stem, c)| (stem.to_owned(), c)).collect()
}

/// Two scripted players from quick decks, for at most `calls` turns of
/// the move.
fn bots(seed: u64, calls: usize) -> Game {
    let decks = setup::quick(&pool(), seed).unwrap();
    let seats = decks.map(|deck| setup::Seat { name: deck.name.clone(), control: Control::Local, deck });
    let mut g = setup::new_game(seed, 0, seats, BTreeMap::new(), BTreeMap::new(), None, 0).unwrap();
    for at in 0..calls {
        let s = g.state().unwrap();
        if s.loser.is_some() {
            break;
        }
        let entries = local::turn(&g, s.priority, at as i64).unwrap();
        g.record_all(entries).unwrap();
    }
    g
}

#[test]
fn games_between_scripted_players_count_apart() {
    let done = bots(3, 2_000);
    let open = bots(4, 12);
    let r = report(&[done.clone(), open.clone()]);
    assert!(r.skipped.is_empty());
    assert_eq!(r.games.iter().map(GameResult::finished).collect::<Vec<_>>(), [true, false]);
    assert_eq!(
        (r.summary.finished, r.summary.unfinished),
        (Split { without_local: 0, with_local: 1 }, Split { without_local: 0, with_local: 1 })
    );
    assert!(r.games.iter().all(|g| g.local && g.seats.iter().all(|s| s.colors.len() == 2)));
    assert_eq!(r.games[0].turns, done.state().unwrap().turn);
    assert!(r.cards.iter().all(|c| c.play.without_local == Play::default()));
    assert!(r.summary.colors.iter().all(|c| c.win.without_local == Rate::default()));
    // The scripted players move cards only from library to hand: every
    // card out of a library was drawn, and only drawn cards are played.
    for (g, result) in [&done, &open].into_iter().zip(&r.games) {
        let s = g.state().unwrap();
        let out = |stem: &str| {
            s.objects.iter().filter(|o| !o.token && o.card == stem && o.zone != Some(Zone::Library)).count()
        };
        let battlefield =
            |stem: &str| s.objects.iter().filter(|o| o.card == stem && o.zone == Some(Zone::Battlefield)).count();
        let tally = tally::tally(result.game, g).unwrap();
        for deck in &tally.decks {
            for (stem, d) in deck {
                assert!(d.copies >= d.drawn && d.drawn >= d.played, "{stem}: {d:?}");
            }
        }
        for stem in g.cards.keys().filter(|s| !s.starts_with('~')) {
            let drawn: usize = tally.decks.iter().filter_map(|d| d.get(stem)).map(|d| d.drawn).sum();
            let played: usize = tally.decks.iter().filter_map(|d| d.get(stem)).map(|d| d.played).sum();
            assert_eq!(drawn, out(stem), "{stem}");
            assert!(played >= battlefield(stem), "{stem}");
        }
    }
    let played: usize = r.cards.iter().map(|c| c.play.with_local.played).sum();
    assert!(played > 0 && r.cards.iter().any(|c| c.play.with_local.first_played.is_some()));
    let f = &r.friction;
    assert!(f.takebacks.is_empty() && f.undone_actions.is_empty() && f.illegal.is_empty() && f.hints.is_empty());
}
