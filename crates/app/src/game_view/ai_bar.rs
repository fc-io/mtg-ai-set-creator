//! What the table shows of its AI: the LLM opponent's quiet status (who
//! is thinking, for how long, the requests it took), Pause and Resume,
//! a failure's two ways on, the judge's comments and the rules hints
//! toggles, the coach's button and, once a game is over, its reviews.
//! Every button that costs a request says so; none is pressed for you.
use super::assist::Ask;
use super::{pages::*, *};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

/// What the judge's comments cost, as the toggle's tooltip says.
pub(crate) const COMMENTS: &str = "The judge looks at your plays without being asked: 1 request for each play \
     that puts a card on the stack or the battlefield, attacks or blocks, and that the free rules hints say \
     nothing about. Off: nothing is sent.";

const HINTS: &str = "The free local rules hints under log lines: a second land this turn, a spell without the mana for it. \
     Never a refusal, and never a request.";

const NO_AI: &str = "Connect an AI to use the judge, the coach and the review.";

fn tip(el: Stateful<Div>, text: &'static str) -> Stateful<Div> {
    el.tooltip(move |window, cx| Tooltip::new(text).build(window, cx))
}

impl GameView {
    /// "Opponent is thinking · tactician · 12 s", for the turn strip.
    pub(crate) fn opponent_status(&self, narrow: bool) -> Option<String> {
        let (seat, _) = self.llm_seat()?;
        if self.ai.pausing {
            return Some("Pausing after this reply…".into());
        }
        if let Some((role, since)) = self.ai.thinking {
            let secs = since.elapsed().as_secs();
            return Some(if narrow {
                format!("Thinking · {} · {secs} s", role.label())
            } else {
                format!("Opponent is thinking · {} · {secs} s", role.label())
            });
        }
        let theirs = self.state.priority == seat && self.state.loser.is_none();
        if self.busy && theirs {
            return Some("Opponent is playing…".into());
        }
        if theirs && self.ai.held && self.ai.failure.is_none() {
            return Some("Opponent is paused".into());
        }
        None
    }

    /// The requests the game has cost: "3 this turn · 41 this game".
    pub(crate) fn request_counts(&self) -> String {
        let turn = if self.ai.turn_requests.0 == self.state.turn { self.ai.turn_requests.1 } else { 0 };
        format!("Requests: {turn} this turn · {} this game", self.prefs.requests)
    }

    /// The game bar's AI buttons: Pause or Resume and the counts.
    pub(crate) fn ai_controls(&self, narrow: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let over = self.state.loser.is_some();
        if self.llm_seat().is_some() && !over && self.ai.failure.is_none() {
            let running = !self.ai.held && !self.ai.pausing && self.ai.failure.is_none();
            out.push(if running {
                button(cx, "llm-pause", if narrow { "Pause LLM" } else { "Pause the LLM opponent" }, false, |v, _| {
                    v.pause_llm();
                    Ok(())
                })
                .into_any_element()
            } else {
                button(
                    cx,
                    "llm-resume",
                    if narrow { "Resume LLM" } else { "Resume the LLM opponent" },
                    true,
                    |v, cx| {
                        v.resume_llm(cx);
                        Ok(())
                    },
                )
                .into_any_element()
            });
            if !narrow {
                out.push(note(self.request_counts(), cx).into_any_element());
            }
        }
        out
    }

    /// The log's toggles: the rules hints and the judge's comments.
    pub(crate) fn log_toggles(&self, game: &Game, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let hints = button(cx, "hints", "Hints", self.prefs.hints, |v, _| {
            v.prefs.hints = !v.prefs.hints;
            v.save_prefs();
            Ok(())
        });
        out.push(tip(hints, HINTS).into_any_element());
        let model = self.assistant_model().is_some();
        let people = game.players.iter().any(|p| p.control == Control::Human);
        if model && people {
            let label = if self.prefs.judge {
                format!("Judge comments · {}", self.prefs.comments)
            } else {
                "Judge comments".into()
            };
            let toggle = button(cx, "judge-comments", label, self.prefs.judge, |v, _| {
                v.prefs.judge = !v.prefs.judge;
                v.save_prefs();
                Ok(())
            });
            out.push(tip(toggle, COMMENTS).into_any_element());
        }
        out
    }

