//! The log beside the table: what happened, as the viewer may read it,
//! newest at the bottom. Taken-back entries stay, struck through. Each
//! entry's menu takes back to it or puts it to the judge, whose rulings
//! sit under the entry; chat goes in below.
use super::{pages::*, *};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

/// Draw at most this many lines; a long game keeps its whole log on disk.
const SHOWN: usize = 400;

impl GameView {
    /// The rules hints about an entry (a second land this turn…), from
    /// `card::game::rules`: quiet notes, never a refusal.
    pub(super) fn hints(&self, index: usize) -> Vec<String> {
        self.hint_map.get(&index).map_or_else(Vec::new, |hints| hints.iter().map(|h| h.text.clone()).collect())
    }

    /// A bot's reason and plan for an entry, when the viewer may read them.
    pub(super) fn reasoning(&self, game: &Game, index: usize, replay: bool) -> Option<String> {
        let e = game.log.get(index)?;
        if e.source == Source::Human || (!self.reasoning && !(replay && self.full_replay())) {
            return None;
        }
        let mut text = vec![];
        if !e.reason.is_empty() {
            text.push(format!("Why: {}", e.reason));
        }
        if !e.strategy.is_empty() {
            text.push(format!("Plan: {}", e.strategy));
        }
        (!text.is_empty()).then(|| text.join("\n"))
    }

