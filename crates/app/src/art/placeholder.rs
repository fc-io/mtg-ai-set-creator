//! The fallback when no image model is set up: `card::art`'s gradients in
//! the card's colours, a new picture each time. Free and instant; it stands
//! in for real art and shows how generation works.

use std::io::Cursor;
use std::sync::atomic::{AtomicU32, Ordering};

use futures::FutureExt as _;
use futures::future::BoxFuture;

use super::{ArtBackend, ArtRequest, Generated, GeneratedImage};

pub struct PlaceholderBackend;

/// Picks another picture each time.
static DRAWN: AtomicU32 = AtomicU32::new(0);

impl ArtBackend for PlaceholderBackend {
    fn name(&self) -> &str {
        "Placeholder (no AI)"
    }

    fn seconds_per_image(&self) -> u32 {
        1
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        async move {
            // A moment's wait, so the pending tiles show as they would.
            futures_timer(std::time::Duration::from_millis(600)).await;
            let start = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.subsec_nanos() % 1000)
                .unwrap_or_default();
            (0..request.n)
                .map(|_| {
                    let version = 2 + start + DRAWN.fetch_add(1, Ordering::Relaxed);
                    let image = card::art::placeholder_version(&request.seed, request.frame, version);
                    let mut bytes = Vec::new();
                    image.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
                    Ok(GeneratedImage { bytes })
                })
                .collect::<anyhow::Result<Vec<_>>>()
                .map(Generated::from)
        }
        .boxed()
    }
}

/// Waits `duration` on a thread, without an executor's timer.
async fn futures_timer(duration: std::time::Duration) {
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(duration);
        tx.send(()).ok();
    });
    rx.await.ok();
}