    /// A failed request: what went wrong, Retry and the Non-LLM bot.
    pub(crate) fn failure_row(&self, cx: &Context<Self>) -> Option<Div> {
        let failure = self.ai.failure.as_ref()?;
        let c = theme::colors(cx);
        let theirs = self.llm_seat().is_some_and(|(seat, _)| self.state.priority == seat);
        Some(
            row()
                .px_3()
                .py_1()
                .child(div().text_color(c.error).child(format!("The LLM opponent stopped: {failure}")))
                .when(theirs, |el| {
                    el.child(button(cx, "llm-retry", "Retry", true, |v, cx| {
                        v.resume_llm(cx);
                        Ok(())
                    }))
                    .child(button(cx, "llm-local", "Let the Non-LLM bot take this move", false, |v, cx| {
                        v.local_move(cx)
                    }))
                    .child(note("or keep playing by hand.", cx))
                }),
        )
    }

    /// The coach's button for the seat at the bottom.
    pub(crate) fn coach_button(&self, narrow: bool, cx: &Context<Self>) -> AnyElement {
        if self.state.loser.is_some() || self.closed() {
            return div().into_any_element();
        }
        if self.assistant_model().is_none() {
            return disabled("coach", if narrow { "Coach" } else { "What Would You Do?" }, cx)
                .tooltip(|window, cx| Tooltip::new(NO_AI).build(window, cx))
                .into_any_element();
        }
        let asking = self.assist.waiting(Ask::Coach(self.viewer));
        let label = match (asking, narrow) {
            (true, _) => "Coach is thinking…",
            (false, true) => "Coach · 1 request",
            (false, false) => "What Would You Do? · 1 request",
        };
        button(cx, "coach", label, asking, |v, cx| {
            let seat = v.viewer;
            v.ask_for(Ask::Coach(seat), cx)
        })
        .into_any_element()
    }

    /// The judge, coach or reviewer at work, or why they can't be asked.
    pub(crate) fn assist_line(&self, cx: &Context<Self>) -> Option<Div> {
        if let Some(status) = self.assist_status() {
            return Some(note(status, cx));
        }
        let people = self.game.as_ref().is_some_and(|g| g.players.iter().any(|p| p.control == Control::Human));
        (people && self.assistant_model().is_none()).then(|| note(NO_AI, cx))
    }

    /// The game bar's Review button: a finished game's, or one reviewed.
    pub(crate) fn review_button(&self, game: &Game, cx: &Context<Self>) -> Option<Stateful<Div>> {
        (self.state.loser.is_some() || !game.reviews.is_empty()).then(|| {
            button(cx, "review-open", "Review", self.review_open, |v, _| {
                v.review_open = !v.review_open;
                Ok(())
            })
        })
    }

    /// A finished game's reviews, newest last, and the button for one,
    /// over the top of the table.
    pub(super) fn review_panel(
        &self,
        game: &Game,
        d: &super::table::Dims,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        if !self.review_open {
            return None;
        }
        let c = theme::colors(cx);
        let mut el = panel(cx)
            .id("reviews")
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .max_h(px(d.h * 2.6 + 80.))
            .overflow_y_scroll()
            .occlude()
            .shadow_lg()
            .bg(c.panel_background)
            .child(row().child(heading("Review")).child(div().flex_1()).child(button(
                cx,
                "close-review",
                "Close · Esc",
                false,
                |v, _| {
                    v.review_open = false;
                    Ok(())
                },
            )));
        if game.reviews.is_empty() && self.state.loser.is_none() {
            el = el.child(note("A game can be reviewed once it is over.", cx));
        }
        for review in &game.reviews {
            el = el.child(review_text(review, cx));
        }
        if self.state.loser.is_some() {
            el = el.child(if self.assistant_model().is_none() {
                note(NO_AI, cx).into_any_element()
            } else if self.assist.waiting(Ask::Review) {
                note("The reviewer is reading the game…", cx).into_any_element()
            } else {
                let label = if game.reviews.is_empty() {
                    "Review This Game · 1 request"
                } else {
                    "Review It Again · 1 request"
                };
                row().child(button(cx, "review", label, true, |v, cx| v.ask_for(Ask::Review, cx))).into_any_element()
            });
        }
        Some(el)
    }
}

/// One review: who wrote it, then its text.
pub(crate) fn review_text(review: &card::game::Review, cx: &App) -> Div {
    let by = match &review.source {
        Source::Llm(model) => model.clone(),
        Source::Human => "You".to_owned(),
        Source::Local => "Non-LLM bot".to_owned(),
    };
    let when = chrono::DateTime::from_timestamp_millis(review.at)
        .map(|d| d.with_timezone(&chrono::Local).format("%b %e, %Y  %H:%M").to_string())
        .unwrap_or_default();
    stack()
        .gap_0p5()
        .child(note(format!("{by} · {when}"), cx))
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).child(review.text.clone()))
}
