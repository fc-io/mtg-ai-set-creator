//! What the agent is told of an event and a Draft Lobby, and the changes it
//! makes to your deck (`agent/limited/`). An event is told as your side of it
//! alone ([`Draft::your_side`]); a change is made where the event is, on its
//! desk ([`super::pane`]), as one step of the deck area's own undo.
use super::event_tab::EventView;
use super::*;
use crate::agent::limited::{LobbyAsk, OpenEvent};
use card::draft::layout::{Arranged, Drawn};
use card::draft::why;

impl DraftView {
    /// The event in this pane, for a request.
    pub(crate) fn event_for_agent(&self) -> Option<OpenEvent> {
        let (d, view) = (self.current.as_ref()?, self.event_view()?);
        let event = EventSummary::of(d);
        let turn = d.turn(0);
        let picked = d.pool(0).len();
        let mut facts = Vec::new();
        if d.deal.format == Format::Sealed {
            facts.push(format!("A Sealed pool of {picked} cards, played alone; nothing is picked."));
        } else {
            let total = d.deal.picks_per_seat();
            facts.push(match (&turn, d.deal.format) {
                (Some(turn), Format::Booster) => format!(
                    "Pack {} of 3, pick {} of {}; packs pass to the {}. {picked} of {total} cards picked.",
                    turn.round + 1,
                    turn.number + 1,
                    d.deal.size(),
                    if turn.round == 1 { "right" } else { "left" }
                ),
                (Some(_), _) => format!("Offer {} of {total}: one of three cards.", picked + 1),
                (None, _) if d.complete() => format!("All {picked} cards are picked."),
                (None, _) => format!(
                    "{picked} of {total} cards picked. This pick is locked; the next pack comes when the other seats \
                     have picked."
                ),
            });
        }
        if d.has_opponents() {
            facts.push(format!(
                "Seven bots at the table: {}. {}",
                super::bots::opponents_label(d),
                match d.revealed {
                    true => "The table is revealed.",
                    false => "The table isn't revealed: their picks, packs and decks are hidden.",
                }
            ));
        }
        let guide = d.guide.iter().enumerate().map(|(ix, stem)| (stem.clone(), ix + 1));
        let draft = d.your_side();
        let guide = guide.filter(|(stem, _)| draft.deal.cards.contains_key(stem)).collect();
        Some(OpenEvent {
            title: event.title,
            deal: event.deal,
            facts,
            view: match view {
                EventView::Draft => "Draft",
                EventView::Deck => "Deck",
                EventView::Results => "Results",
                EventView::Replay => "Replay",
            },
            pack: turn.map(|turn| turn.offered),
            guide: (!d.guide.is_empty()).then_some(guide),
            suggested: d.complete().then(|| deck::local_build(d, 0)),
            draft,
        })
    }

    /// What the lobby in this pane is set to, for a request.
    pub(crate) fn lobby_for_agent(&self) -> Option<LobbyAsk> {
        let ask = LobbyAsk { format: self.format, source: self.selected.clone(), size: self.size };
        (self.pane.is_some() && self.page == Page::Lobby).then_some(ask)
    }

    /// How the deck area is drawn in this pane, for what is added to it.
    pub(crate) fn deck_drawn(&self) -> Option<Drawn> {
        self.drawn.get()
    }
}

/// Why events of the set at `root` can't start, for a request: what the
/// Draft Lobby says of `lobby`, or of each format from the set's first
/// source. Nothing when all can. What is dealt to see is let go of.
pub(crate) fn cant_start_text(root: &Path, history: &[Draft], lobby: Option<&LobbyAsk>) -> String {
    let first = setup::sources(root).into_iter().next();
    let mut out = String::new();
    for format in [Format::Booster, Format::Sealed, Format::Arena] {
        let own = lobby.filter(|lobby| lobby.format == format);
        let source = own.map_or(&first, |lobby| &lobby.source);
        let size = own.map_or(15, |lobby| lobby.size);
        // Any seed deals or not alike.
        let seed = Some(1);
        let dealt = source.as_ref().is_some_and(|(name, recipe)| match format {
            Format::Booster => draft::supply::deal(root, name, *recipe, seed, size).is_ok(),
            Format::Sealed => draft::supply::sealed(root, name, *recipe, seed, size).is_ok(),
            Format::Arena => {
                draft::supply::arena_with_strength(root, name, *recipe, seed, history, Filter::Human, 100).is_ok()
            }
        });
        if dealt {
            continue;
        }
        let source = source.as_ref().map(|(name, recipe)| (name.as_str(), *recipe));
        let chosen = if own.is_some() { " (chosen in the open Draft Lobby)" } else { "" };
        out.push_str(&format!("{}{chosen}:\n", lobby::title(format)));
        for answer in why::answers(&why::blockers(root, source, seed, size, format)) {
            out.push_str(&format!("- {} What to do: {}\n", answer.what.join(" "), answer.todo));
        }
    }
    match out.is_empty() {
        true => out,
        false => format!("\n# What can't be started in this set, and why\n{out}"),
    }
}

/// Changes your deck in the event `id` of the set at `root` as `edit` does,
/// as one step of its undo: on its desk, or in its file when no pane has it
/// open. How the deck was, and is.
pub(crate) fn edit_event_deck(
    root: &Path,
    id: &str,
    cx: &mut App,
    edit: impl FnOnce(&mut Draft) -> Result<()>,
) -> Result<(Arranged, Arranged)> {
    pane::on_event(root, id, cx, |v, cx| {
        let deck = |v: &DraftView| v.current.as_ref().map(Draft::arranged).expect("the event is open");
        let before = deck(v);
        v.change_here(cx, edit)?;
        Ok((before, deck(v)))
    })
}

/// Puts your deck back from `from`, as an answer or its Undo left it, to
/// `to`: by the deck's own undo (or `redo`) when that is its last step, else
/// as a step more. Cards drafted since stay on the side they are. An error
/// when the deck was changed since.
pub(crate) fn turn_event_deck(
    root: &Path,
    id: &str,
    (from, to): (&Arranged, &Arranged),
    redo: bool,
    cx: &mut App,
) -> Result<()> {
    pane::on_event(root, id, cx, |v, cx| {
        let d = v.current.as_ref().expect("the event is open");
        let now = d.arranged();
        // A card drafted since is laid out among the others anew.
        let drafted = !d.drafted_since(from).is_empty();
        let (from, to) = (d.since(from), d.since(to));
        ensure!(now == from || drafted && now.same_cards(&from), "your deck was changed since");
        let mut taken = v.steps.get(id).cloned().unwrap_or_default();
        let step = if redo { taken.redo(&now) } else { taken.undo(&now) };
        if step.is_some_and(|step| step.same_cards(&to) && d.since(&step) == to) {
            return v.step_here(redo, cx).unwrap_or(Ok(None)).map(|_| ());
        }
        v.change_here(cx, |d| {
            d.arrange(to);
            Ok(())
        })
    })
}
