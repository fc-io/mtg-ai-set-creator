//! What a seat may know. Every card here has a name no other text
//! contains, so a leak shows up as that name in a seat's view or lines.
use super::fuzz::{Fuzz, card};
use super::*;
use crate::faces::Face;
use std::collections::BTreeSet;

/// Ann's cards are `A00q`…, Bo's `B00q`…; stem and name are the same.
/// `A05q` is double-faced.
fn table(seed: u64) -> Game {
    let mut cards = BTreeMap::new();
    let mut decks = [Vec::new(), Vec::new()];
    for (seat, deck) in decks.iter_mut().enumerate() {
        for i in 0..12 {
            let stem = format!("{}{i:02}q", ["A", "B"][seat]);
            let mut c = card(&stem, "Creature — Spy");
            if stem == "A05q" {
                c.layout = Some("transform".into());
                c.faces = vec![Face { name: "A05qnight".into(), ..Face::default() }];
            }
            cards.insert(stem.clone(), c);
            deck.push(stem);
        }
    }
    let [ann, bo] = decks;
    let player = |name: &str, deck| Player { name: name.into(), deck, ..Player::default() };
    let g = Game {
        id: store::new_id(),
        seed,
        players: vec![player("Ann", ann), player("Bo", bo)],
        cards,
        ..Game::default()
    };
    Game::start(g, 0).unwrap()
}

const VIEWERS: [usize; 3] = [0, 1, SEATS];

#[test]
fn an_id_says_nothing_about_a_cards_place_in_the_deck_list() {
    // A built deck lists its added basics last (`setup::from_build`).
    let mut seen = BTreeSet::new();
    for seed in 0..40 {
        let mut g = table(seed);
        let (forest, card) = setup::basic(4);
        g.cards.insert(forest.clone(), card);
        for p in &mut g.players {
            p.deck.extend(std::iter::repeat_n(forest.clone(), 8));
        }
        g.log.clear();
        let g = Game::start(g, 0).unwrap();
        let s = g.state().unwrap();
        for seat in 0..SEATS {
            let ids = seat * 20..(seat + 1) * 20;
            assert!(s.objects[ids.clone()].iter().all(|o| o.owner == seat), "each seat's cards keep a block of IDs");
            let basics: Vec<Id> = ids.clone().filter(|&id| s.objects[id].card == forest).collect();
            assert_eq!(basics.len(), 8);
            assert_ne!(basics, (ids.end - 8..ids.end).collect::<Vec<_>>(), "seed {seed}: the basics took the last IDs");
            seen.insert(basics);
        }
        assert_eq!(g.state().unwrap(), s, "the same seed numbers the same cards");
    }
    assert!(seen.len() > 70, "the IDs follow the seed: {} orders", seen.len());
}

fn knows(o: &Object, seat: usize) -> bool {
    o.known.get(seat).copied().unwrap_or(o.known == [true; SEATS])
}

/// Each seat's stems it ever knew, at the moment of any entry.
fn learn(ever: &mut [BTreeSet<String>; 3], s: &State) {
    for (i, &seat) in VIEWERS.iter().enumerate() {
        ever[i].extend(s.objects.iter().filter(|o| knows(o, seat)).map(|o| o.card.clone()));
    }
}

fn secrets<'a>(g: &'a Game, known: &'a BTreeSet<String>) -> impl Iterator<Item = &'a String> {
    g.cards.keys().filter(move |stem| !known.contains(*stem))
}

