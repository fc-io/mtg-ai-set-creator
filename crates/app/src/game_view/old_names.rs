//! Games saved before a seat was named by the person's first name call
//! the person "You", and their logs read "You draws a card". Such a seat
//! shows, and its log narrates, the default name instead: the person's
//! first name, else "Player N", as [`Setup::default_name`] names a new
//! game's seat. Only what is shown changes: the file keeps "You".
use super::*;
use std::borrow::Cow;

/// The name those saves gave the person.
const OLD_YOU: &str = "You";

/// The name `game`'s seat `seat` shows: its saved name, or for a seat
/// saved as "You", `me` (the person's first name; for the first such
/// seat only) or "Player N".
pub(crate) fn shown_name(game: &Game, seat: usize, me: Option<&str>) -> String {
    let Some(player) = game.players.get(seat) else { return "?".into() };
    if player.name != OLD_YOU {
        return player.name.clone();
    }
    let first = game.players.iter().position(|p| p.name == OLD_YOU) == Some(seat);
    match me {
        Some(me) if first => me.to_owned(),
        _ => format!("Player {}", seat + 1),
    }
}

/// "Ann vs Bo", the players as they show ([`shown_name`]).
pub(crate) fn shown_names(game: &Game, me: Option<&str>) -> String {
    (0..game.players.len()).map(|seat| shown_name(game, seat, me)).collect::<Vec<_>>().join(" vs ")
}

/// Names `game`'s seats saved as "You" as they show ([`shown_name`]);
/// returns those seats.
pub(crate) fn rename_old_you(game: &mut Game, me: Option<&str>) -> Vec<usize> {
    let seats: Vec<usize> = (0..game.players.len()).filter(|&seat| game.players[seat].name == OLD_YOU).collect();
    let names: Vec<String> = seats.iter().map(|&seat| shown_name(game, seat, me)).collect();
    for (&seat, name) in seats.iter().zip(names) {
        game.players[seat].name = name;
    }
    seats
}

impl GameView {
    /// The person's first name, when the app knows it ([`first_name`]).
    pub(crate) fn me(&self) -> Option<&str> {
        self.setup.me.as_deref()
    }

    /// `game` as its file has it: the open game's seats renamed from
    /// "You" ([`rename_old_you`]) are "You" again, so saving it changes
    /// no name and the file on disk still matches it.
    pub(super) fn for_file<'a>(&self, game: &'a Game) -> Cow<'a, Game> {
        if self.renamed.is_empty() || self.game.as_ref().is_none_or(|open| open.id != game.id) {
            return Cow::Borrowed(game);
        }
        let mut game = game.clone();
        for &seat in &self.renamed {
            if let Some(player) = game.players.get_mut(seat) {
                player.name = OLD_YOU.into();
            }
        }
        Cow::Owned(game)
    }
}
