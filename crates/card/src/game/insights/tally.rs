//! One game walked once, entry by entry against the table of its own
//! moment: what [`super::report`] adds up from it.
use super::super::state::Walk;
use super::*;

/// One stem in one seat's deck.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DeckCard {
    pub copies: usize,
    pub drawn: usize,
    pub played: usize,
    pub stuck: usize,
    /// Its owner's turn number when a copy was first played.
    pub first_played: Option<usize>,
}

/// An entry taken back, ruled "not legal" or hinted at, with the cards it
/// named (stem and name).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Flag {
    pub moment: Moment,
    /// The action's kind, or the hint's code.
    pub code: String,
    pub cards: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Tally {
    pub result: GameResult,
    pub decks: [BTreeMap<String, DeckCard>; SEATS],
    /// Tokens created, by name.
    pub tokens: BTreeMap<String, usize>,
    pub takebacks: Vec<Moment>,
    pub undone: Vec<Flag>,
    pub illegal: Vec<Flag>,
    pub hints: Vec<Flag>,
}

/// The action's kind as a game file names it.
fn code(action: &Action) -> &'static str {
    match action {
        Action::Shuffle => "shuffle",
        Action::Draw { .. } => "draw",
        Action::Mulligan => "mulligan",
        Action::Move { .. } => "move",
        Action::Tap { .. } => "tap",
        Action::Untap { .. } => "untap",
        Action::UntapAll => "untap_all",
        Action::Face { .. } => "face",
        Action::Counter { .. } => "counter",
        Action::Life { .. } => "life",
        Action::PlayerCounter { .. } => "player_counter",
        Action::Token { .. } => "token",
        Action::Attach { .. } => "attach",
        Action::Note { .. } => "note",
        Action::Reveal { .. } => "reveal",
        Action::Look { .. } => "look",
        Action::Roll { .. } => "roll",
        Action::Attack { .. } => "attack",
        Action::Block { .. } => "block",
        Action::Phase { .. } => "phase",
        Action::Pass => "pass",
        Action::Turn => "turn",
        Action::Say { .. } => "say",
        Action::TakeBack { .. } => "take_back",
        Action::Concede => "concede",
        Action::Advice { .. } => "advice",
        Action::Ruling { .. } => "ruling",
    }
}

/// The objects an action names. A draw's cards are chance, not choice,
/// so it names none.
fn named(action: &Action) -> Vec<Id> {
    match action {
        Action::Move { ids, .. }
        | Action::Tap { ids }
        | Action::Untap { ids }
        | Action::Attack { ids }
        | Action::Reveal { ids } => ids.clone(),
        Action::Face { id, .. } | Action::Counter { id, .. } | Action::Note { id, .. } => vec![*id],
        Action::Attach { id, to } => std::iter::once(*id).chain(*to).collect(),
        Action::Block { id, attacker } => vec![*id, *attacker],
        _ => Vec::new(),
    }
}

/// The game's cards an action names, by stem and name, against the table
/// before it. Made-up tokens are the game's own, so they are left out.
fn cards(game: &Game, s: &State, action: &Action) -> Vec<(String, String)> {
    let mut stems: Vec<&String> =
        named(action).into_iter().filter_map(|id| s.objects.get(id)).map(|o| &o.card).collect();
    if let Action::Token { stem: Some(stem), .. } = action {
        stems.push(stem);
    }
    stems.sort_unstable();
    stems.dedup();
    stems.into_iter().filter_map(|stem| Some((stem.clone(), game.cards.get(stem)?.full_name()))).collect()
}

/// Mark deck objects as having reached a hand, or forget it.
fn mark(reached: &mut [bool], ids: &[Id], to: bool) {
    for &id in ids {
        if let Some(r) = reached.get_mut(id) {
            *r = to;
        }
    }
}

/// A seat's own turn number on table turn `turn`: how many of its turns
/// have begun.
fn own_turn(turn: usize, seat: usize, first: usize) -> usize {
    if seat == first { turn.div_ceil(2) } else { turn / 2 }
}

/// Local rules hints on standing entries by people, at their log index,
/// each judged against the table of its own moment as
/// [`rules::check_entry`] judges it ([`rules::check_log`], one pass even
/// with takebacks): none, without a pass over the log, when no person
/// played.
pub(super) fn hints(game: &Game, alive: &[bool]) -> Vec<(usize, &'static str, String)> {
    let human = |i: usize| alive.get(i).copied().unwrap_or(false) && game.log[i].source == Source::Human;
    if !(game.setup_len()..game.log.len()).any(human) {
        return Vec::new();
    }
    let found = rules::check_log(game);
    found.into_iter().filter(|h| h.code != "table" && human(h.at)).map(|h| (h.at, h.code, h.text)).collect()
}

