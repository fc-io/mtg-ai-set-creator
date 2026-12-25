//! Keys and buttons: what a person does to the selected cards and for
//! their seat, and the one-line prompt some of it needs (life, counters,
//! notes, tokens, how many to look at). Every one is a plain log entry.
use super::{pages::*, *};
use card::game::Place;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

/// The keys for the selected cards, as the platform writes them.
fn selection_keys() -> String {
    let key = crate::keys::label;
    format!(
        "T tap · G graveyard · X exile · H hand · B battlefield · S stack · {} library bottom · \
         +/− counter ({} −1/−1) · F flip · N note · A attack ({} no tap) · K block · R reveal · Esc",
        key("shift-l"),
        key("alt--"),
        key("shift-a"),
    )
}

/// The table's key context, around the whole game view.
pub(super) const CONTEXT: &str = "GameTable";

actions!(game_table, [TurnTable]);

/// Tab turns the table, ahead of the window's move to the next field;
/// in the chat box or the prompt it still moves focus.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("tab", TurnTable, Some(CONTEXT))]);
}

/// "17" sets a total; "+3" and "-2" change it.
pub(super) fn life_delta(text: &str, life: i32) -> Result<i32> {
    let text = text.trim().replace('−', "-");
    let n: i32 = text.trim_start_matches('+').parse().map_err(|_| anyhow!("Type a number, such as 17 or −3."))?;
    Ok(if text.starts_with(['+', '-']) { n } else { n - life })
}

/// "poison", "poison 2", "+1/+1 -1".
pub(super) fn kind_and_count(text: &str) -> Result<(String, i32)> {
    let text = text.trim().replace('−', "-");
    let (kind, n) = match text.rsplit_once(' ') {
        Some((kind, n)) if n.parse::<i32>().is_ok() => (kind.trim().to_owned(), n.parse().unwrap_or(1)),
        _ => (text.clone(), 1),
    };
    ensure!(!kind.is_empty(), "Name the counter, such as poison.");
    Ok((kind, n))
}

/// "Goblin, Token Creature — Goblin, 1/1".
pub(super) fn token_card(text: &str) -> Result<card::Card> {
    let mut parts = text.split(',').map(str::trim);
    let name = parts.next().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("Name the token."))?;
    let types = parts.next().filter(|s| !s.is_empty()).unwrap_or("Token Creature");
    let (power, toughness) = match parts.next().and_then(|pt| pt.split_once('/')) {
        Some((p, t)) => (Some(p.trim().to_owned()), Some(t.trim().to_owned())),
        None => (None, None),
    };
    Ok(card::Card { type_line: Some(types.to_owned()), power, toughness, ..card::Card::named(name) })
}

