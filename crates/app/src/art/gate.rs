//! Agent first: while the agent answers (a request on its way in any chat,
//! its follow-up rounds included), the Codex art backend starts no new
//! runs. Both use the same signed-in ChatGPT account, and art runs going
//! at the same time slow the agent's answer down: a one-line edit took
//! over six minutes with four art runs going, 15 seconds without. Runs
//! already going finish; the next waits at [`ArtGate::turn`] until no
//! request is in flight, then starts. The gate also counts the runs going,
//! for the agent panel's status ("art is generating (3 images)"), and lets
//! at most [`CODEX_MAX_PARALLEL`] go at once, whichever cards and batches
//! they are for.
//!
//! The agent panel holds the gate ([`ArtGate::hold`]) while it is busy.
//! The app has one gate ([`global`]); tests make their own.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

use super::codex::CODEX_MAX_PARALLEL;

#[derive(Debug, Default)]
pub struct ArtGate {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The holds taken: agent panels busy with a request.
    holds: usize,
    /// The art runs going.
    runs: usize,
    /// The runs waiting for their turn, by their [`Turn`]'s key; each
    /// leaves when it goes or is dropped.
    waiting: Vec<(u64, Waker)>,
    /// The next waiting run's key.
    next: u64,
}

/// Taken while the agent answers: new art runs wait until it is dropped
/// (and every other hold is).
#[derive(Debug)]
pub struct Hold(Arc<ArtGate>);

/// An art run going, counted in [`ArtGate::runs`] until it is dropped.
#[derive(Debug)]
pub struct Running(Arc<ArtGate>);

/// Waiting for a run's turn ([`ArtGate::turn`]).
#[derive(Debug)]
#[must_use = "a turn waits only when awaited"]
pub struct Turn {
    gate: Arc<ArtGate>,
    /// Its place in [`State::waiting`], once it waits.
    key: Option<u64>,
}

/// The app's gate: the agent panels hold it, the Codex art backend waits
/// at it.
pub fn global() -> Arc<ArtGate> {
    static GATE: OnceLock<Arc<ArtGate>> = OnceLock::new();
    GATE.get_or_init(Default::default).clone()
}

impl ArtGate {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    /// Holds new art runs back until the hold is dropped.
    pub fn hold(self: &Arc<Self>) -> Hold {
        self.state().holds += 1;
        Hold(self.clone())
    }

    /// Whether an agent request holds new art runs back (for tests: the
    /// app asks [`Self::runs`] and [`Self::waiting`]).
    #[cfg(test)]
    pub fn is_held(&self) -> bool {
        self.state().holds > 0
    }

    /// How many art runs are going.
    pub fn runs(&self) -> usize {
        self.state().runs
    }

    /// How many art runs wait for the agent. Those that only wait for one
    /// of the runs going to end aren't counted: they wait on Codex.
    pub fn waiting(&self) -> usize {
        let state = self.state();
        if state.holds == 0 { 0 } else { state.waiting.len() }
    }

    /// Waits until no agent request is in flight and fewer than
    /// [`CODEX_MAX_PARALLEL`] runs are going, then counts a run as going
    /// until the returned guard is dropped. Dropping the future
    /// while it waits (the job was canceled) just stops waiting.
    pub fn turn(self: &Arc<Self>) -> Turn {
        Turn { gate: self.clone(), key: None }
    }
}

impl Future for Turn {
    type Output = Running;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Running> {
        let this = self.get_mut();
        let mut state = this.gate.state();
        if state.holds == 0 && state.runs < CODEX_MAX_PARALLEL {
            if let Some(key) = this.key.take() {
                state.waiting.retain(|(waiting, _)| *waiting != key);
            }
            state.runs += 1;
            return Poll::Ready(Running(this.gate.clone()));
        }
        let key = match this.key {
            Some(key) => key,
            None => {
                state.next += 1;
                *this.key.insert(state.next)
            }
        };
        match state.waiting.iter_mut().find(|(waiting, _)| *waiting == key) {
            Some((_, waker)) => waker.clone_from(cx.waker()),
            None => state.waiting.push((key, cx.waker().clone())),
        }
        Poll::Pending
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.gate.state().waiting.retain(|(waiting, _)| *waiting != key);
        }
    }
}

