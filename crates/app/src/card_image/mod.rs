//! Cards drawn as images, the way Cockatrice shows them: `card_render`
//! draws a card once, in the background, and every view shows that image
//! scaled smoothly to its exact size on screen.
//!
//! Two levels, as Cockatrice's `CardPictureLoader`: the full render
//! (744 × 1039, or 1488 × 2078 when a card is shown wider than that) in
//! memory and on disk ([`store`]), keyed by [`card_render::cache_key`];
//! and a copy per physical display width, handed to GPUI as a
//! `RenderImage`. An edit, new art or a new `set.toml` changes the key,
//! so the card is drawn again; until it is, a view shows, without
//! waiting, the closest thing memory has: another size of the same
//! render, the full render itself (scaled by the GPU), or what the view
//! showed before (its *slot*'s last image). With none of those, it shows
//! nothing for [`HOLD`], then a neutral outline, and fades the card in when
//! it comes. [`warm`] fills the caches when a set opens and [`prefetch`]
//! makes a card's copy before it is clicked, so that is rare. Copies a
//! slot no longer shows leave GPU memory at once and system memory past a
//! budget, least recently used first. A card that fails to draw (an error
//! or a panic in `card_render`) shows the error in its place, never a
//! silent blank, and is tried again after [`RETRY_FAILED`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::*;
use image::RgbaImage;

pub mod queue;
pub mod store;
mod turn;
mod warm;

pub use warm::{prefetch, prefetch_file, warm};

/// Full renders kept in memory: about 30 at 2× or 120 at 1×.
const FULL_BUDGET: usize = 384 << 20;
/// Display copies kept in memory; only those on screen are on the GPU.
const SIZED_BUDGET: usize = 256 << 20;
/// Renders kept on disk between runs.
const DISK_BUDGET: u64 = 1 << 30;
/// A card that failed to draw is tried again after this.
const RETRY_FAILED: Duration = Duration::from_secs(30);
/// How long a view with nothing to show yet stays empty before showing an
/// outline: a card that comes within a few frames just appears.
const HOLD: Duration = Duration::from_millis(180);
/// How long a card a view waited for takes to fade in.
const FADE: Duration = Duration::from_millis(100);
/// The time per frame the draw may spend making images from full renders
/// already in memory (about 1 ms each at 1×); the rest wait for a job.
const SYNC_BUDGET: Duration = Duration::from_millis(4);
const FRAME: Duration = Duration::from_millis(16);
/// How long a view's cache key is used again for the same card, set and
/// options ([`State::key_for`]) without asking the files: the watcher's
/// [`files_changed`] makes it ask at once; this is in case it can't.
const KEY_FRESH: Duration = Duration::from_millis(500);
/// Views whose keys are kept; past this, all are made again.
const KEYS_KEPT: usize = 4096;

/// A display copy: the full render's key and its width in pixels.
type SizedKey = (blake3::Hash, u32);

struct Sized {
    image: Arc<RenderImage>,
    used: u64,
}

#[derive(Default)]
struct State {
    full: Option<store::FullImages>,
    sized: HashMap<SizedKey, Sized>,
    sized_bytes: usize,
    /// What each view showed last.
    slots: HashMap<SharedString, SizedKey>,
    pending: HashSet<SizedKey>,
    /// Views with a job running: each starts at most one at a time, so
    /// zooming through sizes draws the last one, not every step.
    busy: HashSet<SharedString>,
    /// Renders that failed: when, and why.
    failed: HashMap<blake3::Hash, Failed>,
    /// Views drawn without an image yet.
    waiting: HashMap<SharedString, Waiting>,
    /// Views whose first image came after they waited: when, and the fade.
    fading: HashMap<SharedString, (Instant, Fade)>,
    /// The time spent this frame making images from full renders.
    sync_frame: Option<Instant>,
    sync_spent: Duration,
    /// Bumped when a set opens, so the last set's [`warm`] stops.
    warm_generation: u64,
    /// Evicted copies, to be dropped from the window's atlas at the next
    /// draw (which has the window).
    to_drop: Vec<Arc<RenderImage>>,
    /// The render workers ([`queue`]).
    queue: Option<queue::Queue>,
    /// The queued or running job of each copy pending, which its views
    /// keep fresh by drawing.
    tickets: HashMap<SizedKey, Arc<queue::Ticket>>,
    /// The turned copy each rotated view shows ([`turn`]).
    turned: HashMap<SharedString, turn::Turned>,
    tick: u64,
    disk: Option<PathBuf>,
    log: bool,
    /// Each view's last cache key ([`State::key_for`]).
    keys: HashMap<SharedString, KeyMemo>,
    /// The sets drawn lately, each with an id the keys name it by.
    sets: Vec<(SetMeta, u64)>,
    /// Bumped when the set's files change ([`files_changed`]).
    files_epoch: u64,
}

