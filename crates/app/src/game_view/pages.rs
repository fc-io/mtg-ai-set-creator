//! The Games page: saved games, and a new game's decks and players.
//! The small layout helpers are Play Mode's.
use super::*;
use crate::ui;
use gpui_kit::prelude::FluentBuilder as _;

/// New Game's button, able or grayed out.
pub(super) const START: &str = "Start game →";

pub(super) fn button(
    cx: &Context<GameView>,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    action: impl Fn(&mut GameView, &mut Context<GameView>) -> Result<()> + 'static,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let el = ui::small_button(id, label, cx).py_1().px_3();
    let el = if active {
        el.text_color(colors.text_accent).border_color(colors.border_focused).bg(colors.ghost_element_selected)
    } else {
        el
    };
    el.on_click(cx.listener(move |v, _, _, cx| {
        cx.stop_propagation();
        v.run(cx, |v, cx| action(v, cx));
    }))
}

/// A button that does nothing, for a choice that isn't there yet.
pub(super) fn disabled(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    ui::small_button(id, label, cx).py_1().px_3().cursor_default().text_color(colors.text_placeholder)
}

pub(super) fn row() -> Div {
    div().flex().flex_row().flex_wrap().gap_2().items_center()
}

pub(super) fn stack() -> Div {
    div().flex().flex_col().gap_2().min_w_0()
}

pub(super) fn panel(cx: &App) -> Div {
    let c = theme::colors(cx);
    stack().rounded(pt(7.)).border_1().border_color(c.border).bg(c.panel_background).p_3()
}

pub(super) fn note(s: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(s.into())
}

pub(super) fn heading(s: impl Into<SharedString>) -> Div {
    div().text_size(pt(16.)).font_weight(FontWeight::SEMIBOLD).child(s.into())
}

pub(super) fn stamp(id: &str) -> String {
    id.split('-')
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(chrono::DateTime::from_timestamp_micros)
        .map(|d| d.with_timezone(&chrono::Local).format("%b %e, %Y  %H:%M").to_string())
        .unwrap_or_else(|| id.to_string())
}

/// What New Game says when no person plays: the bots stop and wait.
pub(super) fn bots_only(setup: &Setup) -> Option<String> {
    (!setup.who.iter().any(|w| matches!(w, Who::You | Who::Person))).then(|| {
        format!(
            "Nobody but bots at this table: they stop every {} moves and wait for Resume, so they never spend requests on their own for long.",
            super::llm::MAX_MOVES
        )
    })
}

/// The reviews a saved game's row shows: none while the game is on.
pub(super) fn listed_reviews<'a>(game: &'a Game, state: Option<&State>) -> &'a [card::game::Review] {
    state.map_or(&[], |state| game.visible_reviews(state))
}

/// "Ann vs Bo · Turn 4 · Bo won", the players as they show
/// ([`shown_names`]: `me` is the person's first name).
pub(super) fn summary(game: &Game, me: Option<&str>) -> String {
    summary_of(game, game.state().ok().as_ref(), me)
}

/// [`summary`] of `game` at `state`, its table (`None`: it doesn't replay).
pub(super) fn summary_of(game: &Game, state: Option<&State>, me: Option<&str>) -> String {
    let players = shown_names(game, me);
    let names = match &game.custom_name {
        Some(name) => format!("{name}   ·   {players}"),
        None => players,
    };
    let Some(state) = state else { return format!("{names}   ·   can't be replayed") };
    let status = match state.loser {
        Some(loser) => format!("{} won", old_names::shown_name(game, Game::opponent(loser), me)),
        None if game.closed => "Closed without a result".to_owned(),
        None => "In progress".to_owned(),
    };
    format!("{names}   ·   Turn {}   ·   {status}", state.turn)
}

impl GameView {
    fn rename_button(&self, cx: &Context<Self>, key: (&'static str, usize), id: String) -> Stateful<Div> {
        button(cx, key, "Rename…", false, move |_, cx| {
            cx.emit(RenameGame(id.clone()));
            Ok(())
        })
        .debug_selector(move || format!("{}-game-{}", key.0, key.1))
    }

    /// The Games page's subtitle: the set's name, or "Constructed" for the
    /// Play library's games.
    pub(crate) fn games_title(&self) -> String {
        if self.library.is_some() { "Constructed".to_owned() } else { self.set.name.clone() }
    }

    /// Where a new game and its log are saved, for New Game.
    pub(crate) fn saved_where(&self) -> &'static str {
        if self.library.is_some() {
            "Decks and the log are saved in the Play library."
        } else {
            "Decks and the log are saved to games/ in the set repository."
        }
    }

