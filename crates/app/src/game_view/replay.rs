//! Replay: any moment of a game, read-only. Scrub with the bar or ← and
//! →, or click a log entry to see its moment. A finished game's replay
//! shows both hands and every bot's reasons; one still on (a closed game
//! too: it can be reopened) shows exactly the viewer's view, as the table
//! does, reasons only with "Show bot reasoning".
use super::object::Mode;
use super::{pages::*, *};

/// At most this many segments in the scrub bar.
const SEGMENTS: usize = 240;

impl GameView {
    /// Whether the replay shows everything: once a concession has ended
    /// the game, never while it is on.
    pub(crate) fn full_replay(&self) -> bool {
        self.state.loser.is_some()
    }

    /// Replay the open game at `pos` entries (default: the end). Not while
    /// the table is covered for the next player in a game of two people.
    pub(crate) fn show_replay(&mut self, pos: Option<usize>) {
        let Some(game) = self.game.clone() else { return };
        if self.covered {
            return;
        }
        self.stop();
        let viewer = (!self.full_replay()).then_some(self.viewer);
        self.replay_lines = self.narrate(&game, viewer);
        self.page = Page::Replay;
        self.clear_table();
        self.covered = false;
        let len = game.log.len();
        self.set_pos(pos.unwrap_or(len));
        self.wants_focus = true;
    }

    pub(crate) fn set_pos(&mut self, pos: usize) {
        let Some(game) = &self.game else { return };
        let pos = pos.clamp(game.setup_len().min(game.log.len()), game.log.len());
        if let Ok(state) = State::replay_to(game, pos) {
            let mut moment = game.clone();
            moment.log.truncate(pos);
            self.replay_facts = rules::facts(&moment, &state);
            self.pos = pos;
            self.replay_state = state;
        }
    }

    pub(super) fn replay_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(len) = self.game.as_ref().map(|g| g.log.len()) else { return false };
        match key {
            "left" => self.set_pos(self.pos.saturating_sub(1)),
            "right" => self.set_pos(self.pos + 1),
            "home" => self.set_pos(0),
            "end" => self.set_pos(len),
            "escape" => {
                self.page = Page::Table;
                self.drive(cx);
            }
            _ => return false,
        }
        true
    }

    fn scrubber(&self, game: &Game, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let len = game.log.len();
        let start = game.setup_len().min(len);
        let span = (len - start).max(1);
        let n = span.min(SEGMENTS);
        let mut bar = div().flex().flex_row().flex_1().h(pt(14.)).gap(px(1.)).cursor_pointer();
        for i in 0..n {
            let to = start + ((i + 1) * span).div_ceil(n);
            let on = to <= self.pos;
            bar = bar.child(
                div()
                    .id(("scrub", i))
                    .flex_1()
                    .h_full()
                    .rounded(px(1.))
                    .bg(if on { c.text_accent } else { c.border })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            v.set_pos(to);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(MouseButton::Left) && v.pos != to {
                            v.set_pos(to);
                            cx.notify();
                        }
                    })),
            );
        }
        let turn = self.replay_state.turn;
        row()
            .flex_nowrap()
            .px_3()
            .py_1()
            .child(button(cx, "replay-start", "⏮", false, |v, _| {
                v.set_pos(0);
                Ok(())
            }))
            .child(button(cx, "replay-back", "← ", false, |v, _| {
                v.set_pos(v.pos.saturating_sub(1));
                Ok(())
            }))
            .child(button(cx, "replay-next", " →", false, |v, _| {
                v.set_pos(v.pos + 1);
                Ok(())
            }))
            .child(button(cx, "replay-end", "⏭", false, |v, _| {
                let len = v.game.as_ref().map_or(0, |g| g.log.len());
                v.set_pos(len);
                Ok(())
            }))
            .child(note(format!("{} of {len}   ·   Turn {turn}", self.pos), cx))
            .child(note(if self.full_replay() { "Both hands" } else { "Your view" }, cx).text_color(c.text_accent))
            .child(bar)
    }

    pub(super) fn replay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(game) = self.game.clone() else { return div() };
        let state = self.replay_state.clone();
        let full = self.full_replay();
        let d = self.dims(full || (self.show_both && self.two_humans()), window, cx);
        let c = theme::colors(cx);
        let main = stack()
            .gap_0()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.game_bar(&game, d.narrow, cx))
            .child(self.scrubber(&game, cx))
            .child(self.board(&game, &state, &d, Mode::Replay, window, cx))
            .child(note(replay_note(full), cx).px_3().py_1());
        let rail = stack()
            .gap_0()
            .w(px(d.rail))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .child(self.inspector(&game, &state, &d, Mode::Replay, window, cx))
            .child(self.replay_log(&game, cx));
        div().flex().flex_row().size_full().min_h_0().child(main).child(rail)
    }
}

/// What a replay shows, under its table.
fn replay_note(full: bool) -> &'static str {
    if full {
        "A finished game: both hands and every bot’s reasons. ← → step, Esc returns to the table."
    } else {
        "A game still on: your view, as the table showed it. Both hands and the bots’ reasons show once it is over. ← → step, Esc returns to the table."
    }
}
