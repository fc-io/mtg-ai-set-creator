//! Drawing one card at one size, off the main thread, and taking in what
//! it made: every job sends its result (or, dropped from the queue, that
//! it was dropped) to one task, which takes in all that came at once and
//! draws again only the views waiting for them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use image::RgbaImage;

use super::cell::height_of;
use super::{CardImages, Failed, RETRY_FAILED, SizedKey, State, log, queue, redraw, render_image, store, thumbs};

/// Drawing one card at one size, off the main thread.
pub(super) struct Job {
    pub(super) key: blake3::Hash,
    pub(super) opts: RenderOptions,
    pub(super) size: (u32, u32),
    pub(super) card: Arc<Card>,
    pub(super) set: Arc<SetMeta>,
    pub(super) root: PathBuf,
    /// The full render, if memory has it.
    pub(super) full: Option<Arc<RgbaImage>>,
    pub(super) disk: Option<PathBuf>,
    pub(super) slot: SharedString,
    pub(super) log: bool,
    /// [`queue::Class::View`] for a view waiting for it, `Prefetch` for a
    /// [`super::prefetch`].
    pub(super) class: queue::Class,
    /// The clock of the view that asked ([`queue::ViewClock`]).
    pub(super) clock: Option<Arc<queue::ViewClock>>,
    /// Where thumbnails are kept ([`thumbs`]).
    pub(super) thumbs: Option<PathBuf>,
    /// Made ahead of a grid's scrolling ([`super::ahead`]): no view waits
    /// for it yet, and a view that comes to want it asks for its own.
    pub(super) ahead: bool,
    /// The set or grid it's for ([`queue::Queue::cancel_group`]).
    pub(super) group: u64,
    /// One of a grid's copies ([`super::cell`]): kept as a thumbnail, its
    /// full render not kept in memory.
    pub(super) grid: bool,
    /// Only from what the caches have (a grid flinging past the card):
    /// never drawn.
    pub(super) cached_only: bool,
    /// A grid's copy's ladder width and height ([`super::cell::bucket`]):
    /// its thumbnail's size; `size` for any other.
    pub(super) bucket: (u32, u32),
}

/// What a job made: the full render if it was new, and the display copy.
pub(super) struct Made {
    full: Option<Arc<RgbaImage>>,
    sized: anyhow::Result<RenderImage>,
    /// A grid's copy: its full render isn't kept in memory, so a format
    /// scrolled through doesn't push out the renders of the cards opened.
    small: bool,
    pub(super) from: Source,
}

/// Where a job's copy came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Source {
    Memory,
    Thumbnail,
    Disk,
    Render,
    /// A [`Job::cached_only`] with nothing cached.
    Missed,
}

/// A job's result, sent to the task taking them in ([`take_in`]).
pub(super) struct Arrival {
    wanted: SizedKey,
    ahead: bool,
    slot: SharedString,
    requested: Instant,
    log: bool,
    /// `None`: dropped from the queue before it ran.
    made: Option<Made>,
}

#[cfg(test)]
impl Arrival {
    /// With what the job made.
    pub(super) fn with(mut self, made: Made) -> Arrival {
        self.made = Some(made);
        self
    }

    /// Where the job's copy came from, if it ran.
    pub(super) fn source(&self) -> Option<Source> {
        self.made.as_ref().map(|made| made.from)
    }
}

#[cfg(test)]
impl Made {
    /// A job's result of `image`, made without drawing; with its full
    /// render if `full`.
    pub(super) fn fake(image: RgbaImage, full: Option<Arc<RgbaImage>>, grid: bool) -> Made {
        Made { full, sized: Ok(render_image(image)), small: grid, from: Source::Render }
    }
}

/// Sends a job's result, or, if the job is dropped unrun, that it was.
struct Reply {
    send: UnboundedSender<Arrival>,
    arrival: Option<Arrival>,
}

impl Reply {
    fn send(mut self, made: Made) {
        if let Some(mut arrival) = self.arrival.take() {
            arrival.made = Some(made);
            let _ = self.send.unbounded_send(arrival);
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(arrival) = self.arrival.take() {
            let _ = self.send.unbounded_send(arrival);
        }
    }
}

impl Job {
    /// The record of the job's result, still without it ([`Arrival::with`]).
    pub(super) fn arrival(&self) -> Arrival {
        let wanted = (self.key, self.size.0);
        Arrival {
            wanted,
            ahead: self.ahead,
            slot: self.slot.clone(),
            requested: Instant::now(),
            log: self.log,
            made: None,
        }
    }

