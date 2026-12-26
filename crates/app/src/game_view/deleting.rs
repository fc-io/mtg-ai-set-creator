//! Deleting the Play library's games: Delete on a game's row (and on a
//! file that doesn't read) moves its file into the library's archive
//! ([`card::play::Library::delete_game`], committed to the library's
//! history), and the notice's Undo, or Restore under Recently Deleted,
//! puts it back ([`card::play::Library::restore_game`]). The game open
//! at the table closes first, as a deck open in the builder does when it
//! is deleted: a bot's move or a judge's answer in flight is dropped
//! with it. A window where the game is open elsewhere finds it deleted
//! ([`GameView::went`]): its table stops and says so, and a save never
//! writes the file again ([`store::save_existing`]).
//!
//! A limited game is a file in its set's `games/`, with the set's history
//! and Archive: the editor's file tree deletes it (Move to Archive) and
//! Set ▸ Archive restores it.
use super::*;

/// The game Delete moved to the archive last ([`GameView::undo`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Deleted {
    /// The archive entry, for Undo.
    pub entry: String,
    /// What the game is called ("Burn against Green").
    pub label: String,
    /// The notice that offers Undo: Undo shows while it does.
    pub notice: String,
}

impl GameView {
    /// Why the open game can't take a move: it was deleted, or changed
    /// outside this window.
    pub(super) fn outside_why(&self) -> String {
        match (self.gone, self.library.is_some()) {
            (true, true) => "This game was deleted in another window. It stays deleted: Restore brings it back from \
                             Recently Deleted on the Games page."
                .into(),
            (true, false) => "This game’s file was deleted outside this window. It stays deleted: Set ▸ Archive in \
                              the editor brings it back."
                .into(),
            (false, _) => "This game changed outside this window. Reopen it from Games to continue.".into(),
        }
    }

    /// The open game's file was deleted: its table stops and says so, and
    /// nothing of it is saved again.
    pub(super) fn went(&mut self) {
        self.stop();
        self.assist.drop_all();
        self.paused = true;
        self.gone = true;
        self.error = Some(self.outside_why());
    }

    /// Saves the open game, already saved before ([`store::save_existing`]):
    /// its file gone, the table stops ([`Self::went`]) and nothing is written.
    pub(super) fn save_existing(&mut self, game: &Game) -> Result<()> {
        match store::save_existing(&self.root, &self.for_file(game)) {
            Err(err) if err.downcast_ref::<store::Gone>().is_some() => {
                self.went();
                Err(anyhow!(self.outside_why()))
            }
            saved => saved,
        }
    }

    /// Moves the library's game `id` (a game, or a file that doesn't read,
    /// by its name) into the library's archive, closing it first if it is
    /// open at the table. What became of it, for the notice and Undo.
    pub(crate) fn delete_game(&mut self, id: &str, cx: &mut Context<Self>) -> Result<Deleted> {
        let library = self.library.clone().context("Only the Play library’s games are deleted here.")?;
        if self.game.as_ref().is_some_and(|game| game.id == id) {
            self.save_prefs();
            self.show_home();
        }
        let entry = library.delete_game(id)?;
        let label = library
            .deleted_games()
            .into_iter()
            .find(|deleted| deleted.id == entry)
            .and_then(|deleted| deleted.card)
            .unwrap_or_else(|| id.to_owned());
        self.refresh();
        if self.expanded.as_deref() == Some(id) {
            self.expanded = None;
        }
        cx.emit(GameEvent::Changed(file(id)));
        let notice = format!("Deleted {label}: Undo brings it back.");
        Ok(Deleted { entry, label, notice })
    }

    /// Puts the deleted game `entry` (an archive entry's id) back. Its label.
    pub(crate) fn restore_game(&mut self, entry: &str, cx: &mut Context<Self>) -> Result<String> {
        let library = self.library.clone().context("Only the Play library’s games are restored here.")?;
        let label = library.deleted_games().into_iter().find(|deleted| deleted.id == entry).and_then(|e| e.card);
        let id = library.restore_game(entry)?;
        self.refresh();
        cx.emit(GameEvent::Changed(file(&id)));
        Ok(label.unwrap_or(id))
    }

    /// Delete, from the Games page: the notice says so and offers Undo.
    pub(super) fn delete_listed(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let deleted = self.delete_game(id, cx)?;
        self.notice = deleted.notice.clone();
        self.undo = Some(deleted);
        Ok(())
    }

    /// Undo of the notice, or Restore under Recently Deleted.
    pub(super) fn restore_listed(&mut self, entry: &str, cx: &mut Context<Self>) -> Result<()> {
        let label = self.restore_game(entry, cx)?;
        self.undo = None;
        self.notice = format!("Restored {label}.");
        Ok(())
    }

    /// The deleted game Undo brings back: while the notice offering it
    /// still shows.
    pub(crate) fn undoable(&self) -> Option<&Deleted> {
        self.undo.as_ref().filter(|deleted| deleted.notice == self.notice)
    }

    /// The Games page's notice with its Undo, when it has one.
    pub(super) fn notice_row(&self, cx: &Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let mut row = pages::row().child(div().text_color(colors.text_accent).child(self.notice.clone()));
        if let Some(deleted) = self.undoable() {
            let entry = deleted.entry.clone();
            row = row.child(pages::button(cx, "undo-delete", "Undo", false, move |v, cx| v.restore_listed(&entry, cx)));
        }
        row
    }

    /// The library's deleted games, to restore: the decks' Recently
    /// Deleted, for games.
    pub(super) fn deleted_group(&self, cx: &Context<Self>) -> Option<Div> {
        if self.deleted.is_empty() || self.library.is_none() {
            return None;
        }
        let mut group = pages::stack().gap_1().child(pages::heading("Recently Deleted"));
        for (index, entry) in self.deleted.iter().take(12).enumerate() {
            let name = entry.card.clone().unwrap_or_else(|| entry.original.clone());
            let when = chrono::DateTime::from_timestamp(entry.deleted_at, 0)
                .map(|at| at.with_timezone(&chrono::Local).format("%b %e, %H:%M").to_string())
                .unwrap_or_default();
            let id = entry.id.clone();
            group = group.child(
                pages::row()
                    .child(pages::button(cx, ("restore-game", index), "Restore", false, move |v, cx| {
                        v.restore_listed(&id, cx)
                    }))
                    .child(name)
                    .child(pages::note(format!("deleted {when}"), cx)),
            );
        }
        Some(group)
    }
}
