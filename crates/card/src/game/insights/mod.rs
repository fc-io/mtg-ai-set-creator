//! What a pile of played games says about a set's cards: who won and
//! how, how each card fared in play, and the moments where play got
//! stuck (takebacks, a judge's "not legal", local rules hints). Pure
//! functions over saved games ([`super::store::load`]); nothing here
//! reads files or asks a model.
//!
//! Small samples are marked, not hidden, as the draft's pick order marks
//! a card offered fewer than five times: a win rate over fewer than
//! [`MIN_GAMES`] finished games is [`Rate::provisional`], and so are a
//! card's counts from fewer than [`MIN_DECKS`] decks
//! ([`Play::provisional`]).
//!
//! The scripted local bot ([`Control::Local`]) casts no instants or
//! sorceries and never carries out card text, so its games say little
//! about balance: every aggregate is a [`Split`], with the games where it
//! sat at the table apart from the rest.
use super::*;
use crate::stats;
use std::collections::{BTreeSet, HashMap, HashSet};

mod tally;

use tally::{DeckCard, Flag, Tally};

/// A win rate over fewer finished games than this is provisional. Ten
/// games still leave a 95% interval about 30 points either side of a
/// 50% rate ([`Rate::interval`]), so even past it a rate is a lead, not
/// a verdict.
pub const MIN_GAMES: usize = 10;
/// A card's counts from fewer decks than this are provisional: the
/// threshold the draft's pick order uses for offers.
pub const MIN_DECKS: usize = 5;
/// A color on fewer of a deck's spells than this is a splash, not one of
/// its colors.
const MIN_COLOR: usize = 3;

/// Who decided something: a person, a model, or the scripted local bot
/// (which also deals the opening hands).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    #[default]
    Human,
    Llm,
    Local,
}

impl Kind {
    pub fn of(control: &Control) -> Kind {
        match control {
            Control::Human => Kind::Human,
            Control::Llm(_) => Kind::Llm,
            Control::Local => Kind::Local,
        }
    }

    pub fn of_source(source: &Source) -> Kind {
        match source {
            Source::Human => Kind::Human,
            Source::Llm(_) => Kind::Llm,
            Source::Local => Kind::Local,
        }
    }
}

/// Wins out of finished games.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rate {
    pub wins: usize,
    pub games: usize,
}

impl Rate {
    fn add(&mut self, won: bool) {
        self.games += 1;
        self.wins += usize::from(won);
    }

    /// Wins per game, `None` without games.
    pub fn rate(self) -> Option<f64> {
        (self.games > 0).then(|| self.wins as f64 / self.games as f64)
    }

    /// Fewer than [`MIN_GAMES`] games: show it as provisional.
    pub fn provisional(self) -> bool {
        self.games < MIN_GAMES
    }

    /// The 95% Wilson score interval of the rate, `None` without games:
    /// how far chance alone could move it.
    pub fn interval(self) -> Option<(f64, f64)> {
        let p = self.rate()?;
        let (n, z) = (self.games as f64, 1.96f64);
        let denominator = 1.0 + z * z / n;
        let center = (p + z * z / (2.0 * n)) / denominator;
        let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / denominator;
        Some(((center - half).max(0.0), (center + half).min(1.0)))
    }
}

/// One figure for the games where the scripted local bot sat at the
/// table, and one for the rest. They are never added together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Split<T> {
    /// Games between people and models only.
    pub without_local: T,
    /// Games with the scripted local bot in at least one seat.
    pub with_local: T,
}

impl<T> Split<T> {
    fn get(&mut self, local: bool) -> &mut T {
        if local { &mut self.with_local } else { &mut self.without_local }
    }
}

impl Split<usize> {
    /// Both sides: for a count of games, not a rate.
    pub fn total(self) -> usize {
        self.without_local + self.with_local
    }
}

/// Game length in table turns (each seat's turn counts as one), over
/// finished games.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Length {
    pub games: usize,
    pub average: Option<f64>,
    pub median: Option<f64>,
}