/// A view's cache key and what it was made from.
struct KeyMemo {
    card: Card,
    root: PathBuf,
    scale: u32,
    art: Option<String>,
    face: usize,
    set: u64,
    files_epoch: u64,
    at: Instant,
    key: blake3::Hash,
}

/// How many sets [`State::sets`] keeps (a window or two each).
const SETS_KEPT: usize = 4;

/// Makes every view ask the files for its cache key again: the watcher
/// saw files of the set change (art, a template, another card).
pub fn files_changed(cx: &App) {
    if let Some(images) = cx.try_global::<CardImages>() {
        images.0.borrow_mut().files_epoch += 1;
    }
}

struct Failed {
    at: Instant,
    message: SharedString,
}

struct Waiting {
    since: Instant,
    last: Instant,
    draws: u32,
}

/// A card fading in: the animation's id, and whether it fades in over the
/// outline (the view waited past [`HOLD`]) rather than over nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fade {
    id: u64,
    over_skeleton: bool,
}

/// What a view draws.
enum Shown {
    /// An image, fading in if the view waited for it.
    Image(Arc<RenderImage>, Option<Fade>),
    /// Nothing yet, for this long.
    Waiting(Duration),
    /// The card failed to draw: why.
    Failed(SharedString),
}

#[derive(Default)]
pub struct CardImages(RefCell<State>);

impl Global for CardImages {}

pub fn init(cx: &mut App) {
    let disk = store::disk_dir();
    if let Some(dir) = disk.clone() {
        cx.background_spawn(async move {
            store::prune_disk(&dir, DISK_BUDGET);
        })
        .detach();
    }
    std::sync::LazyLock::force(&START);
    cx.set_global(CardImages(RefCell::new(State {
        full: Some(store::FullImages::new(FULL_BUDGET)),
        queue: Some(queue::Queue::start(queue::workers())),
        disk,
        log: logging(),
        ..Default::default()
    })));
}

/// The size a card `width` points wide is drawn at: its width and height
/// in device pixels, and the width in points that gives exactly that.
pub fn pixel_size(width: Pixels, scale_factor: f32) -> (u32, u32, Pixels) {
    let w = (f32::from(width) * scale_factor).round().max(1.) as u32;
    let h =
        (w as f32 * card_render::Layout::m15().height as f32 / card_render::Layout::m15().width as f32).round() as u32;
    (w, h, px(w as f32 / scale_factor))
}

/// The card's height for a width, in points.
pub fn height_for(width: Pixels) -> Pixels {
    let layout = card_render::Layout::m15();
    width * (layout.height as f32 / layout.width as f32)
}

/// The corner radius of a card `width` wide: 0.05 × width, as Cockatrice.
pub fn corner_radius(width: Pixels) -> Pixels {
    width * 0.05
}

/// The render options for a card shown `pixels` wide: 2× once 1× would
/// have to be enlarged by more than a little.
fn options_for(pixels: u32) -> RenderOptions {
    let canonical = card_render::Layout::m15().width;
    RenderOptions { scale: if pixels as f32 > canonical as f32 * 1.1 { 2 } else { 1 }, ..Default::default() }
}

/// `card` as an image `width` points wide with rounded corners. `slot`
/// names the view (one per place a card shows), so a view keeps its last
/// image while a new one is drawn.
pub fn view(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_with_art(card, set, root, width, None, slot, window, cx)
}

/// [`view`] of side `face` (0 the front, 1 a double-faced card's back;
/// [`card::Card::sides`]).
#[allow(clippy::too_many_arguments)] // As view_opts: the card, where it's drawn, and GPUI's window and context.
pub fn view_side(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    face: usize,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_opts(card, set, root, width, None, face, 0, slot, window, cx)
}