impl State {
    /// The runs waiting, to wake once the state is let go: those there is
    /// room for go, the others wait on. All of them, so that one canceled
    /// just then keeps no other from going.
    fn to_wake(&self) -> Vec<Waker> {
        match self.holds {
            0 => self.waiting.iter().map(|(_, waker)| waker.clone()).collect(),
            _ => Vec::new(),
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let waiting = {
            let mut state = self.0.state();
            state.holds = state.holds.saturating_sub(1);
            state.to_wake()
        };
        waiting.into_iter().for_each(Waker::wake);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let waiting = {
            let mut state = self.0.state();
            state.runs = state.runs.saturating_sub(1);
            state.to_wake()
        };
        waiting.into_iter().for_each(Waker::wake);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures::FutureExt as _;

    use super::*;

    #[test]
    fn new_runs_wait_while_the_agent_answers_and_go_after() {
        let gate = Arc::new(ArtGate::default());
        // Nothing holds it: a run goes at once.
        let going = futures::executor::block_on(gate.turn());
        assert_eq!(gate.runs(), 1);

        let hold = gate.hold();
        let second = gate.hold();
        assert!(gate.is_held());
        let mut next = Box::pin(gate.turn());
        assert!(next.as_mut().now_or_never().is_none(), "no new run while the agent answers");
        assert_eq!(gate.runs(), 1, "the run going keeps going");
        drop(going);
        assert_eq!(gate.runs(), 0);

        // Every hold must go: one chat done, another still answering.
        drop(hold);
        assert!(next.as_mut().now_or_never().is_none());
        drop(second);
        assert!(!gate.is_held());
        let resumed = next.as_mut().now_or_never().expect("it goes once the agent is done");
        assert_eq!(gate.runs(), 1);
        drop(resumed);
        assert_eq!(gate.runs(), 0);
    }

    #[test]
    fn a_waiting_run_is_woken_when_the_hold_goes() {
        let gate = Arc::new(ArtGate::default());
        let hold = gate.hold();
        let waiter = std::thread::spawn({
            let gate = gate.clone();
            move || {
                let _run = futures::executor::block_on(gate.turn());
            }
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiter.is_finished(), "it waits for the agent");
        drop(hold);
        waiter.join().unwrap();
        assert_eq!(gate.runs(), 0);
    }

    #[test]
    fn only_so_many_runs_go_at_once_and_the_next_is_woken_by_an_end() {
        let gate = Arc::new(ArtGate::default());
        let mut going: Vec<Running> =
            (0..CODEX_MAX_PARALLEL).map(|_| futures::executor::block_on(gate.turn())).collect();
        // One canceled while it waits doesn't keep the other from going.
        let mut canceled = Box::pin(gate.turn());
        assert!(canceled.as_mut().now_or_never().is_none(), "no room for a fourth");
        let next = std::thread::spawn({
            let gate = gate.clone();
            move || drop(futures::executor::block_on(gate.turn()))
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!next.is_finished());
        assert_eq!((gate.runs(), gate.waiting()), (CODEX_MAX_PARALLEL, 0), "they don't wait for the agent");
        let hold = gate.hold();
        assert_eq!(gate.waiting(), 2, "now they do");
        drop(hold);
        assert_eq!(gate.runs(), CODEX_MAX_PARALLEL, "the agent's end makes no room");
        going.pop();
        next.join().unwrap();
        drop(canceled);
        drop(going);
        assert_eq!(gate.runs(), 0);
    }

    #[test]
    fn a_cancelled_wait_counts_no_run() {
        let gate = Arc::new(ArtGate::default());
        let hold = gate.hold();
        let mut next = Box::pin(gate.turn());
        assert!(next.as_mut().now_or_never().is_none());
        assert_eq!(gate.waiting(), 1);
        drop(next);
        assert_eq!(gate.waiting(), 0, "a dropped wait leaves no waker behind");
        drop(hold);
        assert_eq!(gate.runs(), 0);
    }

    #[test]
    fn a_run_polled_again_waits_once() {
        let gate = Arc::new(ArtGate::default());
        let hold = gate.hold();
        let mut next = Box::pin(gate.turn());
        for _ in 0..3 {
            assert!(next.as_mut().now_or_never().is_none());
        }
        assert_eq!(gate.waiting(), 1);
        drop(hold);
        let run = next.as_mut().now_or_never().expect("it goes");
        assert_eq!((gate.waiting(), gate.runs()), (0, 1));
        drop(run);
    }
}
