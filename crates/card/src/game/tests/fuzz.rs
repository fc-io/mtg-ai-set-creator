//! Thousands of random and hostile entries: the table must refuse what
//! makes no sense without panicking, leave the log as it was when it
//! does, and keep its zones consistent when it doesn't.
use super::*;
use crate::faces::Face;
use crate::game::rng::Rng;
use std::time::{Duration, Instant};

pub(super) struct Fuzz(Rng);

impl Fuzz {
    pub(super) fn new(seed: u64) -> Self {
        Self(Rng::new(seed, 0))
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        self.0.below(n.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }

    fn seat(&mut self) -> usize {
        if self.chance(95) { self.below(SEATS) } else { self.pick(&[SEATS, 7, usize::MAX]) }
    }

    /// Mostly an object that is there, sometimes one that is gone or never was.
    fn id(&mut self, s: &State) -> Id {
        let there: Vec<Id> = (0..s.objects.len()).filter(|&id| s.objects[id].zone.is_some()).collect();
        match self.below(20) {
            0 => self.pick(&[s.objects.len(), s.objects.len() + 1, usize::MAX, usize::MAX / 2]),
            1 => self.below(s.objects.len()),
            2..=9 => {
                let mine: Vec<Id> = s.sides.iter().flat_map(|side| side.battlefield.iter().copied()).collect();
                if mine.is_empty() { self.pick(&there) } else { self.pick(&mine) }
            }
            _ => self.pick(&there),
        }
    }

    fn ids(&mut self, s: &State) -> Vec<Id> {
        match self.below(30) {
            0 => Vec::new(),
            1 => {
                let id = self.id(s);
                vec![id, id]
            }
            2 => (0..5_000).collect(),
            3 => s.sides.iter().flat_map(|side| side.battlefield.iter().copied()).collect(),
            _ => {
                let n = 1 + self.below(3);
                let mut ids: Vec<Id> = (0..n).map(|_| self.id(s)).collect();
                ids.dedup();
                ids
            }
        }
    }

    fn count(&mut self) -> usize {
        if self.chance(80) { 1 + self.below(3) } else { self.pick(&[0, 7, 13, 100, 101, 5_000, usize::MAX]) }
    }

    fn delta(&mut self) -> i32 {
        if self.chance(85) {
            self.below(7) as i32 - 3
        } else {
            self.pick(&[i32::MIN, i32::MAX, -1_000_000, 1_000_000, 1_000_001, -20])
        }
    }

    fn text(&mut self) -> String {
        match self.below(12) {
            0 => String::new(),
            1 => "   ".into(),
            2 => "x".repeat(2 * MAX_TEXT + 1),
            3 => format!("{}+1/+1", " ".repeat(100)),
            4 => "é".repeat(150),
            _ => self.pick(&["+1/+1", "loyalty", "poison", "red", "Good game"]).into(),
        }
    }

    fn zone(&mut self) -> Zone {
        self.pick(&Zone::ALL)
    }

    fn token_card(&mut self) -> Card {
        match self.below(8) {
            0 => Card::named(""),
            1 => Card { art: Some("../../secret.png".into()), ..Card::named("Leak") },
            2 => Card { rules_text: Some("x".repeat(10 * MAX_TEXT)), ..Card::named("Huge") },
            3 => Card::named(format!("Goblin {}", self.below(150))),
            _ => Card { type_line: Some("Token Creature — Goblin".into()), ..Card::named("Goblin") },
        }
    }

    pub(super) fn action(&mut self, g: &Game, s: &State) -> Action {
        let len = g.log.len();
        match self.below(29) {
            0 => Action::Shuffle,
            1 | 2 => Action::Draw { count: self.count() },
            3 => Action::Mulligan,
            4..=8 => Action::Move {
                ids: self.ids(s),
                to: self.zone(),
                place: if self.chance(30) { Place::Bottom } else { Place::Top },
                face_down: self.chance(20),
                controller: if self.chance(80) { None } else { Some(self.seat()) },
            },
            9 => Action::Tap { ids: self.ids(s) },
            10 => Action::Untap { ids: self.ids(s) },
            11 => Action::UntapAll,
            12 => Action::Face { id: self.id(s), down: self.chance(50), side: self.pick(&[0, 0, 1, 2, usize::MAX]) },
            13 => Action::Counter { id: self.id(s), kind: self.text(), delta: self.delta() },
            14 => Action::Life { seat: self.seat(), delta: self.delta() },
            15 => Action::PlayerCounter { seat: self.seat(), kind: self.text(), delta: self.delta() },
            16 => {
                let stem = self.pick(&["card/bear", "card/moon", "nope", "~token/4"]).to_owned();
                match self.below(4) {
                    0 => Action::Token { stem: Some(stem), card: None, count: self.count() },
                    1 => Action::Token { stem: None, card: None, count: 1 },
                    2 => Action::Token { stem: Some(stem), card: Some(Box::new(self.token_card())), count: 1 },
                    _ => Action::Token { stem: None, card: Some(Box::new(self.token_card())), count: self.count() },
                }
            }
            17 => Action::Attach { id: self.id(s), to: if self.chance(80) { Some(self.id(s)) } else { None } },
            18 => Action::Note { id: self.id(s), text: self.text() },
            19 => Action::Reveal { ids: self.ids(s) },
            20 => Action::Look { seat: self.seat(), count: self.count() },
            21 => Action::Roll { sides: self.pick(&[0, 1, 2, 6, 20, 1_000_000, 1_000_001, u32::MAX]) },
            22 => Action::Attack { ids: self.ids(s) },
            23 => Action::Block { id: self.id(s), attacker: self.id(s) },
            24 => Action::Phase { phase: self.pick(&Phase::ALL) },
            25 => self.pick(&[Action::Pass, Action::Turn, Action::Concede]),
            26 => match self.below(3) {
                0 => Action::Say { text: self.text() },
                1 => Action::Advice { text: self.text() },
                _ => Action::Ruling {
                    on: self.pick(&[0, len / 2, len.saturating_sub(1), len, usize::MAX]),
                    legal: self.chance(50),
                    rule: self.text(),
                    fix: self.text(),
                    private: self.chance(30),
                },
            },
            _ => {
                let to = match self.below(6) {
                    0 => self.below(g.setup_len()),
                    1 => len,
                    2 => usize::MAX,
                    _ => len.saturating_sub(1 + self.below(6)),
                };
                Action::TakeBack { to }
            }
        }
    }

    pub(super) fn entry(&mut self, g: &Game, s: &State) -> Entry {
        let source = match self.below(10) {
            0 => Source::Llm(String::new()),
            1 => Source::Llm("model".into()),
            2 => Source::Local,
            _ => Source::Human,
        };
        let mut e = Entry::new(self.seat(), source, self.action(g, s), self.below(1000) as i64);
        if self.chance(5) {
            e.strategy = self.text();
        }
        e
    }
}

pub(super) fn card(name: &str, types: &str) -> Card {
    Card { type_line: Some(types.into()), ..Card::named(name) }
}

/// Small decks with a double-faced card, so every action has something to work on.
fn table(seed: u64) -> Game {
    let mut g = game();
    g.seed = seed;
    let moon = Card {
        layout: Some("transform".into()),
        faces: vec![Face { name: "Night".into(), ..Face::default() }],
        ..card("Moon", "Creature — Wolf")
    };
    g.cards.insert("card/moon".into(), moon);
    for (seat, p) in g.players.iter_mut().enumerate() {
        p.deck = (0..10 + 3 * seat).map(|i| ["card/bear", "card/moon", "~basic/forest"][i % 3].to_owned()).collect();
    }
    g.log.clear();
    Game::start(g, 0).unwrap()
}

/// What must hold of any table, however it was reached.
pub(super) fn check_table(g: &Game, s: &State) {
    let mut lists = vec![0; s.objects.len()];
    for seat in 0..SEATS {
        for zone in Zone::ALL.into_iter().filter(|&z| z != Zone::Stack) {
            for &id in s.zone(seat, zone) {
                let o = &s.objects[id];
                assert_eq!(o.zone, Some(zone), "object {id} is listed in the wrong zone");
                assert_eq!(s.holder(id), Some(seat), "object {id} is in the wrong seat's {zone:?}");
                lists[id] += 1;
            }
        }
    }
    for &id in &s.stack {
        assert_eq!(s.objects[id].zone, Some(Zone::Stack));
        lists[id] += 1;
    }
    for (id, o) in s.objects.iter().enumerate() {
        let listed = if o.zone.is_some() { 1 } else { 0 };
        assert_eq!(lists[id], listed, "object {id} ({:?}) is in {} lists", o.zone, lists[id]);
        assert!(o.zone.is_some() || o.token, "only a token leaves the game");
        assert!(o.owner < SEATS && o.controller < SEATS);
        if !matches!(o.zone, Some(Zone::Battlefield | Zone::Stack)) {
            assert_eq!(o.controller, o.owner, "object {id} off the battlefield has another controller");
        }
        if o.zone != Some(Zone::Battlefield) {
            assert!(!o.tapped && !o.attacking && o.blocking.is_none() && o.attached.is_none(), "{id}: {o:?}");
        }
        assert!(o.counters.values().all(|&n| n > 0), "object {id} has counters at or below zero");
        assert!(s.card(g, id).is_some(), "object {id} names no card");
        if o.token {
            assert_eq!(o.known, [true; SEATS], "a token is public");
        }
        if o.zone == Some(Zone::Hand) {
            assert!(o.known[o.owner], "a seat knows its own hand");
        }
        // Attachments end, on the battlefield.
        let mut at = o.attached;
        for _ in 0..=s.objects.len() {
            let Some(next) = at else { break };
            assert_ne!(next, id, "object {id} is attached to itself");
            assert_eq!(s.objects[next].zone, Some(Zone::Battlefield));
            at = s.objects[next].attached;
        }
        assert!(at.is_none(), "attachments loop");
        if let Some(attacker) = o.blocking {
            assert_eq!(s.objects[attacker].zone, Some(Zone::Battlefield));
        }
    }
    for side in &s.sides {
        assert!(side.counters.values().all(|&n| n > 0));
        assert!(side.life.abs() <= 1_000_000);
    }
}

/// Every way of reading the game agrees and nothing panics.
fn check_reads(g: &Game, s: &State) {
    validate(g).unwrap();
    assert_eq!(&State::replay(g).unwrap(), s);
    assert_eq!(&State::replay_to(g, g.log.len()).unwrap(), s);
    assert!(State::replay_to(g, g.log.len() + 1).is_err());
    let name = |c: &Card| c.name.clone();
    let all = narrate(g, None, &name).unwrap();
    assert_eq!(all.len(), g.log.len());
    let alive = live(&g.log);
    assert!(all.iter().all(|l| l.live == alive[l.index]));
    for viewer in [Some(0), Some(1), Some(SEATS), Some(usize::MAX)] {
        assert_eq!(narrate(g, viewer, &name).unwrap().len(), g.log.len());
    }
    for seat in [0, 1, SEATS, usize::MAX] {
        serde_json::to_string(&s.view(seat)).unwrap();
        let _ = g.strategy(seat);
    }
    let json = serde_json::to_string(g).unwrap();
    assert_eq!(&serde_json::from_str::<Game>(&json).unwrap(), g, "the game changed through JSON");
}

#[test]
fn random_and_hostile_entries_never_break_the_table() {
    let (mut accepted, mut refused) = (0, 0);
    for seed in 0..8 {
        let mut g = table(seed);
        let mut f = Fuzz::new(seed);
        let mut s = g.state().unwrap();
        for step in 0..400 {
            let before = g.log.clone();
            let result = if f.chance(5) {
                // A batch with one bad entry in it records nothing.
                let good = Entry::new(0, Source::Human, Action::Say { text: "Hi".into() }, 0);
                let bad = Entry::new(0, Source::Human, Action::Draw { count: usize::MAX }, 0);
                assert!(g.record_all(vec![good, bad]).is_err());
                assert_eq!(g.log, before);
                continue;
            } else {
                let e = f.entry(&g, &s);
                g.record(e)
            };
            match result {
                Ok(next) => {
                    accepted += 1;
                    check_table(&g, &next);
                    s = next;
                }
                Err(_) => {
                    refused += 1;
                    assert_eq!(g.log, before, "a refused entry changed the log");
                }
            }
            if step % 40 == 0 {
                check_reads(&g, &s);
            }
        }
        check_reads(&g, &s);
        for len in [0, g.setup_len(), g.log.len() / 2, g.log.len()] {
            check_table(&g, &State::replay_to(&g, len).unwrap());
        }
    }
    assert!(accepted > 1_000 && refused > 1_000, "{accepted} accepted, {refused} refused");
}

#[test]
fn a_hostile_log_from_another_clone_is_refused_without_panicking() {
    let mut f = Fuzz::new(99);
    let name = |c: &Card| c.name.clone();
    for seed in 0..40 {
        // A played game, then entries nobody could have recorded.
        let mut g = table(seed);
        let mut s = g.state().unwrap();
        for _ in 0..60 {
            let e = f.entry(&g, &s);
            if let Ok(next) = g.record(e) {
                s = next;
            }
        }
        for _ in 0..1 + f.below(4) {
            let e = f.entry(&g, &s);
            let at = f.below(g.log.len() + 1);
            g.log.insert(at, e);
        }
        if f.chance(50) {
            g.first = f.seat();
        }
        if let Ok(()) = validate(&g) {
            check_reads(&g, &g.state().unwrap());
        }
        let _ = State::replay(&g);
        let _ = narrate(&g, Some(f.seat()), &name);
        let _ = g.strategy(f.seat());
        let _ = live(&g.log);
    }
}

#[test]
fn twenty_thousand_entries_of_takebacks_replay_quickly() {
    let name = |c: &Card| c.name.clone();
    let mut g = table(1);
    let first = g.state().unwrap().objects.len();
    let tokens = Action::Token { stem: Some("card/bear".into()), card: None, count: 100 };
    let mut log = std::mem::take(&mut g.log);
    for _ in 0..10 {
        log.push(Entry::new(0, Source::Human, tokens.clone(), 0));
    }
    let attack = Action::Attack { ids: (first..first + 1_000).collect() };
    // Undo, undo, undo: each takeback one step further back.
    let start = log.len();
    for _ in 0..4_000 {
        log.push(Entry::new(0, Source::Human, Action::Phase { phase: Phase::Main }, 0));
    }
    for i in 0..4_000 {
        let to = start + 3_999 - i;
        log.push(Entry::new(0, Source::Human, Action::TakeBack { to }, 0));
    }
    // Do and undo, with the whole battlefield in every move.
    while log.len() + 2 <= MAX_LOG {
        let i = log.len();
        let action = if i.is_multiple_of(4) { attack.clone() } else { Action::Phase { phase: Phase::Main } };
        log.push(Entry::new(0, Source::Human, action, 0));
        log.push(Entry::new(0, Source::Human, Action::TakeBack { to: i }, 0));
    }
    g.log = log;
    let clock = Instant::now();
    validate(&g).unwrap();
    let lines = narrate(&g, Some(1), &name).unwrap();
    assert_eq!(lines.len(), g.log.len());
    assert_eq!(lines.last().unwrap().text, "Ann takes back 1 action.");
    let s = g.state().unwrap();
    assert_eq!(s.objects.len(), first + 1_000);
    // A save writes it and reads it back, unknown fields and all.
    let json = serde_json::to_vec_pretty(&g).unwrap();
    assert_eq!(serde_json::from_slice::<Game>(&json).unwrap(), g);
    // Debug builds are slow; this was hours before the walk.
    assert!(clock.elapsed() < Duration::from_secs(60), "took {:?}", clock.elapsed());
}

/// [`Game::record`] without replaying the log: `s` is the table after it.
fn record(g: &mut Game, s: &State, e: Entry) -> Result<State> {
    if matches!(e.action, Action::TakeBack { .. }) {
        return g.record(e);
    }
    super::super::entry(&e)?;
    let mut next = s.clone();
    next.apply(g, g.log.len(), &e)?;
    g.log.push(e);
    Ok(next)
}

#[test]
fn checking_a_whole_log_is_checking_each_entry_however_much_is_taken_back() {
    use crate::game::rules::{self, Hint};
    let mut f = Fuzz::new(21);
    let (mut takebacks, mut mana) = (0, 0);
    for seed in 0..3 {
        // Lands and spells with costs, so taps pay for what is cast.
        let mut g = table(seed);
        g.cards = rules::tests::cards();
        let stems = ["forest", "forest", "mountain", "bear", "elf", "goblin", "ogre", "shock"];
        for p in &mut g.players {
            p.deck = (0..24).map(|i| stems[i % stems.len()].to_owned()).collect();
        }
        g.log.clear();
        let mut g = Game::start(g, 0).unwrap();
        let mut s = g.state().unwrap();
        while g.log.len() < 600 {
            let e = f.entry(&g, &s);
            let (seat, cast) = (e.seat, matches!(e.action, Action::Move { .. }));
            let Ok(next) = record(&mut g, &s, e) else { continue };
            s = next;
            // Often tap for it right after, as a player pays.
            let mine = if seat < SEATS { s.sides[seat].battlefield.clone() } else { Vec::new() };
            if cast && !mine.is_empty() && f.chance(60) {
                let ids: Vec<Id> = (0..1 + f.below(2)).map(|_| f.pick(&mine)).collect();
                if let Ok(next) = record(&mut g, &s, Entry::new(seat, Source::Human, Action::Tap { ids }, 0)) {
                    s = next;
                }
            }
        }
        validate(&g).unwrap();
        takebacks += g.log.iter().filter(|e| matches!(e.action, Action::TakeBack { .. })).count();
        let each: Vec<Hint> = (0..g.log.len())
            .flat_map(|i| rules::check_entry(&g, i).into_iter().map(move |h| Hint { at: i, ..h }))
            .collect();
        mana += each.iter().filter(|h| h.code == "mana").count();
        assert_eq!(rules::check_log(&g), each, "seed {seed}");
    }
    assert!(takebacks > 60 && mana > 0, "{takebacks} takebacks, {mana} mana hints");
}

#[test]
fn moving_a_whole_battlefield_back_and_forth_stays_linear() {
    let mut g = table(2);
    let first = g.state().unwrap().objects.len();
    let mut log = std::mem::take(&mut g.log);
    let rats = Action::Token { stem: None, card: Some(Box::new(card("Rat", "Token Creature — Rat"))), count: 100 };
    for _ in 0..30 {
        log.push(Entry::new(1, Source::Human, rats.clone(), 0));
    }
    let ids: Vec<Id> = (first..first + 3_000).collect();
    for i in 0..1_000 {
        let to = if i % 2 == 0 { Zone::Stack } else { Zone::Battlefield };
        let place = if i % 3 == 0 { Place::Bottom } else { Place::Top };
        let action = Action::Move { ids: ids.clone(), to, place, face_down: false, controller: None };
        log.push(Entry::new(1, Source::Human, action, 0));
    }
    g.log = log;
    let clock = Instant::now();
    let s = State::replay(&g).unwrap();
    check_table(&g, &s);
    assert_eq!((s.sides[1].battlefield.len(), s.tokens.len()), (3_000, 1), "the same made-up card is one stem");
    assert!(clock.elapsed() < Duration::from_secs(30), "took {:?}", clock.elapsed());
}

#[test]
fn moving_cards_together_is_moving_them_one_at_a_time() {
    let mut f = Fuzz::new(11);
    let mut g = table(11);
    let mut s = g.state().unwrap();
    let mut compared = 0;
    for _ in 0..1_500 {
        let e = f.entry(&g, &s);
        if let Action::Move { ids, to, place, face_down, controller } = &e.action {
            let mut together = g.clone();
            if let Ok(after) = together.record(e.clone()) {
                let one = |id| Action::Move {
                    ids: vec![id],
                    to: *to,
                    place: *place,
                    face_down: *face_down,
                    controller: *controller,
                };
                let entries = ids.iter().map(|&id| Entry::new(e.seat, e.source.clone(), one(id), 0)).collect();
                let mut apart = g.clone();
                assert_eq!(apart.record_all(entries).unwrap(), after, "{:?}", e.action);
                compared += 1;
            }
        }
        if let Ok(next) = g.record(e) {
            s = next;
        }
    }
    assert!(compared > 50, "{compared}");
}

#[test]
fn a_takeback_reads_the_moves_it_undid_and_live_matches_the_slow_rule() {
    let mut f = Fuzz::new(5);
    let mut g = table(5);
    let mut s = g.state().unwrap();
    for _ in 0..600 {
        let e = f.entry(&g, &s);
        if let Ok(next) = g.record(e) {
            s = next;
        }
    }
    // Quadratic but obviously right.
    let mut slow = vec![true; g.log.len()];
    for (i, e) in g.log.iter().enumerate() {
        if let Action::TakeBack { to } = e.action {
            for j in to.min(i)..i {
                if !g.log[j].action.is_talk() {
                    slow[j] = false;
                }
            }
        }
    }
    assert_eq!(live(&g.log), slow);
    assert!(g.log.iter().any(|e| matches!(e.action, Action::TakeBack { .. })));
}
