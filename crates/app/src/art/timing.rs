//! How long art batches take, so the next estimate is honest. Each
//! finished batch's pace (images drawn, how many at once, how long it
//! took) is kept per backend in `art-timings.toml` beside `recent.toml`
//! (`MTG_ART_TIMINGS_FILE` overrides it; unit tests write none), the last
//! [`KEEP`] batches each. [`estimate`] uses those when there are any (as
//! they were for a backend with an account limit, whose pace doesn't follow
//! how many run at once), else the backend's own guess
//! ([`super::ArtBackend::seconds_per_image`]), never faster than its limit
//! ([`super::ArtBackend::images_per_minute`]: Codex's ChatGPT image
//! allowance, once it runs low, gives about 5 images every 10 minutes
//! however many run at once), and gives a range rather than one number:
//! "about 40–80 min".

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Batches kept per backend.
pub const KEEP: usize = 20;
/// The fewest images a batch needs to count: a couple of images say
/// little about the pace.
pub const MIN_IMAGES: usize = 3;
/// The recent batches an estimate reads.
const RECENT: usize = 8;

/// One finished batch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The backend's name ([`super::ArtBackend::name`]).
    pub backend: String,
    /// The images it drew.
    pub images: u32,
    /// How many ran at once.
    pub parallel: u32,
    /// From its first image's start to its end.
    pub seconds: f64,
    /// When it ended (seconds since 1970).
    #[serde(default)]
    pub at: u64,
}

impl Record {
    /// Seconds an image took overall (with `parallel` at once).
    fn pace(&self) -> f64 {
        self.seconds / f64::from(self.images.max(1))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timings {
    #[serde(default, rename = "batch")]
    pub batches: Vec<Record>,
}

impl Timings {
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        card::project::atomic_write(path, &text)
    }

    /// Adds `record`, keeping the last [`KEEP`] of its backend.
    pub fn add(&mut self, record: Record) {
        let backend = record.backend.clone();
        self.batches.push(record);
        let mine = self.batches.iter().filter(|r| r.backend == backend).count();
        let mut drop = mine.saturating_sub(KEEP);
        self.batches.retain(|r| {
            if drop > 0 && r.backend == backend {
                drop -= 1;
                return false;
            }
            true
        });
    }

    /// `backend`'s batches, oldest first.
    pub fn of(&self, backend: &str) -> Vec<Record> {
        self.batches.iter().filter(|r| r.backend == backend).cloned().collect()
    }
}

/// Where the timings live; `None` in unit tests unless
/// `MTG_ART_TIMINGS_FILE` names a file.
pub fn file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_ART_TIMINGS_FILE") {
        return Some(PathBuf::from(path));
    }
    if cfg!(test) {
        return None;
    }
    Some(dirs::data_dir()?.join("mtg-ai-set-creator").join("art-timings.toml"))
}

/// The timings, read once and kept (the dialogs ask every frame).
fn cache() -> &'static Mutex<Option<Timings>> {
    static CACHE: Mutex<Option<Timings>> = Mutex::new(None);
    &CACHE
}

/// `backend`'s recorded batches, oldest first.
pub fn history(backend: &str) -> Vec<Record> {
    let mut cache = cache().lock().unwrap_or_else(|err| err.into_inner());
    let timings = cache.get_or_insert_with(|| file().map(|path| Timings::load_from(&path)).unwrap_or_default());
    timings.of(backend)
}

/// Keeps a finished batch's pace: `images` drawn, `parallel` at once, in
/// `elapsed`. Fewer than [`MIN_IMAGES`] are left out.
pub fn record(backend: &str, images: usize, parallel: usize, elapsed: Duration) {
    if images < MIN_IMAGES || elapsed.is_zero() {
        return;
    }
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let record = Record {
        backend: backend.to_string(),
        images: images as u32,
        parallel: parallel.max(1) as u32,
        seconds: elapsed.as_secs_f64(),
        at,
    };
    let mut cache = cache().lock().unwrap_or_else(|err| err.into_inner());
    let path = file();
    let timings = cache.get_or_insert_with(|| path.as_deref().map(Timings::load_from).unwrap_or_default());
    timings.add(record);
    if let Some(path) = path
        && let Err(err) = timings.save_to(&path)
    {
        eprintln!("mtg-ai-set-creator: couldn't save art timings to {}: {err}", path.display());
    }
}

