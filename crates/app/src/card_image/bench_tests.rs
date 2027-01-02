//! Timings of the card image cache on a big synthetic library, ignored by
//! default. Run them alone, in release:
//! `cargo test --release -p app --bin mtg-ai-set-creator card_image::bench_tests -- --ignored --nocapture --test-threads 1`

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use gpui_kit::{EntityId, SharedString};

use super::State;
use super::queue::{Class, Queue, Spec, Ticket, ViewClock};

/// A library on disk: each set's `set.toml` and a `card art/` folder with
/// art for every third card (matched by name), and the cards in memory:
/// the shared big library's ([`card::fixtures`]), Scryfall's ten
/// `[lang.*]` tables on each and 30% reprints. Names interleave the sets
/// when sorted, as a format's cards sorted by name do.
pub(super) struct Library {
    _dir: tempfile::TempDir,
    pub sets: Vec<(PathBuf, Arc<SetMeta>)>,
    /// Each card with its set's index, in set order.
    pub cards: Vec<(usize, Arc<Card>)>,
}

/// `sets` sets of `per_set` cards.
pub(super) fn library(sets: usize, per_set: usize) -> Library {
    let spec = card::fixtures::Spec::of(sets, per_set);
    let dir = tempfile::tempdir().unwrap();
    let mut out = Library { sets: Vec::new(), cards: Vec::new(), _dir: dir };
    for s in 0..sets {
        let root = out._dir.path().join(spec.code(s));
        std::fs::create_dir_all(root.join("card art")).unwrap();
        let toml = format!("name = {:?}\ncode = {:?}\n", spec.name(s), spec.code(s));
        std::fs::write(root.join("set.toml"), toml).unwrap();
        let set = card::project::load_set(&root).unwrap();
        for n in 0..per_set {
            let card = spec.card(s, n);
            if n % 3 == 0 {
                std::fs::write(root.join("card art").join(format!("{}.png", card.name)), b"png").unwrap();
            }
            out.cards.push((s, Arc::new(card)));
        }
        out.sets.push((root, Arc::new(set)));
    }
    out
}

// What the measurements call, as the cache's API is now.

fn key(
    state: &mut State,
    slot: &SharedString,
    card: &Card,
    set: &SetMeta,
    root: &std::path::Path,
    opts: &card_render::RenderOptions,
) {
    let set = state.keys.sets.id(set.into(), root);
    std::hint::black_box(state.keys.key_for(slot, card.into(), set, opts, state.files_epoch, Some(EntityId::from(1))));
}

fn key_shared(
    state: &mut State,
    slot: &SharedString,
    card: &Arc<Card>,
    set: &Arc<SetMeta>,
    root: &std::path::Path,
    opts: &card_render::RenderOptions,
) {
    let set = state.keys.sets.id(set.into(), root);
    std::hint::black_box(state.keys.key_for(slot, card.into(), set, opts, state.files_epoch, Some(EntityId::from(1))));
}

/// The key work a frame leaves for later, done now; its time.
fn after_frame(state: &mut State) -> Duration {
    let at = Instant::now();
    state.keys.make_now();
    at.elapsed()
}

fn view() -> Arc<ViewClock> {
    Arc::default()
}

fn view_drawn(view: &Arc<ViewClock>) {
    view.drawn();
}

fn push(queue: &Queue, spec: Spec, view: &Arc<ViewClock>, work: impl FnOnce() + Send + 'static) -> Arc<Ticket> {
    queue.push(spec, Some(view.clone()), work)
}

/// Frame times: mean, 95th percentile and the longest, in µs.
fn summary(times: &[Duration]) -> String {
    let mut us: Vec<u128> = times.iter().map(Duration::as_micros).collect();
    us.sort();
    let mean = us.iter().sum::<u128>() / us.len().max(1) as u128;
    let p95 = us[(us.len() * 95 / 100).min(us.len() - 1)];
    format!("mean {mean} µs, p95 {p95} µs, max {} µs over {} frames", us.last().unwrap(), us.len())
}

/// The cells of a grid frame: `cells` cards of `order` from `first`.
fn cells(order: &[usize], first: usize, cells: usize) -> impl Iterator<Item = usize> + '_ {
    (0..cells).map(move |ix| order[(first + ix) % order.len()])
}

