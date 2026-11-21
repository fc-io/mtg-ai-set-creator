//! Cards drawn as images, the way Cockatrice shows them: `card_render`
//! draws a card once, in the background, and every view shows that image
//! scaled smoothly to its exact size on screen.
//!
//! Two levels, as Cockatrice's `CardPictureLoader`: the full render
//! (744 × 1039, or 1488 × 2078 when a card is shown wider than that) in
//! memory and on disk ([`store`]), keyed by [`card_render::cache_key`];
//! and a copy per physical display width, handed to GPUI as a
//! `RenderImage`. An edit, new art or a new `set.toml` changes the key,
//! so the card is drawn again; until it is, a view keeps showing what it
//! showed before (its *slot*'s last image), or on the first draw a
//! Cockatrice-style placeholder: the card's colour with its name. Copies
//! a slot no longer shows, and the least recently used past a budget,
//! are dropped from GPU memory.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use card::{Card, Frame, SetMeta};
use card_render::RenderOptions;
use gpui_kit::*;
use image::RgbaImage;

pub mod store;

/// Full renders kept in memory: about 30 at 2× or 120 at 1×.
const FULL_BUDGET: usize = 384 << 20;
/// Display copies kept on the GPU.
const SIZED_BUDGET: usize = 256 << 20;
/// Renders kept on disk between runs.
const DISK_BUDGET: u64 = 1 << 30;
/// A card that failed to draw is tried again after this.
const RETRY_FAILED: Duration = Duration::from_secs(30);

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
    failed: HashMap<blake3::Hash, Instant>,
    /// Views drawn without an image yet: since when, and how many times.
    waiting: HashMap<SharedString, (Instant, u32)>,
    /// Evicted copies, to be dropped from the window's atlas at the next
    /// draw (which has the window).
    to_drop: Vec<Arc<RenderImage>>,
    tick: u64,
    disk: Option<PathBuf>,
    log: bool,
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
    cx.set_global(CardImages(RefCell::new(State {
        full: Some(store::FullImages::new(FULL_BUDGET)),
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
    view_opts(card, set, root, width, None, face, slot, window, cx)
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
    view_opts(card, set, root, width, art, 0, slot, window, cx)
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
    view_opts(card, set, root, width, art, face, slot, window, cx)
}

#[allow(clippy::too_many_arguments)]
fn view_opts(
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
    let (pw, ph, width) = pixel_size(width, window.scale_factor());
    let height = px(ph as f32 / window.scale_factor());
    let opts = RenderOptions { art_override: art, face, ..options_for(pw) };
    let key = card_render::cache_key(card, set, root, &opts);
    let slot = slot.into();
    let Some(images) = cx.try_global::<CardImages>() else {
        return placeholder(card, width, height).into_any_element();
    };
    let (image, to_drop, job) = {
        let mut state = images.0.borrow_mut();
        state.tick += 1;
        let tick = state.tick;
        let wanted = (key, pw);
        let mut job = None;
        let image = if let Some(sized) = state.sized.get_mut(&wanted) {
            sized.used = tick;
            let image = sized.image.clone();
            state.show(slot.clone(), wanted);
            if let Some((since, frames)) = state.waiting.remove(&slot) {
                if state.log {
                    log(format_args!(
                        "card image {slot} {pw}px: shown {} ms after its first draw ({frames} draws without it)",
                        since.elapsed().as_millis()
                    ));
                }
            }
            Some(image)
        } else {
            let start = !state.pending.contains(&wanted)
                && !state.busy.contains(&slot)
                && state.failed.get(&key).is_none_or(|at| at.elapsed() > RETRY_FAILED);
            if start {
                state.pending.insert(wanted);
                state.busy.insert(slot.clone());
                job = Some(Job {
                    key,
                    opts,
                    size: (pw, ph),
                    card: card.clone(),
                    set: set.clone(),
                    root: root.to_path_buf(),
                    full: state.full.as_mut().and_then(|full| full.get(&key)),
                    disk: state.disk.clone(),
                    slot: slot.clone(),
                    log: state.log,
                });
            }
            // Until it's ready, what this view showed before.
            let old = state.slots.get(&slot).and_then(|old| state.sized.get(old)).map(|sized| sized.image.clone());
            if old.is_none() {
                state.waiting.entry(slot.clone()).or_insert((Instant::now(), 0)).1 += 1;
            }
            old
        };
        (image, std::mem::take(&mut state.to_drop), job)
    };
    finish(image, to_drop, job, card, width, height, window, cx)
}

#[allow(clippy::too_many_arguments)]
fn finish(
    image: Option<Arc<RenderImage>>,
    to_drop: Vec<Arc<RenderImage>>,
    job: Option<Job>,
    card: &Card,
    width: Pixels,
    height: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    for old in to_drop {
        cx.drop_image(old, Some(window));
    }
    if let Some(job) = job {
        job.spawn(cx);
    }
    match image {
        Some(image) => img(image).w(width).h(height).rounded(corner_radius(width)).into_any_element(),
        None => placeholder(card, width, height).into_any_element(),
    }
}

impl State {
    /// Makes `slot` show `key`, evicting what it showed before unless
    /// another view shows it too.
    fn show(&mut self, slot: SharedString, key: SizedKey) {
        let Some(old) = self.slots.insert(slot, key) else {
            return;
        };
        if old != key && !self.slots.values().any(|shown| *shown == old) {
            self.evict(&old);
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
}

/// What a job made: the full render if it was new, and the display copy.
struct Made {
    full: Option<Arc<RgbaImage>>,
    sized: anyhow::Result<RenderImage>,
}

impl Job {
    fn spawn(self, cx: &App) {
        let wanted = (self.key, self.size.0);
        let (key, slot, log) = (self.key, self.slot.clone(), self.log);
        let requested = Instant::now();
        let task = cx.background_spawn(async move { self.run() });
        cx.spawn(async move |cx| {
            let made = task.await;
            cx.update(|cx| {
                let Some(images) = cx.try_global::<CardImages>() else {
                    return;
                };
                {
                    let mut state = images.0.borrow_mut();
                    state.pending.remove(&wanted);
                    state.busy.remove(&slot);
                    if let (Some(full), Some(cache)) = (made.full, state.full.as_mut()) {
                        cache.insert(key, full);
                    }
                    match made.sized {
                        Ok(image) => {
                            state.insert_sized(wanted, Arc::new(image));
                            state.failed.remove(&key);
                        }
                        Err(err) => {
                            eprintln!("card image {slot}: {err:#}");
                            state.failed.insert(key, Instant::now());
                        }
                    }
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
                        match card_render::render(&self.card, &self.set, &self.root, &self.opts) {
                            Ok(image) => {
                                if let Some(dir) = &self.disk {
                                    if let Err(err) = store::save_disk(dir, &self.key, &image) {
                                        eprintln!("card image cache: {err:#}");
                                    }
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
        let mut sized = store::downscale(&full, w, h);
        // GPUI wants BGRA.
        for pixel in sized.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        if self.log {
            self::log(format_args!(
                "card image {} {w}px: full {}× from {from} {} ms, scaled {} ms",
                self.slot,
                self.opts.scale,
                got_full.as_millis(),
                (started.elapsed() - got_full).as_millis()
            ));
        }
        let frame = image::Frame::new(sized);
        Made { full: new_full, sized: Ok(RenderImage::new(vec![frame])) }
    }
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

/// Cockatrice's stand-in while a card has no image: its colour, with its
/// name in white on black at the top left.
pub fn placeholder(card: &Card, width: Pixels, height: Pixels) -> impl IntoElement {
    let (r, g, b) = match card.frame() {
        Frame::Black => (0, 0, 0),
        Frame::Blue => (0, 140, 180),
        Frame::White => (255, 250, 140),
        Frame::Red => (230, 0, 0),
        Frame::Green => (0, 160, 0),
        Frame::Multicolor => (250, 190, 30),
        _ => (230, 230, 230),
    };
    let scale = width / px(72.);
    div()
        .w(width)
        .h(height)
        .flex_none()
        .rounded(corner_radius(width))
        .overflow_hidden()
        .bg(rgb((r << 16) | (g << 8) | b))
        .p(px(3.) * scale)
        .child(div().bg(rgb(0x000000)).text_color(rgb(0xffffff)).text_size(px(5.) * scale).child(card.name.clone()))
}
