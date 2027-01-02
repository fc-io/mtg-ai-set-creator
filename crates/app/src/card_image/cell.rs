//! What one view of a card draws this frame, decided without the window
//! ([`State::cell`]): its key, the copy it shows or what stands in for it,
//! and the job to start, if any.
//!
//! A grid's views ([`Cell::grid`]: the Cards overviews, with hundreds or
//! tens of thousands of cards) differ in two ways:
//!
//! - a card is drawn, and its thumbnail kept ([`super::thumbs`]), at the
//!   smallest [`LADDER`] width at or above its width on screen
//!   ([`bucket`]); its copy on screen is made at its exact width, from the
//!   full render when it was just drawn, else from that thumbnail (or one
//!   a step or two wider), scaled smoothly. A window resized, a pane split
//!   or a zoom step draws a card again only when its width grows into
//!   another step, the disk holds a card's thumbnail per step rather than
//!   per width it was seen at, and memory one copy of it;
//! - a card the user scrolls into view quickly is drawn only once it has
//!   been in view for [`DWELL`]: quickly when the user scrolled the grid in
//!   the last [`DWELL`] ([`super::follow_scrolling`]) and another card came
//!   into view in it too. Any other is drawn at once: a grid opened, its
//!   filter changed, a jump, a slow scroll. While a grid flings past cards
//!   it shows what the caches have (a copy in memory or its thumbnail on
//!   disk, [`super::thumbs`]) and an outline for the rest, and draws and
//!   writes nothing for them.

use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::{EntityId, SharedString};

use super::{HOLD, Job, RETRY_FAILED, Shared, Shown, State, options_for, queue, thumbs, turn};

/// The widths in device pixels a grid's copies are made at: about a tenth
/// apart, and the full render's own 744 and 1488 (a copy as wide as the
/// render is the render).
pub(super) const LADDER: [u32; 34] = [
    64, 72, 80, 88, 96, 104, 116, 124, 136, 152, 168, 184, 200, 220, 244, 268, 296, 324, 356, 392, 432, 472, 520, 572,
    632, 692, 744, 820, 904, 996, 1096, 1204, 1324, 1488,
];

/// The width a grid's copy of a card `width` device pixels wide is made at:
/// the smallest [`LADDER`] width at or above it (past the ladder, its own).
pub(super) fn bucket(width: u32) -> u32 {
    LADDER.iter().copied().find(|&w| w >= width).unwrap_or(width)
}

/// `width` and the next `steps` - 1 ladder widths above it.
pub(super) fn wider(width: u32, steps: usize) -> impl Iterator<Item = u32> {
    let from = LADDER.iter().position(|w| *w >= width).unwrap_or(LADDER.len());
    std::iter::once(width).chain(LADDER[from..].iter().copied().filter(move |w| *w > width)).take(steps)
}

/// A card's height in device pixels for `width`.
pub(super) fn height_of(width: u32) -> u32 {
    let layout = card_render::Layout::m15();
    (width as f32 * layout.height as f32 / layout.width as f32).round() as u32
}

/// How long a card must be in view before a scrolling grid draws it.
pub(super) const DWELL: Duration = Duration::from_millis(100);
/// Cards coming into view within this of each other came in one frame.
const SAME_FRAME: Duration = Duration::from_millis(12);

/// A view of a card, as drawn this frame.
pub(super) struct Cell<'a> {
    pub card: Shared<'a, Card>,
    pub set: Shared<'a, SetMeta>,
    pub root: &'a Path,
    pub opts: RenderOptions,
    /// Its size on screen in device pixels.
    pub size: (u32, u32),
    pub turns: u8,
    pub slot: SharedString,
    /// The GPUI view it is drawn in.
    pub view: EntityId,
    /// One of a grid's cards.
    pub grid: bool,
}

/// What a view draws, and what it sets off.
pub(super) struct Drawn {
    pub shown: Shown,
    pub job: Option<Job>,
    /// Draw the view again after this, to show its outline.
    pub hold: Option<Duration>,
    /// Draw the view again after this: a card it shows waits to be drawn
    /// until it has been in view for [`DWELL`].
    pub dwell: Option<Duration>,
}

