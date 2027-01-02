//! The card render queue, without GPUI: a few worker threads (one per core
//! but two, [`workers`]) drawing cards, taking what's on screen first.
//!
//! A job has a [`Class`]: a view waiting for it, a [`super::prefetch`], or
//! the set's background [`super::warm`]. Workers take the most urgent job
//! first; of views, the one asked for last (the card just opened or
//! scrolled to), of the others the oldest. A view's job for a card its view
//! went on drawing without for [`ABANDON`] (scrolled off, a fling past it)
//! is dropped ([`ViewClock`]); one whose view hasn't been drawn at all for
//! [`STALE`] (its tab closed or switched away) counts as background until
//! the view asks again ([`Ticket::touch`]). Background work never takes the last worker, so a
//! card on screen starts at once, and a view's job for a card drops the
//! background job queued for the same card. At most [`HEAVY_AT_ONCE`] 2×
//! renders run at once, to bound memory. Jobs of a set that was closed are
//! dropped ([`Queue::cancel_group`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A view's job counts as background once its view hasn't asked for this
/// long.
pub const STALE: Duration = Duration::from_millis(500);
/// A view's job is dropped once its view has drawn this long without the
/// card: a few frames, longer than one frame takes to draw all of a view's
/// cards, however slow.
pub const ABANDON: Duration = Duration::from_millis(250);
/// 2× renders (about 12 MB each, several times that while drawing) at once.
pub const HEAVY_AT_ONCE: usize = 4;

/// How urgent a job is, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// A view on screen is waiting for it.
    View,
    /// The pointer is over a link to the card.
    Prefetch,
    /// The set's background warm, or a view's job gone stale.
    Background,
}

/// The worker threads: one per core, leaving two for the window and the
/// rest of the app; at least one.
pub fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1)
}

static EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

fn now_ms() -> u64 {
    EPOCH.elapsed().as_millis() as u64
}

/// When a view last drew a card: a view's jobs for cards it drew on
/// without are dropped ([`ABANDON`]).
#[derive(Debug)]
pub struct ViewClock(AtomicU64);

impl Default for ViewClock {
    fn default() -> Self {
        ViewClock(AtomicU64::new(now_ms()))
    }
}

impl ViewClock {
    /// The view drew a card just now.
    pub fn drawn(&self) {
        self.0.store(now_ms(), Ordering::Relaxed);
    }

    /// How long ago it last drew one.
    pub fn age(&self) -> Duration {
        Duration::from_millis(now_ms().saturating_sub(self.0.load(Ordering::Relaxed)))
    }
}

/// A queued job's handle: when its view last asked for it.
#[derive(Debug)]
pub struct Ticket {
    touched: AtomicU64,
    cancelled: AtomicBool,
    /// The clock of the view whose job it is.
    view: Option<Arc<ViewClock>>,
    /// Set when it was dropped as abandoned.
    abandoned: AtomicBool,
}

impl Ticket {
    fn new(view: Option<Arc<ViewClock>>) -> Arc<Self> {
        Arc::new(Self {
            touched: AtomicU64::new(now_ms()),
            cancelled: AtomicBool::new(false),
            view,
            abandoned: AtomicBool::new(false),
        })
    }

    /// Whether it was dropped because its view drew on without it.
    pub fn abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Relaxed)
    }

    /// Whether its view has drawn for [`ABANDON`] since it last drew this.
    fn left_behind(&self) -> bool {
        let Some(view) = &self.view else { return false };
        let drawn = view.0.load(Ordering::Relaxed);
        drawn.saturating_sub(self.touched.load(Ordering::Relaxed)) > ABANDON.as_millis() as u64
    }

    /// The view still wants it: it was drawn again.
    pub fn touch(&self) {
        self.touched.store(now_ms(), Ordering::Relaxed);
    }

    /// Drops the job if it hasn't started.
    #[cfg(test)]
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    fn age(&self, now: u64) -> Duration {
        Duration::from_millis(now.saturating_sub(self.touched.load(Ordering::Relaxed)))
    }
}

type Work = Box<dyn FnOnce() + Send>;

/// What a job is, for the queue's choices.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub class: Class,
    /// The card's cache key, so a view's job drops a background one for
    /// the same card.
    pub key: Option<blake3::Hash>,
    /// A 2× render.
    pub heavy: bool,
    /// The set it's for (0: none), for [`Queue::cancel_group`].
    pub group: u64,
}

struct Entry {
    spec: Spec,
    seq: u64,
    ticket: Arc<Ticket>,
    work: Work,
}