    /// One line of the log. In a replay, `pos` marks the moment shown.
    /// At the table, right-click offers Take Back to Here, Ask Judge and
    /// Replay from Here, and the judge's rulings on the entry sit under
    /// it.
    fn log_line(
        &self,
        game: &Game,
        line: &Line,
        pos: Option<usize>,
        rulings: &[&Line],
        cx: &Context<Self>,
    ) -> AnyElement {
        let c = theme::colors(cx);
        let index = line.index;
        let ahead = pos.is_some_and(|pos| index >= pos);
        let current = pos.is_some_and(|pos| index + 1 == pos);
        let mut text = div().child(line.text.clone());
        if !line.live {
            text = text.line_through().text_color(c.text_placeholder);
        } else if ahead {
            text = text.text_color(c.text_placeholder);
        } else if line.seat != self.viewer && pos.is_none() {
            text = text.text_color(c.text_muted);
        }
        let mut el = div()
            .id(("log-line", index))
            .px_2()
            .py_0p5()
            .rounded(pt(3.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .when(current, |el| el.bg(c.ghost_element_selected))
            .hover(|el| el.bg(c.ghost_element_hover))
            .child(text);
        if line.live && self.prefs.hints {
            for hint in self.hints(index) {
                el = el.child(note(hint, cx).text_color(c.text_placeholder));
            }
        }
        if let Some(why) = self.reasoning(game, index, pos.is_some()) {
            el = el.child(note(why, cx).italic());
        }
        for ruling in rulings {
            el = el.child(self.ruling(game, ruling, cx));
        }
        if pos.is_some() {
            return el
                .cursor_pointer()
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.set_pos(index + 1);
                    cx.notify();
                }))
                .into_any_element();
        }
        if game.log[index].action.is_talk() {
            return el.into_any_element();
        }
        self.with_menu(el, super::menus::Target::Line(index), cx)
    }

    /// A ruling under the entry it is about, with a way back to before
    /// that entry when it says "not legal" about a person's live play.
    fn ruling(&self, game: &Game, line: &Line, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let (legal, on) = match game.log.get(line.index).map(|e| &e.action) {
            Some(Action::Ruling { legal, on, .. }) => (*legal, *on),
            _ => (true, 0),
        };
        let undo = !legal
            && !game.closed
            && line.live
            && on >= game.setup_len()
            && game.log.get(on).is_some_and(|e| e.source == Source::Human)
            && game::live(&game.log).get(on).copied().unwrap_or(false);
        let mut el = stack()
            .gap_0p5()
            .mt_0p5()
            .ml_2()
            .pl_2()
            .border_l_2()
            .border_color(if legal { rgb(0x98c379).into() } else { c.error })
            .child(div().text_color(if line.live { c.text } else { c.text_placeholder }).child(line.text.clone()));
        if undo {
            el = el.child(row().child(button(
                cx,
                ("ruling-undo", line.index),
                "Take Back to Here",
                false,
                move |v, cx| v.take_back(on, cx),
            )));
        }
        el
    }

    /// The table's log lines, each ruling moved under the entry it is
    /// about when that entry is shown.
    pub(super) fn nested<'a>(&self, game: &Game, lines: &'a [Line]) -> Vec<(&'a Line, Vec<&'a Line>)> {
        let shown: std::collections::HashSet<usize> = lines.iter().map(|l| l.index).collect();
        let on = |line: &Line| match game.log.get(line.index).map(|e| &e.action) {
            Some(Action::Ruling { on, .. }) if shown.contains(on) && *on < line.index => Some(*on),
            _ => None,
        };
        let mut under: std::collections::HashMap<usize, Vec<&'a Line>> = Default::default();
        for line in lines {
            if let Some(target) = on(line) {
                under.entry(target).or_default().push(line);
            }
        }
        lines.iter().filter(|l| on(l).is_none()).map(|l| (l, under.remove(&l.index).unwrap_or_default())).collect()
    }

    pub(super) fn log_panel(&self, game: &Game, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let start = self.lines.len().saturating_sub(SHOWN);
        let mut lines = stack().gap_0().py_1();
        if start > 0 {
            lines = lines.child(note(format!("{start} earlier entries are in Replay."), cx).px_2());
        }
        if self.prefs.judge && self.assistant_model().is_some() {
            let text = format!(
                "The judge comments on your plays that put a card on the stack or the battlefield, attack or block and that the hints don’t settle: 1 request each, {} so far.",
                self.prefs.comments
            );
            lines = lines.child(note(text, cx).px_2().pb_1());
        }
        for (line, rulings) in self.nested(game, &self.lines[start..]) {
            lines = lines.child(self.log_line(game, line, None, &rulings, cx));
        }
        let mut chat = row().flex_none().flex_nowrap().p_2().border_t_1().border_color(c.border_variant);
        if game.closed {
            // A closed game records nothing, chat included.
            chat = chat.child(note("Closed: reopen the game to chat.", cx));
        } else {
            if let Some(input) = &self.chat {
                chat = chat.child(div().flex_1().min_w_0().child(Input::new(input)));
            }
            chat = chat.child(button(cx, "say", "Say", false, |v, _| {
                v.wants_say = true;
                Ok(())
            }));
        }
        stack()
            .gap_0()
            .flex_1()
            .min_h_0()
            .child(
                // The header keeps its line: the entries scroll under it.
                row()
                    .flex_none()
                    .px_3()
                    .py_1()
                    .child(heading("Log"))
                    .child(note(format!("{} entries", game.log.len()), cx))
                    .child(div().flex_1())
                    .children(self.log_toggles(game, cx)),
            )
            .child(
                div()
                    .id("game-log")
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.log_scroll)
                    .child(lines),
            )
            .child(chat)
    }

    /// The replay's log: everything, the moment shown highlighted.
    pub(super) fn replay_log(&self, game: &Game, cx: &Context<Self>) -> Div {
        let mut lines = stack().gap_0().py_1();
        for line in &self.replay_lines {
            lines = lines.child(self.log_line(game, line, Some(self.pos), &[], cx));
        }
        stack()
            .gap_0()
            .flex_1()
            .min_h_0()
            .child(
                row()
                    .flex_none()
                    .px_3()
                    .py_1()
                    .child(heading("Log"))
                    .child(note("Click an entry to see its moment.", cx)),
            )
            .child(
                div()
                    .id("replay-log")
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.log_scroll)
                    .child(lines),
            )
    }

    /// Send the chat box's text to the log.
    pub(super) fn say(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.clone() else { return };
        let text = chat.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.run(cx, |v, cx| v.act(Action::Say { text }, cx));
        if self.error.is_none() {
            chat.update(cx, |c, cx| c.set_value("", window, cx));
        }
    }
}
