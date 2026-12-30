//! Drawing a print job's cards: each different image ([`crate::Plan::images`])
//! once, at the run's quality, on a thread per core but one
//! ([`card_render::parallel::threads`]), reporting progress and stopping
//! when canceled ([`Job`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use card::print_run::Quality;

use crate::{Image, Jpeg, Plan, bleed};

/// What a print job is doing, for a progress line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Drawing the different cards: `done` of `total` images.
    Drawing,
    /// Writing pages: `done` of `total` pages, over every file.
    Pages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done: usize,
    pub total: usize,
}

impl Progress {
    /// `Drawing 40/120 cards…` or `Printing 120/320 pages…`.
    pub fn line(&self) -> String {
        match self.stage {
            Stage::Drawing => format!("Drawing {}/{} cards…", self.done, self.total),
            Stage::Pages => format!("Printing {}/{} pages…", self.done, self.total),
        }
    }
}

/// How a print job reports and stops: `cancel` set makes it end with
/// [`Cancelled`] soon after; `progress` hears every step (from any thread).
#[derive(Clone, Copy, Default)]
pub struct Job<'a> {
    pub cancel: Option<&'a AtomicBool>,
    pub progress: Option<&'a (dyn Fn(Progress) + Sync)>,
    /// Renders kept from before (the app's disk cache), read instead of
    /// drawn: see [`Renders`].
    pub renders: Option<Renders<'a>>,
}

/// A card's render from elsewhere: given the card, the set, its folder
/// and the options it would be drawn with, the image
/// `card_render::render` draws for them, or `None` to draw it.
pub type Renders<'a> = &'a (
        dyn Fn(&card::Card, &card::SetMeta, &std::path::Path, &card_render::RenderOptions) -> Option<image::RgbaImage>
            + Sync
    );

impl Job<'_> {
    pub(crate) fn check(&self) -> anyhow::Result<()> {
        if self.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) { Err(Cancelled.into()) } else { Ok(()) }
    }

    pub(crate) fn report(&self, stage: Stage, done: usize, total: usize) {
        if let Some(progress) = self.progress {
            progress(Progress { stage, done, total });
        }
    }
}

/// The error a canceled job ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("canceled")
    }
}

impl std::error::Error for Cancelled {}

/// A card drawn at `quality`'s size ([`Quality::card_px`]): `card_render`
/// at scale 2 for high, 1 for standard, and scale 1 scaled down for draft.
pub fn render_card(plan: &Plan, image: &Image<'_>) -> anyhow::Result<image::RgbaImage> {
    render_card_with(plan, image, None)
}

/// [`render_card`], its render read from `renders` when it has it.
pub fn render_card_with(
    plan: &Plan,
    &(card, art, face): &Image<'_>,
    renders: Option<Renders<'_>>,
) -> anyhow::Result<image::RgbaImage> {
    let quality = plan.settings.quality;
    let scale = if quality == Quality::High { 2 } else { 1 };
    let opts = card_render::RenderOptions { scale, art_override: art.map(str::to_string), face, ..Default::default() };
    let card = &plan.cards[card].card;
    let kept = renders.and_then(|renders| renders(card, &plan.set, &plan.root, &opts));
    let image = match kept.filter(|image| image.dimensions() == opts.size()) {
        Some(image) => image,
        None => card_render::render(card, &plan.set, &plan.root, &opts)?,
    };
    let (w, h) = quality.card_px();
    Ok(if image.dimensions() == (w, h) {
        image
    } else {
        image::imageops::resize(&image, w, h, image::imageops::FilterType::CatmullRom)
    })
}

/// At most this many cards drawn at once at high quality (2×, about
/// 100 MB each while drawing, with the art and the bleed).
const HIGH_AT_ONCE: usize = 6;

/// Each of `images` drawn once with `bleed_mm` of bleed, as JPEG, in
/// order. Threads take the next image as they finish one, so progress
/// counts steadily.
pub(crate) fn render_images(plan: &Plan, images: &[Image<'_>], bleed_mm: f32, job: &Job) -> anyhow::Result<Vec<Jpeg>> {
    let mut threads = card_render::parallel::threads();
    if plan.settings.quality == Quality::High {
        threads = threads.min(HIGH_AT_ONCE);
    }
    let threads = threads.min(images.len().max(1));
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<anyhow::Result<Jpeg>>>> = images.iter().map(|_| Mutex::new(None)).collect();
    let quality = plan.settings.jpeg();
    job.report(Stage::Drawing, 0, images.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let ix = next.fetch_add(1, Ordering::Relaxed);
                    if ix >= images.len() || job.check().is_err() {
                        return;
                    }
                    let jpeg = render_card_with(plan, &images[ix], job.renders).and_then(|image| {
                        let image = bleed::with_bleed(&image, bleed_mm);
                        let (width, height) = image.dimensions();
                        Ok(Jpeg { data: bleed::jpeg(&image, quality)?, width, height })
                    });
                    *results[ix].lock().expect("not poisoned") = Some(jpeg);
                    job.report(Stage::Drawing, done.fetch_add(1, Ordering::Relaxed) + 1, images.len());
                }
            });
        }
    });
    job.check()?;
    results.into_iter().map(|r| r.into_inner().expect("not poisoned").expect("every image drawn")).collect()
}