pub(super) fn tally(index: usize, game: &Game) -> Result<Tally> {
    let mut walk = Walk::new(game)?;
    let alive = live(&game.log);
    let first = game.first;
    let local = game.players.iter().any(|p| p.control == Control::Local);
    let moment = |i: usize, text: String| Moment {
        game: index,
        id: game.id.clone(),
        index: i,
        by: Kind::of_source(&game.log[i].source),
        local,
        live: alive[i],
        text,
    };
    let hinted = hints(game, &alive);
    let ruled: Vec<(usize, String)> = (game.log.iter().enumerate())
        .filter_map(|(i, e)| match &e.action {
            Action::Ruling { on, legal: false, rule, .. } if *on < i => Some((*on, rule.clone())),
            _ => None,
        })
        .collect();
    // Entries whose cards a ruling or a hint needs, besides those taken back.
    let wanted: HashSet<usize> = ruled.iter().map(|r| r.0).chain(hinted.iter().map(|h| h.0)).collect();
    let mut named_by: HashMap<usize, Vec<(String, String)>> = HashMap::new();

    // Deck objects come first, in seat order (shuffled within a seat).
    let dealt: usize = game.players.iter().map(|p| p.deck.len()).sum();
    let mut reached = vec![false; dealt];
    let mut played: Vec<Option<usize>> = vec![None; dealt];
    let mut mulligans = [0; SEATS];
    let mut t = Tally::default();
    let mut conceded_at = None;
    for (i, e) in game.log.iter().enumerate() {
        let s = &walk.state;
        let mut text = String::new();
        let named = if !alive[i] || wanted.contains(&i) { cards(game, s, &e.action) } else { Vec::new() };
        let mut cast = Vec::new();
        let mut shuffled = Vec::new();
        let turn = s.turn;
        match &e.action {
            Action::Move { ids, to, .. } => {
                let from = ids.first().and_then(|&id| s.objects.get(id)?.zone).filter(|_| !alive[i]);
                if let Some(from) = from {
                    text = format!("{} to {}", from.label(), to.label());
                }
                if alive[i] && matches!(to, Zone::Stack | Zone::Battlefield) {
                    let from_hand = |id: &Id| {
                        *id < dealt
                            && s.objects.get(*id).is_some_and(|o| o.zone == Some(Zone::Hand) && o.owner == e.seat)
                    };
                    cast = ids.iter().copied().filter(from_hand).collect();
                }
            }
            Action::Mulligan if alive[i] => {
                shuffled = s.sides.get(e.seat).map(|side| side.hand.clone()).unwrap_or_default()
            }
            _ => {}
        }
        walk.step(i, e)?;
        let s = &walk.state;
        if wanted.contains(&i) {
            named_by.insert(i, named.clone());
        }
        if !alive[i] {
            t.undone.push(Flag { moment: moment(i, text), code: code(&e.action).into(), cards: named });
            continue;
        }
        let hand = s.sides.get(e.seat).map_or(&[][..], |side| &side.hand);
        match &e.action {
            Action::Draw { count } => mark(&mut reached, &hand[hand.len().saturating_sub(*count)..], true),
            Action::Mulligan => {
                mulligans[e.seat % SEATS] += 1;
                mark(&mut reached, &shuffled, false);
                mark(&mut reached, hand, true);
            }
            Action::Move { ids, to: Zone::Hand, .. } => mark(&mut reached, ids, true),
            Action::Move { .. } => {
                for id in cast {
                    played[id].get_or_insert(own_turn(turn, e.seat, first));
                }
            }
            Action::Token { count, .. } => {
                let name = s.objects.len().checked_sub(1).and_then(|id| s.card(game, id)).map(|c| c.full_name());
                *t.tokens.entry(name.unwrap_or_default()).or_default() += count;
            }
            Action::Concede => conceded_at = Some(i),
            Action::TakeBack { .. } => t.takebacks.push(moment(i, String::new())),
            _ => {}
        }
    }
    for (on, rule) in ruled {
        let cards = named_by.get(&on).cloned().unwrap_or_default();
        t.illegal.push(Flag { moment: moment(on, rule), code: code(&game.log[on].action).into(), cards });
    }
    for (at, code, text) in hinted {
        let cards = named_by.get(&at).cloned().unwrap_or_default();
        t.hints.push(Flag { moment: moment(at, text), code: code.into(), cards });
    }

    let end = &walk.state;
    // As `validate` refuses it: a closed game is never a win.
    ensure!(!game.closed || end.loser.is_none(), "A game a concession ended can't be closed too.");
    let winner = end.loser.map(Game::opponent);
    for (id, o) in end.objects.iter().enumerate().take(dealt) {
        let d = t.decks[o.owner % SEATS].entry(o.card.clone()).or_default();
        d.copies += 1;
        d.drawn += usize::from(reached[id]);
        if let Some(turn) = played[id] {
            d.played += 1;
            d.first_played = Some(d.first_played.map_or(turn, |t| t.min(turn)));
        }
        d.stuck += usize::from(winner.is_some() && o.zone == Some(Zone::Hand));
    }
    let seats = std::array::from_fn(|seat| {
        let Some(p) = game.players.get(seat) else { return SeatResult::default() };
        SeatResult {
            name: p.name.clone(),
            control: p.control.clone(),
            colors: deck_colors(game, &p.deck),
            cards: p.deck.len(),
            mulligans: mulligans[seat],
            life: end.sides[seat].life,
        }
    });
    t.result = GameResult {
        game: index,
        id: game.id.clone(),
        winner,
        conceded_at,
        turns: end.turn,
        first,
        seats,
        origin: game.origin.clone(),
        local,
        takebacks: t.takebacks.len(),
        closed: game.closed,
    };
    Ok(t)
}