/// A seat's view names only cards it knows now; its lines only cards it knew at some point.
fn check_seat(g: &Game, s: &State, i: usize, ever: &BTreeSet<String>, lines: bool) {
    let seat = VIEWERS[i];
    let now: BTreeSet<String> = s.objects.iter().filter(|o| knows(o, seat)).map(|o| o.card.clone()).collect();
    let view = s.view(seat);
    let json = serde_json::to_string(&view).unwrap();
    for stem in secrets(g, &now) {
        assert!(!json.contains(stem.as_str()), "seat {seat} sees {stem}: {json}");
    }
    let shown = |seen: &Seen| seen.card.is_some() || seen.side == 0;
    for side in &view.sides {
        assert!(side.battlefield.iter().chain(&side.graveyard).chain(&side.exile).all(shown));
        assert!(side.hand_known.iter().chain(side.library_known.iter().map(|(_, c)| c)).all(|c| c.card.is_some()));
    }
    // A hidden card carries no ID.
    for (holder, side) in s.sides.iter().enumerate() {
        for &id in side.hand.iter().chain(&side.library) {
            let listed =
                view.sides[holder].hand_known.iter().chain(view.sides[holder].library_known.iter().map(|(_, c)| c));
            let listed = listed.filter(|c| c.id == id).count();
            assert_eq!(listed, usize::from(knows(&s.objects[id], seat)), "seat {seat}, object {id}");
        }
    }
    if lines {
        let name = |c: &Card| c.name.clone();
        let text: Vec<String> = narrate(g, Some(seat), &name).unwrap().into_iter().map(|l| l.text).collect();
        let text = text.join("\n");
        for stem in secrets(g, ever) {
            assert!(!text.contains(stem.as_str()), "seat {seat} reads {stem}:\n{text}");
        }
    }
}

#[test]
fn no_seat_ever_sees_or_reads_a_card_it_was_never_shown() {
    for seed in 0..6 {
        let mut g = table(seed);
        let mut f = Fuzz::new(1_000 + seed);
        let mut s = g.state().unwrap();
        let mut ever: [BTreeSet<String>; 3] = Default::default();
        learn(&mut ever, &s);
        for step in 0..300 {
            let mut e = f.entry(&g, &s);
            // Aim the moves at hidden cards half the time.
            if f.below(2) == 0
                && let Action::Move { ids, .. } | Action::Reveal { ids } = &mut e.action
            {
                let side = &s.sides[f.below(SEATS)];
                let hidden: Vec<Id> = side.hand.iter().chain(&side.library).copied().collect();
                if !hidden.is_empty() {
                    *ids = vec![hidden[f.below(hidden.len())]];
                }
            }
            let Ok(next) = g.record(e) else { continue };
            s = next;
            learn(&mut ever, &s);
            for (i, seen) in ever.iter().enumerate() {
                check_seat(&g, &s, i, seen, step % 30 == 0);
            }
        }
        for (i, seen) in ever.iter().enumerate() {
            check_seat(&g, &s, i, seen, true);
        }
    }
}

fn act(g: &mut Game, seat: usize, action: Action) -> State {
    g.act(seat, Source::Human, action, 0).unwrap()
}

fn mv(ids: &[Id], to: Zone, face_down: bool) -> Action {
    Action::Move { ids: ids.to_vec(), to, place: Place::Top, face_down, controller: None }
}

fn lines(g: &Game, viewer: Option<usize>) -> Vec<String> {
    narrate(g, viewer, &|c: &Card| c.name.clone()).unwrap().into_iter().map(|l| l.text).collect()
}

fn name(g: &Game, s: &State, id: Id) -> String {
    s.card(g, id).unwrap().name.clone()
}

#[test]
fn a_card_put_back_from_a_hand_unseen_is_forgotten_with_the_rest_of_that_hand() {
    let mut g = table(1);
    let s = g.state().unwrap();
    let hand = s.sides[0].hand.clone();
    act(&mut g, 0, Action::Reveal { ids: hand[..2].to_vec() });
    assert_eq!(g.state().unwrap().view(1).sides[0].hand_known.len(), 2);
    let back = hand[0];
    let s = act(&mut g, 0, mv(&[back], Zone::Library, false));
    let (ann, bo) = (s.view(0), s.view(1));
    assert!(bo.sides[0].hand_known.is_empty() && bo.sides[0].library_known.is_empty(), "Bo can't tell which went back");
    assert_eq!(ann.sides[0].library_known.iter().map(|(depth, c)| (*depth, c.id)).collect::<Vec<_>>(), [(0, back)]);
    assert_eq!(lines(&g, Some(1)).last().unwrap(), "Ann moves a card from the hand on top of the library.");
    assert_eq!(
        lines(&g, Some(0)).last().unwrap(),
        &format!("Ann moves {} from the hand on top of the library.", name(&g, &s, back))
    );
    // Discarding face up shows it, and doesn't muddle the rest.
    act(&mut g, 0, Action::Reveal { ids: vec![hand[1]] });
    let s = act(&mut g, 0, mv(&[hand[2]], Zone::Graveyard, false));
    assert_eq!(s.view(1).sides[0].hand_known.iter().map(|c| c.id).collect::<Vec<_>>(), [hand[1]]);
}

