//! The table: the opponent across the top, the viewer at the bottom, the
//! turn strip between them, the stack at the side and a rail with the
//! card inspector over the log. Card sizes follow the window.
use super::object::{Mode, ratio};
use super::{pages::*, *};
use gpui_kit::prelude::FluentBuilder as _;

/// Sizes in points, worked out once a frame from the window.
pub(super) struct Dims {
    /// A battlefield card's width and height.
    pub w: f32,
    pub h: f32,
    pub hand: f32,
    pub top_hand: f32,
    pub pile: f32,
    pub panel: f32,
    pub stack: f32,
    pub rail: f32,
    /// What a battlefield row may take before its cards overlap.
    pub table: f32,
    /// Short labels, so the bars stay on one line.
    pub narrow: bool,
}

/// Match card_render: localize keyword lines before expanding English
/// reminders, on the whole card before splitting it into faces.
pub(super) fn inspector_text(card: &card::Card, set: &card::SetMeta) -> Vec<(String, String)> {
    let shown = card::lang::shown::with_shown_rules(card, set);
    let shown = card::keywords::with_reminders(&shown, &set.keywords);
    shown
        .face_cards()
        .iter()
        .map(|face| {
            let cost = face.mana_cost.as_deref().unwrap_or_default();
            (format!("{cost}  {}", set.locale.type_line(face)), set.locale.rules(face).to_owned())
        })
        .collect()
}

impl GameView {
    pub(super) fn dims(&self, open_top: bool, window: &Window, cx: &App) -> Dims {
        let z = crate::zoom::get(cx);
        let size = window.viewport_size();
        let (vw, vh) = (f32::from(size.width) / z, f32::from(size.height) / z);
        let rail = (vw * 0.24).clamp(240., 340.);
        // The simulator's navigation, the game bar, the turn strip, the
        // seat's buttons and the gaps between rows; a line for an error or
        // a notice, kept so cards don't change size as they come and go;
        // and the lines that stay a while: a failure, the judge or coach
        // at work.
        let lines = [self.ai.failure.is_some(), self.assist_line_shows()];
        let extra = (1 + lines.iter().filter(|&&on| on).count()) as f32 * 26.;
        let chrome = 46. + 38. + 40. + 62. + 40. + extra;
        let top = if open_top { 0.8 } else { 0.42 };
        let h = ((vh - chrome) / (4. + 1.12 + top)).clamp(56., 200.);
        let w = (h / ratio()).floor();
        let panel = 172.;
        let stack = (w * 0.95 + 16.).floor();
        let table = (vw - rail - panel - stack - 40.).max(200.);
        Dims {
            w,
            h: w * ratio(),
            hand: (w * 1.12).floor(),
            top_hand: (w * top).floor(),
            pile: 42.,
            panel,
            stack,
            rail,
            table,
            narrow: table < 760.,
        }
    }

