//! What one view of a card draws this frame, decided without the window
//! ([`State::cell`]): its key, the copy it shows or what stands in for it,
//! and the job to start, if any.
//!
//! A grid's card ([`Cell::grid`]: the Cards overviews, with hundreds or
//! tens of thousands of cards) is drawn, and its thumbnail kept
//! ([`super::thumbs`]), at the smallest [`LADDER`] width at or above its
//! width on screen ([`bucket`]); its copy on screen is made at its exact
//! width, from the full render when it was just drawn, else from that
//! thumbnail (or one a step or two wider), scaled smoothly. A window
//! resized, a pane split or a zoom step draws a card again only when its
//! width grows into another step, the disk holds a card's thumbnail per
//! step rather than per width it was seen at, and memory one copy of it.

use std::path::Path;
use std::time::Duration;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::{EntityId, SharedString};

use super::{HOLD, Job, RETRY_FAILED, Shared, Shown, State, options_for, queue, turn};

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
}

impl State {
    /// What `cell` draws now, and the job to start for it.
    pub(super) fn cell(&mut self, cell: Cell) -> Drawn {
        let Cell { card, set, root, mut opts, size: (pw, ph), turns, slot, view, grid } = cell;
        self.sweep();
        // A grid's card is drawn (and its thumbnail kept) at its ladder
        // width, its copy made at its own; any other card at its own.
        let (cw, ch) = if grid { (bucket(pw), height_of(bucket(pw))) } else { (pw, ph) };
        opts.scale = options_for(cw).scale;
        let clock = self.clock(view);
        let set_id = self.keys.sets.id(set, root);
        let epoch = self.files_epoch;
        let key = self.keys.key_for(&slot, card, set_id, &opts, epoch, Some(view));
        let mut job = None;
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
                let start = !exact
                    && !self.pending.contains(&wanted)
                    && !self.busy.contains(&slot)
                    && self.failed.get(&key).is_none_or(|failed| failed.at.elapsed() > RETRY_FAILED);
                if start && let Some((set, root)) = self.keys.sets.get(set_id) {
                    self.pending.insert(wanted);
                    self.busy.insert(slot.clone());
                    let what = (card.to_arc(), set, root);
                    let mut new = self.job(key, opts, (pw, ph), what, slot.clone(), queue::Class::View, Some(clock));
                    new.grid = grid;
                    new.bucket = (cw, ch);
                    job = Some(new);
                }
            }
            image
        } else {
            // Its key is being made: what it showed, meanwhile.
            self.slots.get(&slot).and_then(|old| self.sized.get(old)).map(|sized| sized.image.clone())
        };
        let mut hold = None;
        let shown = match image {
            Some(image) if !turns.is_multiple_of(4) => {
                let fade = self.arrived(&slot, pw);
                Shown::Image(turn::turned(self, &slot, image, turns), fade)
            }
            Some(image) => Shown::Image(image, self.arrived(&slot, pw)),
            None => match key.and_then(|key| self.failed.get(&key)) {
                Some(failed) => Shown::Failed(failed.message.clone()),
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
        Drawn { shown, job, hold }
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