    /// Queues the job ([`queue`]); what it makes is taken in by [`take_in`].
    pub(super) fn spawn(self, cx: &App) {
        let wanted = (self.key, self.size.0);
        let Some(images) = cx.try_global::<CardImages>() else {
            return;
        };
        let Some(queue) = images.0.borrow().queue.clone() else {
            return;
        };
        let send = arrivals(&mut images.0.borrow_mut(), cx);
        let reply = Reply { send, arrival: Some(self.arrival()) };
        let spec =
            queue::Spec { class: self.class, key: Some(self.key), heavy: self.opts.scale >= 2, group: self.group };
        let (clock, ahead) = (self.clock.clone(), self.ahead);
        let ticket = queue.push(spec, clock, move || reply.send(self.run()));
        if !ahead {
            images.0.borrow_mut().tickets.insert(wanted, ticket);
        }
    }

    /// Makes the copy: from the full render in memory; else, for a grid's
    /// copy, from its thumbnail ([`thumbs`]); else from the full render on
    /// disk or drawn now. A grid's copy new to the disk is kept as a
    /// thumbnail, and its full render isn't written: tens of thousands of
    /// those would churn the disk cache for a format scrolled through.
    pub(super) fn run(self) -> Made {
        let started = Instant::now();
        let (w, h) = self.size;
        let (bw, bh) = self.bucket;
        let thumbs = self.thumbs.as_deref().filter(|_| self.grid && thumbs::kept(bw));
        // A grid's copy from the thumbnail at its ladder width, or one a
        // step or two wider (the window got smaller), scaled smoothly.
        if self.full.is_none()
            && let Some(dir) = thumbs
            && let Some(image) = super::cell::wider(bw, 3).find_map(|b| thumbs::load(dir, &self.key, b, height_of(b)))
        {
            let from_width = image.width();
            let sized = if image.dimensions() == (w, h) { image } else { store::downscale(&image, w, h) };
            if self.log {
                self::log(format_args!(
                    "card image {} {w}px: from its {from_width}px thumbnail {} ms",
                    self.slot,
                    started.elapsed().as_millis()
                ));
            }
            return Made { full: None, sized: Ok(render_image(sized)), small: true, from: Source::Thumbnail };
        }
        if self.cached_only && self.full.is_none() {
            let sized = Err(anyhow::anyhow!("not in the caches"));
            return Made { full: None, sized, small: true, from: Source::Missed };
        }
        let full_size = self.opts.size();
        let mut new_full = None;
        let mut from = Source::Memory;
        let full = match self.full {
            Some(full) => full,
            None => {
                let cached = self.disk.as_deref().and_then(|dir| store::load_disk(dir, &self.key, full_size));
                let full = match cached {
                    Some(image) => {
                        from = Source::Disk;
                        image
                    }
                    None => {
                        from = Source::Render;
                        match draw(&self.card, &self.set, &self.root, &self.opts) {
                            Ok(image) => {
                                if thumbs.is_none()
                                    && let Some(dir) = &self.disk
                                    && let Err(err) = store::save_disk(dir, &self.key, &image)
                                {
                                    eprintln!("card image cache: {err:#}");
                                }
                                image
                            }
                            Err(err) => {
                                return Made { full: None, sized: Err(err), small: self.grid, from };
                            }
                        }
                    }
                };
                let full = Arc::new(full);
                new_full = Some(full.clone());
                full
            }
        };
        let got_full = started.elapsed();
        let sized = store::downscale(&full, w, h);
        // The thumbnail at the ladder width, from the full render; a card a
        // grid flings past leaves nothing on disk.
        if let Some(dir) = thumbs
            && !self.cached_only
            && !thumbs::has(dir, &self.key, bw)
        {
            let copy = if (bw, bh) == (w, h) { None } else { Some(store::downscale(&full, bw, bh)) };
            if let Err(err) = thumbs::save(dir, &self.key, copy.as_ref().unwrap_or(&sized)) {
                eprintln!("card thumbnail cache: {err:#}");
            }
        }
        if self.log {
            self::log(format_args!(
                "card image {} {w}px: full {}× from {from:?} {} ms, scaled {} ms",
                self.slot,
                self.opts.scale,
                got_full.as_millis(),
                (started.elapsed() - got_full).as_millis()
            ));
        }
        Made { full: new_full, sized: Ok(render_image(sized)), small: self.grid, from }
    }
}

/// Where jobs send what they made: the task taking it in, started with
/// the first job.
fn arrivals(state: &mut State, cx: &App) -> UnboundedSender<Arrival> {
    if let Some(send) = &state.arrivals {
        return send.clone();
    }
    let (send, mut arrived) = unbounded::<Arrival>();
    state.arrivals = Some(send.clone());
    cx.spawn(async move |cx| {
        while let Some(first) = arrived.next().await {
            let mut batch = vec![first];
            while let Ok(more) = arrived.try_recv() {
                batch.push(more);
            }
            cx.update(|cx| take_in(batch, cx));
        }
    })
    .detach();
    send
}

/// Takes in what jobs made, together ([`State::arrive`]); then draws the
/// views that waited for them once each.
fn take_in(batch: Vec<Arrival>, cx: &mut App) {
    let Some(images) = cx.try_global::<CardImages>() else {
        return;
    };
    let mut views: Vec<EntityId> = Vec::new();
    let mut retry: Vec<EntityId> = Vec::new();
    {
        let mut state = images.0.borrow_mut();
        for arrival in batch {
            let arrived = state.arrive(arrival);
            views.extend(arrived.views);
            retry.extend(arrived.retry);
        }
    }
    if !retry.is_empty() {
        // Draw again once it may be retried.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(RETRY_FAILED).await;
            cx.update(|cx| redraw(cx, retry));
        })
        .detach();
    }
    views.sort();
    views.dedup();
    redraw(cx, views);
}