/// [`view_side`] turned `turns` quarter turns clockwise, as the preview's
/// rotation shows it: `width` is the upright card's, so a card on its
/// side is that tall.
#[allow(clippy::too_many_arguments)]
pub fn view_side_turned(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    face: usize,
    turns: u8,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_opts(card, set, root, width, None, face, turns, slot, window, cx)
}

/// [`view`] with `art` (relative to `root`) in place of the card's own:
/// one of its art versions, as the print preview cycles them.
#[allow(clippy::too_many_arguments)]
pub fn view_with_art(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    art: Option<String>,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_opts(card, set, root, width, art, 0, 0, slot, window, cx)
}

/// [`view_side`] with `art` in place of that side's own: a copy's art
/// version, as the print preview cycles them.
#[allow(clippy::too_many_arguments)]
pub fn view_side_with_art(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    art: Option<String>,
    face: usize,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_opts(card, set, root, width, art, face, 0, slot, window, cx)
}

#[allow(clippy::too_many_arguments)]
fn view_opts(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    width: Pixels,
    art: Option<String>,
    face: usize,
    turns: u8,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (pw, ph, width) = pixel_size(width, window.scale_factor());
    let height = px(ph as f32 / window.scale_factor());
    let radius = corner_radius(width);
    let (width, height) = crate::card_tab::rotation::turned_size(width, height, turns);
    let opts = RenderOptions { art_override: art, face, ..options_for(pw) };
    let slot = slot.into();
    let Some(images) = cx.try_global::<CardImages>() else {
        return skeleton(width, height, cx).into_any_element();
    };
    let (shown, to_drop, job, first_wait) = {
        let mut state = images.0.borrow_mut();
        let key = state.key_for(&slot, card, set, root, &opts);
        let wanted = (key, pw);
        if let Some(ticket) = state.tickets.get(&wanted) {
            // Still on screen: its job keeps its place ahead of the rest.
            ticket.touch();
        }
        let mut job = None;
        let mut image = state.touch(&wanted);
        if image.is_some() {
            state.show(slot.clone(), wanted);
        } else {
            let (stand_in, exact) = state.stand_in(key, pw, &slot);
            image = stand_in;
            let start = !exact
                && !state.pending.contains(&wanted)
                && !state.busy.contains(&slot)
                && state.failed.get(&key).is_none_or(|failed| failed.at.elapsed() > RETRY_FAILED);
            if start {
                state.pending.insert(wanted);
                state.busy.insert(slot.clone());
                job = Some(state.job(key, opts, (pw, ph), (card, set, root), slot.clone(), queue::Class::View));
            }
        }
        let mut first_wait = false;
        let shown = match image {
            Some(image) if !turns.is_multiple_of(4) => {
                let fade = state.arrived(&slot, pw);
                Shown::Image(turn::turned(&mut state, &slot, image, turns), fade)
            }
            Some(image) => Shown::Image(image, state.arrived(&slot, pw)),
            None => match state.failed.get(&key) {
                Some(failed) => Shown::Failed(failed.message.clone()),
                None => {
                    let (waited, first) = state.wait(&slot);
                    first_wait = first;
                    Shown::Waiting(waited)
                }
            },
        };
        (shown, std::mem::take(&mut state.to_drop), job, first_wait)
    };
    for old in to_drop {
        cx.drop_image(old, Some(window));
    }
    if let Some(job) = job {
        job.spawn(cx);
    }
    if first_wait {
        // Draw again when the hold is over, to show the outline if the card
        // still isn't there.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOLD).await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
    match shown {
        Shown::Image(image, fade) => {
            let image = img(image).w(width).h(height).rounded(radius);
            let Some(fade) = fade else {
                return image.into_any_element();
            };
            let image = image.with_animation(
                ("card-fade", fade.id as usize),
                Animation::new(FADE).with_easing(ease_out),
                |image, t| image.opacity(t),
            );
            if !fade.over_skeleton {
                return image.into_any_element();
            }
            // A cross-fade: the outline stays under the card as it comes in.
            div()
                .relative()
                .w(width)
                .h(height)
                .flex_none()
                .child(skeleton(width, height, cx))
                .child(div().absolute().top_0().left_0().child(image))
                .into_any_element()
        }
        Shown::Waiting(waited) if waited < HOLD => div().w(width).h(height).flex_none().into_any_element(),
        Shown::Waiting(_) => skeleton(width, height, cx).into_any_element(),
        Shown::Failed(message) => failed_card(width, height, message, cx).into_any_element(),
    }
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t) * (1. - t)
}