impl Entry {
    /// The class it counts as now: a view's job its view stopped asking
    /// for is background.
    fn class(&self, now: u64) -> Class {
        if self.spec.class == Class::View && self.ticket.age(now) > STALE { Class::Background } else { self.spec.class }
    }
}

#[derive(Default)]
struct Inner {
    queued: Vec<Entry>,
    seq: u64,
    workers: usize,
    running_background: usize,
    running_heavy: usize,
    shut_down: bool,
    /// How many view jobs were dropped as abandoned.
    abandoned: u64,
}

impl Inner {
    /// The job to run next, taken from the queue, with the class it ran
    /// as; dropping canceled jobs on the way.
    fn take(&mut self, now: u64) -> Option<(Entry, Class)> {
        self.queued.retain(|entry| {
            if entry.ticket.cancelled.load(Ordering::Relaxed) {
                return false;
            }
            let abandoned = entry.spec.class == Class::View && entry.ticket.left_behind();
            if abandoned {
                entry.ticket.abandoned.store(true, Ordering::Relaxed);
                self.abandoned += 1;
            }
            !abandoned
        });
        let background_ok = self.workers <= 1 || self.running_background + 1 < self.workers;
        let heavy_ok = self.running_heavy < HEAVY_AT_ONCE;
        let best = self
            .queued
            .iter()
            .enumerate()
            .filter(|(_, entry)| heavy_ok || !entry.spec.heavy)
            .map(|(ix, entry)| (ix, entry.class(now), entry.seq))
            .filter(|&(_, class, _)| background_ok || class != Class::Background)
            // Views newest first; the rest oldest first.
            .min_by_key(|&(_, class, seq)| (class, if class == Class::View { u64::MAX - seq } else { seq }))?;
        let (ix, class, _) = best;
        let entry = self.queued.remove(ix);
        if class == Class::Background {
            self.running_background += 1;
        }
        if entry.spec.heavy {
            self.running_heavy += 1;
        }
        Some((entry, class))
    }

    fn finished(&mut self, class: Class, heavy: bool) {
        if class == Class::Background {
            self.running_background -= 1;
        }
        if heavy {
            self.running_heavy -= 1;
        }
    }
}

/// The queue and its workers. Cloning shares them.
#[derive(Clone)]
pub struct Queue(Arc<(Mutex<Inner>, Condvar)>);

impl Queue {
    /// A queue with `workers` threads drawing from it.
    pub fn start(workers: usize) -> Self {
        let queue = Self::paused(workers);
        for n in 0..workers {
            let queue = queue.clone();
            std::thread::Builder::new()
                .name(format!("card-render-{n}"))
                .spawn(move || queue.work())
                .expect("a card render thread starts");
        }
        queue
    }

    /// A queue no thread runs (the tests take jobs with [`Queue::run_next`]),
    /// choosing as if `workers` ran it.
    pub fn paused(workers: usize) -> Self {
        Self(Arc::new((Mutex::new(Inner { workers: workers.max(1), ..Default::default() }), Condvar::new())))
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues `work`, a view's with the view's clock. A view's or
    /// prefetch's job drops the background jobs queued for the same card
    /// (it saves the render they would).
    pub fn push(&self, spec: Spec, view: Option<Arc<ViewClock>>, work: impl FnOnce() + Send + 'static) -> Arc<Ticket> {
        let ticket = Ticket::new(view);
        let mut inner = self.inner();
        if spec.class != Class::Background
            && let Some(key) = spec.key
        {
            inner.queued.retain(|entry| entry.spec.class != Class::Background || entry.spec.key != Some(key));
        }
        inner.seq += 1;
        let seq = inner.seq;
        inner.queued.push(Entry { spec, seq, ticket: ticket.clone(), work: Box::new(work) });
        drop(inner);
        self.0.1.notify_one();
        ticket
    }

    /// Drops the queued jobs of `group` (a set closed).
    pub fn cancel_group(&self, group: u64) {
        self.inner().queued.retain(|entry| entry.spec.group != group);
    }

    /// How many jobs wait.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.inner().queued.len()
    }

    /// How many view jobs were dropped as abandoned so far.
    #[cfg(test)]
    pub fn abandoned(&self) -> u64 {
        self.inner().abandoned
    }

    /// Runs the next job on this thread, if one may start; returns the
    /// class it ran as.
    #[cfg(test)]
    pub fn run_next(&self) -> Option<Class> {
        let (entry, class) = self.inner().take(now_ms())?;
        let heavy = entry.spec.heavy;
        (entry.work)();
        self.inner().finished(class, heavy);
        self.0.1.notify_all();
        Some(class)
    }