    /// What an LLM opponent costs, before Start.
    fn cost_note(&self, cx: &Context<Self>) -> Div {
        use card::game::bot;
        panel(cx)
            .gap_1()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("What the LLM opponent costs"))
            .child(note(bot::cost_note(), cx))
            .child(note(
                "A game is many moves, so expect dozens of requests. A saved game reopens paused, Pause stops it \
                 at any time, and a move interrupted waits for Resume.",
                cx,
            ))
            .child(note("Provider limits and charges may apply.", cx))
    }

    fn who_label(who: Who) -> &'static str {
        match who {
            Who::You => "You",
            Who::Person => "Another person",
            Who::Local => "Non-LLM bot",
            Who::Llm => "LLM bot",
        }
    }

    /// Whether New Game shows the LLM bot's model beside `seat`: only
    /// when the LLM bot plays it.
    pub(super) fn shows_model(&self, seat: usize) -> bool {
        self.setup.who[seat] == Who::Llm
    }

    fn seat_setup(&self, seat: usize, cx: &Context<Self>) -> Div {
        let mut who = row().gap_1().child(div().w(pt(74.)).child("Played by"));
        for (i, choice) in [Who::You, Who::Person, Who::Local].into_iter().enumerate() {
            who = who.child(button(
                cx,
                ("who", seat * 10 + i),
                Self::who_label(choice),
                self.setup.who[seat] == choice,
                move |v, _| {
                    v.setup.who[seat] = choice;
                    Ok(())
                },
            ));
        }
        let model = self.bot_model.clone().or_else(|| self.llm_model());
        who = match model {
            Some(model) => {
                let who = who.child(button(
                    cx,
                    ("who", seat * 10 + 3),
                    Self::who_label(Who::Llm),
                    self.setup.who[seat] == Who::Llm,
                    move |v, _| {
                        v.setup.who[seat] = Who::Llm;
                        Ok(())
                    },
                ));
                // The model the LLM bot plays, as the draft's bots pick it:
                // only beside a seat the LLM bot plays.
                match crate::draft_view::bots::choice_for_label(&model) {
                    _ if !self.shows_model(seat) => who,
                    Some(current) => {
                        let this = cx.entity().downgrade();
                        who.child(crate::draft_view::model_menu("game-model", &current, move |choice, cx| {
                            this.update(cx, |v, cx| {
                                v.bot_model = Some(choice.label(None));
                                v.setup.who[seat] = Who::Llm;
                                cx.notify();
                            })
                            .ok();
                        }))
                    }
                    None => who.child(note(model, cx)),
                }
            }
            None => who.child(crate::draft_view::unavailable(
                ("who-llm", seat),
                Self::who_label(Who::Llm),
                super::blocked::NO_LLM,
                cx,
            )),
        };
        if self.library.is_some() {
            let decks = self.saved_deck_choices(seat, cx);
            return self.seat_panel(seat, who, decks, cx);
        }
        let mut decks = stack().gap_1().child(button(
            cx,
            ("deck-quick", seat),
            "Quick random deck",
            self.setup.decks[seat] == DeckChoice::Quick,
            move |v, _| {
                v.setup.decks[seat] = DeckChoice::Quick;
                Ok(())
            },
        ));
        let mut shown = 0;
        for (i, b) in self.builds.iter().enumerate() {
            if self.setup.only.as_ref().is_some_and(|only| *only != b.draft) {
                continue;
            }
            shown += 1;
            let choice = DeckChoice::Build { draft: b.draft.clone(), seat: b.seat };
            let active = self.setup.decks[seat] == choice;
            decks = decks.child(button(cx, ("deck", seat * 10_000 + i), b.label.clone(), active, move |v, _| {
                v.setup.decks[seat] = choice.clone();
                Ok(())
            }));
        }
        if shown == 0 && self.setup.only.is_none() {
            decks = decks.child(note("Finish a draft and save a build to play its deck here.", cx));
        }
        self.seat_panel(seat, who, decks, cx)
    }

    /// A seat of the New Game page: who plays it, under what name, and
    /// with which deck.
    fn seat_panel(&self, seat: usize, who: Div, decks: Div, cx: &Context<Self>) -> Div {
        let mut name = row().gap_1().child(div().w(pt(74.)).child("Name"));
        if let Some(input) = self.name_inputs.get(seat) {
            name = name.child(div().w(pt(220.)).child(gpui_kit::component::input::Input::new(input)));
        }
        panel(cx)
            .flex_1()
            .min_w(pt(320.))
            .child(heading(format!("Seat {}", seat + 1)))
            .child(who)
            .child(name)
            .child(div().id(("decks", seat)).max_h(pt(220.)).overflow_y_scroll().child(decks))
    }

    pub(super) fn home(&self, cx: &Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let mut page = stack().gap_3().p_4().child(ui::page_heading("Games", self.games_title(), cx).child(note(
            "A table that plays like paper Magic: nothing is refused, everything is logged and can be taken back.",
            cx,
        )));
        if let Some(error) = &self.error {
            page = page.child(div().text_color(colors.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            page = page.child(self.notice_row(cx));
            if let Some(told) = self.told.as_ref().filter(|told| self.notice.starts_with(&told.line)) {
                told.mark_shown();
            }
        }
        let mut first = row().child(div().child("First turn"));
        for (i, (choice, label)) in [(None, "Random"), (Some(0), "Seat 1"), (Some(1), "Seat 2")].into_iter().enumerate()
        {
            first = first.child(button(cx, ("first", i), label, self.setup.first == choice, move |v, _| {
                v.setup.first = choice;
                Ok(())
            }));
        }
        let mut new_game = stack()
            .gap_3()
            .child(row().child(heading("New game")).when(self.setup.only.is_some(), |el| {
                el.child(note("Decks from this draft", cx)).child(button(
                    cx,
                    "all-decks",
                    "All decks",
                    false,
                    |v, _| {
                        v.setup.only = None;
                        Ok(())
                    },
                ))
            }))
            .child(row().items_start().gap_3().child(self.seat_setup(0, cx)).child(self.seat_setup(1, cx)))
            .children(self.no_llm_bot(cx));
        let tokens = match self.tokens {
            _ if self.library.is_some() => "The token cards of the decks’ sets come along for Create token.".to_owned(),
            0 => "The set has no token cards: Create token makes a plain token.".to_owned(),
            1 => "The set’s token card comes along for Create token.".to_owned(),
            n => format!("The set’s {n} token cards come along for Create token."),
        };
        if self.setup.who.contains(&Who::Llm) {
            new_game = new_game.child(self.cost_note(cx));
        }
        if let Some(text) = bots_only(&self.setup) {
            new_game = new_game.child(note(text, cx));
        }
        let kept = note(format!("{tokens} {}", self.saved_where()), cx);
        new_game = match self.blockers().as_slice() {
            [] => new_game.child(
                first
                    .child(div().w(pt(16.)))
                    .child(button(cx, "start", START, true, |v, cx| v.start(cx)).test_support())
                    .child(kept),
            ),
            reasons => new_game.child(first).child(self.blocked_start(reasons, cx)).child(kept),
        };
        page = page.child(panel(cx).child(new_game)).child(row().child(heading("Saved games")).when(
            !self.games.is_empty(),
            |el| {
                el.child(button(cx, "statistics", "Statistics", false, |v, _| {
                    v.show_stats();
                    Ok(())
                }))
            },
        ));
        let (games, closed) = self.listed();
        if !self.broken_games.is_empty() {
            let count = match self.broken_games.len() {
                1 => "One game file doesn’t read and isn’t listed:".to_owned(),
                n => format!("{n} game files don’t read and aren’t listed:"),
            };
            page = page.child(note(count, cx).text_color(colors.error));
            for (i, broken) in self.broken_games.iter().enumerate() {
                let line = note(format!("{}: {}", broken.file, broken.error), cx);
                // The library's: Delete clears it from the list, into the
                // archive (a set's goes from the editor's file tree).
                let id = self.library.as_ref().and_then(|_| broken_id(&broken.file));
                page = page.child(match id {
                    Some(id) => row().child(self.delete_button(cx, ("delete-broken", i), id)).child(line),
                    None => line,
                });
            }
        }
        if games.is_empty() {
            page = page.child(note("Your games will appear here.", cx));
        }
        for (i, game) in games.into_iter().enumerate() {
            let id = game.id.clone();
            let replay_id = id.clone();
            let close_id = id.clone();
            let delete_id = id.clone();
            let state = game.state().ok();
            let reviews = listed_reviews(game, state.as_ref());
            page = page.child(
                panel(cx)
                    .child(
                        row()
                            .child(heading(summary_of(game, state.as_ref(), self.setup.me.as_deref())))
                            .child(note(stamp(&game.id), cx)),
                    )
                    .child(note(
                        format!(
                            "{} actions{}",
                            game.log.len(),
                            if game.origin.is_some() { "   ·   Decks from a draft" } else { "" }
                        ),
                        cx,
                    ))
                    .child(
                        row()
                            .child(button(cx, ("resume", i), "Resume", true, move |v, cx| {
                                if v.tab.is_some() {
                                    cx.emit(ResumeGame(id.clone()));
                                    return Ok(());
                                }
                                let game = store::read(&v.root, &id)?;
                                v.open(game, cx)
                            }))
                            .child(button(cx, ("replay", i), "Replay", false, move |v, cx| {
                                let game = store::read(&v.root, &replay_id)?;
                                v.open(game, cx)?;
                                v.show_replay(None);
                                Ok(())
                            }))
                            .when(Self::can_close(game), |el| {
                                el.child(button(cx, ("close", i), "Close", false, move |v, cx| {
                                    v.close_game(&close_id, cx)
                                }))
                            })
                            .when(self.library.is_some(), |el| {
                                el.when(self.tab.is_some(), |el| {
                                    el.child(self.rename_button(cx, ("rename", i), delete_id.clone()))
                                })
                                .child(self.delete_button(
                                    cx,
                                    ("delete", i),
                                    delete_id,
                                ))
                            })
                            .when(!reviews.is_empty(), |el| {
                                let open = self.expanded.as_ref() == Some(&game.id);
                                let id = game.id.clone();
                                let label = match reviews.len() {
                                    1 => "Review".to_owned(),
                                    n => format!("Reviews ({n})"),
                                };
                                el.child(button(cx, ("reviews", i), label, open, move |v, _| {
                                    v.expanded = if open { None } else { Some(id.clone()) };
                                    Ok(())
                                }))
                            }),
                    )
                    .when(self.expanded.as_ref() == Some(&game.id), |el| {
                        el.children(reviews.iter().map(|r| super::ai_bar::review_text(r, cx)))
                    }),
            );
        }
        if !closed.is_empty() {
            page = page.child(self.closed_group(&closed, cx));
        }
        if let Some(deleted) = self.deleted_group(cx) {
            page = page.child(deleted);
        }
        div().id("game-home").size_full().overflow_y_scroll().child(page.child(div().h(pt(24.))))
    }

    /// Closed games, folded away at the bottom, each with Reopen and
    /// Replay: the draft history's Closed group.
    fn closed_group(&self, closed: &[&Game], cx: &Context<Self>) -> Div {
        let fold = if self.show_closed { "▾" } else { "▸" };
        let mut group = stack().child(row().child(button(
            cx,
            "show-closed",
            format!("{fold} Closed ({})", closed.len()),
            false,
            |v, _| {
                v.show_closed = !v.show_closed;
                Ok(())
            },
        )));
        if !self.show_closed {
            return group;
        }
        for (i, game) in closed.iter().enumerate() {
            let (id, replay_id, delete_id) = (game.id.clone(), game.id.clone(), game.id.clone());
            group = group.child(
                panel(cx)
                    .child(
                        row().child(heading(summary(game, self.setup.me.as_deref()))).child(note(stamp(&game.id), cx)),
                    )
                    .child(note(format!("{} actions", game.log.len()), cx))
                    .child(
                        row()
                            .child(button(cx, ("reopen", i), "Reopen", false, move |v, cx| v.reopen_game(&id, cx)))
                            .child(button(cx, ("closed-replay", i), "Replay", false, move |v, cx| {
                                let game = store::read(&v.root, &replay_id)?;
                                v.open(game, cx)?;
                                v.show_replay(None);
                                Ok(())
                            }))
                            .when(self.library.is_some(), |el| {
                                el.when(self.tab.is_some(), |el| {
                                    el.child(self.rename_button(cx, ("closed-rename", i), delete_id.clone()))
                                })
                                .child(self.delete_button(
                                    cx,
                                    ("closed-delete", i),
                                    delete_id,
                                ))
                            }),
                    ),
            );
        }
        group
    }
}

/// The game ID of a `games/` file that doesn't read (`games/x.json` is
/// `x`), as Delete takes it; none for another name.
pub(crate) fn broken_id(file: &str) -> Option<String> {
    let name = file.strip_prefix(&format!("{}/", store::DIR))?.strip_suffix(".json")?;
    (!name.is_empty() && !name.contains('/')).then(|| name.to_owned())
}