impl State {
    /// [`card_render::cache_key`] of what `slot` draws. Making it reads the
    /// card's art folders and stamps its files and serializes the card and
    /// the set, so a view drawn again with the same card, set and options
    /// uses its last key, until the set's files change ([`files_changed`])
    /// or [`KEY_FRESH`] has passed.
    fn key_for(
        &mut self,
        slot: &SharedString,
        card: &Card,
        set: &SetMeta,
        root: &Path,
        opts: &RenderOptions,
    ) -> blake3::Hash {
        let set_id = match self.sets.iter().find(|(known, _)| known == set) {
            Some((_, id)) => *id,
            None => {
                self.tick += 1;
                if self.sets.len() >= SETS_KEPT {
                    self.sets.remove(0);
                }
                self.sets.push((set.clone(), self.tick));
                self.tick
            }
        };
        let now = Instant::now();
        if let Some(memo) = self.keys.get(slot)
            && memo.set == set_id
            && memo.files_epoch == self.files_epoch
            && now - memo.at < KEY_FRESH
            && (memo.scale, memo.face, &memo.art) == (opts.scale, opts.face, &opts.art_override)
            && memo.root == root
            && memo.card == *card
        {
            return memo.key;
        }
        let key = card_render::cache_key(card, set, root, opts);
        if self.keys.len() >= KEYS_KEPT {
            self.keys.clear();
        }
        let memo = KeyMemo {
            card: card.clone(),
            root: root.to_path_buf(),
            scale: opts.scale,
            art: opts.art_override.clone(),
            face: opts.face,
            set: set_id,
            files_epoch: self.files_epoch,
            at: now,
            key,
        };
        self.keys.insert(slot.clone(), memo);
        key
    }

    /// A job making `card`'s render `key` with `opts` and its copy at
    /// `size`, for `slot`; with the full render if memory has it.
    fn job(
        &mut self,
        key: blake3::Hash,
        opts: RenderOptions,
        size: (u32, u32),
        (card, set, root): (&Card, &SetMeta, &Path),
        slot: SharedString,
        class: queue::Class,
    ) -> Job {
        Job {
            key,
            opts,
            size,
            card: card.clone(),
            set: set.clone(),
            root: root.to_path_buf(),
            full: self.full.as_mut().and_then(|full| full.get(&key)),
            disk: self.disk.clone(),
            slot,
            log: self.log,
            class,
        }
    }

    /// The copy `key`, marked as just used.
    fn touch(&mut self, key: &SizedKey) -> Option<Arc<RenderImage>> {
        self.tick += 1;
        let tick = self.tick;
        self.sized.get_mut(key).map(|sized| {
            sized.used = tick;
            sized.image.clone()
        })
    }

    /// What `slot` shows while the copy of `key` at `width` is made, without
    /// waiting: a larger copy of the same render (the GPU scales it down),
    /// else the full render if memory has it (made into a copy now, within
    /// [`SYNC_BUDGET`]), else a smaller copy, else what the slot showed
    /// before. True if that is the copy wanted, so no job is needed.
    fn stand_in(&mut self, key: blake3::Hash, width: u32, slot: &SharedString) -> (Option<Arc<RenderImage>>, bool) {
        let widths: Vec<u32> = self.sized.keys().filter(|(k, _)| *k == key).map(|(_, w)| *w).collect();
        let pick = match closest_larger(&widths, width) {
            Some(w) => Some(w),
            None => self.copy_full(key, width).or_else(|| widths.iter().max().copied()),
        };
        if let Some(w) = pick
            && let Some(image) = self.touch(&(key, w))
        {
            self.show(slot.clone(), (key, w));
            return (Some(image), w == width);
        }
        let old = self.slots.get(slot).and_then(|old| self.sized.get(old)).map(|sized| sized.image.clone());
        (old, false)
    }