/// How long a batch should take: a range, and what it's based on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub low: Duration,
    pub high: Duration,
    /// The recorded batches and their images it comes from; `None`: the
    /// backend's own guess.
    pub from: Option<(usize, usize)>,
}

impl Estimate {
    /// "about 40–80 min", ", from your last 3 batches (112 images)" when
    /// it comes from them.
    pub fn describe(&self) -> String {
        let range = describe_range(self.low, self.high);
        match self.from {
            Some((1, images)) => format!("{range}, from your last batch ({images} images)"),
            Some((batches, images)) => format!("{range}, from your last {batches} batches ({images} images)"),
            None => range,
        }
    }
}

/// How long `images` take, `parallel` at once, at `seconds_each` an image
/// alone, at most `per_minute` images a minute overall, from `history`
/// (the backend's recorded batches, oldest first) when it has any.
pub fn estimate(
    images: usize,
    seconds_each: u32,
    parallel: usize,
    per_minute: Option<f64>,
    history: &[Record],
) -> Estimate {
    let zero = Estimate { low: Duration::ZERO, high: Duration::ZERO, from: None };
    if images == 0 {
        return zero;
    }
    let parallel = parallel.max(1) as f64;
    // The backend's limit: never faster than this, however many at once.
    let floor = per_minute.filter(|rate| *rate > 0.0).map_or(0.0, |rate| 60.0 / rate);
    let recent: Vec<&Record> = history.iter().rev().filter(|r| r.images as usize >= MIN_IMAGES).take(RECENT).collect();
    let n = images as f64;
    if recent.is_empty() {
        let rounds = (n / parallel).ceil();
        let mid = (rounds * f64::from(seconds_each)).max(n * floor);
        return Estimate { low: secs(mid * 0.75), high: secs(mid * 1.5), from: None };
    }
    // Each batch's pace: as it was under an account's limit (more at once
    // doesn't help there, and how fast the allowance lets it go is what
    // the batches measured), else scaled to this many at once.
    let paces: Vec<f64> = recent
        .iter()
        .map(|r| if floor > 0.0 { r.pace() } else { r.pace() * f64::from(r.parallel) / parallel })
        .collect();
    let low = paces.iter().copied().fold(f64::INFINITY, f64::min) * n;
    let high = paces.iter().copied().fold(0.0, f64::max) * n;
    // A single batch, or batches that agree, still give a range.
    let (low, high) = (low * 0.9, (high * 1.1).max(low * 1.3));
    let counted = recent.iter().map(|r| r.images as usize).sum();
    Estimate { low: secs(low), high: secs(high), from: Some((recent.len(), counted)) }
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.0))
}