/// Since when a grid's card has been in view, and whether the grid was
/// still then.
pub(super) struct Seen {
    since: Instant,
    last: Instant,
    calm: bool,
}

/// When a grid view's frames brought cards into view, the last [`DWELL`].
#[derive(Default)]
pub(super) struct Motion {
    frames: VecDeque<Instant>,
}

impl State {
    /// The cache's clock: the time, moved on in tests.
    pub(super) fn now(&self) -> Instant {
        #[cfg(test)]
        return Instant::now() + self.test_clock;
        #[cfg(not(test))]
        Instant::now()
    }

    /// Whether a grid has been flinging past cards just now (cards came
    /// into view while others had, within [`DWELL`]): hovering the cards it
    /// scrolls under the pointer prefetches nothing then.
    pub(super) fn flinging(&self) -> bool {
        self.flung.is_some_and(|at| self.now() - at < DWELL)
    }

    /// Notes that the user scrolled grid `view` just now.
    pub(super) fn scrolled(&mut self, view: EntityId) {
        let now = self.now();
        self.scrolls.insert(view, now);
    }

    /// Notes that grid `view` draws `slot` now: whether it may be drawn
    /// (in view for [`DWELL`], or it came into view while the grid was
    /// still), and since when it has been in view.
    fn settled(&mut self, slot: &SharedString, view: EntityId, now: Instant) -> (bool, Instant) {
        if let Some(seen) = self.seen.get_mut(slot)
            && now - seen.last <= DWELL
        {
            seen.last = now;
            return (seen.calm || now - seen.since >= DWELL, seen.since);
        }
        let scrolling = self.scrolls.get(&view).is_some_and(|at| now - *at < DWELL);
        let motion = self.motion.entry(view).or_default();
        while motion.frames.front().is_some_and(|at| now - *at > DWELL) {
            motion.frames.pop_front();
        }
        // Still unless the user scrolls it and an earlier frame of the last
        // DWELL brought cards in too: cards that come into view otherwise
        // (the grid opened, a filter changed) aren't passed in a fling.
        let calm = !scrolling || motion.frames.iter().all(|at| now - *at < SAME_FRAME);
        if motion.frames.back().is_none_or(|at| now - *at >= SAME_FRAME) {
            motion.frames.push_back(now);
        }
        if !calm {
            self.flung = Some(now);
        }
        self.seen.insert(slot.clone(), Seen { since: now, last: now, calm });
        (calm, now)
    }

    /// Forgets the grids' cards out of view and views that stopped.
    pub(super) fn sweep_motion(&mut self, now: Instant) {
        self.seen.retain(|_, seen| now - seen.last <= DWELL * 4);
        self.scrolls.retain(|_, at| now - *at <= DWELL * 4);
        self.motion.retain(|_, motion| motion.frames.back().is_some_and(|at| now - *at <= DWELL));
        self.missed.clear();
    }

