//! What a request tells of the set beside the open event, as text made from
//! its saved drafts, which are let go of at once ([`History::read`]): the
//! pick order, the analytics, your other events, and why an event can't
//! start.
//!
//! The people's figures are the pages' own: only you are a person at the
//! table, and what you were offered you have seen. The LLMs' leave out
//! drafts whose table isn't revealed, or their picks would tell what the
//! bots across from you took.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use card::Card;
use card::draft::ranking::{self, Filter, Row};
use card::draft::{Draft, Source, insights, store};

use super::LobbyAsk;
use crate::draft_view::EventSummary;

/// Your newest finished events told with their decks.
const DECKS: usize = 8;
/// The most rows of one list of the analytics.
const ROWS: usize = 12;

#[derive(Clone, Debug, Default)]
pub struct History {
    pub order: String,
    /// The order alone, without its figures.
    pub order_short: String,
    pub analytics: String,
    pub events: String,
    /// The events without their decks.
    pub events_short: String,
    pub blocked: String,
    /// Each ranked card's place, by stem and revision.
    ranks: BTreeMap<(String, String), usize>,
}

impl History {
    /// The saved drafts of the set at `root`, `open` being the one in the
    /// active tab, and what `lobby` can't start.
    pub fn read(root: &Path, open: Option<&str>, lobby: Option<&LobbyAsk>) -> History {
        let mut out = History::default();
        let drafts = match store::load(root) {
            Ok(drafts) => drafts.into_iter().filter(|d| !d.closed).collect(),
            Err(err) => {
                let files: Vec<String> = store::unreadable(root).into_iter().map(|(name, _)| name).collect();
                eprintln!("mtg-ai-set-creator: the agent reads the draft history: {err:#}");
                out.order = format!(
                    "\n# The pick order\nNothing is ranked: these saved drafts can't be read: drafts/{}. Restore them \
                     from the set's history or move them away.\n",
                    files.join(", drafts/")
                );
                out.order_short.clone_from(&out.order);
                Vec::new()
            }
        };
        let revealed: Vec<Draft> = drafts.iter().filter(|d| d.revealed || !d.has_opponents()).cloned().collect();
        let human = ranking::rank(&drafts, Filter::Human);
        let llm = ranking::rank(&revealed, Filter::Llm);
        out.rank(&human, &llm);
        out.analytics = analytics(&drafts, &revealed, &human, &llm);
        out.list_events(&drafts, open);
        out.blocked = crate::draft_view::cant_start_text(root, &drafts, lobby);
        out
    }

    /// How many cards are ranked.
    pub fn ranked(&self) -> usize {
        self.ranks.len()
    }

    /// The place in the pick order of `card` as it was dealt.
    pub fn rank_of(&self, stem: &str, card: &Card, keywords: &BTreeMap<String, String>) -> Option<usize> {
        self.ranks.get(&(stem.to_owned(), ranking::revision(card, keywords))).copied()
    }

    fn rank(&mut self, human: &[Row], llm: &[Row]) {
        // The people's order; the LLMs' until there is one.
        let (rows, whose) = match human.is_empty() {
            true => (llm, "the LLM bots' picks, as no person has drafted the set"),
            false => (human, "the player's picks"),
        };
        if rows.is_empty() {
            if self.order.is_empty() {
                self.order = "\n# The pick order\nNobody has drafted the set yet, so nothing is ranked.\n".into();
                self.order_short.clone_from(&self.order);
            }
            return;
        }
        let head = format!("\n# The set's pick order, from {whose}, best first");
        let _ = writeln!(
            self.order,
            "{head}: place. card | score (how often it won against what it was offered with) | taken of offers | \
             average pick | in the main deck of copies drafted; * is a small sample (under 5 offers)"
        );
        let _ = write!(self.order_short, "{head} (* a small sample): ");
        for (ix, row) in rows.iter().enumerate() {
            let place = ix + 1;
            self.ranks.insert((row.stem.clone(), row.revision.clone()), place);
            let small = if row.provisional { "*" } else { "" };
            let _ = writeln!(self.order, "{place}. {}{small} | {}", row.name, figures(row));
            let _ = write!(self.order_short, "{place}. {}{small}; ", row.name);
        }
        self.order_short.push('\n');
    }