/// The views to draw again for a job's result: now, and once its failure
/// may be retried.
pub(super) struct Arrived {
    pub views: Vec<EntityId>,
    pub retry: Vec<EntityId>,
}

impl State {
    /// Takes in what a job made: the copy and the full render into memory,
    /// or the failure with its message.
    pub(super) fn arrive(&mut self, arrival: Arrival) -> Arrived {
        let mut out = Arrived { views: Vec::new(), retry: Vec::new() };
        let Arrival { wanted, ahead, slot, requested, log, made } = arrival;
        let (key, _) = wanted;
        let (ticket, watchers) = if ahead {
            // A view waiting for it has a job of its own.
            (None, self.watchers.get(&wanted).cloned().unwrap_or_default())
        } else {
            self.pending.remove(&wanted);
            self.busy.remove(&slot);
            (self.tickets.remove(&wanted), self.watchers.remove(&wanted).unwrap_or_default())
        };
        let Some(made) = made else {
            // Dropped from the queue: a view still drawing it asks again.
            // One that drew on without it doesn't need to.
            if !ahead && !ticket.is_some_and(|ticket| ticket.abandoned()) {
                out.views = watchers;
            }
            return out;
        };
        let source = made.from;
        if source == Source::Missed {
            // Drawn once the grid stops there.
            self.missed.insert(wanted);
            return out;
        }
        if let (Some(full), Some(cache), false) = (made.full, self.full.as_mut(), made.small) {
            cache.insert(key, full);
        }
        match made.sized {
            Ok(image) => {
                self.insert_sized(wanted, Arc::new(image));
                self.failed.remove(&key);
                if made.small {
                    // One grid copy of a card in memory: the others no view shows go.
                    self.drop_other_widths(wanted);
                }
            }
            Err(err) => {
                eprintln!("card image {slot}: could not draw the card: {err:#}");
                let message = format!("{err:#}").into();
                self.failed.insert(key, Failed { at: Instant::now(), message });
                out.retry = watchers.clone();
            }
        }
        if log {
            self::log(format_args!(
                "card image {slot} {}px: ready {} ms after it was asked for ({source:?})",
                wanted.1,
                requested.elapsed().as_millis()
            ));
        }
        out.views = watchers;
        out
    }
}

/// [`card_render::render`], with a panic in it as an error, so a card that
/// can't be drawn says why instead of never arriving.
pub(super) fn draw(card: &Card, set: &SetMeta, root: &Path, opts: &RenderOptions) -> anyhow::Result<RgbaImage> {
    catching(|| card_render::render(card, set, root, opts))
}

/// `f`'s result, or its panic as an error.
pub(super) fn catching<T>(f: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        Err(anyhow::anyhow!("the renderer panicked: {message}"))
    })
}