impl GameView {
    pub(super) fn turn_table(&mut self, _: &TurnTable, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keys.is_focused(window) || self.page != Page::Table {
            cx.propagate();
            return;
        }
        self.table_key("tab", None, Modifiers::default(), cx);
        cx.notify();
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keys.is_focused(window) {
            return;
        }
        let k = &e.keystroke;
        let handled = match self.page {
            Page::Table => self.table_key(&k.key, k.key_char.as_deref(), k.modifiers, cx),
            Page::Replay => self.replay_key(&k.key, cx),
            Page::Home | Page::Stats => false,
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// A key at the table; `true` if it meant something here.
    pub(crate) fn table_key(&mut self, key: &str, typed: Option<&str>, m: Modifiers, cx: &mut Context<Self>) -> bool {
        if self.game.is_none() {
            return false;
        }
        if m.platform || m.control {
            if key == "z" && !m.shift {
                self.run(cx, |v, cx| v.undo(cx));
                return true;
            }
            return false;
        }
        if self.covered {
            if matches!(key, "space" | "enter") {
                self.covered = false;
            }
            return true;
        }
        if (self.closed() || self.over()) && !matches!(key, "escape" | "tab") {
            // A closed or finished game's table only looks (Undo above
            // takes a concession back).
            return false;
        }
        let shift = m.shift;
        let minus = matches!(key, "-" | "−") || typed == Some("−");
        let plus = key == "+" || typed == Some("+") || (key == "=" && shift);
        match key {
            "escape" => {
                self.selected.clear();
                self.blocker = None;
                self.attaching = None;
                self.review_open = false;
                self.prompt = None;
                self.browse = None;
                self.notice.clear();
            }
            "tab" => self.flip(),
            "space" => self.run(cx, |v, cx| v.act(Action::Pass, cx)),
            "enter" | "e" => self.run(cx, |v, cx| v.act(Action::Turn, cx)),
            "d" => self.run(cx, |v, cx| v.act(Action::Draw { count: 1 }, cx)),
            "u" => self.run(cx, |v, cx| v.act(Action::UntapAll, cx)),
            "m" => self.run(cx, |v, cx| v.act(Action::Mulligan, cx)),
            "t" => self.run(cx, |v, cx| v.tap_selected(cx)),
            "g" => self.run(cx, |v, cx| v.move_selected(Zone::Graveyard, Place::Top, cx)),
            "x" => self.run(cx, |v, cx| v.move_selected(Zone::Exile, Place::Top, cx)),
            "h" => self.run(cx, |v, cx| v.move_selected(Zone::Hand, Place::Top, cx)),
            "b" => self.run(cx, |v, cx| v.move_selected(Zone::Battlefield, Place::Top, cx)),
            "s" => self.run(cx, |v, cx| v.move_selected(Zone::Stack, Place::Top, cx)),
            "l" => {
                let place = if shift { Place::Bottom } else { Place::Top };
                self.run(cx, |v, cx| v.move_selected(Zone::Library, place, cx));
            }
            "f" => self.run(cx, |v, cx| v.face_selected(cx)),
            "r" => self.run(cx, |v, cx| {
                let ids = v.selection()?;
                v.act(Action::Reveal { ids }, cx)
            }),
            "a" => self.run(cx, |v, cx| v.attack(!shift, cx)),
            "k" => self.run(cx, |v, _| v.start_block()),
            "n" => self.run(cx, |v, _| {
                let id = *v.selection()?.last().context("Select a card first.")?;
                let note = v.note_to_edit(id)?;
                v.ask(Prompt::Note(id), &note, "A note on the card: +2/+2 until end of turn");
                Ok(())
            }),
            _ if plus || minus => {
                let kind = if m.alt { "-1/-1" } else { "+1/+1" };
                let delta = if plus { 1 } else { -1 };
                self.run(cx, |v, cx| v.counter(kind, delta, cx));
            }
            _ => return false,
        }
        true
    }

    /// The selected cards still in the game, at least one.
    pub(crate) fn selection(&self) -> Result<Vec<Id>> {
        let ids: Vec<Id> = self.selected.iter().copied().filter(|&id| self.state.object(id).is_ok()).collect();
        ensure!(!ids.is_empty(), "Select a card first.");
        Ok(ids)
    }

    fn permanents(&self) -> Result<Vec<Id>> {
        let ids: Vec<Id> = self
            .selection()?
            .into_iter()
            .filter(|&id| self.state.objects[id].zone == Some(Zone::Battlefield))
            .collect();
        ensure!(!ids.is_empty(), "Select a permanent first.");
        Ok(ids)
    }

    pub(crate) fn tap_selected(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let ids = self.permanents()?;
        let untapped: Vec<Id> = ids.iter().copied().filter(|&id| !self.state.objects[id].tapped).collect();
        if untapped.is_empty() {
            self.act(Action::Untap { ids }, cx)
        } else {
            self.act(Action::Tap { ids: untapped }, cx)
        }
    }

    pub(crate) fn move_selected(&mut self, to: Zone, place: Place, cx: &mut Context<Self>) -> Result<()> {
        let ids: Vec<Id> = self
            .selection()?
            .into_iter()
            .filter(|&id| to == Zone::Library || self.state.objects[id].zone != Some(to))
            .collect();
        ensure!(!ids.is_empty(), "Already there.");
        self.act(Action::Move { ids, to, place, face_down: false, controller: None }, cx)?;
        self.selected.clear();
        Ok(())
    }

    pub(crate) fn counter(&mut self, kind: &str, delta: i32, cx: &mut Context<Self>) -> Result<()> {
        let ids = self.selection()?;
        let actions = ids.into_iter().map(|id| Action::Counter { id, kind: kind.to_owned(), delta }).collect();
        self.record(actions, cx)
    }

    /// A double-faced card turns to its other side; any other turns face
    /// down or up.
    pub(crate) fn face_selected(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("Open a game first.")?;
        let mut actions = vec![];
        for id in self.selection()? {
            let o = &self.state.objects[id];
            let sides = self.state.card(game, id).map_or(1, card::Card::sides);
            actions.push(if sides > 1 && !o.face_down {
                Action::Face { id, down: false, side: (o.side + 1) % sides }
            } else {
                Action::Face { id, down: !o.face_down, side: o.side }
            });
        }
        self.record(actions, cx)
    }

    /// Declare the selected creatures as attackers, tapping them unless
    /// `tap` is off (vigilance).
    pub(crate) fn attack(&mut self, tap: bool, cx: &mut Context<Self>) -> Result<()> {
        let ids = self.permanents()?;
        let mut actions = vec![Action::Attack { ids: ids.clone() }];
        let untapped: Vec<Id> = ids.into_iter().filter(|&id| !self.state.objects[id].tapped).collect();
        if tap && !untapped.is_empty() {
            actions.push(Action::Tap { ids: untapped });
        }
        self.record(actions, cx)
    }

    pub(super) fn start_block(&mut self) -> Result<()> {
        let ids = self.permanents()?;
        ensure!(ids.len() == 1, "Select one blocker, then click the attacker.");
        self.blocker = Some(ids[0]);
        self.notice = "Now click the attacker it blocks.".into();
        Ok(())
    }

    /// Open the prompt line with a starting value.
    pub(super) fn ask(&mut self, prompt: Prompt, value: &str, placeholder: &str) {
        self.prompt = Some(prompt);
        self.pending = Some((value.to_owned(), placeholder.to_owned()));
        self.focus_prompt = true;
    }

    fn close_prompt(&mut self) {
        self.prompt = None;
        self.wants_focus = true;
    }

    pub(super) fn submit_prompt(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompt.clone() else { return };
        let text = self.input.as_ref().map(|i| i.read(cx).value().trim().to_owned()).unwrap_or_default();
        self.run(cx, |v, cx| v.answer(prompt, &text, cx));
        if self.error.is_none() {
            self.close_prompt();
        }
    }

    pub(crate) fn answer(&mut self, prompt: Prompt, text: &str, cx: &mut Context<Self>) -> Result<()> {
        match prompt {
            Prompt::Life(seat) => {
                let delta = life_delta(text, self.state.sides[seat].life)?;
                self.act(Action::Life { seat, delta }, cx)
            }
            Prompt::PlayerCounter(seat) => {
                let (kind, delta) = kind_and_count(text)?;
                self.act(Action::PlayerCounter { seat, kind, delta }, cx)
            }
            Prompt::Counter(ids) => {
                let (kind, delta) = kind_and_count(text)?;
                self.record(ids.into_iter().map(|id| Action::Counter { id, kind: kind.clone(), delta }).collect(), cx)
            }
            Prompt::Note(id) => {
                // The card may have gone out of sight since the prompt opened.
                self.note_to_edit(id)?;
                self.act(Action::Note { id, text: text.to_owned() }, cx)
            }
            Prompt::Token => {
                self.act(Action::Token { stem: None, card: Some(Box::new(token_card(text)?)), count: 1 }, cx)
            }
            Prompt::Look(seat) => {
                let count: usize = text.parse().map_err(|_| anyhow!("How many cards?"))?;
                self.act(Action::Look { seat, count }, cx)?;
                self.browse = Some((seat, Zone::Library));
                Ok(())
            }
            Prompt::Concede => self.act(Action::Concede, cx),
        }
    }

    /// The prompt line over the seat's buttons.
    pub(super) fn prompt_row(&self, game: &Game, cx: &Context<Self>) -> Option<Div> {
        let prompt = self.prompt.as_ref()?;
        let c = theme::colors(cx);
        let label = match prompt {
            Prompt::Life(seat) => format!("{}’s life", game.players[*seat].name),
            Prompt::PlayerCounter(seat) => format!("Counter on {}", game.players[*seat].name),
            Prompt::Counter(ids) => format!(
                "Counter on {}",
                if ids.len() == 1 { "the card".into() } else { format!("{} cards", ids.len()) }
            ),
            Prompt::Note(_) => "Note".into(),
            Prompt::Token => "Create a token".into(),
            Prompt::Look(_) => "Look at the top".into(),
            Prompt::Concede => "Concede this game?".into(),
        };
        let mut el = row()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(c.border_variant)
            .bg(c.panel_background)
            .child(heading(label));
        if *prompt == Prompt::Concede {
            return Some(
                el.child(button(cx, "concede-yes", "Concede", true, |v, cx| {
                    v.answer(Prompt::Concede, "", cx)?;
                    v.close_prompt();
                    Ok(())
                }))
                .child(button(cx, "concede-no", "Keep playing", false, |v, _| {
                    v.close_prompt();
                    Ok(())
                })),
            );
        }
        if *prompt == Prompt::Token {
            for (i, (stem, card)) in game.cards.iter().filter(|(_, c)| setup::is_token(c)).enumerate() {
                let stem = stem.clone();
                el = el.child(button(cx, ("token", i), self.name(card), false, move |v, cx| {
                    v.act(Action::Token { stem: Some(stem.clone()), card: None, count: 1 }, cx)?;
                    v.close_prompt();
                    Ok(())
                }));
            }
            el = el.child(note("or make one up:", cx));
        }
        if let Some(input) = &self.input {
            el = el.child(div().w(pt(260.)).child(Input::new(input)));
        }
        Some(
            el.child(button(cx, "prompt-ok", "OK · Enter", true, |v, _| {
                v.wants_submit = true;
                Ok(())
            }))
            .child(button(cx, "prompt-cancel", "Cancel", false, |v, _| {
                v.close_prompt();
                Ok(())
            })),
        )
    }

    /// The viewer's seat: draw, untap, shuffle and the rest.
    pub(super) fn seat_bar(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        if let Some(game) = self.game.as_ref().filter(|g| g.closed) {
            let id = game.id.clone();
            return row()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(c.border_variant)
                .child(note("Closed without a result. Reopen it to play on, exactly where it stopped.", cx))
                .child(button(cx, "reopen-seat", "Reopen", true, move |v, cx| v.reopen_game(&id, cx)));
        }
        if let Some(result) =
            self.game.as_ref().filter(|_| self.over()).and_then(|g| closing::result_line(g, &self.state))
        {
            // A finished game: nothing to play, the way back and on.
            return row()
                .gap_1()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(c.border_variant)
                .child(note(format!("{result}. Undo takes the concession back and play goes on."), cx))
                .child(div().flex_1())
                .child(button(cx, "over-statistics", "Statistics", false, |v, _| {
                    v.show_stats();
                    Ok(())
                }));
        }
        let mut bar = row()
            .gap_1()
            .px_3()
            .py_1p5()
            .border_t_1()
            .border_color(c.border_variant)
            .child(button(cx, "draw", if narrow { "Draw" } else { "Draw · D" }, false, |v, cx| {
                v.act(Action::Draw { count: 1 }, cx)
            }))
            .child(button(cx, "untap-all", if narrow { "Untap all" } else { "Untap all · U" }, false, |v, cx| {
                v.act(Action::UntapAll, cx)
            }))
            // A narrow window keeps these to M and the library's menu.
            .when(!narrow, |bar| {
                bar.child(button(cx, "mulligan", "Mulligan · M", false, |v, cx| v.act(Action::Mulligan, cx)))
                    .child(button(cx, "shuffle", "Shuffle", false, |v, cx| v.act(Action::Shuffle, cx)))
            })
            .child(button(cx, "look", if narrow { "Look…" } else { "Look at top…" }, false, |v, _| {
                v.ask(Prompt::Look(v.viewer), "3", "How many cards");
                Ok(())
            }))
            .child(button(cx, "d6", "d6", false, |v, cx| v.act(Action::Roll { sides: 6 }, cx)))
            .child(button(cx, "d20", "d20", false, |v, cx| v.act(Action::Roll { sides: 20 }, cx)))
            .child(button(cx, "coin", "Coin", false, |v, cx| v.act(Action::Roll { sides: 2 }, cx)))
            .child(button(cx, "token", if narrow { "Token…" } else { "Create token…" }, false, |v, _| {
                v.ask(Prompt::Token, "", "Name, type line, power/toughness");
                Ok(())
            }));
        if !self.selected.is_empty() {
            bar = bar.child(button(cx, "counter", "Counter…", false, |v, _| {
                let ids = v.selection()?;
                v.ask(Prompt::Counter(ids), "+1/+1", "Kind, and a number if not 1: loyalty 3");
                Ok(())
            }));
        }
        bar = bar.child(div().flex_1()).child(self.coach_button(narrow, cx)).child(button(
            cx,
            "concede",
            "Concede",
            false,
            |v, _| {
                v.ask(Prompt::Concede, "", "");
                Ok(())
            },
        ));
        let hint = if self.selected.is_empty() {
            "Click a card to select it · Drag cards between zones · Double-click to play, resolve or tap".to_owned()
        } else {
            format!("{} selected: {}", self.selected.len(), selection_keys())
        };
        stack().gap_0().child(bar).child(note(hint, cx).px_3().pb_1())
    }
}
