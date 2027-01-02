//! The card image cache's first level, without GPUI: the full renders
//! (744 × 1039, or 1488 × 2078 at scale 2) in an LRU kept under a byte
//! budget, and on disk in `~/Library/Caches/mtg-ai-set-creator/cards/`
//! as `<cache key>.qoi`; plus the smooth downscale to a display's size.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use image::RgbaImage;

/// The full renders kept in memory, least recently used dropped first.
pub struct FullImages {
    map: HashMap<blake3::Hash, (Arc<RgbaImage>, u64)>,
    bytes: usize,
    budget: usize,
    tick: u64,
}

impl FullImages {
    pub fn new(budget: usize) -> Self {
        Self { map: HashMap::new(), bytes: 0, budget, tick: 0 }
    }

    pub fn get(&mut self, key: &blake3::Hash) -> Option<Arc<RgbaImage>> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(key).map(|(image, used)| {
            *used = tick;
            image.clone()
        })
    }

    pub fn insert(&mut self, key: blake3::Hash, image: Arc<RgbaImage>) {
        self.tick += 1;
        self.bytes += image.as_raw().len();
        if let Some((old, _)) = self.map.insert(key, (image, self.tick)) {
            self.bytes -= old.as_raw().len();
        }
        while self.bytes > self.budget && self.map.len() > 1 {
            let oldest = *self.map.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| key).expect("not empty");
            let (image, _) = self.map.remove(&oldest).expect("present");
            self.bytes -= image.as_raw().len();
        }
    }

    pub fn contains(&self, key: &blake3::Hash) -> bool {
        self.map.contains_key(key)
    }

    /// Whether `bytes` more fit with `reserve` of the budget still free,
    /// without dropping anything.
    pub fn has_room(&self, bytes: usize, reserve: usize) -> bool {
        self.bytes + bytes + reserve <= self.budget
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// The bytes of the renders held.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Where rendered cards are kept between runs, if the system has a cache
/// folder.
pub fn disk_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("mtg-ai-set-creator").join("cards"))
}

/// A render's file: QOI, lossless as PNG was (until December 2026) but
/// read in about 1.3 ms instead of 3.5 ms at 1×, written a little faster
/// and about a quarter smaller.
fn disk_path(dir: &Path, key: &blake3::Hash) -> PathBuf {
    dir.join(format!("{}.{DISK_EXT}", key.to_hex()))
}

const DISK_EXT: &str = "qoi";

/// Whether a render is saved under `key`.
pub fn on_disk(dir: &Path, key: &blake3::Hash) -> bool {
    disk_path(dir, key).is_file()
}

/// The render saved under `key`, if there is one of the expected size.
pub fn load_disk(dir: &Path, key: &blake3::Hash, size: (u32, u32)) -> Option<RgbaImage> {
    let bytes = std::fs::read(disk_path(dir, key)).ok()?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Qoi).ok()?.into_rgba8();
    (image.dimensions() == size).then_some(image)
}

/// Saves a render under `key`, through a temporary file so a reader never
/// sees half of it.
pub fn save_disk(dir: &Path, key: &blake3::Hash, image: &RgbaImage) -> anyhow::Result<()> {
    use image::ImageEncoder as _;
    std::fs::create_dir_all(dir)?;
    let path = disk_path(dir, key);
    let tmp = path.with_extension(format!("{DISK_EXT}.tmp"));
    let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
    image::codecs::qoi::QoiEncoder::new(&mut file).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    std::io::Write::flush(&mut file)?;
    drop(file);
    let bytes = std::fs::metadata(&tmp).map_or(0, |meta| meta.len());
    std::fs::rename(&tmp, &path)?;
    PRUNER.wrote(dir, bytes, super::DISK_BUDGET);
    Ok(())
}

static PRUNER: Pruner = Pruner::new();

/// Keeps a cache folder within its budget while the app runs, not only at
/// the start: prunes it ([`prune_disk`]) each time another sixteenth of
/// its budget was written, one thread at a time.
pub struct Pruner {
    written: AtomicU64,
    pruning: AtomicBool,
}