impl Length {
    fn of(mut turns: Vec<usize>) -> Length {
        turns.sort_unstable();
        let n = turns.len();
        let average = (n > 0).then(|| turns.iter().sum::<usize>() as f64 / n as f64);
        let median = (n > 0).then(|| (turns[(n - 1) / 2] + turns[n / 2]) as f64 / 2.0);
        Length { games: n, average, median }
    }

    /// Fewer than [`MIN_GAMES`] games.
    pub fn provisional(&self) -> bool {
        self.games < MIN_GAMES
    }
}

/// One seat of one game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeatResult {
    pub name: String,
    pub control: Control,
    /// The deck's colors, as [`deck_colors`].
    pub colors: String,
    pub cards: usize,
    /// Standing mulligans.
    pub mulligans: usize,
    /// Life at the end of the log.
    pub life: i32,
}

/// One game: show it as a row of the games list, opening the game at
/// `conceded_at` (or its end) when picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameResult {
    /// Its index in the slice given to [`report`].
    pub game: usize,
    pub id: String,
    /// The seat that didn't concede. `None`: nobody has conceded, so the
    /// game is unfinished (a game is never a draw): still open, or
    /// `closed`.
    pub winner: Option<usize>,
    /// The log index of the standing concession.
    pub conceded_at: Option<usize>,
    /// The table's turn counter at the end: each seat's turn counts as one.
    pub turns: usize,
    /// The seat that took the first turn: on the play.
    pub first: usize,
    pub seats: [SeatResult; SEATS],
    /// The draft behind the decks, if any.
    pub origin: Option<Origin>,
    /// A seat was the scripted local bot: see [`Split`].
    pub local: bool,
    pub takebacks: usize,
    /// The players stopped it without a result ([`Game::closed`]): never
    /// finished, and no longer in progress either.
    pub closed: bool,
}

impl GameResult {
    pub fn finished(&self) -> bool {
        self.winner.is_some()
    }

    /// Nobody has conceded and it isn't closed: still in progress.
    pub fn open(&self) -> bool {
        self.winner.is_none() && !self.closed
    }
}

/// How decks of some colors did: show as a row per color pair.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorRecord {
    /// As [`deck_colors`]: `"UR"`, `"G"`, or empty for colorless.
    pub colors: String,
    pub win: Split<Rate>,
}

/// How one kind of player did against another: show as "Human vs local
/// bot: 7–3". A person's results are never added to a bot's, and every
/// model label is its own row. Both seats of a mirror count, so its rate
/// is one half by construction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlRecord {
    pub control: Control,
    pub against: Control,
    pub record: Rate,
}

/// The games as a whole: the header of an insights page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// A concession ended them.
    pub finished: Split<usize>,
    /// Still in progress: nobody has conceded, and they aren't closed.
    pub unfinished: Split<usize>,
    /// Stopped without a result ([`Game::closed`]).
    pub closed: Split<usize>,
    /// The win rate of the seat that went first.
    pub on_the_play: Split<Rate>,
    /// By deck colors, most games first.
    pub colors: Vec<ColorRecord>,
    pub length: Split<Length>,
    /// By controller against controller.
    pub controls: Vec<ControlRecord>,
}

/// One card's play in one kind of game ([`Split`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Play {
    /// Games in which a deck held it.
    pub games: usize,
    /// Decks that held it: both seats' decks may.
    pub decks: usize,
    pub copies: usize,
    /// Copies that reached a hand. A mulligan forgets the hand it
    /// shuffles away.
    pub drawn: usize,
    /// Copies its owner moved from hand to the stack or the battlefield
    /// in a standing entry; a copy played twice counts once.
    pub played: usize,
    /// Copies in their owner's hand at the end of a finished game.
    pub stuck: usize,
    /// The average of its owner's turn number (their first turn is 1)
    /// when a deck first played a copy; `None` if no deck did.
    pub first_played: Option<f64>,
    /// Decks behind `first_played`.
    pub first_played_decks: usize,
    /// Decks holding it, finished games only.
    pub win: Rate,
    /// Decks that drew a copy, finished games only.
    pub drawn_win: Rate,
}

