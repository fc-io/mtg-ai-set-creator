//! What one view of a card draws this frame, decided without the window
//! ([`State::cell`]): its key, the copy it shows or what stands in for it,
//! and the job to start, if any.

use std::path::Path;
use std::time::Duration;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::{EntityId, SharedString};

use super::{HOLD, Job, RETRY_FAILED, Shared, Shown, State, queue, turn};

/// A view of a card, as drawn this frame.
pub(super) struct Cell<'a> {
    pub card: Shared<'a, Card>,
    pub set: Shared<'a, SetMeta>,
    pub root: &'a Path,
    pub opts: RenderOptions,
    /// Its size in device pixels.
    pub size: (u32, u32),
    pub turns: u8,
    pub slot: SharedString,
    /// The GPUI view it is drawn in.
    pub view: EntityId,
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
        let Cell { card, set, root, opts, size: (pw, ph), turns, slot, view } = cell;
        self.sweep();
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
                    job = Some(self.job(key, opts, (pw, ph), what, slot.clone(), queue::Class::View, Some(clock)));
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