    /// A worker: runs jobs as they come, until the queue shuts down.
    fn work(&self) {
        loop {
            let (entry, class) = {
                let mut inner = self.inner();
                loop {
                    if inner.shut_down {
                        return;
                    }
                    if let Some(next) = inner.take(now_ms()) {
                        break next;
                    }
                    // A stale view's job may become runnable without a push.
                    let wait = if inner.queued.is_empty() { Duration::from_secs(60) } else { STALE };
                    inner = self.0.1.wait_timeout(inner, wait).unwrap_or_else(|e| e.into_inner()).0;
                }
            };
            let heavy = entry.spec.heavy;
            // A panic is the job's to report (it catches its own); the
            // worker carries on either way.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(entry.work));
            self.inner().finished(class, heavy);
            self.0.1.notify_all();
        }
    }

    /// Stops the workers once they finish what they're drawing.
    #[cfg(test)]
    pub fn shut_down(&self) {
        self.inner().shut_down = true;
        self.0.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn spec(class: Class) -> Spec {
        Spec { class, key: None, heavy: false, group: 0 }
    }

    /// Pushes a job that records `name` when it runs.
    fn push(queue: &Queue, spec: Spec, name: &'static str, log: &Arc<Mutex<Vec<&'static str>>>) -> Arc<Ticket> {
        let log = log.clone();
        queue.push(spec, None, move || log.lock().unwrap().push(name))
    }

    fn drain(queue: &Queue) {
        while queue.run_next().is_some() {}
    }

    #[test]
    fn views_go_first_newest_first_then_prefetches_then_the_background_in_order() {
        let queue = Queue::paused(4);
        let log = Arc::new(Mutex::new(Vec::new()));
        push(&queue, spec(Class::Background), "warm 1", &log);
        push(&queue, spec(Class::Background), "warm 2", &log);
        push(&queue, spec(Class::View), "view a", &log);
        push(&queue, spec(Class::Prefetch), "hover", &log);
        push(&queue, spec(Class::View), "view b", &log);
        drain(&queue);
        assert_eq!(*log.lock().unwrap(), ["view b", "view a", "hover", "warm 1", "warm 2"]);
    }

    #[test]
    fn a_view_no_longer_drawn_waits_behind_the_others_until_it_asks_again() {
        let mut inner = Inner { workers: 4, ..Default::default() };
        let entry = |name: &'static str, class, seq| Entry {
            spec: Spec { key: Some(blake3::hash(name.as_bytes())), ..spec(class) },
            seq,
            ticket: Ticket::new(None),
            work: Box::new(|| ()),
        };
        inner.queued.push(entry("scrolled away", Class::View, 1));
        inner.queued.push(entry("warm", Class::Background, 2));
        inner.queued.push(entry("hover", Class::Prefetch, 3));
        let later = now_ms() + STALE.as_millis() as u64 + 100;
        inner.queued.push(entry("back", Class::View, 4));
        // Only "back" is drawn again by then.
        inner.queued[3].ticket.touched.store(later, Ordering::Relaxed);
        let name = |taken: Option<(Entry, Class)>| taken.map(|(entry, class)| (entry.spec.key, class));
        let key = |name: &str| Some(blake3::hash(name.as_bytes()));
        // "scrolled away" wasn't drawn for longer than STALE: background,
        // still ahead of the warm queued after it.
        assert_eq!(name(inner.take(later)), Some((key("back"), Class::View)));
        assert_eq!(name(inner.take(later)), Some((key("hover"), Class::Prefetch)));
        assert_eq!(name(inner.take(later)), Some((key("scrolled away"), Class::Background)));

        // Asking again makes it a view's job again.
        let mut inner = Inner { workers: 4, ..Default::default() };
        inner.queued.push(entry("hover", Class::Prefetch, 1));
        inner.queued.push(entry("asked again", Class::View, 2));
        inner.queued[1].ticket.touched.store(later, Ordering::Relaxed);
        assert_eq!(name(inner.take(later)), Some((key("asked again"), Class::View)));
    }

