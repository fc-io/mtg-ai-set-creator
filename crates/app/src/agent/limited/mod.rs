//! The agent in Play Mode's Limited (`docs/agent.md`, "Limited"): what a
//! request tells it of the open event and its set ([`LimitedContext`],
//! [`sections`]), its instructions ([`system_prompt`]) and the changes it
//! makes to your deck ([`desk`], [`steps`]). Everything around them is the
//! set editor's agent, as in Constructed ([`super::play`]), whose readers of
//! cards, counts, sections and sorts are used here too.
//!
//! **Nothing hidden gets in.** The context has no draft but
//! [`card::draft::Draft::your_side`], which is without the other seats'
//! picks and decks and every card you haven't had in hand; what is told of the
//! set's other drafts ([`history`]) is made into text off the main thread and
//! the drafts are let go of. There are no lookup tools, and the backends run
//! without a shell: they could read the set's `drafts/`, which has it all.
//!
//! It never picks a card: no action does, and a [`steps::DeckStep`] can only
//! change where your pool's cards lie and which basic lands are added.

pub mod desk;
pub mod guide;
pub mod history;
pub mod steps;
pub mod stub;

pub use guide::system_prompt;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use card::draft::deck::{self, BASICS};
use card::draft::layout::Sort;
use card::draft::{Build, Draft, Format, Id, insights};
use card::stats;

use super::play::describe;
use super::prompt_parts::{Priority, Section};

/// The panel's first message in Limited.
pub const GREETING: &str = "Hi! Ask me which card to take from the pack and why, what your deck is missing, or how the \
                            set drafts. I can also change your deck: move cards, sort it, suggest a deck or add \
                            lands, with Undo under each answer. I never pick for you, and I can't see the other \
                            seats' cards.";

/// The event in the active tab, as you may know it.
#[derive(Clone, Debug)]
pub struct OpenEvent {
    /// Your side of it ([`Draft::your_side`]), never the whole draft.
    pub draft: Draft,
    /// Its tab's name: "Draft · 16:51".
    pub title: String,
    /// "Booster draft · Draft night".
    pub deal: String,
    /// Where you are in it, and the bots: a line each.
    pub facts: Vec<String>,
    /// The view its tab shows: "Deck".
    pub view: &'static str,
    /// The pack or offer in front of you, while it is your pick.
    pub pack: Option<Vec<Id>>,
    /// A guide was chosen at the start: the ranks it shows, by stem from 1.
    pub guide: Option<BTreeMap<String, usize>>,
    /// The deck Suggest Deck makes; once every card is picked.
    pub suggested: Option<Build>,
}

/// What the Draft Lobby in the active tab is set to.
#[derive(Clone, Debug, PartialEq)]
pub struct LobbyAsk {
    pub format: Format,
    /// The booster file (`true`) or print runs, if there are any.
    pub source: Option<(String, bool)>,
    pub size: usize,
}

/// What a request knows of Limited.
#[derive(Clone, Debug, Default)]
pub struct LimitedContext {
    /// The folder of the set the active tab is of; empty with none.
    pub root: PathBuf,
    /// "Swedish Folk Tales (SWE)".
    pub set: String,
    /// The active tab's name.
    pub tab: String,
    pub event: Option<OpenEvent>,
    pub lobby: Option<LobbyAsk>,
    /// Read off the main thread ([`Self::load`]).
    pub history: history::History,
}

impl LimitedContext {
    /// Reads the set's drafts and what can be started ([`Self::history`]).
    pub fn load(&mut self) {
        if self.root.as_os_str().is_empty() {
            return;
        }
        let open = self.event.as_ref().map(|event| event.draft.id.clone());
        self.history = history::History::read(&self.root, open.as_deref(), self.lobby.as_ref());
    }

    /// How many cards the request is about, for its size budget.
    pub fn card_count(&self) -> usize {
        self.history.ranked() + self.event.as_ref().map_or(0, |event| event.draft.deal.cards.len())
    }
}