#[test]
fn a_face_down_permanent_is_known_to_its_controller_only() {
    let mut g = table(2);
    let s = g.state().unwrap();
    let morph = s.sides[0].hand[0];
    let s = act(&mut g, 0, mv(&[morph], Zone::Battlefield, true));
    let seen =
        |s: &State, seat: usize| s.view(seat).sides[0].battlefield.iter().find(|c| c.id == morph).unwrap().clone();
    assert!(seen(&s, 0).card.is_some() && seen(&s, 1).card.is_none() && seen(&s, SEATS).card.is_none());
    assert_eq!(lines(&g, Some(1)).last().unwrap(), "Ann moves a card from the hand to the battlefield face down.");
    // Manifest: the top of the library, face down. Its controller may look.
    let top = *s.sides[0].library.last().unwrap();
    let s = act(&mut g, 0, mv(&[top], Zone::Battlefield, true));
    assert_eq!(s.objects[top].known, [true, false]);
    // Bo takes it: now Bo controls it and may look, too.
    let steal =
        Action::Move { ids: vec![top], to: Zone::Battlefield, place: Place::Top, face_down: true, controller: Some(1) };
    let s = act(&mut g, 1, steal);
    assert_eq!(s.objects[top].known, [true, true]);
    // Exile face down: nobody new looks.
    let hidden = s.sides[1].hand[0];
    let s = act(&mut g, 1, mv(&[hidden], Zone::Exile, true));
    assert_eq!(s.objects[hidden].known, [false, true]);
}

#[test]
fn turning_a_hidden_card_tells_nothing_about_its_back() {
    let mut g = table(3);
    let s = g.state().unwrap();
    let dfc = (0..s.objects.len()).find(|&id| s.objects[id].card == "A05q").unwrap();
    let face = Action::Face { id: dfc, down: false, side: 1 };
    let error = g.act(1, Source::Human, face.clone(), 0).unwrap_err().to_string();
    let single = (0..s.objects.len()).find(|&id| s.objects[id].card == "A06q").unwrap();
    let other = g.act(1, Source::Human, Action::Face { id: single, down: false, side: 1 }, 0).unwrap_err().to_string();
    if s.objects[dfc].zone == s.objects[single].zone {
        assert_eq!(error, other, "a hidden card's sides are no secret oracle");
    }
    // Face down on the battlefield showing its back: the side is hidden too.
    let to_field =
        Action::Move { ids: vec![dfc], to: Zone::Battlefield, place: Place::Top, face_down: true, controller: None };
    act(&mut g, 0, to_field);
    let s = act(&mut g, 0, Action::Face { id: dfc, down: true, side: 1 });
    let seen = |seat: usize| s.view(seat).sides[0].battlefield.iter().find(|c| c.id == dfc).unwrap().side;
    assert_eq!((seen(0), seen(1), seen(SEATS)), (1, 0, 0));
}

