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

#[cfg(test)]
mod bench_tests;
mod cell;
#[cfg(test)]
mod grid_bench_tests;
mod job;
mod keys;
pub mod play;
pub mod queue;
#[cfg(test)]
mod redraw_tests;
mod stand_in;
pub mod store;
mod thumbs;
mod turn;
#[cfg(test)]
mod waiting_tests;
mod warm;

#[cfg(test)]
use job::catching;
use job::{Job, draw};
#[cfg(test)]
use keys::KEY_FRESH;
pub use keys::Shared;
use stand_in::failed_card;
pub use stand_in::skeleton;
pub use warm::{ahead, ahead_again, prefetch, prefetch_file, warm};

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
/// How often what views no longer draw is forgotten ([`State::sweep`]).
const SWEEP: Duration = Duration::from_secs(1);
/// A view not drawn for this long (scrolled away, its tab closed) lets go
/// of its image: the copy leaves the GPU unless another view shows it,
/// and stays in memory within the budget.
const SLOT_KEPT: Duration = Duration::from_secs(5);
/// How long a failure is remembered after it was last tried.
const FAILED_KEPT: Duration = Duration::from_secs(600);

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
    /// The widths of each render's copies in `sized`.
    widths: HashMap<blake3::Hash, Vec<u32>>,
    /// What each view showed last.
    slots: HashMap<SharedString, SizedKey>,
    /// How many views show each copy.
    shown: HashMap<SizedKey, u32>,
    pending: HashSet<SizedKey>,
    /// The views waiting for each copy pending, drawn again when it comes.
    watchers: HashMap<SizedKey, Vec<EntityId>>,
    /// Views with a job running: each starts at most one at a time, so
    /// zooming through sizes draws the last one, not every step.
    busy: HashSet<SharedString>,
    /// Renders that failed: when, and why.
    failed: HashMap<blake3::Hash, Failed>,
    /// Views drawn without an image yet.
    waiting: HashMap<SharedString, Waiting>,
    /// Views whose first image came after they waited: when, and the fade.
    fading: HashMap<SharedString, (Instant, Fade)>,
    /// Views that will be drawn again when their wait passes [`HOLD`].
    holding: HashSet<EntityId>,
    /// The time spent this frame making images from full renders.
    sync_frame: Option<Instant>,
    sync_spent: Duration,
    /// Bumped when a set opens, so the last set's [`warm`] stops.
    warm_generation: u64,
    /// Bumped with each [`ahead`], so the last one's jobs stop.
    ahead_generation: u64,
    /// Evicted copies, to be dropped from the window's atlas at the next
    /// draw (which has the window).
    to_drop: Vec<Arc<RenderImage>>,
    /// The render workers ([`queue`]).
    queue: Option<queue::Queue>,
    /// The queued or running job of each copy pending, which its views
    /// keep fresh by drawing.
    tickets: HashMap<SizedKey, Arc<queue::Ticket>>,
    /// When each view last drew a card, so its jobs for cards it no longer
    /// draws are dropped ([`queue::ViewClock`]).
    clocks: HashMap<EntityId, Arc<queue::ViewClock>>,
    /// Where jobs send what they made ([`job::Arrival`]).
    arrivals: Option<futures::channel::mpsc::UnboundedSender<job::Arrival>>,
    /// The turned copy each rotated view shows ([`turn`]).
    turned: HashMap<SharedString, turn::Turned>,
    tick: u64,
    disk: Option<PathBuf>,
    /// Where grid-size copies are kept ([`thumbs`]).
    thumbs: Option<PathBuf>,
    log: bool,
    /// Each view's cache key, and the sets they're drawn from ([`keys`]).
    keys: keys::Keys,
    /// Bumped when the set's files change ([`files_changed`]).
    files_epoch: u64,
    /// When [`State::sweep`] last ran.
    swept: Option<Instant>,
    /// How many times views were asked to draw again, for the
    /// measurements.
    redraws: u64,
    /// Since when each grid card in view has been ([`cell`]).
    seen: HashMap<SharedString, cell::Seen>,
    /// When each grid view's frames brought cards into view.
    motion: HashMap<EntityId, cell::Motion>,
    /// When the user last scrolled each grid view ([`follow_scrolling`]).
    scrolls: HashMap<EntityId, Instant>,
    /// When a grid last flung past a card it didn't draw.
    flung: Option<Instant>,
    /// Grid views that will be drawn again once their cards have been in
    /// view long enough.
    dwelling: HashSet<EntityId>,
    /// Copies whose thumbnail wasn't there, lately: asked for again only
    /// to be drawn.
    missed: HashSet<SizedKey>,
    /// Whether [`ahead`]'s last cards came while a grid was flinging: then
    /// the grid asks again once it is still ([`ahead_again`]).
    ahead_flung: bool,
    /// Added to the cache's clock ([`State::now`]).
    #[cfg(test)]
    test_clock: Duration,
}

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