/// Draws `frames` frames of a grid of 60 cards (ten rows of six, about a
/// screen and the list's overdraw), moving `step` cards a frame, one frame
/// every 16 ms; returns the time the keys took each frame on the UI
/// thread, and off it (the keys a frame asked for). `cloned`: each
/// cell gets a fresh copy of its card and set, as the Constructed overview
/// passes them.
fn run_frames(
    lib: &Library,
    order: &[usize],
    step: usize,
    frames: usize,
    cloned: bool,
) -> (Vec<Duration>, Vec<Duration>) {
    let mut state = State::default();
    let opts = super::options_for(352);
    let (mut times, mut off) = (Vec::new(), Vec::new());
    for frame in 0..frames {
        let started = Instant::now();
        let mut spent = Duration::ZERO;
        for ix in cells(order, frame * step, 60) {
            let (set_ix, card) = &lib.cards[ix];
            let (root, set) = &lib.sets[*set_ix];
            let slot: SharedString = format!("cards:{ix}").into();
            if cloned {
                let (card, set) = ((**card).clone(), (**set).clone());
                let at = Instant::now();
                key(&mut state, &slot, &card, &set, root, &opts);
                spent += at.elapsed();
            } else {
                let at = Instant::now();
                key_shared(&mut state, &slot, card, set, root, &opts);
                spent += at.elapsed();
            }
        }
        times.push(spent);
        off.push(after_frame(&mut state));
        if let Some(rest) = Duration::from_millis(16).checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    (times, off)
}

/// The UI thread's time for cache keys per frame, for a set's grid and
/// the Constructed overview of a big format (200 sets × 300 cards), still
/// and scrolling.
#[test]
#[ignore = "timing; run in release"]
fn key_time_per_frame_for_a_screenful() {
    let lib = library(200, 300);
    let one_set: Vec<usize> = (0..300).collect();
    let mut by_name: Vec<usize> = (0..lib.cards.len()).collect();
    by_name.sort_by(|a, b| lib.cards[*a].1.name.cmp(&lib.cards[*b].1.name));
    let card = &lib.cards[0].1;
    let at = Instant::now();
    for _ in 0..100 {
        std::hint::black_box(card.to_toml());
    }
    println!("a card's TOML: {} bytes, {} µs", card.to_toml().len(), at.elapsed().as_micros() / 100);
    let (root, set) = &lib.sets[0];
    let opts = super::options_for(352);
    let at = Instant::now();
    for _ in 0..100 {
        std::hint::black_box(card_render::cache_key(card, set, root, &opts));
    }
    println!("card_render::cache_key: {} µs", at.elapsed().as_micros() / 100);
    let runs = [
        ("set editor grid, still", &one_set, 0, false),
        ("set editor grid, scrolling a row a frame", &one_set, 6, false),
        ("Constructed overview, still", &by_name, 0, true),
        ("Constructed overview, scrolling a row a frame", &by_name, 6, true),
        ("Constructed overview with Arcs, still", &by_name, 0, false),
        ("Constructed overview with Arcs, scrolling", &by_name, 6, false),
    ];
    for (name, order, step, cloned) in runs {
        let (times, off) = run_frames(&lib, order, step, 120, cloned);
        println!("{name}: UI thread {}; off it {}", summary(&times), summary(&off));
    }
}

/// How many cards the workers draw that nobody sees, after a fling past
/// 3000 cards (24 a frame, a screen of 60), with eight workers taking
/// about four frames a card.
#[test]
#[ignore = "timing; takes a few seconds"]
fn renders_wasted_after_a_fling() {
    let queue = Queue::paused(8);
    let ran: Arc<Mutex<Vec<usize>>> = Arc::default();
    let mut tickets: HashMap<usize, Arc<Ticket>> = HashMap::new();
    let mut drawn: HashSet<usize> = HashSet::new();
    let (total, step, screen) = (3000, 24, 60);
    let (mut pushed, mut useful, mut wasted) = (0, 0, 0);
    let view = view();
    let mut frame = 0;
    loop {
        let top = (frame * step).min(total - screen);
        let visible = top..top + screen;
        view_drawn(&view);
        for card in visible.clone() {
            if drawn.contains(&card) {
                continue;
            }
            match tickets.get(&card) {
                Some(ticket) => ticket.touch(),
                None => {
                    let ran = ran.clone();
                    let spec = Spec {
                        class: Class::View,
                        key: Some(blake3::hash(&card.to_le_bytes())),
                        heavy: false,
                        group: 0,
                    };
                    let ticket = push(&queue, spec, &view, move || ran.lock().unwrap().push(card));
                    tickets.insert(card, ticket);
                    pushed += 1;
                }
            }
        }
        // Eight workers, about four frames a card: two a frame.
        for _ in 0..2 {
            if queue.run_next().is_none() {
                break;
            }
        }
        for card in ran.lock().unwrap().drain(..) {
            tickets.remove(&card);
            drawn.insert(card);
            if visible.contains(&card) { useful += 1 } else { wasted += 1 }
        }
        frame += 1;
        let settled = top == total - screen && queue.len() == 0;
        if settled || frame > 2000 {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    println!(
        "fling past {total} cards: {pushed} jobs queued, {} drawn: {useful} on screen, {wasted} nobody saw; {} \
         dropped; {frame} frames until the queue was empty",
        useful + wasted,
        pushed - useful - wasted
    );
}

/// A grid's cards drawn at 352 px, then again with memory empty (a new
/// run), with the disk's full renders alone (as before thumbnails) and
/// with thumbnails: where the second pass's copies came from, how long
/// each took, and how many cards each cache holds within its budget. For
/// 60 of the big library's cards (placeholder art) and the Sample Set's
/// (its art read, nothing written to it).
#[test]
#[ignore = "timing; run in release"]
fn thumbnails_on_a_second_pass() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let spec = card::fixtures::Spec::of(1, 60);
    let cards: Vec<Arc<Card>> = (0..60).map(|n| Arc::new(spec.card(0, n))).collect();
    second_pass("big library", &root, cards, dir.path());
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let cards: Vec<Arc<Card>> = card::project::card_files(&sample)
        .into_iter()
        .filter_map(|path| Card::from_toml(&std::fs::read_to_string(path).ok()?).ok())
        .map(Arc::new)
        .collect();
    second_pass("Sample Set", &sample, cards.clone(), &dir.path().join("sample"));
    // Two cards as drawn (left) and as their thumbnails bring them back
    // (right), to look at.
    let set = card::project::load_set(&sample).unwrap();
    let opts = super::options_for(352);
    let (w, h, _) = super::pixel_size(gpui_kit::px(176.), 2.);
    let mut side = image::RgbaImage::new(w * 2 + 8, h * 2 + 8);
    for (row, card) in cards.iter().take(2).enumerate() {
        let key = card_render::cache_key(card, &set, &sample, &opts);
        let full = card_render::render(card, &set, &sample, &opts).unwrap();
        let exact = super::store::downscale(&full, w, h);
        let thumb = super::thumbs::load(&dir.path().join("sample/thumbs"), &key, w, h).expect("a thumbnail");
        image::imageops::overlay(&mut side, &exact, 0, (row as u32 * (h + 8)).into());
        image::imageops::overlay(&mut side, &thumb, (w + 8).into(), (row as u32 * (h + 8)).into());
    }
    let out = std::env::temp_dir().join("card-thumbnails-side-by-side.png");
    side.save(&out).unwrap();
    println!("drawn and from thumbnails, side by side: {}", out.display());
}

fn second_pass(what: &str, root: &std::path::Path, cards: Vec<Arc<Card>>, caches: &std::path::Path) {
    use super::job::{Job, Source};
    let set = Arc::new(card::project::load_set(root).unwrap());
    let root = root.to_path_buf();
    let dir = caches;
    let opts = super::options_for(352);
    let (w, h, _) = super::pixel_size(gpui_kit::px(176.), 2.);
    for thumbnails in [false, true] {
        let disk = dir.join(format!("cards-{thumbnails}"));
        let thumbs = thumbnails.then(|| dir.join("thumbs"));
        let pass = |label: &str| {
            let mut from: HashMap<Source, usize> = HashMap::new();
            let started = Instant::now();
            for card in &cards {
                let key = card_render::cache_key(card, &set, &root, &opts);
                let job = Job {
                    key,
                    opts: opts.clone(),
                    size: (w, h),
                    card: card.clone(),
                    set: set.clone(),
                    root: root.clone(),
                    full: None,
                    disk: Some(disk.clone()),
                    slot: "bench".into(),
                    log: false,
                    class: Class::View,
                    clock: None,
                    thumbs: thumbs.clone(),
                    ahead: false,
                    group: 0,
                    grid: true,
                    cached_only: false,
                    bucket: (w, h),
                };
                *from.entry(job.run().from).or_default() += 1;
            }
            let per = started.elapsed() / cards.len() as u32;
            println!("{what}, {label}: {from:?}, {} µs a copy", per.as_micros());
        };
        let name = if thumbnails { "with thumbnails" } else { "full renders only" };
        pass(&format!("{name}, first pass"));
        pass(&format!("{name}, second pass"));
        for (kind, folder, budget) in [
            ("full renders", Some(disk.clone()), super::DISK_BUDGET),
            ("thumbnails", thumbs.clone(), super::thumbs::BUDGET),
        ] {
            let Some(folder) = folder else { continue };
            let files: Vec<u64> = std::fs::read_dir(&folder)
                .map(|entries| entries.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).collect())
                .unwrap_or_default();
            if files.is_empty() {
                println!("{name}: no {kind} on disk");
                continue;
            }
            let mean = files.iter().sum::<u64>() / files.len() as u64;
            println!(
                "{what}, {name}: {} {kind} on disk, {mean} bytes each: {} cards in {} MB",
                files.len(),
                budget / mean,
                budget >> 20
            );
        }
    }
}