impl Play {
    /// Fewer than [`MIN_DECKS`] decks: its counts say little yet.
    pub fn provisional(&self) -> bool {
        self.decks < MIN_DECKS
    }
}

/// One card of the decks: a row of the cards table. Added basics and
/// tokens aren't cards here; see [`Report::tokens`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardStats {
    /// The set's own stem (`shock`), another set's (`~set/ABC/bolt`), or
    /// the second deck's different version (`~seat1/shock`).
    pub stem: String,
    /// From the first of the given games that holds it.
    pub name: String,
    /// Different gameplay versions among these games, as
    /// [`crate::draft::ranking::revision`]: more than one means the
    /// numbers span edits of the card.
    pub revisions: usize,
    pub play: Split<Play>,
}

/// Tokens created in standing entries, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TokenStats {
    pub name: String,
    pub created: Split<usize>,
    pub games: Split<usize>,
}

/// A moment to jump to: a game and a log index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    /// Its game's index in the slice given to [`report`].
    pub game: usize,
    pub id: String,
    /// The log entry: the action taken back, ruled on or hinted at, or
    /// the takeback itself.
    pub index: usize,
    /// Who decided that entry.
    pub by: Kind,
    /// The scripted local bot sat at that game: see [`Split`].
    pub local: bool,
    /// `false`: that entry was taken back.
    pub live: bool,
    /// A moved card's way (`hand to stack`), the judge's rule, or the
    /// hint's text.
    pub text: String,
}

/// Moments that share an action kind, a hint code or a card: a row of a
/// friction table, most moments first, expanding to its moments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// The action's kind as in a game file (`move`, `draw`) or the hint's
    /// code (`land-drop`); empty when grouped by card alone.
    pub code: String,
    /// The card the moments' entries named; empty when grouped by kind
    /// alone, or for entries naming no card. Basics and copies of the
    /// set's tokens count here; made-up tokens don't.
    pub stem: String,
    pub name: String,
    pub moments: Vec<Moment>,
}

/// Where play got stuck.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Friction {
    /// Every takeback.
    pub takebacks: Vec<Moment>,
    /// Entries taken back, by action kind.
    pub undone_actions: Vec<Group>,
    /// Entries taken back, by card named.
    pub undone_cards: Vec<Group>,
    /// A judge's "not legal", by card named in the entry it is about.
    pub illegal: Vec<Group>,
    /// Local rules hints ([`rules::check_log`]) on standing entries by
    /// people, by code and card. Bots' entries are screened with them
    /// before they are recorded.
    pub hints: Vec<Group>,
}

/// A game left out: its log doesn't replay, or it came twice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skipped {
    pub game: usize,
    pub id: String,
    pub reason: String,
}

/// Everything [`report`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// In the order given, without the skipped.
    pub games: Vec<GameResult>,
    pub summary: Summary,
    /// By name.
    pub cards: Vec<CardStats>,
    /// By name.
    pub tokens: Vec<TokenStats>,
    pub friction: Friction,
    /// Say how many games couldn't be read, rather than failing.
    pub skipped: Vec<Skipped>,
}

impl Report {
    /// The result of the game at `index` in the slice given to
    /// [`report`], as a [`Moment`] names it; `None` if it was skipped.
    pub fn game(&self, index: usize) -> Option<&GameResult> {
        self.games.binary_search_by_key(&index, |g| g.game).ok().map(|i| &self.games[i])
    }
}

/// A deck's colors: of its spells' mana costs (lands don't count, a
/// split card's halves do), the two colors on the most cards, each on at
/// least three, in WUBRG order. Empty for a colorless deck.
pub fn deck_colors(game: &Game, deck: &[String]) -> String {
    let mut counts = [0usize; 5];
    for card in deck.iter().filter_map(|stem| game.cards.get(stem)) {
        if !stats::is_land(card) {
            for color in crate::mana::colors(&card.colour_costs()) {
                counts[color as usize] += 1;
            }
        }
    }
    let mut order: Vec<usize> = (0..5).filter(|&i| counts[i] >= MIN_COLOR).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    order.truncate(2);
    order.sort_unstable();
    order.into_iter().map(|i| "WUBRG".as_bytes()[i] as char).collect()
}