    /// Makes a copy of the full render of `key` if memory has it and this
    /// frame has time left; the copy is the full render's size, or `width`
    /// if that is larger (then it's the copy wanted: copies are never
    /// enlarged). Returns its width.
    fn copy_full(&mut self, key: blake3::Hash, width: u32) -> Option<u32> {
        let now = Instant::now();
        if self.sync_frame.is_none_or(|at| now - at > FRAME) {
            self.sync_frame = Some(now);
            self.sync_spent = Duration::ZERO;
        }
        if self.sync_spent >= SYNC_BUDGET {
            return None;
        }
        let full = self.full.as_mut()?.get(&key)?;
        let image = render_image(full.as_ref().clone());
        let took = now.elapsed();
        self.sync_spent += took;
        let w = width.max(full.width());
        if self.log {
            log(format_args!("card image {}px: from the full render in memory, {} µs", full.width(), took.as_micros()));
        }
        self.insert_sized((key, w), Arc::new(image));
        Some(w)
    }

    /// Notes that `slot` drew an image; if it waited for it, the fade.
    fn arrived(&mut self, slot: &SharedString, width: u32) -> Option<Fade> {
        if let Some(waiting) = self.waiting.remove(slot) {
            if self.log {
                log(format_args!(
                    "card image {slot} {width}px: shown {} ms after its first draw ({} draws without it)",
                    waiting.since.elapsed().as_millis(),
                    waiting.draws
                ));
            }
            self.tick += 1;
            let fade = Fade { id: self.tick, over_skeleton: waiting.last - waiting.since >= HOLD };
            self.fading.insert(slot.clone(), (Instant::now(), fade));
        }
        let (at, fade) = *self.fading.get(slot)?;
        // Past the fade, so a view drawn again later doesn't fade again.
        if at.elapsed() > FADE * 2 {
            self.fading.remove(slot);
            return None;
        }
        Some(fade)
    }

    /// Notes that `slot` drew without an image: how long it has waited,
    /// and whether this is the first draw of the wait. A view not drawn
    /// for a while (scrolled away) starts its wait again.
    fn wait(&mut self, slot: &SharedString) -> (Duration, bool) {
        let now = Instant::now();
        let waiting = self.waiting.entry(slot.clone()).or_insert(Waiting { since: now, last: now, draws: 0 });
        if now - waiting.last > HOLD * 2 {
            *waiting = Waiting { since: now, last: now, draws: 0 };
        }
        waiting.last = now;
        waiting.draws += 1;
        (now - waiting.since, waiting.draws == 1)
    }

    /// Makes `slot` show `key`. What it showed before leaves the GPU unless
    /// another view shows it too; it stays in memory (within the budget),
    /// so showing it again is instant.
    fn show(&mut self, slot: SharedString, key: SizedKey) {
        let Some(old) = self.slots.insert(slot, key) else {
            return;
        };
        if old != key
            && !self.slots.values().any(|shown| *shown == old)
            && let Some(sized) = self.sized.get(&old)
        {
            self.to_drop.push(sized.image.clone());
        }
    }

    fn evict(&mut self, key: &SizedKey) {
        if let Some(sized) = self.sized.remove(key) {
            self.sized_bytes -= bytes(&sized.image);
            self.to_drop.push(sized.image);
        }
    }

    fn insert_sized(&mut self, key: SizedKey, image: Arc<RenderImage>) {
        self.tick += 1;
        self.sized_bytes += bytes(&image);
        if let Some(old) = self.sized.insert(key, Sized { image, used: self.tick }) {
            self.sized_bytes -= bytes(&old.image);
            self.to_drop.push(old.image);
        }
        while self.sized_bytes > SIZED_BUDGET && self.sized.len() > 1 {
            let oldest = *self.sized.iter().min_by_key(|(_, sized)| sized.used).map(|(key, _)| key).expect("not empty");
            self.evict(&oldest);
        }
    }
}

/// The width in `widths` closest to `width` but not below it.
fn closest_larger(widths: &[u32], width: u32) -> Option<u32> {
    widths.iter().copied().filter(|&w| w >= width).min()
}

/// An RGBA image as GPUI's `RenderImage`, which wants BGRA.
fn render_image(mut image: RgbaImage) -> RenderImage {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RenderImage::new(vec![image::Frame::new(image)])
}

fn bytes(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}

