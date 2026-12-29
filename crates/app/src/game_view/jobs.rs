//! Bots at the table. When a bot's seat is to act, its entries are
//! worked out in the background and recorded one at a time, about 350 ms
//! apart, each through the same save as a person's. A takeback, a
//! person's move, leaving the table or closing the game cancels the rest
//! (the epoch); the bot then looks at the new table. The LLM opponent's
//! loop is `llm.rs`. No bot plays while they are held (Pause, a reopened
//! game, the cap on moves without a person) or an LLM seat has failed.
use super::*;
use std::time::Duration;

pub(crate) const STEP: Duration = Duration::from_millis(350);

impl GameView {
    /// Let a bot act if it holds priority. Idempotent.
    pub(crate) fn drive(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.paused || self.page != Page::Table || self.tab_hidden() {
            return;
        }
        let Some(game) = &self.game else { return };
        if self.state.loser.is_some() || game.closed {
            return;
        }
        let seat = self.state.priority;
        let control = game.players[seat].control.clone();
        if control == Control::Human || self.ai.held || self.ai.failure.is_some() {
            return;
        }
        if self.ai.moves >= llm::MAX_MOVES {
            self.hold_bots();
            return;
        }
        match control {
            Control::Human => {}
            Control::Llm(model) => self.drive_llm(seat, model, cx),
            Control::Local => {
                if self.stalled != Some(game.log.len()) {
                    self.play_local(seat, false, cx);
                }
            }
        }
    }

    /// The scripted opponent's move for `seat`. `once`: it stands in for
    /// the LLM opponent this one move, then waits.
    pub(crate) fn play_local(&mut self, seat: usize, once: bool, cx: &mut Context<Self>) {
        let Some(game) = &self.game else { return };
        self.busy = true;
        let epoch = self.epoch;
        let snapshot = game.clone();
        self.job = Some(cx.spawn(async move |this, cx| {
            let at = now_ms();
            let planned = cx.background_spawn(async move { card::game::local::turn(&snapshot, seat, at) }).await;
            let entries = match planned {
                Ok(entries) => entries,
                Err(e) => {
                    this.update(cx, |this, cx| {
                        if epoch == this.epoch {
                            this.busy = false;
                            this.error = Some(format!("The Non-LLM bot couldn’t play: {e:#}"));
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            for entry in entries {
                cx.background_executor().timer(STEP).await;
                let ok = this.update(cx, |this, cx| {
                    if epoch != this.epoch {
                        return false;
                    }
                    let result = if entry.seat == seat && entry.source == Source::Local {
                        this.commit(vec![entry], cx)
                    } else {
                        Err(anyhow!("The bot answered for the wrong seat."))
                    };
                    // A game deleted meanwhile says so on its table instead.
                    if let Err(e) = result
                        && !this.gone
                    {
                        this.busy = false;
                        this.error = Some(format!("The Non-LLM bot’s move didn’t fit the table: {e:#}"));
                    }
                    cx.notify();
                    this.busy
                });
                if !matches!(ok, Ok(true)) {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                if epoch != this.epoch {
                    return;
                }
                this.busy = false;
                this.job = None;
                this.ai.end_move();
                let len = this.game.as_ref().map_or(0, |g| g.log.len());
                let holds = this.state.priority == seat && this.state.loser.is_none();
                if once {
                    if holds {
                        // Never on to paid requests by itself.
                        this.ai.held = true;
                        this.notice = "The Non-LLM bot is done. Resume the LLM opponent when it should go on.".into();
                    }
                } else if holds {
                    // It stopped without handing over: wait for the person.
                    this.stalled = Some(len);
                    this.notice = "The Non-LLM bot is done. Your move.".into();
                } else {
                    this.drive(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }
}
