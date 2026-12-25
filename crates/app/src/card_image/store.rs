//! The card image cache's first level, without GPUI: the full renders
//! (744 × 1039, or 1488 × 2078 at scale 2) in an LRU kept under a byte
//! budget, and on disk in `~/Library/Caches/mtg-ai-set-creator/cards/`
//! as `<cache key>.png`; plus the smooth downscale to a display's size.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
}

/// Where rendered cards are kept between runs, if the system has a cache
/// folder.
pub fn disk_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("mtg-ai-set-creator").join("cards"))
}

fn disk_path(dir: &Path, key: &blake3::Hash) -> PathBuf {
    dir.join(format!("{}.png", key.to_hex()))
}

/// Whether a render is saved under `key`.
pub fn on_disk(dir: &Path, key: &blake3::Hash) -> bool {
    disk_path(dir, key).is_file()
}

/// The render saved under `key`, if there is one of the expected size.
pub fn load_disk(dir: &Path, key: &blake3::Hash, size: (u32, u32)) -> Option<RgbaImage> {
    let image = image::open(disk_path(dir, key)).ok()?.into_rgba8();
    (image.dimensions() == size).then_some(image)
}

/// Saves a render under `key`, through a temporary file so a reader never
/// sees half of it. Fast compression: the file is a cache, not an export.
pub fn save_disk(dir: &Path, key: &blake3::Hash, image: &RgbaImage) -> anyhow::Result<()> {
    use image::ImageEncoder as _;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    std::fs::create_dir_all(dir)?;
    let path = disk_path(dir, key);
    let tmp = path.with_extension("png.tmp");
    let file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
    PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Sub).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Deletes the least recently written renders until the folder holds at
/// most `budget` bytes. Returns how many files went.
pub fn prune_disk(dir: &Path, budget: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file().then(|| (meta.modified().ok(), meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    files.sort();
    let mut removed = 0;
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

    #[test]
    fn downscale_shrinks_but_never_enlarges() {
        let full = image(744, 1039, 50);
        assert_eq!(downscale(&full, 372, 520).dimensions(), (372, 520));
        assert_eq!(downscale(&full, 1488, 2078).dimensions(), (744, 1039));
    }
}
