//! Constructed games: the Play library's games, two of its decks played
//! against each other ([`card::play::Library::new_constructed_game`]). A
//! [`GameView`] made with [`GameView::constructed`] works in the library's
//! folder and offers its decks; one made with [`GameView::new`] works in
//! a set and offers quick decks and the drafts' builds.
use super::*;
use card::play::{ConstructedSeat, Library};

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
    pub(crate) fn refresh_saved_decks(&mut self) {
        let Some(library) = &self.library else { return };
        let (sets, _) = library.sets();
        // Every collection's decks, labeled with their collection, and with their
        // folder where two of the collection have the name.
        let decks = library.all_decks(&sets);
        let named = |collection: &str, name: &str| {
            let same = |(own, deck): &&(_, card::play::DeckSummary)| {
                let own: &card::play::Collection = own;
                own.folder == collection && deck.name.eq_ignore_ascii_case(name)
            };
            decks.iter().filter(same).count()
        };
        let called = |collection: &str, deck: &card::play::DeckSummary| match named(collection, &deck.name) {
            0 | 1 => deck.name.clone(),
            _ => card::play::name_in_folder(&deck.stem, &deck.name),
        };
        self.saved_decks = decks
            .iter()
            .filter(|(_, deck)| deck.error.is_none())
            .map(|(collection, deck)| SavedDeckOption {
                label: format!("{}  ·  {}  ·  {} cards", called(&collection.folder, deck), collection.name, deck.main),
                stem: deck.stem.clone(),
            })
            .collect();
        // Those that don't read are said, not dropped without a word.
        self.unread_decks =
            decks.iter().filter(|(_, deck)| deck.error.is_some()).map(|(_, deck)| deck.name.clone()).collect();
        for seat in 0..SEATS {
            let known = |stem: &String| self.saved_decks.iter().any(|deck| &deck.stem == stem);
            if !matches!(&self.setup.decks[seat], DeckChoice::Saved(stem) if known(stem)) {
                let pick = self.saved_decks.get(seat).or(self.saved_decks.first());
                self.setup.decks[seat] = pick.map_or(DeckChoice::Quick, |deck| DeckChoice::Saved(deck.stem.clone()));
            }
        }
        self.look_at_decks();
    }

    /// Whether a game starts with the decks chosen: looked at as they are
    /// chosen and as the library changes, not for every deck listed, as it
    /// reads their sets' cards.
    fn look_at_decks(&mut self) {
        let Some(library) = &self.library else { return };
        self.unplayable.clear();
        for choice in &self.setup.decks {
            let DeckChoice::Saved(stem) = choice else { continue };
            if self.unplayable.iter().any(|(deck, _)| deck == stem) {
                continue;
            }
            if let Some(why) = library.why_unplayable(stem) {
                self.unplayable.push((stem.clone(), why));
            }
        }
    }

    /// The library's decks as a seat's choices list them.
    #[cfg(test)]
    pub(crate) fn deck_labels(&self) -> Vec<String> {
        self.saved_decks.iter().map(|deck| deck.label.clone()).collect()
    }

    /// What New Game says above the seats, and seat 1's deck (a library
    /// deck's stem), for tests of the pages that lead here.
    #[cfg(test)]
    pub(crate) fn new_game_says(&self) -> (&str, Option<&str>) {
        let seat = match &self.setup.decks[0] {
            DeckChoice::Saved(stem) => Some(stem.as_str()),
            _ => None,
        };
        (&self.notice, seat)
    }

    /// New Game with the library's deck `stem` in seat 1 (the deck
    /// builder's Play This Deck) and another of its decks in seat 2. With
    /// `told`, the builder's word of what saving just did of the edits
    /// (made the deck played a copy of them), said here first.
    pub(crate) fn setup_with_deck(&mut self, stem: &str, told: Option<crate::deck_view::Told>) {
        self.show_home();
        self.told = None;
        if !self.saved_decks.iter().any(|deck| deck.stem == stem) {
            self.notice = "That deck doesn’t read: open it under Constructed ▸ Decks to see why.".into();
            return;
        }
        let mine = DeckChoice::Saved(stem.to_owned());
        if self.setup.decks[1] == mine {
            let other = self.saved_decks.iter().find(|deck| deck.stem != stem);
            self.setup.decks[1] = other.map_or(mine.clone(), |deck| DeckChoice::Saved(deck.stem.clone()));
        }
        self.setup.decks[0] = mine;
        self.look_at_decks();
        self.notice = match &told {
            Some(told) => format!("{} That deck is seat 1. Choose the opponent’s deck and press Start.", told.line),
            None => "Your deck is seat 1. Choose the opponent’s deck and press Start.".into(),
        };
        self.told = told;
    }

    /// Makes a constructed game from the setup's decks and players, pinned
    /// to its sets' versions, saved and committed to the library: the
    /// returned job does, off the UI thread ([`GameView::deal`]).
    pub(super) fn new_constructed_game(
        &self,
        controls: [Control; SEATS],
        first: usize,
        seed: u64,
    ) -> Result<impl FnOnce() -> Result<Game> + Send + 'static> {
        let library = self.library.clone().context("No Play library.")?;
        let mut seats = Vec::new();
        for (seat, control) in controls.into_iter().enumerate() {
            let DeckChoice::Saved(stem) = &self.setup.decks[seat] else {
                anyhow::bail!("Pick one of the library's decks for seat {}.", seat + 1);
            };
            seats.push(ConstructedSeat { deck: stem.clone(), name: self.setup.name(seat), control });
        }
        let seats: [ConstructedSeat; SEATS] = seats.try_into().map_err(|_| anyhow!("A game has two seats."))?;
        let at = now_ms();
        Ok(move || library.new_constructed_game(seats, first, seed, at))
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
                    v.look_at_decks();
                    Ok(())
                }
            }));
        }
        if !self.unread_decks.is_empty() {
            let names = self.unread_decks.join(", ");
            decks = decks
                .child(pages::note(format!("Can’t be read, so not listed: {names}. Open it in Decks to see why."), cx));
        }
        if self.saved_decks.is_empty() {
            decks = decks.child(pages::note(
                "Make a deck under Constructed ▸ Decks (a collection's decks folder, +) to play it here.",
                cx,
            ));
        }
        decks
    }
}
