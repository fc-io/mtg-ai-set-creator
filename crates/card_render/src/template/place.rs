//! Template images placed on the card: scaled to a layout box (in
//! canonical pixels) at the render's scale, nine-slice when the box isn't
//! the image's shape, and cached.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, OnceLock};

use image::{ImageBuffer, Rgba, imageops::FilterType};
use resvg::tiny_skia::{IntRect, IntSize, Pixmap};

use super::Template;
use crate::layout::Box2;

/// An image placed on the card: its pixels and their top left, in
/// physical pixels.
#[derive(Clone)]
pub(crate) struct Placed {
    pub pix: Arc<Pixmap>,
    pub x: i32,
    pub y: i32,
}

type Key = (String, [i32; 4], [u32; 4]);

/// Placed images, by file, physical box and slice; cleared past a budget.
pub(crate) type Cache = Memo<Key, Arc<Pixmap>>;

const BUDGET: usize = 192 << 20;

/// Images made from placed ones (a frame layer's colors blended), by a
/// key naming everything they're made from; cleared past a budget.
pub(crate) type Made = Memo<String, Placed>;

const MADE_BUDGET: usize = 96 << 20;

/// Values made once per key and kept until their bytes pass a budget,
/// when all are let go. Render threads asking for a key another is making
/// wait for it rather than make it again (eight threads warming a set's
/// cards all start on the same frames), and each value is counted once.
pub(crate) struct Memo<K, T>(Mutex<Slots<K, T>>);

/// The slots by key, and the bytes of the values made in them.
type Slots<K, T> = (HashMap<K, Arc<OnceLock<Option<T>>>>, usize);

impl<K, T> Default for Memo<K, T> {
    fn default() -> Self {
        Self(Mutex::new((HashMap::new(), 0)))
    }
}

impl<K: Eq + Hash + Clone, T: Clone> Memo<K, T> {
    /// The value for `key`, made by `make` if no thread has made it (or
    /// it was let go); `None` isn't kept. `bytes` is a value's size.
    fn get_or_make(
        &self,
        key: K,
        budget: usize,
        bytes: impl Fn(&T) -> usize,
        make: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        let slot = self.0.lock().unwrap_or_else(|e| e.into_inner()).0.entry(key.clone()).or_default().clone();
        let mut made = false;
        let value = slot
            .get_or_init(|| {
                made = true;
                make()
            })
            .clone();
        if !made {
            return value;
        }
        let mut slots = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // Counted only while the slot is still the key's (not let go
        // since).
        if !slots.0.get(&key).is_some_and(|kept| Arc::ptr_eq(kept, &slot)) {
            return value;
        }
        let Some(value) = value else {
            slots.0.remove(&key);
            return None;
        };
        let size = bytes(&value);
        if slots.1 + size > budget {
            slots.0.clear();
            slots.0.insert(key, slot);
            slots.1 = 0;
        }
        slots.1 += size;
        Some(value)
    }
}

impl Template {
    /// The image `rel` scaled onto `rect` (canonical pixels, margin
    /// included) at scale `s`, its `slice` edges (canonical pixels) kept
    /// unstretched.
    pub(crate) fn place(&self, rel: &str, rect: Box2, slice: [f32; 4], s: f32) -> Option<Placed> {
        let (x0, y0) = ((rect.x * s).round() as i32, (rect.y * s).round() as i32);
        let (x1, y1) = ((rect.right() * s).round() as i32, (rect.bottom() * s).round() as i32);
        let (w, h) = ((x1 - x0).max(1) as u32, (y1 - y0).max(1) as u32);
        let key = (rel.to_string(), [x0, y0, x1, y1], slice.map(f32::to_bits));
        let pix = self.placed.get_or_make(
            key,
            BUDGET,
            |pix| pix.data().len(),
            || {
                let source = self.image(rel)?;
                Some(Arc::new(fit(&source, w, h, slice, self.asset_scale(), s)))
            },
        )?;
        Some(Placed { pix, x: x0, y: y0 })
    }

    /// What `make` gives, made once per `key` (which names all it depends
    /// on besides this template); `None` isn't kept.
    pub(crate) fn made(&self, key: String, make: impl FnOnce() -> Option<Placed>) -> Option<Placed> {
        self.made.get_or_make(key, MADE_BUDGET, |placed| placed.pix.data().len(), make)
    }
}