/// Tests only: the card images' state, with no render workers: the views
/// get their keys, and no image is drawn.
#[cfg(test)]
pub(crate) fn keys_only(cx: &mut App) {
    cx.set_global(CardImages(RefCell::new(State::default())));
}

/// Tests only: how many keys the views asked for, and the key each view
/// whose slot starts with `prefix` shows.
#[cfg(test)]
pub(crate) fn slot_keys(prefix: &str, cx: &App) -> (u64, std::collections::BTreeMap<String, blake3::Hash>) {
    let Some(images) = cx.try_global::<CardImages>() else { return Default::default() };
    let state = images.0.borrow();
    let memos = state.keys.memos.iter().filter(|(slot, _)| slot.starts_with(prefix));
    (state.keys.asked(), memos.map(|(slot, memo)| (slot.to_string(), memo.key)).collect())
}

pub fn init(cx: &mut App) {
    let (disk, thumbs) = (store::disk_dir(), thumbs::dir());
    for (dir, budget) in [(disk.clone(), DISK_BUDGET), (thumbs.clone(), thumbs::BUDGET)] {
        let Some(dir) = dir else { continue };
        cx.background_spawn(async move {
            store::prune_disk(&dir, budget);
        })
        .detach();
    }
    std::sync::LazyLock::force(&START);
    cx.set_global(CardImages(RefCell::new(State {
        full: Some(store::FullImages::new(FULL_BUDGET)),
        queue: Some(queue::Queue::start(queue::workers())),
        disk,
        thumbs,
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
/// image while a new one is drawn. `card` and `set` may be `&Arc`s (then
/// known again by address, frame after frame) or plain references.
pub fn view<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_with_art(card, set, root, width, None, slot, window, cx)
}

/// Tells the card images when the user scrolls `list`, grid `view`'s
/// ([`grid_view`]): cards coming into view while the user scrolls fast wait
/// to be drawn; those coming in otherwise (the grid opened, its filter
/// changed, a jump) are drawn at once ([`cell`]).
pub fn follow_scrolling(list: &ListState, view: EntityId) {
    list.set_scroll_handler(move |_, _, cx| {
        if let Some(images) = cx.try_global::<CardImages>() {
            images.0.borrow_mut().scrolled(view);
        }
    });
}

/// [`view`] for one of a grid's cards (the Cards overviews): its copy is
/// made at the next of a few widths and scaled down, and while the grid
/// flings past it nothing is drawn for it ([`cell`]).
pub fn grid_view<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let opts = RenderOptions::default();
    view_opts(card.into(), set.into(), root, width, opts, 0, true, slot.into(), window, cx)
}

/// [`view`] of side `face` (0 the front, 1 a double-faced card's back;
/// [`card::Card::sides`]).
#[allow(clippy::too_many_arguments)] // As view_opts: the card, where it's drawn, and GPUI's window and context.
pub fn view_side<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    face: usize,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_side_turned(card, set, root, width, face, 0, slot, window, cx)
}

/// [`view_side`] turned `turns` quarter turns clockwise, as the preview's
/// rotation shows it: `width` is the upright card's, so a card on its
/// side is that tall.
#[allow(clippy::too_many_arguments)]
pub fn view_side_turned<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    face: usize,
    turns: u8,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let opts = RenderOptions { face, ..Default::default() };
    view_opts(card.into(), set.into(), root, width, opts, turns, false, slot.into(), window, cx)
}

/// [`view`] with `art` (relative to `root`) in place of the card's own:
/// one of its art versions, as the print preview cycles them.
#[allow(clippy::too_many_arguments)]
pub fn view_with_art<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    art: Option<String>,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_side_with_art(card, set, root, width, art, 0, slot, window, cx)
}

/// [`view_side`] with `art` in place of that side's own: a copy's art
/// version, as the print preview cycles them.
#[allow(clippy::too_many_arguments)]
pub fn view_side_with_art<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    art: Option<String>,
    face: usize,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let opts = RenderOptions { art_override: art, face, ..Default::default() };
    view_opts(card.into(), set.into(), root, width, opts, 0, false, slot.into(), window, cx)
}

