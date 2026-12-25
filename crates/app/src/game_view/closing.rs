//! Closing an unfinished game without a result ([`Game::closed`]), and
//! reopening it. Close stops whatever drives the game at once (a bot's
//! entries still to come and the LLM opponent's reply in flight are
//! dropped, as a takeback drops them) and saves the flag through the
//! usual save, so the editor commits it; it needs no confirmation, as
//! Reopen puts the game back exactly as it was. A closed game sits in
//! the Games page's folded "Closed" group, and its table only looks
//! ([`Mode::Closed`](super::object::Mode)) until it is reopened.
use super::*;

impl GameView {
    /// The open game is closed: its table only looks.
    pub(crate) fn closed(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.closed)
    }

    /// A standing concession ended the open game: its table only looks,
    /// as a closed game's does, and the strip says who won, until Undo
    /// takes the concession back and play goes on.
    pub(crate) fn over(&self) -> bool {
        self.game.is_some() && !self.closed() && self.state.loser.is_some()
    }

    /// How the open game's table is drawn: read-only once it is closed
    /// or over.
    pub(super) fn table_mode(&self) -> object::Mode {
        if self.closed() || self.over() { object::Mode::Closed } else { object::Mode::Live }
    }

    /// Whether `game` can be closed: it isn't already, and no concession
    /// ended it.
    pub(crate) fn can_close(game: &Game) -> bool {
        !game.closed && game.state().is_ok_and(|s| s.loser.is_none())
    }

    /// The saved games as the Games page lists them: in progress and
    /// finished, then the closed ones.
    pub(crate) fn listed(&self) -> (Vec<&Game>, Vec<&Game>) {
        self.games.iter().partition(|g| !g.closed)
    }

    /// Save `game` (a flag or a review changed, not the log), tell the
    /// editor, and keep it where this view shows it.
    pub(super) fn put(&mut self, game: Game, cx: &mut Context<Self>) -> Result<()> {
        card::game::validate(&game)?;
        store::save(&self.root, &self.for_file(&game))?;
        cx.emit(GameEvent::Changed(file(&game.id)));
        if let Some(saved) = self.games.iter_mut().find(|g| g.id == game.id) {
            *saved = game.clone();
        }
        if self.game.as_ref().is_some_and(|g| g.id == game.id) {
            self.game = Some(game);
        }
        Ok(())
    }

    /// The game `id` (the open one, or a saved one), for a change of its
    /// flags.
    fn flags_of(&self, id: &str) -> Result<Game> {
        match &self.game {
            Some(g) if g.id == id => {
                ensure!(!self.paused, "This game changed outside this window. Reopen it from Games to continue.");
                Ok(g.clone())
            }
            _ => store::read(&self.root, id),
        }
    }

    /// Close the unfinished game `id` without a result.
    pub(crate) fn close_game(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let mut game = self.flags_of(id)?;
        game.close()?;
        if self.game.as_ref().is_some_and(|g| g.id == id) {
            self.stop();
            self.assist.drop_all();
            self.ai.reset(true);
            self.clear_table();
            self.stalled = None;
            self.error = None;
            self.notice.clear();
        }
        self.put(game, cx)
    }

    /// Put the closed game `id` back as it was. An LLM opponent waits for
    /// Resume, as in any game reopened.
    pub(crate) fn reopen_game(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let mut game = self.flags_of(id)?;
        game.reopen()?;
        let open = self.game.as_ref().is_some_and(|g| g.id == id);
        let llm = game.players.iter().any(|p| matches!(p.control, Control::Llm(_)));
        self.put(game, cx)?;
        if !self.games.iter().any(|g| g.closed) {
            self.show_closed = false;
        }
        if open {
            self.ai.reset(llm);
            self.drive(cx);
        }
        Ok(())
    }
}

/// "Bo won · Ann conceded on turn 4", once a concession ended `game` at
/// `state`; `None` while it goes on.
pub(super) fn result_line(game: &Game, state: &State) -> Option<String> {
    let loser = state.loser?;
    let who = |seat: usize| game.players.get(seat).map_or("?", |p| p.name.as_str());
    Some(format!("{} won   ·   {} conceded on turn {}", who(Game::opponent(loser)), who(loser), state.turn))
}