/// `src` scaled to `w` × `h`; its edges `slice` canonical pixels wide
/// (`k` image pixels per canonical pixel, `s` output pixels per canonical
/// pixel) keep their scale and the middle stretches, when the image's
/// shape differs from the box's.
pub(crate) fn fit(src: &Pixmap, w: u32, h: u32, slice: [f32; 4], k: f32, s: f32) -> Pixmap {
    let (sw, sh) = (src.width(), src.height());
    let ratio = s / k;
    let uniform = ((sw as f32 * ratio) - w as f32).abs() <= 1. && ((sh as f32 * ratio) - h as f32).abs() <= 1.;
    if uniform || slice == [0.; 4] {
        return resize(src, w, h);
    }
    // Nine-slice: three columns and rows in the source and the output.
    let cut = |edges: [f32; 2], size: u32, scale: f32| -> [u32; 4] {
        let a = ((edges[0] * scale).round() as u32).min(size / 2);
        let b = ((edges[1] * scale).round() as u32).min(size - a);
        [0, a, size - b, size]
    };
    let (sx, sy) = (cut([slice[0], slice[2]], sw, k), cut([slice[1], slice[3]], sh, k));
    let (dx, dy) = (cut([slice[0], slice[2]], w, s), cut([slice[1], slice[3]], h, s));
    let mut out = Pixmap::new(w, h).expect("a placed image has a size");
    for row in 0..3 {
        for col in 0..3 {
            let (sw, sh) = (sx[col + 1] - sx[col], sy[row + 1] - sy[row]);
            let (dw, dh) = (dx[col + 1] - dx[col], dy[row + 1] - dy[row]);
            if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
                continue;
            }
            let rect = IntRect::from_xywh(sx[col] as i32, sy[row] as i32, sw, sh).expect("a patch");
            let Some(patch) = src.clone_rect(rect) else {
                continue;
            };
            copy_into(&mut out, &resize(&patch, dw, dh), dx[col], dy[row]);
        }
    }
    out
}

/// Copies `src` into `dst` at (`x`, `y`), replacing what was there.
fn copy_into(dst: &mut Pixmap, src: &Pixmap, x: u32, y: u32) {
    let (dw, sw) = (dst.width() as usize, src.width() as usize);
    let data = dst.data_mut();
    for (row, line) in src.data().chunks_exact(sw * 4).enumerate() {
        let at = ((y as usize + row) * dw + x as usize) * 4;
        if at + line.len() <= data.len() {
            data[at..at + line.len()].copy_from_slice(line);
        }
    }
}

/// `src` scaled to `w` × `h`: as it is, halved by averaging, or resampled
/// (Catmull-Rom, on premultiplied pixels so edges don't fringe).
pub(crate) fn resize(src: &Pixmap, w: u32, h: u32) -> Pixmap {
    let (sw, sh) = (src.width(), src.height());
    if (sw, sh) == (w, h) {
        return src.clone();
    }
    if (sw, sh) == (w * 2, h * 2) {
        return halve(src);
    }
    let buffer: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(sw, sh, src.data().to_vec()).expect("pixmap bytes are RGBA");
    let filter = if w < sw { FilterType::Lanczos3 } else { FilterType::CatmullRom };
    let mut data = image::imageops::resize(&buffer, w, h, filter).into_raw();
    // Resampling can overshoot: keep colors within their alpha.
    for px in data.as_chunks_mut::<4>().0 {
        let a = px[3];
        px[0] = px[0].min(a);
        px[1] = px[1].min(a);
        px[2] = px[2].min(a);
    }
    Pixmap::from_vec(data, IntSize::from_wh(w, h).expect("a size")).expect("RGBA bytes")
}

