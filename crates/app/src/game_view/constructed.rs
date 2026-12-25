//! Constructed games: the Play library's games, two of its decks played
//! against each other ([`card::play::Library::new_constructed_game`]). A
//! [`GameView`] made with [`GameView::constructed`] works in the library's
//! folder and offers its decks; one made with [`GameView::new`] works in
//! a set and offers quick decks and the drafts' builds.
use super::*;
use card::play::{ConstructedSeat, Library, Pool};

/// A library deck a seat may play: its stem and how it is listed.
#[derive(Clone, Debug)]
pub(crate) struct SavedDeckOption {
    pub stem: String,
    pub label: String,
}

impl GameView {
    /// The library's games and decks.
    pub(crate) fn constructed(library: Library, cx: &mut Context<Self>) -> Self {
        let mut view = Self::new(library.root().to_path_buf(), cx);
        view.library = Some(library);
        view.refresh();
        view
    }

    /// Reads the library's decks again, for a constructed game's seats.
    pub(super) fn refresh_saved_decks(&mut self) {
        let Some(library) = &self.library else { return };
        let (sets, _) = library.sets();
        let pool = Pool::load(&sets);
        self.saved_decks = library
            .decks(&sets, &pool)
            .into_iter()
            .filter(|deck| deck.error.is_none())
            .map(|deck| SavedDeckOption { label: format!("{}  ·  {} cards", deck.name, deck.main), stem: deck.stem })
            .collect();
        for seat in 0..SEATS {
            let known = |stem: &String| self.saved_decks.iter().any(|deck| &deck.stem == stem);
            if !matches!(&self.setup.decks[seat], DeckChoice::Saved(stem) if known(stem)) {
                let pick = self.saved_decks.get(seat).or(self.saved_decks.first());
                self.setup.decks[seat] = pick.map_or(DeckChoice::Quick, |deck| DeckChoice::Saved(deck.stem.clone()));
            }
        }
    }

    /// A constructed game from the setup's decks and players, saved and
    /// committed to the library.
    pub(super) fn new_constructed_game(&self, controls: [Control; SEATS], first: usize, seed: u64) -> Result<Game> {
        let library = self.library.as_ref().context("No Play library.")?;
        let mut seats = Vec::new();
        for (seat, control) in controls.into_iter().enumerate() {
            let DeckChoice::Saved(stem) = &self.setup.decks[seat] else {
                anyhow::bail!("Pick one of the library's decks for seat {}.", seat + 1);
            };
            seats.push(ConstructedSeat { deck: stem.clone(), name: self.setup.name(seat), control });
        }
        let seats: [ConstructedSeat; SEATS] = seats.try_into().map_err(|_| anyhow!("A game has two seats."))?;
        library.new_constructed_game(seats, first, seed, now_ms())
    }

    /// A seat's choice of the library's decks.
    pub(super) fn saved_deck_choices(&self, seat: usize, cx: &Context<Self>) -> Div {
        let mut decks = pages::stack().gap_1();
        for (i, deck) in self.saved_decks.iter().enumerate() {
            let choice = DeckChoice::Saved(deck.stem.clone());
            let active = self.setup.decks[seat] == choice;
            decks = decks.child(pages::button(cx, ("saved-deck", seat * 10_000 + i), deck.label.clone(), active, {
                move |v, _| {
                    v.setup.decks[seat] = choice.clone();
                    Ok(())
                }
            }));
        }
        if self.saved_decks.is_empty() {
            decks = decks.child(pages::note("Make a deck on the Decks page to play it here.", cx));
        }
        decks
    }
}