    fn life(&self, seat: usize, life: i32, mode: Mode, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let number = div()
            .id(("life", seat))
            .min_w(pt(38.))
            .text_center()
            .text_size(pt(22.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if life <= 0 { c.error } else { c.text })
            .child(life.to_string());
        if mode != Mode::Live {
            return row().child(number);
        }
        let step = |delta: i32| {
            button(
                cx,
                ("life-step", seat * 2 + usize::from(delta > 0)),
                if delta > 0 { "+" } else { "−" },
                false,
                move |v, cx| v.act(Action::Life { seat, delta }, cx),
            )
            .px_2()
        };
        row()
            .gap_1()
            .child(step(-1))
            .child(number.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.ask(Prompt::Life(seat), "", "A new total, or +3 / −2");
                cx.notify();
            })))
            .child(step(1))
    }

    /// Name, life, player counters and the three piles of one seat.
    #[allow(clippy::too_many_arguments)] // A seat's game, state and layout, and GPUI's window and context.
    fn player(
        &self,
        game: &Game,
        state: &State,
        seat: usize,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = theme::colors(cx);
        let side = &state.sides[seat];
        let p = &game.players[seat];
        let mut name = row().gap_1().child(div().font_weight(FontWeight::SEMIBOLD).child(p.name.clone()));
        if state.active == seat {
            name = name.child(div().text_color(c.text_accent).text_size(rems(0.7)).child("● turn"));
        }
        if state.priority == seat && state.loser.is_none() && mode != Mode::Closed {
            name = name.child(div().text_color(rgb(0xe5c07b)).text_size(rems(0.7)).child("▶ to act"));
        }
        if state.loser == Some(seat) {
            name = name.child(div().text_color(c.error).text_size(rems(0.7)).child("lost"));
        }
        let mut counters = row().gap_1();
        for (kind, n) in &side.counters {
            let (k1, k2) = (kind.clone(), kind.clone());
            counters = counters.child(note(format!("{kind} {n}"), cx));
            if mode == Mode::Live {
                counters = counters
                    .child(
                        button(cx, SharedString::from(format!("pc-down-{seat}-{kind}")), "−", false, move |v, cx| {
                            v.act(Action::PlayerCounter { seat, kind: k1.clone(), delta: -1 }, cx)
                        })
                        .px_1(),
                    )
                    .child(
                        button(cx, SharedString::from(format!("pc-up-{seat}-{kind}")), "+", false, move |v, cx| {
                            v.act(Action::PlayerCounter { seat, kind: k2.clone(), delta: 1 }, cx)
                        })
                        .px_1(),
                    );
            }
        }
        if mode == Mode::Live {
            counters = counters.child(
                button(cx, ("player-counter", seat), "Counter…", false, move |v, _| {
                    v.ask(Prompt::PlayerCounter(seat), "poison", "Kind, and a number if not 1: poison 2");
                    Ok(())
                })
                .px_1(),
            );
        }
        let piles = row()
            .gap_1()
            .items_start()
            .child(self.pile(game, state, seat, Zone::Library, d.pile, mode, window, cx))
            .child(self.pile(game, state, seat, Zone::Graveyard, d.pile, mode, window, cx))
            .child(self.pile(game, state, seat, Zone::Exile, d.pile, mode, window, cx));
        let hidden = side.hand.iter().filter(|&&id| !self.sees(&state.objects[id], mode)).count();
        stack()
            .gap_1()
            .w(px(d.panel))
            .flex_none()
            .p_2()
            .child(name)
            .child(self.life(seat, side.life, mode, cx))
            .child(counters)
            .child(piles)
            .when(hidden > 0, |el| el.child(note(format!("Hand {}", side.hand.len()), cx)))
    }

    /// The marker strip: turn, phase (click to move it), who acts, and
    /// the facts the rules hints know; once a concession ends the game,
    /// who won instead of who acts, and nothing to click.
    fn strip(&self, state: &State, game: &Game, mode: Mode, narrow: bool, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let who = |seat: usize| game.players.get(seat).map_or("?", |p| p.name.as_str());
        let mut strip = row()
            .flex_nowrap()
            .px_2()
            .py_1()
            .border_t_1()
            .border_b_1()
            .border_color(c.border_variant)
            .bg(c.panel_background)
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(format!("Turn {}", state.turn)));
        if let Some(result) = super::closing::result_line(game, state) {
            strip = strip.child(div().flex_none().text_color(c.text_accent).child(result));
        } else if mode == Mode::Closed {
            strip = strip.child(note("Closed without a result", cx).text_color(c.text_accent));
        } else if let Some(status) = self.opponent_status(narrow).filter(|_| mode == Mode::Live) {
            strip = strip.child(note(status, cx).text_color(c.text_accent));
        } else if !narrow {
            strip = strip.child(note(format!("{}’s turn   ·   {} to act", who(state.active), who(state.priority)), cx));
        }
        let mut phases = row().flex_nowrap().flex_none().gap_1();
        for (i, phase) in card::game::Phase::ALL.into_iter().enumerate() {
            let on = state.phase == phase;
            let label = match phase {
                card::game::Phase::Beginning if narrow => "Begin",
                card::game::Phase::Main2 if narrow => "Main 2",
                _ => phase.label(),
            };
            phases = phases.child(if mode == Mode::Live {
                button(cx, ("phase", i), label, on, move |v, cx| v.act(Action::Phase { phase }, cx))
                    .px_2()
                    .into_any_element()
            } else {
                ui_tag(label, on, cx).into_any_element()
            });
        }
        strip = strip.child(phases);
        for fact in self.facts(game, state, mode) {
            strip = strip.child(note(fact, cx));
        }
        if mode == Mode::Live {
            let mine = state.active == self.viewer;
            strip = strip
                .child(div().flex_1())
                .child(button(
                    cx,
                    "untap-draw",
                    "Untap, draw",
                    mine && state.phase == card::game::Phase::Beginning,
                    |v, cx| v.record(vec![Action::UntapAll, Action::Draw { count: 1 }], cx),
                ))
                .child(button(cx, "pass", if narrow { "Pass" } else { "Pass · Space" }, false, |v, cx| {
                    v.act(Action::Pass, cx)
                }))
                .child(button(
                    cx,
                    "end-turn",
                    if narrow { "End turn" } else { "End turn · Enter" },
                    false,
                    |v, cx| v.act(Action::Turn, cx),
                ));
        }
        strip
    }

    /// The table without its rail: both seats, the strip, the stack.
    pub(super) fn board(
        &self,
        game: &Game,
        state: &State,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        let me = self.viewer;
        let them = Game::opponent(me);
        let open_top = (mode == Mode::Replay && self.full_replay()) || (self.show_both && self.two_humans());
        let top_width = if open_top { d.top_hand } else { d.top_hand.min(d.w * 0.5) };
        let top_rows = self.battlefield(game, state, them, true, d, mode, window, cx);
        let bottom_rows = self.battlefield(game, state, me, false, d, mode, window, cx);
        let top = div().flex().flex_row().child(self.player(game, state, them, d, mode, window, cx)).child(
            stack()
                .gap_0p5()
                .flex_1()
                .child(self.hand(game, state, them, top_width, d, mode, window, cx))
                .children(top_rows),
        );
        let bottom = div().flex().flex_row().child(self.player(game, state, me, d, mode, window, cx)).child(
            stack()
                .gap_0p5()
                .flex_1()
                .children(bottom_rows)
                .child(div().h(px(2.)).bg(c.border_variant))
                .child(self.hand(game, state, me, d.hand, d, mode, window, cx)),
        );
        let seats = stack()
            .gap_0()
            .flex_1()
            .min_w_0()
            .child(top)
            .child(self.strip(state, game, mode, d.narrow, cx))
            .child(div().flex_1())
            .child(bottom);
        let mut area = div()
            .id("board")
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(seats)
            .child(self.stack_column(game, state, d, mode, window, cx));
        if let Some(browser) = self.browser(game, state, d, mode, window, cx) {
            area = area.child(browser);
        }
        if self.covered && mode == Mode::Live {
            let name = game.players[self.viewer].name.clone();
            area = area.child(
                div()
                    .id("cover")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(c.editor_background)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .cursor_pointer()
                    .child(heading(format!("Pass the keyboard to {name}.")))
                    .child(note("Click to continue.", cx))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.covered = false;
                        cx.notify();
                    })),
            );
        }
        area
    }

    /// The card under the pointer (or last clicked), large, with its text:
    /// the rail's top, a fixed height above the log. The card stays put
    /// and its text scrolls in its own area under it, so a long rules text
    /// never runs into the log.
    pub(super) fn inspector(
        &self,
        game: &Game,
        state: &State,
        d: &Dims,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        let z = crate::zoom::get(cx);
        let size = window.viewport_size();
        let tall = (f32::from(size.height) / z * 0.36).max(180.);
        let width = (d.rail - 24.).min(tall / ratio()).min(240.);
        let height = width * ratio() + 160.;
        let shown = self
            .hover
            .or(self.focus)
            .filter(|&id| state.object(id).is_ok_and(|o| self.sees(o, mode)) && state.card(game, id).is_some());
        let el = stack()
            .id("inspector")
            .gap_0()
            .h(px(height))
            .flex_none()
            .overflow_hidden()
            .border_b_1()
            .border_color(c.border_variant);
        let Some(id) = shown else {
            return el
                .p_3()
                .gap_1()
                .justify_center()
                .items_center()
                .child(note("Hover over a card to see it here.", cx))
                .when(mode == Mode::Live, |el| {
                    el.child(note("Click to select · Shift-click for more · Double-click to play", cx))
                        .child(note("Right-click a card, a pile or a log entry for the rest", cx))
                });
        };
        let o = &state.objects[id];
        let card = self.shown_card(game, state, id).expect("checked above");
        let side = o.side.min(card.sides().saturating_sub(1));
        let image = crate::card_image::view_side(
            card,
            self.card_set_of(&o.card),
            self.card_root_of(&o.card),
            px(width),
            side,
            format!("game-inspect-{id}-{side}"),
            window,
            cx,
        );
        let who = |seat: usize| game.players.get(seat).map_or("?", |p| p.name.as_str()).to_owned();
        let mut facts = format!("Owner: {}", who(o.owner));
        if o.controller != o.owner && matches!(o.zone, Some(Zone::Battlefield | Zone::Stack)) {
            facts.push_str(&format!(", controlled by {}", who(o.controller)));
        }
        if let Some(zone) = o.zone {
            facts.push_str(&format!("   ·   {}", zone.label()));
        }
        if o.token {
            facts.push_str("   ·   token");
        }
        if o.tapped && o.zone == Some(Zone::Battlefield) {
            facts.push_str("   ·   tapped");
        }
        if o.face_down {
            facts.push_str("   ·   face down");
        }
        let mut text = stack().gap_1().child(heading(self.name(card))).child(note(facts, cx));
        let counters: Vec<String> = o.counters.iter().map(|(kind, n)| format!("{kind} × {n}")).collect();
        if !counters.is_empty() {
            text = text.child(note(format!("Counters: {}", counters.join(", ")), cx).text_color(rgb(0x98c379)));
        }
        if !o.note.is_empty() {
            text = text.child(note(format!("Note: {}", o.note), cx).text_color(rgb(0xe5c07b)));
        }
        if let Some(host) = o.attached.filter(|&h| state.object(h).is_ok_and(|h| h.zone == Some(Zone::Battlefield))) {
            let name = state.card(game, host).map_or_else(|| "a card".to_owned(), |c| self.name(c));
            text = text.child(note(format!("Attached to {name}"), cx));
        }
        for (types, rules) in inspector_text(card, self.card_set_of(&o.card)) {
            text = text.child(note(types, cx)).child(div().text_size(theme::TEXT_UI_SM_SIZE).child(rules));
        }
        el.child(div().flex().flex_none().justify_center().pt_3().px_3().pb_1().child(image))
            .child(div().id("inspector-text").flex_1().min_h_0().overflow_y_scroll().px_3().pb_3().child(text))
    }

    /// The game's own bar: back to all games, table or replay, the view.
    pub(super) fn game_bar(&self, game: &Game, narrow: bool, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let names = game.players.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" vs ");
        let mut bar = row()
            .flex_nowrap()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(c.border_variant)
            .child(button(cx, "all-games", "← Games", false, |v, _| {
                v.show_home();
                Ok(())
            }))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(names))
            .child(button(cx, "to-table", "Table", self.page == Page::Table, |v, cx| {
                v.page = Page::Table;
                v.clear_table();
                v.drive(cx);
                Ok(())
            }))
            .child(button(cx, "to-replay", "Replay", self.page == Page::Replay, |v, _| {
                v.show_replay(None);
                Ok(())
            }));
        if self.page == Page::Table {
            if self.two_humans() {
                bar = bar
                    .child(button(
                        cx,
                        "flip",
                        if narrow { "Turn · Tab" } else { "Turn the table · Tab" },
                        false,
                        |v, _| {
                            v.flip();
                            Ok(())
                        },
                    ))
                    .child(button(
                        cx,
                        "hide-hands",
                        if narrow { "Hide hands" } else { "Hide hands when turning" },
                        self.hide_hands,
                        |v, _| {
                            v.hide_hands = !v.hide_hands;
                            v.save_prefs();
                            Ok(())
                        },
                    ))
                    .child(button(
                        cx,
                        "show-both",
                        if narrow { "Both hands" } else { "Show both hands" },
                        self.show_both,
                        |v, _| {
                            v.show_both = !v.show_both;
                            v.save_prefs();
                            Ok(())
                        },
                    ));
            }
            if game.players.iter().any(|p| p.control != Control::Human) {
                bar = bar.child(button(
                    cx,
                    "reasoning",
                    if narrow { "Reasoning" } else { "Show bot reasoning" },
                    self.reasoning,
                    |v, _| {
                        v.reasoning = !v.reasoning;
                        Ok(())
                    },
                ));
            }
            if let Some(review) = self.review_button(game, cx) {
                bar = bar.child(review);
            }
            if game.closed {
                let id = game.id.clone();
                bar = bar.child(button(cx, "reopen-game", "Reopen", true, move |v, cx| v.reopen_game(&id, cx)));
            } else {
                for control in self.ai_controls(narrow, cx) {
                    bar = bar.child(control);
                }
                bar = bar.child(button(
                    cx,
                    "undo",
                    if narrow { "Undo".to_owned() } else { format!("Undo · {}", crate::keys::label("secondary-z")) },
                    false,
                    |v, cx| v.undo(cx),
                ));
                if Self::can_close(game) {
                    let id = game.id.clone();
                    bar = bar.child(button(cx, "close-game", "Close", false, move |v, cx| v.close_game(&id, cx)));
                }
            }
        }
        if self.busy && self.llm_seat().is_none() {
            bar = bar.child(note("The bot is playing…", cx));
        }
        bar
    }

    pub(super) fn table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(game) = self.game.clone() else { return div() };
        let state = self.state.clone();
        let open_top = self.show_both && self.two_humans();
        let d = self.dims(open_top, window, cx);
        let c = theme::colors(cx);
        let mut main = stack().gap_0().flex_1().min_w_0().h_full().child(self.game_bar(&game, d.narrow, cx));
        if let Some(failure) = self.failure_row(cx) {
            main = main.child(failure);
        }
        if let Some(error) = &self.error {
            let line = pages::row().px_3().child(div().text_color(c.error).child(error.clone()));
            // Its file gone: kept as it is here, as a new game.
            main = main.child(line.when(self.gone, |line| {
                line.child(pages::button(cx, "save-as-new", "Save as a new game", false, |v, cx| v.save_as_new(cx)))
            }));
        } else if !self.notice.is_empty() {
            main = main.child(div().px_3().text_color(c.text_accent).child(self.notice.clone()));
        } else if let Some(why) = self.frozen_note() {
            main = main.child(div().px_3().truncate().text_color(c.text_muted).child(why));
        }
        if let Some(line) = self.assist_line(cx) {
            main = main.child(line.px_3());
        }
        let mode = self.table_mode();
        let board = self.board(&game, &state, &d, mode, window, cx);
        main = main.child(board.children(self.review_panel(&game, &d, cx)));
        if let Some(prompt) = self.prompt_row(&game, cx) {
            main = main.child(prompt);
        }
        main = main.child(self.seat_bar(d.narrow, cx));
        let rail = stack()
            .gap_0()
            .w(px(d.rail))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .when(self.covered, |el| el.child(note("The log waits for the next player.", cx).p_3()))
            .when(!self.covered, |el| {
                el.child(self.inspector(&game, &state, &d, mode, window, cx)).child(self.log_panel(&game, cx))
            });
        div().flex().flex_row().size_full().min_h_0().child(main).child(rail)
    }

    /// What `card::game::rules::facts` knows that a person may forget:
    /// lands played this turn, a seat that has lost by the rules.
    pub(super) fn facts(&self, game: &Game, state: &State, mode: Mode) -> Vec<String> {
        let facts = if mode == Mode::Replay { &self.replay_facts } else { &self.facts };
        let mut lines = vec![];
        match facts.lands_played {
            0 => {}
            1 => lines.push("1 land played".to_owned()),
            n => lines.push(format!("{n} lands played")),
        }
        if state.loser.is_none() {
            for (seat, why) in facts.should_lose.iter().enumerate() {
                if let Some(why) = why {
                    let name = game.players.get(seat).map_or("?", |p| p.name.as_str());
                    lines.push(format!("{name} should lose: {why}"));
                }
            }
        }
        lines
    }
}

/// A marker that can't be clicked (replay).
fn ui_tag(label: &str, on: bool, cx: &App) -> Div {
    let c = theme::colors(cx);
    div()
        .px_2()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .border_color(if on { c.border_focused } else { c.border_variant })
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if on { c.text_accent } else { c.text_muted })
        .child(label.to_owned())
}
