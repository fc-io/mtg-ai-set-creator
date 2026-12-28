//! Why a new game can't start: New Game lists every reason, each with what
//! to do and a button, and grays Start out while there is one. A set's
//! drafts have their own ([`crate::draft_view`]).
use super::pages::{START, button, note, row, stack};
use super::*;
use crate::draft_view::{EditorTask, unavailable};
use crate::ui;

/// A reason a new game can't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Blocker {
    /// A quick random deck of a set with nothing to play but lands and
    /// tokens.
    NoCards,
    /// An LLM bot without an AI.
    NoAi,
    /// The Play library has no deck that reads.
    NoDecks,
    /// The deck chosen for a seat can't be played, and why.
    Deck { seat: usize, why: String },
}

impl Blocker {
    pub(crate) fn what(&self) -> String {
        match self {
            Blocker::NoCards => {
                "A random deck needs cards that aren't lands or tokens, and this set has none yet.".into()
            }
            Blocker::NoAi => "The LLM bot needs an AI, and neither Codex nor Claude is set up.".into(),
            Blocker::NoDecks => "You have no decks to play yet.".into(),
            Blocker::Deck { seat, why, .. } => format!("Seat {}'s deck can't be played. {why}", seat + 1),
        }
    }

    pub(crate) fn todo(&self) -> &'static str {
        match self {
            Blocker::NoCards => "Make some cards in the set, or choose a deck built in a draft.",
            Blocker::NoAi => "Set one up, or let the Non-LLM bot play: it needs none.",
            Blocker::NoDecks => "Make one in Decks, with at least one card in its main deck.",
            Blocker::Deck { .. } => "Change it in Decks, or choose another deck above.",
        }
    }
}

impl GameView {
    /// Every reason Start can't: none exactly when it can.
    pub(crate) fn blockers(&self) -> Vec<Blocker> {
        let mut found = Vec::new();
        if self.library.is_none() && self.setup.decks.contains(&DeckChoice::Quick) && self.spells == 0 {
            found.push(Blocker::NoCards);
        }
        if self.library.is_some() && self.saved_decks.is_empty() {
            found.push(Blocker::NoDecks);
        }
        for (seat, choice) in self.setup.decks.iter().enumerate() {
            let DeckChoice::Saved(stem) = choice else { continue };
            if let Some((_, why)) = self.unplayable.iter().find(|(deck, _)| deck == stem) {
                found.push(Blocker::Deck { seat, why: why.clone() });
            }
        }
        if self.setup.who.contains(&Who::Llm) && self.bot_model.is_none() && self.llm_model().is_none() {
            found.push(Blocker::NoAi);
        }
        found
    }

    /// Whether the set has a card a quick random deck can play.
    pub(crate) fn has_spells(&self) -> bool {
        self.spells > 0
    }

    /// Why a game that should start didn't: a game's own words (a deck
    /// changed meanwhile), else why it couldn't be saved.
    pub(super) fn start_problem(&self, err: &anyhow::Error) -> String {
        let io = err.chain().any(|e| e.is::<std::io::Error>());
        let why = self.blockers();
        match why.first() {
            Some(reason) => format!("{} {}", reason.what(), reason.todo()),
            None if self.library.is_some() && !io => format!("{err:#}"),
            None => crate::draft_view::save_problem(err, &self.root, store::DIR),
        }
    }

    /// The button that goes where a reason is put right.
    fn fix_button(&self, i: usize, reason: &Blocker, cx: &Context<Self>) -> AnyElement {
        let (label, event) = match reason {
            Blocker::NoCards => ("Open the Set", GameEvent::Editor(EditorTask::SetPage)),
            Blocker::NoAi => ("Set Up AI…", GameEvent::Editor(EditorTask::SetUpAi)),
            Blocker::NoDecks | Blocker::Deck { .. } => ("Open Decks", GameEvent::Decks),
        };
        button(cx, ("game-fix", i), label, i == 0, move |_, cx| {
            cx.emit(event.clone());
            Ok(())
        })
        .test_support()
        .into_any_element()
    }

    /// Why a game can't start, as a new event says it: each reason, its
    /// button and what to do under it, then Start, grayed out.
    pub(super) fn blocked_start(&self, reasons: &[Blocker], cx: &Context<Self>) -> Div {
        let mut el = stack();
        for (i, reason) in reasons.iter().enumerate() {
            el = el.child(div().child(reason.what())).child(
                row()
                    .mb_2()
                    .child(self.fix_button(i, reason, cx))
                    .child(note(reason.todo(), cx).flex_1().min_w(pt(260.))),
            );
        }
        let why = crate::draft_view::cant_start(reasons.len());
        el.child(row().child(unavailable("start-blocked", START, why.clone(), cx).test_support()).child(note(why, cx)))
    }

    /// Why the LLM bot is grayed out beside the seats, when it is.
    pub(super) fn no_llm_bot(&self, cx: &Context<Self>) -> Option<Div> {
        let chosen = self.setup.who.contains(&Who::Llm);
        (!chosen && self.bot_model.is_none() && self.llm_model().is_none()).then(|| {
            row().gap_1().child(note(NO_LLM, cx)).child(
                ui::small_button("set-up-ai", "Set Up AI…", cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(GameEvent::Editor(EditorTask::SetUpAi))))
                    .test_support(),
            )
        })
    }
}

/// Why the LLM bot can't be chosen for a seat.
pub(super) const NO_LLM: &str =
    "The LLM bot needs an AI, and neither Codex nor Claude is set up. The Non-LLM bot needs none.";

#[cfg(test)]
#[path = "blocked_tests.rs"]
mod tests;