/// Every game's result, each card's play and the friction, from games
/// such as [`super::store::load`] returns. Each game is replayed once
/// (and once more for the rules hints if a person played in it). A game
/// whose log doesn't replay is skipped and listed, never fatal.
pub fn report(games: &[Game]) -> Report {
    let mut sum = Sums::default();
    let mut report = Report::default();
    let mut seen = HashSet::new();
    for (index, game) in games.iter().enumerate() {
        let skip = |reason: String| Skipped { game: index, id: game.id.clone(), reason };
        if !seen.insert(game.id.as_str()) {
            report.skipped.push(skip("The same game is listed twice.".into()));
            continue;
        }
        match tally::tally(index, game) {
            Ok(t) => sum.add(game, t, &mut report),
            Err(e) => report.skipped.push(skip(format!("{e:#}"))),
        }
    }
    sum.finish(&mut report);
    report
}

/// A card's sums over the games, before averages.
#[derive(Default)]
struct CardSum<'a> {
    name: String,
    /// Versions seen, with their revision: a card and keywords equal to
    /// one seen before reuse its revision instead of hashing again.
    versions: Vec<(&'a Card, &'a BTreeMap<String, String>, String)>,
    play: Split<Play>,
    /// Sum of first-played turns.
    turns: Split<usize>,
}

#[derive(Default)]
struct Sums<'a> {
    cards: BTreeMap<String, CardSum<'a>>,
    tokens: BTreeMap<String, TokenStats>,
    turns: Split<Vec<usize>>,
    colors: BTreeMap<String, Split<Rate>>,
    controls: Vec<ControlRecord>,
    undone_actions: BTreeMap<(String, String), Group>,
    undone_cards: BTreeMap<(String, String), Group>,
    illegal: BTreeMap<(String, String), Group>,
    hints: BTreeMap<(String, String), Group>,
}

fn group(groups: &mut BTreeMap<(String, String), Group>, code: &str, stem: &str, name: &str, moment: Moment) {
    groups
        .entry((code.to_owned(), stem.to_owned()))
        .or_insert_with(|| Group {
            code: code.to_owned(),
            stem: stem.to_owned(),
            name: name.to_owned(),
            ..Group::default()
        })
        .moments
        .push(moment);
}

/// Every flag once per card it names, or once without a card; by its
/// code too if `with_code`.
fn by_card(groups: &mut BTreeMap<(String, String), Group>, flags: Vec<Flag>, with_code: bool) {
    for f in flags {
        let code = if with_code { f.code.as_str() } else { "" };
        if f.cards.is_empty() {
            group(groups, code, "", "", f.moment);
            continue;
        }
        for (stem, name) in &f.cards {
            group(groups, code, stem, name, f.moment.clone());
        }
    }
}

fn sorted(groups: BTreeMap<(String, String), Group>) -> Vec<Group> {
    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by(|a, b| {
        b.moments.len().cmp(&a.moments.len()).then_with(|| (&a.code, &a.stem).cmp(&(&b.code, &b.stem)))
    });
    groups
}