/// The request's parts: first what changes least.
/// AI prompt: limited-request
pub fn sections(limited: &LimitedContext) -> Vec<Section> {
    use Priority::*;
    let mut set = String::from("# Limited\n");
    let _ = match limited.set.is_empty() {
        true => writeln!(set, "No set's tab is open."),
        false => writeln!(set, "The set: {}. The open tab: {}.", limited.set, limited.tab),
    };
    let history = &limited.history;
    let mut out = vec![
        Section::new("set", "The set", set).priority(SetFacts),
        Section::new("events", "Your other events", history.events.clone())
            .priority(LorePages)
            .smaller(vec![history.events_short.clone()]),
        Section::new("pick order", "The pick order", history.order.clone())
            .priority(SetMap)
            .smaller(vec![history.order_short.clone()]),
        Section::new("analytics", "Set analytics", history.analytics.clone()).priority(Goals),
        Section::new("starting", "What can't be started", history.blocked.clone()).priority(SetFacts),
    ];
    let Some(event) = &limited.event else {
        let none = "\n# No event is open: there is no deck to change and no pack to advise on.\n".to_owned();
        out.push(Section::new("event", "The open event", none).always().priority(Relevant));
        return out;
    };
    out.push(Section::new("event", "The open event", event_text(limited, event)).always().priority(Relevant));
    out.push(Section::new("pack", "The pack in front of you", pack_text(limited, event)).always().priority(Relevant));
    out
}

/// "2 shock | Shock {R} · Instant · … | pick order 12": a card of yours.
fn card_line(limited: &LimitedContext, event: &OpenEvent, id: Id, count: Option<usize>) -> String {
    let d = &event.draft;
    let (stem, card) = (&d.deal.copies[id], d.deal.card(id));
    let mut out = count.map(|n| format!("{n} ")).unwrap_or_default();
    let _ = write!(out, "{stem} | {}", describe(card, usize::MAX));
    if let Some(rarity) = &card.rarity {
        let _ = write!(out, " | {rarity}");
    }
    if let Some(rank) = event.guide.as_ref().and_then(|guide| guide.get(stem)) {
        let _ = write!(out, " | guide {rank}");
    }
    if let Some(rank) = limited.history.rank_of(stem, card, &d.deal.keywords) {
        let _ = write!(out, " | pick order {rank}");
    }
    out
}

/// `ids` by card, each with its copies, by mana value then name.
fn counted(d: &Draft, ids: &[Id]) -> Vec<(Id, usize)> {
    let mut by: BTreeMap<&String, (Id, usize)> = BTreeMap::new();
    for &id in ids {
        by.entry(&d.deal.copies[id]).or_insert((id, 0)).1 += 1;
    }
    let mut out: Vec<_> = by.into_values().collect();
    out.sort_by_key(|&(id, _)| {
        let card = d.deal.card(id);
        (stats::is_land(card), card.mana_value() as i64, card.name.clone())
    });
    out
}

/// "8 Island, 9 Forest".
pub(super) fn basics_text(counts: [usize; 5]) -> String {
    let some = counts.iter().zip(BASICS).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{n} {name}"));
    some.collect::<Vec<_>>().join(", ")
}

/// Your pool's cards that aren't in the main deck.
pub(super) fn sideboard(d: &Draft) -> Vec<Id> {
    d.pool(0).into_iter().filter(|id| !d.working.main.contains(id)).collect()
}

fn sorted(sort: Sort) -> &'static str {
    match sort {
        Sort::Cost => "sorted by mana value",
        Sort::Color => "sorted by color",
        Sort::Custom => "arranged by hand",
    }
}