#[allow(clippy::too_many_arguments)]
fn view_opts(
    card: Shared<Card>,
    set: Shared<SetMeta>,
    root: &Path,
    width: Pixels,
    opts: RenderOptions,
    turns: u8,
    grid: bool,
    slot: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (pw, ph, width) = pixel_size(width, window.scale_factor());
    let height = px(ph as f32 / window.scale_factor());
    let radius = corner_radius(width);
    let (width, height) = crate::card_tab::rotation::turned_size(width, height, turns);
    let Some(images) = cx.try_global::<CardImages>() else {
        return skeleton(width, height, cx).into_any_element();
    };
    let view = window.current_view();
    let (drawn, to_drop, make_keys) = {
        let mut state = images.0.borrow_mut();
        let cell = cell::Cell { card, set, root, opts, size: (pw, ph), turns, slot, view, grid };
        let drawn = state.cell(cell);
        let make_keys = state.keys.start_making();
        (drawn, std::mem::take(&mut state.to_drop), make_keys)
    };
    let cell::Drawn { shown, job, hold, dwell } = drawn;
    for old in to_drop {
        cx.drop_image(old, Some(window));
    }
    if make_keys {
        keys::make_keys(cx);
    }
    if let Some(job) = job {
        job.spawn(cx);
    }
    if let Some(hold) = hold {
        // Draw again when the hold is over, to show the outline if the card
        // still isn't there.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(hold).await;
            cx.update(|cx| {
                if let Some(images) = cx.try_global::<CardImages>() {
                    images.0.borrow_mut().holding.remove(&view);
                }
                redraw(cx, [view]);
            });
        })
        .detach();
    }
    if let Some(dwell) = dwell {
        // Draw again once the cards waiting have been in view long enough.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(dwell).await;
            cx.update(|cx| {
                if let Some(images) = cx.try_global::<CardImages>() {
                    images.0.borrow_mut().dwelling.remove(&view);
                }
                redraw(cx, [view]);
            });
        })
        .detach();
    }
    match shown {
        Shown::Image(image, fade) => {
            // A grid's copy may be a little wider: the GPU scales it down.
            let image = img(image).w(width).h(height).object_fit(ObjectFit::Fill).rounded(radius);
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

/// Draws `views` again (those still on screen; GPUI draws each window once
/// a frame however many of its views ask).
fn redraw(cx: &mut App, views: impl IntoIterator<Item = EntityId>) {
    let mut count = 0;
    for view in views {
        cx.notify(view);
        count += 1;
    }
    if count > 0
        && let Some(images) = cx.try_global::<CardImages>()
    {
        images.0.borrow_mut().redraws += count;
    }
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t) * (1. - t)
}

impl State {
    /// A job making `card`'s render `key` with `opts` and its copy at
    /// `size`, for `slot`; with the full render if memory has it. `clock`:
    /// the view's, for a view's job ([`queue::ViewClock`]).
    #[allow(clippy::too_many_arguments)] // What the job draws, and for whom.
    fn job(
        &mut self,
        key: blake3::Hash,
        opts: RenderOptions,
        size: (u32, u32),
        (card, set, root): (Arc<Card>, Arc<SetMeta>, PathBuf),
        slot: SharedString,
        class: queue::Class,
        clock: Option<Arc<queue::ViewClock>>,
    ) -> Job {
        Job {
            key,
            opts,
            size,
            card,
            set,
            root,
            full: self.full.as_mut().and_then(|full| full.get(&key)),
            disk: self.disk.clone(),
            slot,
            log: self.log,
            class,
            clock,
            thumbs: self.thumbs.clone(),
            ahead: false,
            group: 0,
            grid: false,
            cached_only: false,
            bucket: size,
        }
    }

    /// The key `slot` draws `card` with, made now if need be: as a view
    /// gets it once its key has come.
    #[cfg(test)]
    fn key_now<'a>(
        &mut self,
        slot: &SharedString,
        card: impl Into<Shared<'a, Card>>,
        set: impl Into<Shared<'a, SetMeta>>,
        root: &Path,
        opts: &RenderOptions,
    ) -> blake3::Hash {
        let (card, set) = (card.into(), set.into());
        let set = self.keys.sets.id(set, root);
        if let Some(key) = self.keys.key_for(slot, card, set, opts, self.files_epoch, None) {
            return key;
        }
        self.keys.make_now();
        self.keys.key_for(slot, card, set, opts, self.files_epoch, None).expect("made")
    }

    /// The clock of `view`, set to now: it drew a card.
    fn clock(&mut self, view: EntityId) -> Arc<queue::ViewClock> {
        let clock = self.clocks.entry(view).or_default().clone();
        clock.drawn();
        clock
    }

    /// Draws `view` again when the copy `wanted` comes.
    fn watch(&mut self, wanted: SizedKey, view: EntityId) {
        let views = self.watchers.entry(wanted).or_default();
        if !views.contains(&view) {
            views.push(view);
        }
    }

    /// Forgets, at most once every [`SWEEP`], what views no longer draw:
    /// the image of each view not drawn for [`SLOT_KEPT`] (it leaves the
    /// GPU unless another view shows it; memory keeps it within the
    /// budget), their waits, fades and turned copies, old failures, and
    /// the clocks and watchers no job needs.
    fn sweep(&mut self) {
        let now = Instant::now();
        if self.swept.is_some_and(|at| now - at < SWEEP) {
            return;
        }
        self.swept = Some(now);
        let drawn = |keys: &keys::Keys, slot: &SharedString| {
            keys.memos.get(slot).is_some_and(|memo| now - memo.drawn < SLOT_KEPT)
        };
        let gone: Vec<SharedString> =
            self.slots.keys().filter(|slot| !drawn(&self.keys, slot) && !self.busy.contains(*slot)).cloned().collect();
        for slot in gone {
            if let Some(old) = self.slots.remove(&slot) {
                self.unshow(old);
            }
        }
        self.waiting.retain(|_, waiting| now - waiting.last < SLOT_KEPT);
        self.fading.retain(|_, (at, _)| now - *at < FADE * 2);
        let turned: Vec<SharedString> = self.turned.keys().filter(|slot| !drawn(&self.keys, slot)).cloned().collect();
        for slot in turned {
            if let Some(turned) = self.turned.remove(&slot) {
                self.to_drop.push(turned.into_image());
            }
        }
        self.failed.retain(|_, failed| now - failed.at < FAILED_KEPT);
        let pending = &self.pending;
        self.watchers.retain(|wanted, _| pending.contains(wanted));
        let clock = self.now();
        self.sweep_motion(clock);
        self.keys.sweep(now, SLOT_KEPT);
        // A clock a queued job holds stays, so the job can tell it's stale.
        self.clocks.retain(|_, clock| Arc::strong_count(clock) > 1 || clock.age() < SLOT_KEPT);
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
        let widths = self.widths.get(&key).cloned().unwrap_or_default();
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

    /// Notes that `slot` drew without an image: how long it has waited. A
    /// view not drawn for a while (scrolled away) starts its wait again.
    fn wait(&mut self, slot: &SharedString) -> Duration {
        let now = Instant::now();
        let waiting = self.waiting.entry(slot.clone()).or_insert(Waiting { since: now, last: now, draws: 0 });
        if now - waiting.last > HOLD * 2 {
            *waiting = Waiting { since: now, last: now, draws: 0 };
        }
        waiting.last = now;
        waiting.draws += 1;
        now - waiting.since
    }

    /// [`State::wait`], at least `least` long: a grid's card passed in a
    /// fling shows its outline at once.
    fn wait_at_least(&mut self, slot: &SharedString, least: Duration) -> Duration {
        self.wait(slot);
        let waiting = self.waiting.get_mut(slot).expect("just noted");
        if waiting.last - waiting.since < least {
            waiting.since = waiting.last - least;
        }
        waiting.last - waiting.since
    }

    /// Makes `slot` show `key`. What it showed before leaves the GPU unless
    /// another view shows it too; it stays in memory (within the budget),
    /// so showing it again is instant.
    fn show(&mut self, slot: SharedString, key: SizedKey) {
        match self.slots.insert(slot, key) {
            Some(old) if old == key => return,
            Some(old) => self.unshow(old),
            None => {}
        }
        *self.shown.entry(key).or_default() += 1;
    }

    /// A view stopped showing `key`: off the GPU if no other shows it.
    fn unshow(&mut self, key: SizedKey) {
        let Some(count) = self.shown.get_mut(&key) else { return };
        *count -= 1;
        if *count > 0 {
            return;
        }
        self.shown.remove(&key);
        if let Some(sized) = self.sized.get(&key) {
            self.to_drop.push(sized.image.clone());
        }
    }

    /// Drops the copies of `wanted`'s render at other grid widths (at most
    /// [`thumbs::MAX_WIDTH`]) that no view shows.
    fn drop_other_widths(&mut self, wanted: SizedKey) {
        let (key, width) = wanted;
        let Some(widths) = self.widths.get(&key) else { return };
        let others: Vec<u32> = widths
            .iter()
            .copied()
            .filter(|w| *w != width && *w <= thumbs::MAX_WIDTH && !self.shown.contains_key(&(key, *w)))
            .collect();
        for w in others {
            self.evict(&(key, w));
        }
    }

    fn evict(&mut self, key: &SizedKey) {
        if let Some(sized) = self.sized.remove(key) {
            self.sized_bytes -= bytes(&sized.image);
            self.to_drop.push(sized.image);
            if let Some(widths) = self.widths.get_mut(&key.0) {
                widths.retain(|w| *w != key.1);
                if widths.is_empty() {
                    self.widths.remove(&key.0);
                }
            }
        }
    }

    fn insert_sized(&mut self, key: SizedKey, image: Arc<RenderImage>) {
        self.tick += 1;
        self.sized_bytes += bytes(&image);
        match self.sized.insert(key, Sized { image, used: self.tick }) {
            Some(old) => {
                self.sized_bytes -= bytes(&old.image);
                self.to_drop.push(old.image);
            }
            None => self.widths.entry(key.0).or_default().push(key.1),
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

#[cfg(test)]
mod tests;