    fn list_events(&mut self, drafts: &[Draft], open: Option<&str>) {
        let others: Vec<&Draft> = drafts.iter().filter(|d| Some(d.id.as_str()) != open).collect();
        if others.is_empty() {
            return;
        }
        let head = "\n# The player's other events of the set, newest first (only their own side of each)\n";
        (self.events, self.events_short) = (head.to_owned(), head.to_owned());
        let mut decks = 0;
        for d in others {
            let event = EventSummary::of(d);
            let state = match event.state.as_str() {
                "done" => "finished".to_owned(),
                "build" => "picked, no build saved yet".to_owned(),
                picked => format!("{picked} picked"),
            };
            let build = d.latest(0);
            let main = build.map_or(&d.working.main, |build| &build.main);
            let deck = if main.is_empty() { String::new() } else { format!(", {}", insights::archetype(d, main)) };
            let line = format!("- {} ({}): {state}{deck}", event.name, event.deal);
            let _ = writeln!(self.events_short, "{line}");
            let _ = writeln!(self.events, "{line}");
            if let Some(build) = build.filter(|_| decks < DECKS) {
                decks += 1;
                let cards = super::counted(d, &build.main);
                let cards = cards.into_iter().map(|(id, n)| format!("{n} {}", d.deal.card(id).full_name()));
                let cards: Vec<String> = cards.collect();
                let _ = writeln!(self.events, "  Its deck: {}; {}", cards.join(", "), super::basics_text(build.basics));
            }
        }
    }
}

fn figures(row: &Row) -> String {
    format!(
        "{:.0}% | {} of {} | {:.1} | {} of {}",
        row.score * 100.,
        row.picked,
        row.offered,
        row.average,
        row.played,
        row.built
    )
}

/// "WU 4, BR 2": the colors of the finished decks of `drafts`, the people's
/// or the LLMs'.
fn top_colors(drafts: &[Draft], people: bool) -> String {
    let mut counts = BTreeMap::<String, usize>::new();
    for d in drafts.iter().filter(|d| d.complete() && !d.excluded) {
        for build in (0..d.seats()).filter_map(|seat| d.latest(seat)) {
            if matches!((&build.source, people), (Source::Human, true) | (Source::Llm(_), false)) {
                let key = insights::colors(d, &build.main, 1);
                *counts.entry(if key.is_empty() { "Colorless".into() } else { key }).or_default() += 1;
            }
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts.into_iter().map(|(colors, n)| format!("{colors} {n}")).collect::<Vec<_>>().join(", ")
}

/// What the Set analytics page says, in lines.
fn analytics(drafts: &[Draft], revealed: &[Draft], human: &[Row], llm: &[Row]) -> String {
    let mut out = String::new();
    for (whose, colors) in [("the player", top_colors(drafts, true)), ("LLM bots", top_colors(revealed, false))] {
        if !colors.is_empty() {
            let _ = writeln!(out, "Colors of finished decks, {whose}: {colors}");
        }
    }
    for (whose, rows) in [("the player's picks", human), ("the LLM bots' picks", llm)] {
        let flags = rows.iter().filter_map(|row| Some(format!("{} ({})", row.name, insights::balance_flag(row)?)));
        let flags: Vec<String> = flags.take(ROWS).collect();
        if !flags.is_empty() {
            let _ = writeln!(out, "Balance watch, {whose} (worth a look, not a win rate): {}", flags.join("; "));
        }
    }
    let compared = insights::compare(human, llm, human);
    let percent = |row: &Row| format!("{:.0}%{}", row.score * 100., if row.provisional { "*" } else { "" });
    let pairs = |rows: &[(&Row, &Row)], a: &str, b: &str| {
        let rows = rows.iter().take(ROWS);
        let rows = rows.map(|(x, y)| format!("{}: {a} {}, {b} {}", x.name, percent(x), percent(y)));
        rows.collect::<Vec<_>>().join("; ")
    };
    if !compared.preferences.is_empty() {
        let gaps = pairs(&compared.preferences, "player", "LLM");
        let _ = writeln!(out, "Largest gaps in pick score, player and LLM bots: {gaps}");
    }
    if !compared.revisions.is_empty() {
        let _ = writeln!(out, "Pick score before and after a card was changed: {}", {
            pairs(&compared.revisions, "before", "after")
        });
    }
    let mut left: Vec<&Row> = human.iter().filter(|row| row.built > row.played).collect();
    left.sort_by_key(|row| std::cmp::Reverse(row.built - row.played));
    let left = left.into_iter().take(ROWS);
    let left: Vec<String> =
        left.map(|row| format!("{} ({} of {})", row.name, row.built - row.played, row.built)).collect();
    if !left.is_empty() {
        let _ = writeln!(out, "Most often left in the player's sideboard (of copies drafted): {}", left.join(", "));
    }
    match out.is_empty() {
        true => String::new(),
        false => {
            format!("\n# Set analytics (LLM bots only from drafts whose table is revealed; * is a small sample)\n{out}")
        }
    }
}