    #[test]
    fn cancelled_jobs_and_closed_sets_are_dropped() {
        let queue = Queue::paused(4);
        let log = Arc::new(Mutex::new(Vec::new()));
        let ticket = push(&queue, spec(Class::View), "closed tab", &log);
        push(&queue, Spec { group: 7, ..spec(Class::Background) }, "old set", &log);
        push(&queue, Spec { group: 8, ..spec(Class::Background) }, "new set", &log);
        ticket.cancel();
        queue.cancel_group(7);
        drain(&queue);
        assert_eq!(*log.lock().unwrap(), ["new set"]);
        assert_eq!(queue.len(), 0);
    }

    /// A fling: the view drew on without a card for longer than
    /// [`ABANDON`], so its job goes; one it still draws stays, and so do
    /// jobs of a view not drawn at all (a tab switched away).
    #[test]
    fn a_views_job_for_a_card_it_drew_on_without_is_dropped() {
        let queue = Queue::paused(4);
        let log = Arc::new(Mutex::new(Vec::new()));
        let (view, away) = (Arc::new(ViewClock::default()), Arc::new(ViewClock::default()));
        let record = |name: &'static str, clock: &Arc<ViewClock>| {
            let log = log.clone();
            queue.push(spec(Class::View), Some(clock.clone()), move || log.lock().unwrap().push(name))
        };
        let gone = record("scrolled past", &view);
        let kept = record("still drawn", &view);
        let switched = record("tab switched away", &away);
        let later = now_ms() + ABANDON.as_millis() as u64 + 50;
        view.0.store(later, Ordering::Relaxed);
        kept.touched.store(later, Ordering::Relaxed);
        drain(&queue);
        // Views newest first.
        assert_eq!(*log.lock().unwrap(), ["tab switched away", "still drawn"]);
        assert!(gone.abandoned() && !kept.abandoned() && !switched.abandoned());
        assert_eq!(queue.abandoned(), 1);
    }

    #[test]
    fn a_view_drops_the_background_job_for_the_same_card() {
        let queue = Queue::paused(4);
        let log = Arc::new(Mutex::new(Vec::new()));
        let key = blake3::hash(b"card");
        push(&queue, Spec { key: Some(key), ..spec(Class::Background) }, "warm card", &log);
        push(&queue, Spec { key: Some(blake3::hash(b"other")), ..spec(Class::Background) }, "warm other", &log);
        push(&queue, Spec { key: Some(key), ..spec(Class::View) }, "view card", &log);
        drain(&queue);
        assert_eq!(*log.lock().unwrap(), ["view card", "warm other"]);
    }

    #[test]
    fn the_background_leaves_a_worker_free_and_heavy_renders_are_bounded() {
        let mut inner = Inner { workers: 3, ..Default::default() };
        let entry = |spec: Spec, seq| Entry { spec, seq, ticket: Ticket::new(None), work: Box::new(|| ()) };
        for seq in 0..3 {
            inner.queued.push(entry(spec(Class::Background), seq));
        }
        let now = now_ms();
        assert!(inner.take(now).is_some());
        assert!(inner.take(now).is_some());
        assert!(inner.take(now).is_none(), "the last worker is kept for views");
        inner.queued.push(entry(spec(Class::View), 9));
        assert_eq!(inner.take(now).map(|(_, class)| class), Some(Class::View));
        inner.finished(Class::Background, false);
        assert!(inner.take(now).is_some(), "a worker came free");

        let mut inner = Inner { workers: 16, ..Default::default() };
        for seq in 0..HEAVY_AT_ONCE as u64 + 1 {
            inner.queued.push(entry(Spec { heavy: true, ..spec(Class::View) }, seq));
        }
        inner.queued.push(entry(spec(Class::View), 0));
        for _ in 0..HEAVY_AT_ONCE {
            assert!(inner.take(now).unwrap().0.spec.heavy);
        }
        assert!(!inner.take(now).unwrap().0.spec.heavy, "a 1× render may still start");
        assert!(inner.take(now).is_none(), "the fifth 2× render waits");
        inner.finished(Class::View, true);
        assert!(inner.take(now).unwrap().0.spec.heavy);
    }

    #[test]
    fn workers_run_everything_pushed() {
        let queue = Queue::start(3);
        let (sender, receiver) = std::sync::mpsc::channel();
        for n in 0..20 {
            let sender = sender.clone();
            let class = [Class::View, Class::Prefetch, Class::Background][n % 3];
            queue.push(spec(class), None, move || sender.send(n).unwrap());
        }
        let mut got: Vec<usize> = (0..20).map(|_| receiver.recv_timeout(Duration::from_secs(10)).unwrap()).collect();
        got.sort();
        assert_eq!(got, (0..20).collect::<Vec<_>>());
        queue.shut_down();
    }
}
