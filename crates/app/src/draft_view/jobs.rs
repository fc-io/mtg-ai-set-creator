//! Run at most three CLI requests concurrently. A failed seat doesn't
//! invalidate successful replies. Pausing discards outstanding replies.
use super::*;
use card::draft::Turn;

enum Reply {
    Pick(Turn, Id, String, String),
    Build(Build),
}

async fn decide(d: &Draft, seat: usize, script: Option<&bots::Script>) -> Result<Reply> {
    if let Some(turn) = d.turn(seat) {
        let (id, why, plan) = if let Some(forced) = bots::forced_pick(d, seat, &turn.offered) {
            forced
        } else if d.local {
            deck::local_pick(d, seat, &turn.offered)
        } else {
            bots::pick(d, seat, &turn.offered, script).await?
        };
        Ok(Reply::Pick(turn, id, why, plan))
    } else {
        ensure!(d.complete(), "The pack has moved.");
        let b = if d.local { deck::local_build(d, seat) } else { bots::build(d, seat, script).await? };
        ensure!(b.seat == seat, "Invalid deck owner.");
        deck::validate(d, &b)?;
        Ok(Reply::Build(b))
    }
}
fn apply(d: &mut Draft, seat: usize, reply: Reply) -> Result<()> {
    let source = if d.local { Source::Local } else { Source::Llm(d.model.clone()) };
    match reply {
        Reply::Pick(turn, id, why, plan) => d.lock(seat, turn, id, source, why, plan),
        Reply::Build(b) => {
            ensure!(b.source == source && b.seat == seat, "Wrong model or seat in deck response.");
            deck::validate(d, &b)?;
            d.builds.push(b);
            Ok(())
        }
    }
}

impl DraftView {
    /// Stops the bots; a reply on its way is dropped.
    pub(super) fn pause_bots(&mut self) {
        self.job = None;
        self.epoch += 1;
        self.busy = false;
        self.paused = true;
    }
    pub(super) fn resume_bots(&mut self, cx: &mut Context<Self>) {
        self.paused = false;
        self.error = None;
        self.drive(cx);
    }
    pub(super) fn drive(&mut self, cx: &mut Context<Self>) {
        self.load_frozen(cx);
        if self.busy || self.paused {
            return;
        }
        let Some(d) = &self.current else { return };
        let todo = (1..d.seats())
            .filter(|&s| if d.complete() { d.latest(s).is_none() } else { d.turn(s).is_some() })
            .collect::<Vec<_>>();
        if !todo.is_empty() {
            self.run(todo, cx);
        }
    }
    pub(super) fn run(&mut self, todo: Vec<usize>, cx: &mut Context<Self>) {
        if self.busy || self.paused {
            return;
        }
        let Some(d) = self.current.clone() else { return };
        if !d.local && self.script.is_none() && bots::choice_for(&d).is_none() {
            self.paused = true;
            self.error = Some(format!("Reconnect {} to resume this draft, or finish with Non-LLM bots.", d.model));
            return;
        }
        self.busy = true;
        self.error = None;
        let epoch = self.epoch;
        let script = self.script.clone();
        self.job = Some(cx.spawn(async move |this, cx| {
            let shared = std::sync::Arc::new(d);
            for batch in todo.chunks(3) {
                let mut tasks = vec![];
                for &seat in batch {
                    let (d, script) = (shared.clone(), script.clone());
                    tasks.push((seat, cx.background_spawn(async move { decide(&d, seat, script.as_ref()).await })));
                }
                let mut answers = vec![];
                let mut errors = vec![];
                for (seat, task) in tasks {
                    match task.await {
                        Ok(reply) => answers.push((seat, reply)),
                        Err(e) => errors.push(format!("Seat {}: {e:#}", seat + 1)),
                    }
                }
                let ok = this.update(cx, |this, cx| {
                    if epoch != this.epoch {
                        return false;
                    }
                    if !answers.is_empty()
                        && let Err(e) = this.change(cx, |d| {
                            for (seat, reply) in answers {
                                if let Err(e) = apply(d, seat, reply) {
                                    errors.push(format!("Seat {}: {e}", seat + 1));
                                }
                            }
                            Ok(())
                        })
                    {
                        errors.push(e.to_string());
                    }
                    if !errors.is_empty() {
                        this.error = Some(errors.join(" · "));
                        this.busy = false;
                        this.paused = true;
                    }
                    cx.notify();
                    !this.paused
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
                this.drive(cx);
                cx.notify();
            })
            .ok();
        }));
    }
}