impl Pruner {
    pub const fn new() -> Self {
        Pruner { written: AtomicU64::new(0), pruning: AtomicBool::new(false) }
    }

    /// Counts `bytes` written to `dir`, and prunes it if that's due.
    pub fn wrote(&self, dir: &Path, bytes: u64, budget: u64) {
        if self.written.fetch_add(bytes, Ordering::Relaxed) + bytes < budget / 16 {
            return;
        }
        if self.pruning.swap(true, Ordering::Acquire) {
            return;
        }
        self.written.store(0, Ordering::Relaxed);
        prune_disk(dir, budget);
        self.pruning.store(false, Ordering::Release);
    }
}

/// Deletes renders saved as PNG (before December 2026; never read now),
/// then the least recently written renders until the folder holds at
/// most `budget` bytes. Returns how many files went.
pub fn prune_disk(dir: &Path, budget: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            let path = entry.path();
            if meta.is_file() && path.extension().is_some_and(|ext| ext == "png") {
                removed += usize::from(std::fs::remove_file(&path).is_ok());
                return None;
            }
            meta.is_file().then(|| (meta.modified().ok(), meta.len(), path))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= budget {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
            removed += 1;
        }
    }
    removed
}

/// `full` scaled smoothly (Lanczos3, with alpha premultiplied so the
/// corners don't darken) to `width` × `height`; never enlarged, since the
/// GPU scales up as well as we would.
pub fn downscale(full: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
    if width >= full.width() || height >= full.height() {
        return full.clone();
    }
    let mut out = RgbaImage::new(width, height);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    match Resizer::new().resize(full, &mut out, &options) {
        Ok(()) => out,
        Err(_) => image::imageops::resize(full, width, height, image::imageops::FilterType::Lanczos3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u32, h: u32, v: u8) -> Arc<RgbaImage> {
        Arc::new(RgbaImage::from_pixel(w, h, image::Rgba([v, v, v, 255])))
    }

    #[test]
    fn lru_keeps_to_its_budget_and_drops_the_least_recently_used() {
        let key = |n: u8| blake3::hash(&[n]);
        // Each image is 400 bytes; room for two.
        let mut cache = FullImages::new(800);
        cache.insert(key(1), image(10, 10, 1));
        cache.insert(key(2), image(10, 10, 2));
        assert!(cache.get(&key(1)).is_some());
        cache.insert(key(3), image(10, 10, 3));
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&key(2)).is_none(), "2 was used least recently");
        assert!(cache.get(&key(1)).is_some());
        assert!(cache.get(&key(3)).is_some());
    }

    #[test]
    fn room_counts_the_reserve_and_never_evicts() {
        let mut cache = FullImages::new(1000);
        cache.insert(blake3::hash(b"a"), image(10, 10, 1));
        assert!(cache.has_room(400, 200));
        assert!(!cache.has_room(400, 201));
        assert!(cache.contains(&blake3::hash(b"a")));
        assert!(!cache.contains(&blake3::hash(b"b")));
    }

    #[test]
    fn disk_cache_round_trips_and_prunes_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"card");
        save_disk(dir.path(), &key, &image(20, 28, 7)).unwrap();
        let loaded = load_disk(dir.path(), &key, (20, 28)).unwrap();
        assert_eq!(loaded.get_pixel(3, 3).0, [7, 7, 7, 255]);
        assert!(load_disk(dir.path(), &key, (40, 56)).is_none(), "wrong size");
        assert!(load_disk(dir.path(), &blake3::hash(b"other"), (20, 28)).is_none());
        assert!(on_disk(dir.path(), &key));
        assert!(!on_disk(dir.path(), &blake3::hash(b"other")));

        std::thread::sleep(std::time::Duration::from_millis(10));
        let newer = blake3::hash(b"newer");
        save_disk(dir.path(), &newer, &image(20, 28, 9)).unwrap();
        let one = std::fs::metadata(disk_path(dir.path(), &newer)).unwrap().len();
        assert_eq!(prune_disk(dir.path(), one), 1);
        assert!(load_disk(dir.path(), &key, (20, 28)).is_none());
        assert!(load_disk(dir.path(), &newer, (20, 28)).is_some());
    }

    /// A render comes back from disk exactly: every channel of every
    /// pixel, the clear corners and half see-through edges too.
    #[test]
    fn a_render_round_trips_through_the_disk_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"exact");
        let mut seed = 0x2545_f491_u32;
        let image = RgbaImage::from_fn(37, 52, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [r, g, b, a] = seed.to_le_bytes();
            match (x + y) % 4 {
                0 => image::Rgba([0, 0, 0, 0]),
                1 => image::Rgba([r, g, b, 255]),
                _ => image::Rgba([r, g, b, a]),
            }
        });
        save_disk(dir.path(), &key, &image).unwrap();
        let loaded = load_disk(dir.path(), &key, (37, 52)).unwrap();
        assert!(loaded == image);
    }

    /// A damaged file (cut short, as a full disk or a crash leaves it)
    /// isn't loaded, so the card is drawn again rather than shown broken.
    #[test]
    fn a_damaged_file_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"cut");
        save_disk(dir.path(), &key, &image(20, 28, 7)).unwrap();
        let path = disk_path(dir.path(), &key);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(load_disk(dir.path(), &key, (20, 28)).is_none());
        std::fs::write(&path, b"not an image").unwrap();
        assert!(load_disk(dir.path(), &key, (20, 28)).is_none());
    }

    /// Renders saved as PNG by older versions go at the next prune, even
    /// under budget; the current ones stay.
    #[test]
    fn prune_removes_renders_saved_as_png() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"now");
        save_disk(dir.path(), &key, &image(20, 28, 7)).unwrap();
        let old = dir.path().join(format!("{}.png", blake3::hash(b"before").to_hex()));
        image(20, 28, 5).save(&old).unwrap();
        assert_eq!(prune_disk(dir.path(), u64::MAX), 1);
        assert!(!old.exists());
        assert!(on_disk(dir.path(), &key));
        assert!(disk_path(dir.path(), &key).to_string_lossy().ends_with(".qoi"));
    }

    /// Guard: reading a card render from the disk cache stays well under
    /// decoding it as the PNG it used to be (QOI: about 1.3 vs 3.5 ms at
    /// 1× when added). Run alone, in release: `cargo test --release -p app
    /// --bin mtg-ai-set-creator reading_a_render -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing; run in release"]
    fn reading_a_render_from_disk_beats_png() {
        use image::ImageEncoder as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        let card = card::Card::from_toml(
            "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Deal 3 damage to any target.\"\n",
        )
        .unwrap();
        let set = card::project::load_set(&root).unwrap();
        let full = card_render::render(&card, &set, &root, &card_render::RenderOptions::default()).unwrap();
        let key = blake3::hash(b"bolt");
        save_disk(dir.path(), &key, &full).unwrap();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new_with_quality(
            &mut png,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        )
        .write_image(full.as_raw(), full.width(), full.height(), image::ExtendedColorType::Rgba8)
        .unwrap();
        let best = |f: &dyn Fn()| {
            (0..15)
                .map(|_| {
                    let started = std::time::Instant::now();
                    f();
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let ours = best(&|| assert!(load_disk(dir.path(), &key, full.dimensions()).is_some()));
        let as_png = best(&|| assert!(image::load_from_memory(&png).is_ok()));
        let size = std::fs::metadata(disk_path(dir.path(), &key)).unwrap().len();
        println!("a render from disk: {ours:?} ({size} bytes); as PNG: {as_png:?} ({} bytes)", png.len());
        assert!(ours * 3 < as_png * 2, "from disk {ours:?}, as PNG {as_png:?}");
    }

    #[test]
    fn downscale_shrinks_but_never_enlarges() {
        let full = image(744, 1039, 50);
        assert_eq!(downscale(&full, 372, 520).dimensions(), (372, 520));
        assert_eq!(downscale(&full, 1488, 2078).dimensions(), (744, 1039));
    }
}