#[test]
fn a_taken_back_draw_is_remembered_by_the_lines_not_the_table() {
    let mut g = table(4);
    let s = g.state().unwrap();
    let top = *s.sides[0].library.last().unwrap();
    let drawn = name(&g, &s, top);
    let at = g.log.len();
    act(&mut g, 0, Action::Draw { count: 1 });
    let s = act(&mut g, 0, Action::TakeBack { to: at });
    assert!(s.view(0).sides[0].library_known.is_empty(), "the table doesn't hold Ann to what she saw");
    assert_eq!(lines(&g, Some(0))[at], format!("Ann draws {drawn}."));
    assert_eq!(lines(&g, Some(1))[at], "Ann draws 1 card.");
    assert_eq!(lines(&g, Some(SEATS))[at], "Ann draws 1 card.");
    assert_eq!(lines(&g, None)[at + 1], "Ann takes back 1 action.");
    // A second takeback over the same range undoes nothing more.
    act(&mut g, 0, Action::Say { text: "Sorry".into() });
    act(&mut g, 0, Action::TakeBack { to: at });
    assert_eq!(lines(&g, None).last().unwrap(), "Ann takes back 0 actions.");
}

#[test]
fn advice_stays_hidden_while_the_game_goes_on() {
    let mut g = table(5);
    act(&mut g, 0, Action::Advice { text: "Hold the A00q".into() });
    act(&mut g, 1, Action::Concede);
    act(&mut g, 0, Action::Advice { text: "Attack next time".into() });
    let bo = lines(&g, Some(1));
    assert!(bo.iter().any(|l| l.contains("Hold the A00q")) && bo.iter().any(|l| l.contains("Attack next time")));
    // Bo takes the concession back: the game goes on, and the coach's words are hidden again.
    let to = g.log.len() - 2;
    act(&mut g, 1, Action::TakeBack { to });
    let bo = lines(&g, Some(1));
    assert!(!bo.iter().any(|l| l.contains("Hold") || l.contains("Attack")), "{bo:?}");
    assert!(lines(&g, Some(0)).iter().any(|l| l.contains("Attack next time")));
    assert!(lines(&g, Some(SEATS)).iter().all(|l| !l.contains("Attack")));
}

#[test]
fn a_ruling_on_a_play_never_made_is_its_seats_own_while_the_game_goes_on() {
    let mut g = table(7);
    let s = g.state().unwrap();
    let secret = name(&g, &s, s.sides[1].hand[0]);
    // Bo's bot proposed casting it, the judge turned that down, and Bo
    // passed instead: the card never left Bo's hand.
    let at = g.log.len();
    let bot = Source::Llm("m".into());
    let rejected = Action::Ruling {
        on: at,
        legal: false,
        rule: format!("Rejected: Bo moves {secret} from the hand to the stack. Not at sorcery speed."),
        fix: "Wait for your turn.".into(),
        private: true,
    };
    g.record_all(vec![Entry::new(1, bot.clone(), Action::Pass, 0), Entry::new(1, bot, rejected, 0)]).unwrap();
    // A ruling on a play that was made stays public.
    let asked =
        Action::Ruling { on: at, legal: true, rule: "Passing is fine.".into(), fix: String::new(), private: false };
    act(&mut g, 0, asked);
    let reads = |g: &Game, viewer: Option<usize>, text: &str| lines(g, viewer).iter().any(|l| l.contains(text));
    let neutral = "Bo reconsiders a play.";
    assert!(reads(&g, Some(1), &secret) && !reads(&g, Some(1), neutral), "Bo reads its own ruling");
    for viewer in [Some(0), Some(SEATS)] {
        assert!(!reads(&g, viewer, &secret) && !reads(&g, viewer, "sorcery"), "{viewer:?} reads Bo's ruling");
        assert!(reads(&g, viewer, neutral) && reads(&g, viewer, "Passing is fine."), "{viewer:?}");
    }
    assert!(reads(&g, None, &secret), "a replay shows everything");
    // Over: no secret any more.
    act(&mut g, 0, Action::Concede);
    for viewer in [Some(0), Some(1), Some(SEATS), None] {
        assert!(reads(&g, viewer, &secret) && !reads(&g, viewer, neutral), "{viewer:?}");
    }
    // The concession is taken back: the game goes on, and it is Bo's again.
    let to = g.log.len() - 1;
    act(&mut g, 0, Action::TakeBack { to });
    assert!(reads(&g, Some(1), &secret) && reads(&g, None, &secret));
    for viewer in [Some(0), Some(SEATS)] {
        assert!(!reads(&g, viewer, &secret) && reads(&g, viewer, neutral), "{viewer:?}");
    }
}