/// "about 40–70 s", "about 30–60 min", "about 1.5–3 h", or one number
/// when both ends round the same.
pub fn describe_range(low: Duration, high: Duration) -> String {
    let (low, high) = (low.as_secs_f64(), high.as_secs_f64().max(low.as_secs_f64()));
    let (lo, hi, unit) = if high < 90.0 {
        (low.round(), high.round(), "s")
    } else if high < 120.0 * 60.0 {
        ((low / 60.0).floor().max(1.0), (high / 60.0).ceil(), "min")
    } else {
        ((low / 1800.0).floor().max(1.0) / 2.0, (high / 1800.0).ceil() / 2.0, "h")
    };
    let number = |value: f64| {
        if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") }
    };
    if number(lo) == number(hi) {
        format!("about {} {unit}", number(hi))
    } else {
        format!("about {}–{} {unit}", number(lo), number(hi))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(images: u32, parallel: u32, seconds: f64) -> Record {
        Record { backend: "Codex (ChatGPT)".into(), images, parallel, seconds, at: 0 }
    }

    #[test]
    fn without_history_it_is_the_backends_guess_as_a_range() {
        // 30 s an image, 2 at once: 10 images take 150 s.
        let e = estimate(10, 30, 2, None, &[]);
        assert_eq!((e.low.as_secs(), e.high.as_secs(), e.from), (112, 225, None));
        assert_eq!(e.describe(), "about 1–4 min");
        assert_eq!(estimate(0, 30, 2, None, &[]).high, Duration::ZERO);
    }

    #[test]
    fn codex_is_never_faster_than_its_image_allowance() {
        // 5 images every 10 minutes: 93 images take at least 186 min,
        // however many run at once.
        let six = estimate(93, 60, 6, Some(0.5), &[]);
        let two = estimate(93, 60, 2, Some(0.5), &[]);
        assert_eq!(six, two);
        assert_eq!(six.low.as_secs(), (93.0 * 120.0 * 0.75) as u64);
        assert_eq!(six.describe(), "about 2–5 h");
    }

    #[test]
    fn history_gives_the_range_and_says_so() {
        // 63 images in 2 h 50 min and 16 in 1965 s, 2 at once.
        let history = [batch(2, 2, 100.0), batch(63, 2, 10_200.0), batch(16, 2, 1965.0)];
        let e = estimate(93, 60, 2, Some(0.5), &history);
        assert_eq!(e.from, Some((2, 79)), "too small a batch doesn't count");
        // 16 in 1965 s is about 123 s an image, 63 in 10 200 s about 162.
        assert!((e.low.as_secs_f64() - 93.0 * 122.8 * 0.9).abs() < 60.0, "{e:?}");
        assert!((e.high.as_secs_f64() - 93.0 * 161.9 * 1.1).abs() < 60.0, "{e:?}");
        assert_eq!(e.describe(), "about 2.5–5 h, from your last 2 batches (79 images)");
        // More at once is faster, down to the limit.
        let fal = [Record { backend: "fal".into(), images: 10, parallel: 1, seconds: 100.0, at: 0 }];
        let e = estimate(10, 10, 2, None, &fal);
        assert_eq!((e.low.as_secs(), e.high.as_secs()), (45, 65));
        assert_eq!(e.describe(), "about 45–65 s, from your last batch (10 images)");
    }

    #[test]
    fn a_limited_backends_batches_count_as_they_were() {
        // 34 images in 790 s while the allowance was fresh: faster than the
        // throttled rate, and the same however many run at once.
        let fresh = [batch(34, 2, 790.0)];
        let two = estimate(93, 60, 2, Some(0.5), &fresh);
        assert_eq!(two, estimate(93, 60, 6, Some(0.5), &fresh));
        assert_eq!(two.describe(), "about 32–47 min, from your last batch (34 images)");
        let both = [batch(34, 2, 790.0), batch(63, 2, 10_200.0)];
        assert_eq!(
            estimate(93, 60, 2, Some(0.5), &both).describe(),
            "about 0.5–5 h, from your last 2 batches (97 images)"
        );
    }

    #[test]
    fn ranges_read_in_seconds_minutes_or_hours() {
        let s = Duration::from_secs;
        assert_eq!(describe_range(s(40), s(70)), "about 40–70 s");
        assert_eq!(describe_range(s(30 * 60), s(60 * 60)), "about 30–60 min");
        assert_eq!(describe_range(s(100), s(110)), "about 1–2 min");
        assert_eq!(describe_range(s(120), s(120)), "about 2 min");
        assert_eq!(describe_range(s(3 * 3600), s(5 * 3600)), "about 3–5 h");
        assert_eq!(describe_range(s(9000), s(15_000)), "about 2.5–4.5 h");
    }

    #[test]
    fn the_file_keeps_the_last_batches_of_each_backend() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("art-timings.toml");
        let mut timings = Timings::default();
        for i in 0..(KEEP + 5) {
            timings.add(batch(10 + i as u32, 2, 600.0));
        }
        timings.add(Record { backend: "fal".into(), images: 4, parallel: 1, seconds: 20.0, at: 0 });
        timings.save_to(&path).unwrap();
        let back = Timings::load_from(&path);
        assert_eq!(back, timings);
        let codex = back.of("Codex (ChatGPT)");
        assert_eq!(codex.len(), KEEP);
        assert_eq!(codex[0].images, 15, "the oldest went");
        assert_eq!(back.of("fal").len(), 1);
        assert_eq!(Timings::load_from(&dir.path().join("none.toml")), Timings::default());
    }
}
