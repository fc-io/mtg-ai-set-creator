//! Drawing one card at one size, off the main thread, and taking in what
//! it made.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::*;
use image::RgbaImage;

use super::{CardImages, Failed, RETRY_FAILED, log, queue, render_image, store};

/// Drawing one card at one size, off the main thread.
pub(super) struct Job {
    pub(super) key: blake3::Hash,
    pub(super) opts: RenderOptions,
    pub(super) size: (u32, u32),
    pub(super) card: Card,
    pub(super) set: SetMeta,
    pub(super) root: PathBuf,
    /// The full render, if memory has it.
    pub(super) full: Option<Arc<RgbaImage>>,
    pub(super) disk: Option<PathBuf>,
    pub(super) slot: SharedString,
    pub(super) log: bool,
    /// [`queue::Class::View`] for a view waiting for it, `Prefetch` for a
    /// [`super::prefetch`].
    pub(super) class: queue::Class,
}

/// What a job made: the full render if it was new, and the display copy.
struct Made {
    full: Option<Arc<RgbaImage>>,
    sized: anyhow::Result<RenderImage>,
}

impl Job {
    /// Queues the job ([`queue`]) and takes in what it made.
    pub(super) fn spawn(self, cx: &App) {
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