#[test]
fn a_note_on_a_hidden_card_is_read_by_those_who_know_the_card() {
    let mut g = table(8);
    let s = g.state().unwrap();
    let (held, morph) = (s.sides[0].hand[0], s.sides[0].hand[1]);
    let held_name = name(&g, &s, held);
    let note = |id: Id, text: &str| Action::Note { id, text: text.into() };
    // In a hand: Ann's own; the others read only that she wrote one.
    act(&mut g, 0, note(held, "Bluff with it"));
    let at = g.log.len() - 1;
    assert_eq!(lines(&g, Some(0))[at], format!("Ann notes on {held_name}: Bluff with it"));
    assert_eq!(lines(&g, None)[at], lines(&g, Some(0))[at]);
    for viewer in [Some(1), Some(SEATS)] {
        assert_eq!(lines(&g, viewer)[at], "Ann notes on a card.", "{viewer:?}");
    }
    // On the top of her library, unknown even to her: she wrote it, so she reads it.
    let top = *g.state().unwrap().sides[0].library.last().unwrap();
    act(&mut g, 0, note(top, "Next turn"));
    assert_eq!(lines(&g, Some(0)).last().unwrap(), "Ann notes on a card: Next turn");
    assert_eq!(lines(&g, Some(1)).last().unwrap(), "Ann notes on a card.");
    // Bo comes to know the card in her hand: his view shows its note.
    let s = act(&mut g, 0, Action::Reveal { ids: vec![held] });
    let known = s.view(1).sides[0].hand_known.iter().find(|c| c.id == held).unwrap().note.clone();
    assert_eq!(known, "Bluff with it");
    // On the table, face down or not, a note is public, as a sticky note is.
    act(&mut g, 0, mv(&[morph], Zone::Battlefield, true));
    let s = act(&mut g, 0, note(morph, "3/3 when turned up"));
    for viewer in [Some(1), Some(SEATS), Some(0)] {
        assert_eq!(
            lines(&g, viewer).last().unwrap(),
            &format!(
                "Ann notes on {}: 3/3 when turned up",
                match viewer {
                    Some(0) => name(&g, &s, morph),
                    _ => "a card".into(),
                }
            )
        );
    }
    for seat in [1, SEATS] {
        let seen = s.view(seat).sides[0].battlefield.iter().find(|c| c.id == morph).unwrap().clone();
        assert_eq!((seen.card, seen.note.as_str()), (None, "3/3 when turned up"), "seat {seat}");
    }
}

#[test]
fn a_watcher_sees_only_what_both_seats_see() {
    let mut g = table(6);
    let s = g.state().unwrap();
    let watcher = s.view(SEATS);
    assert_eq!(watcher.seat, SEATS);
    assert!(
        watcher.sides.iter().all(|side| side.hand == 7 && side.hand_known.is_empty() && side.library_known.is_empty())
    );
    let shown = s.sides[1].hand[0];
    let s = act(&mut g, 1, Action::Reveal { ids: vec![shown] });
    assert_eq!(s.view(SEATS).sides[1].hand_known.iter().map(|c| c.id).collect::<Vec<_>>(), [shown]);
    assert_eq!(s.view(usize::MAX), View { seat: usize::MAX, ..s.view(SEATS) });
    // Bo looks at the top of Ann's library: Bo knows it, the watcher doesn't.
    let s = act(&mut g, 1, Action::Look { seat: 0, count: 1 });
    assert_eq!(s.view(1).sides[0].library_known.len(), 1);
    assert!(s.view(SEATS).sides[0].library_known.is_empty() && s.view(0).sides[0].library_known.is_empty());
    assert_eq!(lines(&g, Some(0)).last().unwrap(), "Bo looks at the top 1 card of Ann's library.");
    // Ann draws it: Bo saw which card that was.
    let s = act(&mut g, 0, Action::Draw { count: 1 });
    assert_eq!(s.view(1).sides[0].hand_known.len(), 1);
}