/// Drawing one card at one size, off the main thread.
struct Job {
    key: blake3::Hash,
    opts: RenderOptions,
    size: (u32, u32),
    card: Card,
    set: SetMeta,
    root: PathBuf,
    /// The full render, if memory has it.
    full: Option<Arc<RgbaImage>>,
    disk: Option<PathBuf>,
    slot: SharedString,
    log: bool,
    /// [`queue::Class::View`] for a view waiting for it, `Prefetch` for a
    /// [`prefetch`].
    class: queue::Class,
}

/// What a job made: the full render if it was new, and the display copy.
struct Made {
    full: Option<Arc<RgbaImage>>,
    sized: anyhow::Result<RenderImage>,
}

impl Job {
    /// Queues the job ([`queue`]) and takes in what it made.
    fn spawn(self, cx: &App) {
        let wanted = (self.key, self.size.0);
        let (key, slot, log) = (self.key, self.slot.clone(), self.log);
        let requested = Instant::now();
        let Some(images) = cx.try_global::<CardImages>() else {
            return;
        };
        let Some(queue) = images.0.borrow().queue.clone() else {
            return;
        };
        let spec = queue::Spec { class: self.class, key: Some(key), heavy: self.opts.scale >= 2, group: 0 };
        let (send, made) = futures::channel::oneshot::channel();
        let ticket = queue.push(spec, move || {
            let _ = send.send(self.run());
        });
        images.0.borrow_mut().tickets.insert(wanted, ticket);
        cx.spawn(async move |cx| {
            let made = made.await;
            cx.update(|cx| {
                let Some(images) = cx.try_global::<CardImages>() else {
                    return;
                };
                let mut failed = false;
                {
                    let mut state = images.0.borrow_mut();
                    state.pending.remove(&wanted);
                    state.busy.remove(&slot);
                    state.tickets.remove(&wanted);
                    // Dropped from the queue: a view still showing asks again.
                    let Ok(made) = made else {
                        drop(state);
                        cx.refresh_windows();
                        return;
                    };
                    if let (Some(full), Some(cache)) = (made.full, state.full.as_mut()) {
                        cache.insert(key, full);
                    }
                    match made.sized {
                        Ok(image) => {
                            state.insert_sized(wanted, Arc::new(image));
                            state.failed.remove(&key);
                        }
                        Err(err) => {
                            eprintln!("card image {slot}: could not draw the card: {err:#}");
                            let message = format!("{err:#}").into();
                            state.failed.insert(key, Failed { at: Instant::now(), message });
                            failed = true;
                        }
                    }
                }
                if failed {
                    // Draw again once it may be retried.
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(RETRY_FAILED).await;
                        cx.update(|cx| cx.refresh_windows());
                    })
                    .detach();
                }
                if log {
                    self::log(format_args!(
                        "card image {slot} {}px: ready {} ms after it was asked for",
                        wanted.1,
                        requested.elapsed().as_millis()
                    ));
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn run(self) -> Made {
        let started = Instant::now();
        let full_size = self.opts.size();
        let mut new_full = None;
        let mut from = "memory";
        let full = match self.full {
            Some(full) => full,
            None => {
                let cached = self.disk.as_deref().and_then(|dir| store::load_disk(dir, &self.key, full_size));
                let full = match cached {
                    Some(image) => {
                        from = "disk";
                        image
                    }
                    None => {
                        from = "render";
                        match draw(&self.card, &self.set, &self.root, &self.opts) {
                            Ok(image) => {
                                if let Some(dir) = &self.disk
                                    && let Err(err) = store::save_disk(dir, &self.key, &image)
                                {
                                    eprintln!("card image cache: {err:#}");
                                }
                                image
                            }
                            Err(err) => {
                                return Made { full: None, sized: Err(err) };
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
        let (w, h) = self.size;
        let sized = store::downscale(&full, w, h);
        if self.log {
            self::log(format_args!(
                "card image {} {w}px: full {}× from {from} {} ms, scaled {} ms",
                self.slot,
                self.opts.scale,
                got_full.as_millis(),
                (started.elapsed() - got_full).as_millis()
            ));
        }
        Made { full: new_full, sized: Ok(render_image(sized)) }
    }
}

/// [`card_render::render`], with a panic in it as an error, so a card that
/// can't be drawn says why instead of never arriving.
fn draw(card: &Card, set: &SetMeta, root: &Path, opts: &RenderOptions) -> anyhow::Result<RgbaImage> {
    catching(|| card_render::render(card, set, root, opts))
}

/// `f`'s result, or its panic as an error.
fn catching<T>(f: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        Err(anyhow::anyhow!("the renderer panicked: {message}"))
    })
}

static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// Whether the render log setting is on (`MTG_RENDER_LOG`): then the cache
/// says what it draws and how long it takes, on stderr.
pub fn logging() -> bool {
    crate::settings::get_bool(crate::settings::Key::RenderLog)
}

/// A line of the render log, stamped with the time since the first.
pub fn log(message: std::fmt::Arguments) {
    eprintln!("[{:>6} ms] {message}", START.elapsed().as_millis());
}

/// What a view shows while it waits for a card past [`HOLD`]: the card's
/// outline in the theme's quiet colors, without its color or name, so
/// nothing flashes when the card comes.
pub fn skeleton(width: Pixels, height: Pixels, cx: &App) -> impl IntoElement {
    let colors = crate::theme::colors(cx);
    div()
        .w(width)
        .h(height)
        .flex_none()
        .rounded(corner_radius(width))
        .bg(colors.element_background.opacity(0.5))
        .border_1()
        .border_color(colors.border_variant)
}

/// What a view shows for a card that failed to draw: the card's outline
/// with the error in it.
fn failed_card(width: Pixels, height: Pixels, message: SharedString, cx: &App) -> impl IntoElement {
    let colors = crate::theme::colors(cx);
    div()
        .w(width)
        .h(height)
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap_1()
        .p(width * 0.06)
        .overflow_hidden()
        .rounded(corner_radius(width))
        .bg(colors.element_background.opacity(0.5))
        .border_1()
        .border_color(colors.error)
        .text_xs()
        .child(div().text_color(colors.error).child("Couldn't draw this card"))
        .child(div().text_color(colors.text_muted).child(message))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use gpui_kit::{RenderImage, SharedString};
    use image::RgbaImage;

    use super::{FULL_BUDGET, KEY_FRESH, SYNC_BUDGET, State, catching, closest_larger, render_image, store};

    fn state_with_full(key: blake3::Hash, width: u32) -> State {
        let mut full = store::FullImages::new(FULL_BUDGET);
        full.insert(key, Arc::new(RgbaImage::from_pixel(width, width * 4 / 3, image::Rgba([10, 20, 30, 255]))));
        State { full: Some(full), ..Default::default() }
    }

    fn copy(width: u32) -> Arc<RenderImage> {
        Arc::new(render_image(RgbaImage::new(width, width * 4 / 3)))
    }

    #[test]
    fn a_panic_while_drawing_is_an_error_with_its_message() {
        let err = catching::<()>(|| panic!("no halves")).unwrap_err();
        assert_eq!(err.to_string(), "the renderer panicked: no halves");
        let err = catching::<()>(|| panic!("{} halves", 2)).unwrap_err();
        assert_eq!(err.to_string(), "the renderer panicked: 2 halves");
        assert_eq!(catching(|| Ok(3)).unwrap(), 3);
    }

    /// A view's key follows its card, set and options at once, and the
    /// set's files once they change (or a moment later).
    #[test]
    fn a_views_key_follows_what_it_draws_and_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("card art")).unwrap();
        let card = card::Card::from_toml("name = \"Bolt\"\nart = \"card art/bolt.png\"\n").unwrap();
        let set = card::SetMeta::default();
        let opts = card_render::RenderOptions::default();
        let slot: SharedString = "preview:bolt".into();
        let mut state = State::default();
        let first = state.key_for(&slot, &card, &set, root, &opts);
        assert_eq!(first, card_render::cache_key(&card, &set, root, &opts));
        assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);

        // The card, the set, the options: a new key at once.
        let mut edited = card.clone();
        edited.rules_text = Some("Deal 3.".into());
        let key = state.key_for(&slot, &edited, &set, root, &opts);
        assert_eq!(key, card_render::cache_key(&edited, &set, root, &opts));
        assert_ne!(key, first);
        let renamed = card::SetMeta { name: "Other".into(), ..set.clone() };
        assert_eq!(
            state.key_for(&slot, &card, &renamed, root, &opts),
            card_render::cache_key(&card, &renamed, root, &opts)
        );
        let back = card_render::RenderOptions { face: 1, ..opts.clone() };
        assert_eq!(state.key_for(&slot, &card, &set, root, &back), card_render::cache_key(&card, &set, root, &back));
        assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);

        // The art file comes: the same until the watcher says so.
        image::RgbImage::new(4, 3).save(root.join("card art/bolt.png")).unwrap();
        let drawn = card_render::cache_key(&card, &set, root, &opts);
        assert_ne!(drawn, first);
        assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);
        state.files_epoch += 1;
        assert_eq!(state.key_for(&slot, &card, &set, root, &opts), drawn);

        // Without the watcher: once the key is a moment old.
        std::fs::remove_file(root.join("card art/bolt.png")).unwrap();
        state.keys.get_mut(&slot).unwrap().at -= KEY_FRESH;
        assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);
    }

    #[test]
    fn closest_larger_prefers_the_nearest_width_at_or_above() {
        assert_eq!(closest_larger(&[200, 720, 1000], 700), Some(720));
        assert_eq!(closest_larger(&[200, 720], 720), Some(720));
        assert_eq!(closest_larger(&[200, 352], 720), None);
    }

    #[test]
    fn a_full_render_in_memory_shows_at_once_and_as_bgra() {
        let key = blake3::hash(b"card");
        let mut state = state_with_full(key, 40);
        let slot: SharedString = "preview:a".into();
        let (image, exact) = state.stand_in(key, 30, &slot);
        let image = image.expect("made from the full render");
        assert!(!exact, "the full render's size, not the size wanted");
        assert_eq!(image.as_bytes(0).unwrap()[..4], [30, 20, 10, 255]);
        assert_eq!(state.slots.get(&slot), Some(&(key, 40)));
        // Wider than the full render: that copy is the one wanted.
        let (_, exact) = state.stand_in(key, 60, &"preview:b".into());
        assert!(exact);
        assert!(state.sized.contains_key(&(key, 60)));
    }

    #[test]
    fn the_sync_budget_stops_making_copies_within_a_frame() {
        let key = blake3::hash(b"card");
        let mut state = state_with_full(key, 40);
        state.sync_frame = Some(Instant::now());
        state.sync_spent = SYNC_BUDGET;
        assert_eq!(state.stand_in(key, 30, &"preview:a".into()).0.map(|_| ()), None);
    }

    #[test]
    fn stand_in_prefers_a_larger_copy_then_the_full_render_then_a_smaller_copy() {
        let key = blake3::hash(b"card");
        let mut state = state_with_full(key, 800);
        state.insert_sized((key, 300), copy(300));
        state.insert_sized((key, 1000), copy(1000));
        state.stand_in(key, 720, &"a".into());
        assert_eq!(state.slots[&SharedString::from("a")], (key, 1000));

        state.sized.remove(&(key, 1000));
        state.stand_in(key, 720, &"b".into());
        assert_eq!(state.slots[&SharedString::from("b")], (key, 800), "from the full render");

        let mut state = State::default();
        state.insert_sized((key, 300), copy(300));
        state.stand_in(key, 720, &"c".into());
        assert_eq!(state.slots[&SharedString::from("c")], (key, 300));
    }

    #[test]
    fn a_copy_no_view_shows_leaves_the_gpu_but_stays_in_memory() {
        let (a, b) = (blake3::hash(b"a"), blake3::hash(b"b"));
        let mut state = State::default();
        state.insert_sized((a, 100), copy(100));
        state.insert_sized((b, 100), copy(100));
        state.to_drop.clear();
        state.show("tab".into(), (a, 100));
        state.show("tab".into(), (b, 100));
        assert_eq!(state.to_drop.len(), 1, "a left the GPU");
        assert!(state.sized.contains_key(&(a, 100)), "and is still there to show again");
    }

    #[test]
    fn a_view_waits_then_fades_its_first_image_in_once() {
        let mut state = State::default();
        let slot: SharedString = "preview:a".into();
        assert!(state.wait(&slot).1, "first draw of the wait");
        assert!(!state.wait(&slot).1);
        let fade = state.arrived(&slot, 100);
        assert!(fade.is_some());
        assert_eq!(state.arrived(&slot, 100), fade, "the same fade while it runs");
        assert!(state.arrived(&"preview:b".into(), 100).is_none(), "no wait, no fade");
    }
}
