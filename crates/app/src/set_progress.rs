//! The set page's progress for "✦ Fill skeleton gaps" ([`FillGaps`]): one
//! agent request from asking to its answer, with no window. The workspace
//! keeps it (so it survives switching tabs) and moves it on as the agent
//! panel's tracked request does ([`AgentOutcome`]); the set overview draws
//! it under its heading. The art batch's progress is the batch itself
//! (`crate::art::batch::Batch`), which the status bar draws too.

use std::time::{Duration, Instant};

use card::stats::CardType;

/// How the agent's tracked request ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentOutcome {
    /// Answered: new cards waiting in the review list, and those created
    /// straight away (with review off).
    Cards {
        review: usize,
        created: usize,
    },
    Error(String),
    /// Stopped in the panel (or by the set page's Stop).
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FillPhase {
    /// Waiting for the answer: since when, and how much text has streamed.
    Asking {
        started: Instant,
        streamed: usize,
    },
    /// The answer is in: its cards in the review list, or created.
    Ready {
        review: usize,
        created: usize,
    },
    Failed(String),
    Cancelled,
}

/// One "Fill skeleton gaps" request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FillGaps {
    /// The cards asked for.
    pub count: i64,
    /// The card type asked for, when the skeleton shows one.
    pub kind: Option<CardType>,
    pub phase: FillPhase,
}

impl FillGaps {
    pub fn start(count: i64, kind: Option<CardType>, now: Instant) -> Self {
        Self { count, kind, phase: FillPhase::Asking { started: now, streamed: 0 } }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.phase, FillPhase::Asking { .. })
    }

    /// The answer's text so far, in characters.
    pub fn streamed(&mut self, chars: usize) {
        if let FillPhase::Asking { streamed, .. } = &mut self.phase {
            *streamed = chars;
        }
    }

    /// The answer is in (or stopped); only a running request takes it.
    pub fn finish(&mut self, outcome: AgentOutcome) {
        if !self.is_running() {
            return;
        }
        self.phase = match outcome {
            AgentOutcome::Cards { review, created } => FillPhase::Ready { review, created },
            AgentOutcome::Error(error) => FillPhase::Failed(error),
            AgentOutcome::Stopped => FillPhase::Cancelled,
        };
    }

    pub fn cancel(&mut self) {
        self.finish(AgentOutcome::Stopped);
    }

    /// "5 creature cards", "1 card".
    fn cards(&self, n: i64) -> String {
        let kind = self.kind.map(|kind| format!("{} ", kind.key())).unwrap_or_default();
        format!("{n} {kind}card{}", if n == 1 { "" } else { "s" })
    }

    /// The progress strip's text at `now`.
    pub fn line(&self, now: Instant) -> String {
        match &self.phase {
            FillPhase::Asking { started, streamed } => {
                let mut line =
                    format!("Asking the agent for {}… ({})", self.cards(self.count), elapsed(now - *started));
                if *streamed > 0 {
                    line.push_str(&format!(" · {streamed} characters so far"));
                }
                line
            }
            FillPhase::Ready { review, created } => match (review, created) {
                (0, 0) => "The agent answered without new cards".into(),
                (0, n) => format!("{} created", self.cards(*n as i64)),
                (n, 0) => format!("{} ready to review", self.cards(*n as i64)),
                (n, m) => format!("{} ready to review, {m} created", self.cards(*n as i64)),
            },
            FillPhase::Failed(error) => format!("The agent failed: {error}"),
            FillPhase::Cancelled => "Stopped asking the agent".into(),
        }
    }
}

/// "0:12", "12:05".
pub fn elapsed(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_gaps_goes_from_asking_to_ready() {
        let t0 = Instant::now();
        let mut fill = FillGaps::start(5, None, t0);
        assert!(fill.is_running());
        assert_eq!(fill.line(t0 + Duration::from_secs(12)), "Asking the agent for 5 cards… (0:12)");
        fill.streamed(1200);
        assert_eq!(
            fill.line(t0 + Duration::from_secs(75)),
            "Asking the agent for 5 cards… (1:15) · 1200 characters so far"
        );
        fill.finish(AgentOutcome::Cards { review: 5, created: 0 });
        assert_eq!(fill.phase, FillPhase::Ready { review: 5, created: 0 });
        assert!(!fill.is_running());
        assert_eq!(fill.line(t0), "5 cards ready to review");
        // A late outcome or stream changes nothing.
        fill.finish(AgentOutcome::Error("late".into()));
        fill.streamed(9);
        assert_eq!(fill.phase, FillPhase::Ready { review: 5, created: 0 });
    }

    #[test]
    fn fill_gaps_names_the_type_and_what_happened() {
        let t0 = Instant::now();
        let mut fill = FillGaps::start(1, Some(CardType::Creature), t0);
        assert_eq!(fill.line(t0), "Asking the agent for 1 creature card… (0:00)");
        fill.finish(AgentOutcome::Cards { review: 0, created: 2 });
        assert_eq!(fill.line(t0), "2 creature cards created");
        let mut none = FillGaps::start(3, None, t0);
        none.finish(AgentOutcome::Cards { review: 0, created: 0 });
        assert_eq!(none.line(t0), "The agent answered without new cards");
    }

    #[test]
    fn fill_gaps_can_fail_or_be_cancelled() {
        let t0 = Instant::now();
        let mut failed = FillGaps::start(5, None, t0);
        failed.finish(AgentOutcome::Error("no network".into()));
        assert_eq!(failed.phase, FillPhase::Failed("no network".into()));
        assert_eq!(failed.line(t0), "The agent failed: no network");
        failed.cancel();
        assert!(matches!(failed.phase, FillPhase::Failed(_)), "a finished request stays as it ended");

        let mut cancelled = FillGaps::start(5, None, t0);
        cancelled.cancel();
        assert_eq!(cancelled.phase, FillPhase::Cancelled);
        assert_eq!(cancelled.line(t0), "Stopped asking the agent");
    }

    #[test]
    fn elapsed_is_minutes_and_seconds() {
        assert_eq!(elapsed(Duration::from_secs(0)), "0:00");
        assert_eq!(elapsed(Duration::from_secs(59)), "0:59");
        assert_eq!(elapsed(Duration::from_secs(725)), "12:05");
    }
}