impl<'a> Sums<'a> {
    fn add(&mut self, game: &'a Game, t: Tally, report: &mut Report) {
        let r = &t.result;
        let local = r.local;
        if let Some(winner) = r.winner {
            *report.summary.finished.get(local) += 1;
            report.summary.on_the_play.get(local).add(winner == r.first);
            self.turns.get(local).push(r.turns);
            for (seat, s) in r.seats.iter().enumerate() {
                let won = seat == winner;
                self.colors.entry(s.colors.clone()).or_default().get(local).add(won);
                let against = &r.seats[Game::opponent(seat)].control;
                let i = match self.controls.iter().position(|c| c.control == s.control && &c.against == against) {
                    Some(i) => i,
                    None => {
                        let row = ControlRecord {
                            control: s.control.clone(),
                            against: against.clone(),
                            ..Default::default()
                        };
                        self.controls.push(row);
                        self.controls.len() - 1
                    }
                };
                self.controls[i].record.add(won);
            }
        } else if r.closed {
            *report.summary.closed.get(local) += 1;
        } else {
            *report.summary.unfinished.get(local) += 1;
        }
        let mut held = BTreeSet::new();
        for (seat, deck) in t.decks.iter().enumerate() {
            for (stem, d) in deck {
                let Some(card) = game.cards.get(stem) else { continue };
                let basic = stem.strip_prefix(SYNTHETIC).is_some_and(|s| s.starts_with("basic/"));
                if basic || setup::is_token(card) {
                    continue;
                }
                held.insert(stem);
                let sum = self
                    .cards
                    .entry(stem.clone())
                    .or_insert_with(|| CardSum { name: card.full_name(), ..Default::default() });
                if !sum.versions.iter().any(|(c, k, _)| *c == card && *k == &game.keywords) {
                    let revision = crate::draft::ranking::revision(card, &game.keywords);
                    sum.versions.push((card, &game.keywords, revision));
                }
                add_deck(sum, d, r.winner.map(|w| w == seat), local);
            }
        }
        for stem in held {
            if let Some(sum) = self.cards.get_mut(stem) {
                sum.play.get(local).games += 1;
            }
        }
        for (name, created) in t.tokens {
            let row = self.tokens.entry(name.clone()).or_insert_with(|| TokenStats { name, ..Default::default() });
            *row.created.get(local) += created;
            *row.games.get(local) += 1;
        }
        report.friction.takebacks.extend(t.takebacks);
        for f in &t.undone {
            group(&mut self.undone_actions, &f.code, "", "", f.moment.clone());
        }
        by_card(&mut self.undone_cards, t.undone, false);
        by_card(&mut self.illegal, t.illegal, false);
        by_card(&mut self.hints, t.hints, true);
        report.games.push(t.result);
    }

    fn finish(self, report: &mut Report) {
        let s = &mut report.summary;
        s.length = Split {
            without_local: Length::of(self.turns.without_local),
            with_local: Length::of(self.turns.with_local),
        };
        s.colors = self.colors.into_iter().map(|(colors, win)| ColorRecord { colors, win }).collect();
        s.colors.sort_by_key(|c| std::cmp::Reverse(c.win.without_local.games + c.win.with_local.games));
        s.controls = self.controls;
        let label = |c: &Control| match c {
            Control::Llm(model) => (Kind::of(c), model.clone()),
            _ => (Kind::of(c), String::new()),
        };
        s.controls.sort_by_key(|c| (label(&c.control), label(&c.against)));
        report.cards = self
            .cards
            .into_iter()
            .map(|(stem, mut sum)| {
                for (play, turns) in [
                    (&mut sum.play.without_local, sum.turns.without_local),
                    (&mut sum.play.with_local, sum.turns.with_local),
                ] {
                    play.first_played =
                        (play.first_played_decks > 0).then(|| turns as f64 / play.first_played_decks as f64);
                }
                let revisions = sum.versions.iter().map(|(_, _, r)| r).collect::<BTreeSet<_>>().len();
                CardStats { stem, name: sum.name, revisions, play: sum.play }
            })
            .collect();
        report.cards.sort_by(|a, b| (&a.name, &a.stem).cmp(&(&b.name, &b.stem)));
        report.tokens = self.tokens.into_values().collect();
        let f = &mut report.friction;
        f.undone_actions = sorted(self.undone_actions);
        f.undone_cards = sorted(self.undone_cards);
        f.illegal = sorted(self.illegal);
        f.hints = sorted(self.hints);
    }
}

/// One deck's copies of a card. `won`: `None` in an unfinished game.
fn add_deck(sum: &mut CardSum, d: &DeckCard, won: Option<bool>, local: bool) {
    let play = sum.play.get(local);
    play.decks += 1;
    play.copies += d.copies;
    play.drawn += d.drawn;
    play.played += d.played;
    play.stuck += d.stuck;
    if let Some(won) = won {
        play.win.add(won);
        if d.drawn > 0 {
            play.drawn_win.add(won);
        }
    }
    if let Some(turn) = d.first_played {
        play.first_played_decks += 1;
        *sum.turns.get(local) += turn;
    }
}

#[cfg(test)]
mod tests;