/// Each 2 × 2 block averaged into one pixel.
fn halve(src: &Pixmap) -> Pixmap {
    let (w, h) = (src.width() / 2, src.height() / 2);
    let sw = src.width() as usize;
    let data = src.data();
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h as usize {
        let (r0, r1) = (2 * y * sw * 4, (2 * y + 1) * sw * 4);
        for x in 0..w as usize {
            let (a, b) = (r0 + 8 * x, r1 + 8 * x);
            for c in 0..4 {
                let sum = data[a + c] as u32 + data[a + 4 + c] as u32 + data[b + c] as u32 + data[b + 4 + c] as u32;
                out[(y * w as usize + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    Pixmap::from_vec(out, IntSize::from_wh(w, h).expect("a size")).expect("RGBA bytes")
}

#[cfg(test)]
impl<K, T> Memo<K, T> {
    /// The keys with a value or being made, and the bytes counted.
    fn usage(&self) -> (usize, usize) {
        let slots = self.0.lock().unwrap();
        (slots.0.len(), slots.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::tiny_skia::Color;

    #[test]
    fn halving_averages() {
        let mut src = Pixmap::new(4, 2).unwrap();
        src.fill(Color::from_rgba8(200, 100, 0, 255));
        let half = resize(&src, 2, 1);
        assert_eq!(half.pixel(1, 0).unwrap().red(), 200);
    }

    #[test]
    fn nine_slice_keeps_the_edges() {
        // A 20 × 20 image (10 × 10 canonical at k = 2) with a 2 px red
        // frame, stretched to 40 × 20 output pixels at s = 2.
        let mut src = Pixmap::new(20, 20).unwrap();
        src.fill(Color::from_rgba8(0, 0, 255, 255));
        for i in 0..20 {
            for j in 0..2 {
                for (x, y) in [(i, j), (i, 19 - j), (j, i), (19 - j, i)] {
                    let at = (y * 20 + x) * 4;
                    src.data_mut()[at..at + 4].copy_from_slice(&[255, 0, 0, 255]);
                }
            }
        }
        let out = fit(&src, 40, 20, [1., 1., 1., 1.], 2., 2.);
        assert_eq!(out.width(), 40);
        // The left edge stays 2 px wide, the middle is blue.
        assert_eq!(out.pixel(1, 10).unwrap().red(), 255);
        assert_eq!(out.pixel(2, 10).unwrap().blue(), 255);
        assert_eq!(out.pixel(20, 10).unwrap().blue(), 255);
        assert_eq!(out.pixel(38, 10).unwrap().red(), 255);
    }

    /// The placed cache's entries and the bytes it counts.
    fn placed_use(template: &Template) -> (usize, usize) {
        template.placed.usage()
    }

    fn made_use(template: &Template) -> (usize, usize) {
        template.made.usage()
    }

    fn card_box() -> Box2 {
        Box2 { x: 0., y: 0., w: 744., h: 1039. }
    }

    #[test]
    fn placing_again_is_a_hit() {
        let template = Template::load(None);
        let a = template.place("frames/r/frame.png", card_box(), [0.; 4], 1.).unwrap();
        let b = template.place("frames/r/frame.png", card_box(), [0.; 4], 1.).unwrap();
        assert!(Arc::ptr_eq(&a.pix, &b.pix));
        assert_eq!(placed_use(&template), (1, a.pix.data().len()));
    }

    #[test]
    fn other_files_and_boxes_are_placed_apart() {
        let template = Template::load(None);
        let red = template.place("frames/r/frame.png", card_box(), [0.; 4], 1.).unwrap();
        let blue = template.place("frames/u/frame.png", card_box(), [0.; 4], 1.).unwrap();
        let small = template.place("frames/r/frame.png", Box2 { w: 372., h: 520., ..card_box() }, [0.; 4], 1.).unwrap();
        assert!(!Arc::ptr_eq(&red.pix, &blue.pix));
        assert_eq!((small.pix.width(), small.pix.height()), (372, 520));
        let bytes = red.pix.data().len() + blue.pix.data().len() + small.pix.data().len();
        assert_eq!(placed_use(&template), (3, bytes));
    }

    fn made_pixmap(side: u32) -> Option<Placed> {
        Some(Placed { pix: Arc::new(Pixmap::new(side, side).unwrap()), x: 1, y: 2 })
    }

    #[test]
    fn made_keeps_what_it_makes_but_not_nothing() {
        let template = Template::load(None);
        let calls = std::cell::Cell::new(0);
        let make = || {
            calls.set(calls.get() + 1);
            made_pixmap(10)
        };
        let a = template.made("a".into(), make).unwrap();
        let b = template.made("a".into(), make).unwrap();
        assert!(Arc::ptr_eq(&a.pix, &b.pix));
        assert_eq!((b.x, b.y), (1, 2));
        assert_eq!(calls.get(), 1);
        let none = || {
            calls.set(calls.get() + 1);
            None
        };
        assert!(template.made("n".into(), none).is_none());
        assert!(template.made("n".into(), none).is_none());
        assert_eq!(calls.get(), 3);
        assert_eq!(made_use(&template), (1, 400));
    }

    #[test]
    fn made_stays_within_its_budget() {
        let template = Template::load(None);
        // 16 MiB each: six fit in the 96 MiB budget.
        for i in 0..20 {
            template.made(format!("{i}"), || made_pixmap(2048)).unwrap();
            let (entries, bytes) = made_use(&template);
            assert!(
                bytes <= MADE_BUDGET && entries * (16 << 20) == bytes,
                "after {i}: {entries} entries, {bytes} bytes"
            );
        }
    }

    /// Eight render threads starting on the same frame: it's resized once,
    /// all get that one, and its bytes count once.
    #[test]
    fn threads_placing_one_image_share_it() {
        let template = Template::load(None);
        let start = std::sync::Barrier::new(8);
        let placed: Vec<Placed> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        template.place("frames/g/frame.png", card_box(), [0.; 4], 1.).unwrap()
                    })
                })
                .collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        assert!(placed.iter().all(|other| Arc::ptr_eq(&other.pix, &placed[0].pix)));
        assert_eq!(placed_use(&template), (1, placed[0].pix.data().len()));
    }

    #[test]
    fn threads_asking_for_one_made_image_make_it_once() {
        let template = Template::load(None);
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    template.made("blend".into(), || {
                        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        made_pixmap(64)
                    })
                });
            }
        });
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(made_use(&template), (1, 64 * 64 * 4));
    }
}