    /// What `cell` draws now, and the job to start for it.
    pub(super) fn cell(&mut self, cell: Cell) -> Drawn {
        let Cell { card, set, root, mut opts, size: (pw, ph), turns, slot, view, grid } = cell;
        self.sweep();
        // A grid's card is drawn (and its thumbnail kept) at its ladder
        // width, its copy made at its own; any other card at its own.
        let (cw, ch) = if grid { (bucket(pw), height_of(bucket(pw))) } else { (pw, ph) };
        opts.scale = options_for(cw).scale;
        let now = self.now();
        let (settled, since) = if grid { self.settled(&slot, view, now) } else { (true, now) };
        let clock = self.clock(view);
        let set_id = self.keys.sets.id(set, root);
        let epoch = self.files_epoch;
        let key = self.keys.key_for(&slot, card, set_id, &opts, epoch, Some(view));
        let mut job = None;
        let mut deferred = false;
        let image = if let Some(key) = key {
            let wanted = (key, pw);
            if let Some(ticket) = self.tickets.get(&wanted) {
                // Still on screen: its job keeps its place ahead of the rest.
                ticket.touch();
            }
            let mut image = self.touch(&wanted);
            if image.is_some() {
                self.show(slot.clone(), wanted);
                if grid {
                    self.drop_other_widths(wanted);
                }
            } else {
                let (stand_in, exact) = self.stand_in(key, pw, &slot);
                image = stand_in;
                if !exact {
                    self.watch(wanted, view);
                }
                let free = !exact
                    && !self.pending.contains(&wanted)
                    && !self.busy.contains(&slot)
                    && self.failed.get(&key).is_none_or(|failed| failed.at.elapsed() > RETRY_FAILED);
                deferred = !exact && !settled;
                // While it flings past: its thumbnail if it has one, nothing drawn.
                let cached_only =
                    deferred && self.thumbs.is_some() && thumbs::kept(cw) && !self.missed.contains(&wanted);
                if free
                    && (settled || cached_only)
                    && let Some((set, root)) = self.keys.sets.get(set_id)
                {
                    self.pending.insert(wanted);
                    self.busy.insert(slot.clone());
                    let what = (card.to_arc(), set, root);
                    let mut new = self.job(key, opts, (pw, ph), what, slot.clone(), queue::Class::View, Some(clock));
                    new.grid = grid;
                    new.cached_only = !settled;
                    new.bucket = (cw, ch);
                    job = Some(new);
                }
            }
            image
        } else {
            // Its key is being made: what it showed, meanwhile.
            self.slots.get(&slot).and_then(|old| self.sized.get(old)).map(|sized| sized.image.clone())
        };
        // One timer a view, to draw the cards waiting once they may be.
        let mut dwell = None;
        if deferred && self.dwelling.insert(view) {
            dwell = Some((since + DWELL).saturating_duration_since(now) + Duration::from_millis(2));
        }
        let mut hold = None;
        let shown = match image {
            Some(image) if !turns.is_multiple_of(4) => {
                let fade = self.arrived(&slot, pw);
                Shown::Image(turn::turned(self, &slot, image, turns), fade)
            }
            Some(image) => Shown::Image(image, self.arrived(&slot, pw)),
            None => match key.and_then(|key| self.failed.get(&key)) {
                Some(failed) => Shown::Failed(failed.message.clone()),
                // Passed in a fling: its outline at once.
                None if deferred => Shown::Waiting(self.wait_at_least(&slot, HOLD)),
                None => {
                    let waited = self.wait(&slot);
                    // One timer a view, to draw its outlines when their hold is over.
                    if waited < HOLD && self.holding.insert(view) {
                        hold = Some(HOLD - waited);
                    }
                    Shown::Waiting(waited)
                }
            },
        };
        Drawn { shown, job, hold, dwell }
    }
}

#[cfg(test)]
mod tests {
    use super::{LADDER, bucket};

    #[test]
    fn wider_widths_are_the_next_steps_up() {
        use super::wider;
        assert_eq!(wider(356, 3).collect::<Vec<_>>(), [356, 392, 432]);
        assert_eq!(wider(1488, 3).collect::<Vec<_>>(), [1488]);
        assert_eq!(wider(2000, 3).collect::<Vec<_>>(), [2000]);
    }

    #[test]
    fn the_ladder_is_a_tenth_apart_at_most_and_a_copy_is_never_smaller() {
        for pair in LADDER.windows(2) {
            assert!(pair[1] > pair[0]);
            let step = pair[1] as f32 / pair[0] as f32;
            assert!(step <= 1.13, "{pair:?}");
        }
        for width in 40..1600 {
            let b = bucket(width);
            assert!(b >= width);
            if (64..=1488).contains(&width) {
                assert!(b as f32 <= width as f32 * 1.13 + 1., "{width} → {b}");
            }
        }
        assert_eq!(bucket(744), 744);
        assert_eq!(bucket(2000), 2000);
    }
}
