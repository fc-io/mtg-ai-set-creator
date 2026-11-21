//! Following files that change on disk, without GPUI: a file's
//! [`FileStamp`] (did it change since it was read?) and the [`Debounce`]
//! that turns a burst of watcher events into one batch.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// What a file looked like when it was read: its modification time and
/// length. A file written again, in place or by a rename over it, gets a
/// new stamp; `None` means there is no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl FileStamp {
    /// The stamp of the file at `path`, or `None` if there is none.
    pub fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        meta.is_file().then(|| Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

/// When to take in a burst of file events: once none has come for
/// `quiet`, or at the latest `max` after the first, so a file written
/// continuously still shows now and then.
#[derive(Clone, Debug)]
pub struct Debounce {
    pub quiet: Duration,
    pub max: Duration,
    first: Instant,
    last: Instant,
}

impl Debounce {
    /// How long the app waits after the last event (about a frame's worth
    /// of editor writes: a temp file, a rename, a metadata touch).
    pub const QUIET: Duration = Duration::from_millis(100);
    /// The longest it waits after the first.
    pub const MAX: Duration = Duration::from_millis(500);

    /// A burst whose first event came at `now`.
    pub fn start(now: Instant) -> Self {
        Self::with(Self::QUIET, Self::MAX, now)
    }

    pub fn with(quiet: Duration, max: Duration, now: Instant) -> Self {
        Self {
            quiet,
            max,
            first: now,
            last: now,
        }
    }

    /// Another event came at `now`.
    pub fn event(&mut self, now: Instant) {
        self.last = self.last.max(now);
    }

    /// When the burst is due if nothing else comes.
    pub fn deadline(&self) -> Instant {
        (self.last + self.quiet).min(self.first + self.max)
    }

    /// How long to wait from `now` before the burst is due; zero if it is.
    pub fn remaining(&self, now: Instant) -> Duration {
        self.deadline().saturating_duration_since(now)
    }

    pub fn is_due(&self, now: Instant) -> bool {
        now >= self.deadline()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_single_event_is_due_after_the_quiet_time() {
        let t0 = Instant::now();
        let burst = Debounce::with(ms(100), ms(500), t0);
        assert!(!burst.is_due(t0 + ms(99)));
        assert!(burst.is_due(t0 + ms(100)));
        assert_eq!(burst.remaining(t0 + ms(40)), ms(60));
    }

    #[test]
    fn each_event_pushes_the_deadline_back() {
        let t0 = Instant::now();
        let mut burst = Debounce::with(ms(100), ms(500), t0);
        burst.event(t0 + ms(80));
        assert!(!burst.is_due(t0 + ms(150)));
        assert!(burst.is_due(t0 + ms(180)));
    }

    #[test]
    fn a_long_burst_is_due_by_the_max_wait() {
        let t0 = Instant::now();
        let mut burst = Debounce::with(ms(100), ms(500), t0);
        for n in 1..20 {
            burst.event(t0 + ms(50 * n));
        }
        assert_eq!(burst.deadline(), t0 + ms(500));
        assert!(burst.is_due(t0 + ms(500)));
    }

    #[test]
    fn events_out_of_order_do_not_pull_the_deadline_forward() {
        let t0 = Instant::now();
        let mut burst = Debounce::with(ms(100), ms(500), t0);
        burst.event(t0 + ms(90));
        burst.event(t0 + ms(10));
        assert_eq!(burst.deadline(), t0 + ms(190));
    }

    #[test]
    fn a_file_rewritten_in_place_gets_a_new_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("art.png");
        assert_eq!(FileStamp::of(&path), None);
        std::fs::write(&path, b"one").unwrap();
        let first = FileStamp::of(&path).unwrap();
        assert_eq!(first.len, 3);
        std::thread::sleep(ms(10));
        std::fs::write(&path, b"other").unwrap();
        assert_ne!(FileStamp::of(&path), Some(first));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(FileStamp::of(&path), None);
        assert_eq!(FileStamp::of(dir.path()), None, "a folder isn't a file");
    }

    #[test]
    fn a_file_renamed_over_gets_a_new_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("art.png");
        std::fs::write(&path, b"same").unwrap();
        let first = FileStamp::of(&path);
        std::thread::sleep(ms(10));
        let temp = dir.path().join(".art.png.tmp");
        std::fs::write(&temp, b"same").unwrap();
        std::fs::rename(&temp, &path).unwrap();
        assert_ne!(FileStamp::of(&path), first, "same length, newer file");
    }
}