fn event_text(limited: &LimitedContext, event: &OpenEvent) -> String {
    let d = &event.draft;
    let mut out = format!("\n# The open event: {} ({}), its {} view\n", event.title, event.deal, event.view);
    out.push_str(&event.facts.iter().map(|fact| format!("{fact}\n")).collect::<String>());
    for (main, ids) in [(true, d.working.main.clone()), (false, sideboard(d))] {
        let basics = d.working.basics_in(main);
        let title = if main { "Your main deck" } else { "Your sideboard" };
        let cards = crate::ui::count(ids.len() + basics.iter().sum::<usize>(), "card", "cards");
        let _ = writeln!(out, "## {title} ({cards}), {}", sorted(d.layout.area(main).sort));
        for (id, count) in counted(d, &ids) {
            let _ = writeln!(out, "{}", card_line(limited, event, id, Some(count)));
        }
        if basics != [0; 5] {
            let _ = writeln!(out, "{} (added basic lands)", basics_text(basics));
        }
    }
    let _ = writeln!(out, "## Facts of the main deck, counted by the app\n{}", facts_text(event));
    let builds: Vec<&Build> = d.builds.iter().filter(|build| build.seat == 0).collect();
    for (ix, build) in builds.iter().enumerate() {
        let _ = writeln!(out, "Your saved Build {}: {}. {}", ix + 1, insights::archetype(d, &build.main), {
            deck::assess(d, build)
        });
    }
    // The table is revealed: the others' decks are yours to see.
    if d.revealed {
        for seat in 1..d.seats() {
            let Some(build) = d.latest(seat) else { continue };
            let names =
                counted(d, &build.main).into_iter().map(|(id, n)| format!("{n} {}", d.deal.card(id).full_name()));
            let _ = writeln!(
                out,
                "Seat {} (the table is revealed): {}. {}; {}",
                seat + 1,
                insights::archetype(d, &build.main),
                names.collect::<Vec<_>>().join(", "),
                basics_text(build.basics)
            );
        }
    }
    out
}

fn facts_text(event: &OpenEvent) -> String {
    let d = &event.draft;
    let main = &d.working.main;
    let total = main.len() + d.working.basics.iter().sum::<usize>();
    if total == 0 {
        return "It is empty.".into();
    }
    let mut out = format!("{total} cards; a finished deck has at least 40. {}", deck::assess(d, &d.working));
    let spells = || main.iter().map(|&id| d.deal.card(id)).filter(|card| !stats::is_land(card));
    let mut curve = [0usize; 7];
    let mut colors = [0usize; 6];
    for card in spells() {
        curve[(card.mana_value() as usize).min(6)] += 1;
        let own = card.colors();
        if own.is_empty() {
            colors[5] += 1;
        }
        own.into_iter().for_each(|color| colors[color as usize] += 1);
    }
    let curve = curve.iter().enumerate().map(|(mv, n)| format!("{mv}{}: {n}", if mv == 6 { "+" } else { "" }));
    let _ = write!(out, "\nSpells by mana value: {}", curve.collect::<Vec<_>>().join(", "));
    let names = ["white", "blue", "black", "red", "green", "colorless"];
    let colors = colors.iter().zip(names).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{n} {name}"));
    let _ = write!(out, "\nSpells by color (a multicolor one in each): {}", colors.collect::<Vec<_>>().join(", "));
    if !main.is_empty() {
        let _ = write!(
            out,
            "\nBasic lands the app's Suggest Lands gives it (to 40 cards): {}",
            basics_text(deck::suggest(d, main))
        );
    }
    let cuts = deck::cuts(d, &d.working).into_iter().map(|cut| match cut {
        deck::Cut::Pick(id, why) => format!("{} ({why})", d.deal.card(id).full_name()),
        deck::Cut::Basic(ix) => BASICS[ix].to_owned(),
    });
    let cuts: Vec<String> = cuts.collect();
    if !cuts.is_empty() {
        let _ = write!(out, "\nCuts the app suggests: {}", cuts.join(", "));
    }
    if let Some(build) = &event.suggested {
        let names = counted(d, &build.main).into_iter().map(|(id, n)| format!("{n} {}", d.deal.card(id).full_name()));
        let names = names.collect::<Vec<_>>().join(", ");
        let _ = write!(out, "\nThe deck the app's Suggest Deck gives: {names}; {}", basics_text(build.basics));
    }
    out
}

fn pack_text(limited: &LimitedContext, event: &OpenEvent) -> String {
    let Some(pack) = &event.pack else { return String::new() };
    let what = if event.draft.deal.format == Format::Arena { "offer" } else { "pack" };
    let mut out = format!("\n# The {what} in front of you ({})\n", crate::ui::count(pack.len(), "card", "cards"));
    for &id in pack {
        let _ = writeln!(out, "{}", card_line(limited, event, id, None));
    }
    if event.guide.is_none() && event.draft.deal.format == Format::Booster {
        out.push_str("This is a blind draft: the player chose to see no ranks, so quote none unless asked for them.\n");
    }
    out
}

#[cfg(test)]
mod tests;
