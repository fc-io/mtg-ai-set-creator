//! Timings and counts of the card image cache in a big grid, ignored by
//! default. Run them alone, in release:
//! `cargo test --release -p app --bin mtg-ai-set-creator card_image::grid_bench_tests -- --ignored --nocapture --test-threads 1`

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::EntityId;

use super::cell::{Cell, Drawn};
use super::job::{Arrival, Job, Source};
use super::{FULL_BUDGET, Shared, Shown, State, queue, store};

// ---- What the measurements call, as the cache's API is now. ----

/// A grid's view of `card` at `size` device pixels.
fn cell(
    state: &mut State,
    card: Shared<Card>,
    set: Shared<SetMeta>,
    root: &Path,
    size: (u32, u32),
    slot: &str,
) -> Drawn {
    let opts = RenderOptions::default();
    let cell = Cell { card, set, root, opts, size, turns: 0, slot: slot.into(), view: EntityId::from(1), grid: true };
    state.cell(cell)
}

/// Makes the copy of `image` a job would have made, without drawing.
fn fake(job: &Job) -> Arrival {
    let (w, h) = job.size;
    job.arrival().with(super::job::Made::fake(image::RgbaImage::new(w, h), None, job.grid))
}

/// Moves the cache's clock `by` ahead (the grid's dwell and motion).
fn advance(state: &mut State, by: Duration) {
    state.test_clock += by;
}

// ---- The measurements. ----

/// A set's folder on disk (set.toml and an empty art folder) and
/// `cards` of the big library's cards.
struct Grid {
    _dir: tempfile::TempDir,
    root: PathBuf,
    set: Arc<SetMeta>,
    cards: Vec<Arc<Card>>,
}

fn grid(cards: usize, fixture: bool) -> Grid {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let set = Arc::new(card::project::load_set(&root).unwrap());
    let per_set = 300;
    let spec = card::fixtures::Spec::of(cards.div_ceil(per_set), per_set);
    let cards = (0..cards)
        .map(|n| match fixture {
            true => Arc::new(spec.card(n / per_set, n % per_set)),
            false => Arc::new(Card::named(format!("Card {n:06}"))),
        })
        .collect();
    Grid { _dir: dir, root, set, cards }
}

/// Runs `jobs` on `threads` threads; what they made.
fn run(jobs: Vec<Job>, threads: usize) -> Vec<Arrival> {
    let jobs = std::sync::Mutex::new(jobs);
    let (send, got) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let send = send.clone();
            let jobs = &jobs;
            scope.spawn(move || {
                while let Some(job) = jobs.lock().unwrap().pop() {
                    let arrival = job.arrival();
                    let _ = send.send(arrival.with(job.run()));
                }
            });
        }
    });
    drop(send);
    got.into_iter().collect()
}

fn files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| entries.flatten().count())
}

/// The device width of a grid card in a pane `pane` points wide, at 2×.
fn card_pixels(pane: f32) -> (u32, u32) {
    let width = crate::cards_view::grid::card_width_for(gpui_kit::px(pane));
    let (w, h, _) = super::pixel_size(width, 2.);
    (w, h)
}

/// A grid of 60 cards shown at five window widths, in one session and in
/// a new session for each: the renders made, the thumbnails and full
/// renders written, and the memory the caches hold.
#[test]
#[ignore = "timing; run in release"]
fn five_window_widths() {
    let lib = grid(60, true);
    let panes = [1000., 1090., 1180., 1290., 1400.];
    println!("grid card widths at 2×: {:?}", panes.map(card_pixels));
    for new_session in [false, true] {
        let caches = tempfile::tempdir().unwrap();
        let (disk, thumbs) = (caches.path().join("cards"), caches.path().join("thumbs"));
        let fresh = || State {
            full: Some(store::FullImages::new(FULL_BUDGET)),
            disk: Some(disk.clone()),
            thumbs: Some(thumbs.clone()),
            ..Default::default()
        };
        let mut state = fresh();
        let (mut renders, mut copies) = (0, 0);
        for (step, pane) in panes.into_iter().enumerate() {
            if new_session {
                state = fresh();
            }
            let size = card_pixels(pane);
            let before = (files(&thumbs), files(&disk));
            let mut made = 0;
            for _frame in 0..30 {
                let mut jobs = Vec::new();
                for (ix, card) in lib.cards.iter().enumerate() {
                    let drawn = cell(&mut state, card.into(), (&lib.set).into(), &lib.root, size, &format!("g:{ix}"));
                    jobs.extend(drawn.job);
                }
                // The app drops these from the GPU at each draw.
                state.to_drop.clear();
                if jobs.is_empty() && state.pending.is_empty() && state.keys.memos.len() >= lib.cards.len() {
                    break;
                }
                state.keys.make_now();
                for arrival in run(jobs, 8) {
                    made += 1;
                    renders += usize::from(arrival.source() == Some(Source::Render));
                    state.arrive(arrival);
                }
            }
            copies += made;
            let full = state.full.as_ref().map_or(0, |full| full.bytes());
            println!(
                "{} width {step} ({} px): {made} copies made; so far {renders} renders; {} thumbnails, {} full renders \
                 written now; memory: {} copies {} MB, full renders {} MB",
                if new_session { "new session per width," } else { "one session," },
                size.0,
                files(&thumbs) - before.0,
                files(&disk) - before.1,
                state.sized.len(),
                state.sized_bytes >> 20,
                full >> 20
            );
        }
        println!(
            "{}: {copies} copies made, {renders} renders, {} thumbnails and {} full renders on disk",
            if new_session { "a new session per width" } else { "one session" },
            files(&thumbs),
            files(&disk)
        );
    }
}

/// A fling past 3,000 cards of a grid of 60 on screen, 24 cards a frame,
/// eight workers taking about four frames a card, over a cold cache: the
/// renders queued, drawn and drawn for nobody, and the thumbnails written.
#[test]
#[ignore = "timing; takes a few seconds"]
fn a_fling_draws_nothing_it_passes() {
    let lib = grid(3000, true);
    let caches = tempfile::tempdir().unwrap();
    let thumbs = caches.path().join("thumbs");
    let mut state =
        State { full: Some(store::FullImages::new(FULL_BUDGET)), thumbs: Some(thumbs.clone()), ..Default::default() };
    let queue = queue::Queue::paused(8);
    let (send, got) = mpsc::channel::<(usize, Arrival)>();
    let (total, step, screen) = (lib.cards.len(), 24, 60);
    let size = card_pixels(1200.);
    let (mut queued, mut mid_fling, mut renders) = (0, 0, 0);
    let mut drawn = Vec::new();
    let mut frame = 0;
    let started = Instant::now();
    loop {
        let top = (frame * step).min(total - screen);
        let visible = top..top + screen;
        if top < total - screen {
            // The user flings it.
            state.scrolled(EntityId::from(1));
        }
        for ix in visible.clone() {
            let card = &lib.cards[ix];
            let drawn = cell(&mut state, card.into(), (&lib.set).into(), &lib.root, size, &format!("g:{ix}"));
            if let Some(job) = drawn.job {
                queued += 1;
                let send = send.clone();
                let spec = queue::Spec { class: job.class, key: Some(job.key), heavy: false, group: job.group };
                let (clock, wanted) = (job.clock.clone(), (job.key, job.size.0));
                let ticket = queue.push(spec, clock, move || {
                    let arrival = job.arrival();
                    let _ = send.send((ix, arrival.with(job.run())));
                });
                state.tickets.insert(wanted, ticket);
            }
        }
        state.keys.make_now();
        // Eight workers, about four frames a card: two a frame.
        for _ in 0..2 {
            if queue.run_next().is_none() {
                break;
            }
        }
        while let Ok((ix, arrival)) = got.try_recv() {
            if arrival.source() == Some(Source::Render) {
                renders += 1;
                mid_fling += usize::from(top < total - screen);
                drawn.push(ix);
            }
            state.arrive(arrival);
        }
        state.to_drop.clear();
        frame += 1;
        let settled = top == total - screen && queue.len() == 0 && frame > total / step + 20;
        if settled || frame > 3000 {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    // Drawn for nothing: cards not on the screen the fling stopped at.
    let wasted = drawn.iter().filter(|ix| **ix < total - screen).count();
    println!(
        "fling past {total} cards: {queued} jobs queued, {renders} renders ({mid_fling} while it flung), {wasted} of \
         them for cards it passed; {} thumbnails written; {frame} frames ({} ms)",
        files(&thumbs),
        started.elapsed().as_millis()
    );
}

/// The process's resident memory, in MB.
fn resident_mb() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    out.ok().and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()).map_or(0, |kb| kb >> 10)
}

/// Scrolling through 10,000 of the big library's cards at a reading pace
/// (a row of eight every three frames), each drawn, as the Constructed
/// overview passes them today (a copy of each card and set every frame):
/// the process's resident memory before and after, and what the caches
/// hold. No disk caches, to keep the disk quiet.
#[test]
#[ignore = "timing; takes a minute or more"]
fn memory_after_scrolling_through_ten_thousand_cards() {
    let lib = grid(10_000, true);
    let queue = queue::Queue::start(8);
    let mut state =
        State { full: Some(store::FullImages::new(FULL_BUDGET)), queue: Some(queue.clone()), ..Default::default() };
    let (send, got) = mpsc::channel::<Arrival>();
    let (columns, rows_on_screen) = (8, 10);
    let rows = lib.cards.len().div_ceil(columns);
    let size = card_pixels(1500.);
    let start_mb = resident_mb();
    let started = Instant::now();
    let mut top = 0;
    let mut frame = 0u64;
    let mut renders = 0;
    while top + rows_on_screen <= rows || !state.pending.is_empty() {
        let first = top * columns;
        let last = ((top + rows_on_screen) * columns).min(lib.cards.len());
        for ix in first..last {
            let (card, set) = ((*lib.cards[ix]).clone(), (*lib.set).clone());
            let drawn = cell(&mut state, (&card).into(), (&set).into(), &lib.root, size, &format!("g:{ix}"));
            if let Some(job) = drawn.job {
                let send = send.clone();
                let spec = queue::Spec { class: job.class, key: Some(job.key), heavy: false, group: job.group };
                let wanted = (job.key, job.size.0);
                let ticket = queue.push(spec, job.clock.clone(), move || {
                    let arrival = job.arrival();
                    let _ = send.send(arrival.with(job.run()));
                });
                state.tickets.insert(wanted, ticket);
            }
        }
        state.keys.make_now();
        while let Ok(arrival) = got.try_recv() {
            renders += usize::from(arrival.source() == Some(Source::Render));
            state.arrive(arrival);
        }
        state.to_drop.clear();
        frame += 1;
        if frame.is_multiple_of(3) && top + rows_on_screen < rows {
            top += 1;
        } else if top + rows_on_screen >= rows && state.pending.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let end_mb = resident_mb();
    let full = state.full.as_ref().map_or(0, |full| full.bytes());
    println!(
        "scrolled through {} cards in {} s, {renders} renders: resident {start_mb} MB before, {end_mb} MB after \
         (+{} MB); the caches: {} copies {} MB, full renders {} MB, {} keys kept",
        lib.cards.len(),
        started.elapsed().as_secs(),
        end_mb.saturating_sub(start_mb),
        state.sized.len(),
        state.sized_bytes >> 20,
        full >> 20,
        state.keys.memos.len()
    );
    queue.shut_down();
}

/// Scrolling through 90,000 cards at a reading pace (the cache's clock
/// moved on for each row, nothing drawn: each copy made at its real size),
/// then back over the last 2,000: whether the memory budgets hold, and
/// where the cards scrolled back to come from.
#[test]
#[ignore = "takes a minute"]
fn the_caches_hold_their_budgets_through_ninety_thousand_cards() {
    let lib = grid(90_000, false);
    let mut state = State { full: Some(store::FullImages::new(FULL_BUDGET)), ..Default::default() };
    let (columns, rows_on_screen) = (8, 10);
    let size = card_pixels(1500.);
    let rows = lib.cards.len().div_ceil(columns);
    let pass = |state: &mut State, rows: Vec<usize>| {
        let (mut hits, mut made, mut most) = (0, 0, (0usize, 0usize, 0usize));
        for top in rows {
            advance(state, Duration::from_millis(150));
            for frame in 0..2 {
                let mut jobs = Vec::new();
                let first = top * columns;
                let last = ((top + rows_on_screen) * columns).min(lib.cards.len());
                for ix in first..last {
                    let card = &lib.cards[ix];
                    let drawn = cell(state, card.into(), (&lib.set).into(), &lib.root, size, &format!("g:{ix}"));
                    let shown = matches!(drawn.shown, Shown::Image(..)) && drawn.job.is_none();
                    // The row that came into view, scrolling back.
                    if frame == 0 && ix < first + columns {
                        hits += usize::from(shown);
                    }
                    jobs.extend(drawn.job);
                }
                state.keys.make_now();
                for job in jobs {
                    made += 1;
                    state.arrive(fake(&job));
                }
                state.to_drop.clear();
            }
            most.0 = most.0.max(state.sized_bytes);
            most.1 = most.1.max(state.keys.memos.len());
            most.2 = most.2.max(state.slots.len());
        }
        (hits, made, most)
    };
    let started = Instant::now();
    let (_, made, most) = pass(&mut state, (0..rows - rows_on_screen).collect());
    println!(
        "forward through {} cards: {made} copies made in {} s; at most {} MB of copies (budget {} MB), {} keys, {} \
         slots held",
        lib.cards.len(),
        started.elapsed().as_secs(),
        most.0 >> 20,
        super::SIZED_BUDGET >> 20,
        most.1,
        most.2
    );
    let back = 2000 / columns;
    let from = rows - rows_on_screen;
    let (hits, made, _) = pass(&mut state, (from - back..from).rev().collect());
    println!(
        "back over the last {} cards: {hits} of them in memory, {made} copies made again (from their thumbnails in \
         the app); {} copies held",
        back * columns,
        state.sized.len()
    );
}

/// `image` scaled to `width` × `height` as the GPU draws a larger image in
/// a smaller box: bilinear, no mipmaps (GPUI's Metal sampler).
fn as_gpu_draws(image: &image::RgbaImage, width: u32, height: u32) -> image::RgbaImage {
    let (sw, sh) = (image.width() as f32, image.height() as f32);
    image::RgbaImage::from_fn(width, height, |x, y| {
        let u = ((x as f32 + 0.5) * sw / width as f32 - 0.5).clamp(0., sw - 1.);
        let v = ((y as f32 + 0.5) * sh / height as f32 - 0.5).clamp(0., sh - 1.);
        let (x0, y0) = (u.floor() as u32, v.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(image.width() - 1), (y0 + 1).min(image.height() - 1));
        let (fx, fy) = (u - x0 as f32, v - y0 as f32);
        let px = |x, y| image.get_pixel(x, y).0.map(f32::from);
        let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
        image::Rgba(std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            (top + (bottom - top) * fy).round() as u8
        }))
    })
}

/// The mean gradient of `image`'s text box (its lower half), a measure of
/// how sharp the text is.
fn sharpness(image: &image::RgbaImage) -> f64 {
    let luma = |x, y| {
        let p = image.get_pixel(x, y).0;
        0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64
    };
    let (w, h) = image.dimensions();
    let mut total = 0.;
    let mut n = 0;
    for y in h / 2..h - 1 {
        for x in 0..w - 1 {
            total += (luma(x + 1, y) - luma(x, y)).abs() + (luma(x, y + 1) - luma(x, y)).abs();
            n += 1;
        }
    }
    total / n as f64
}

/// Sample Set cards as a grid shows them at 1× and 2×, at widths just past
/// a ladder step (the copy a tenth wider, the most it scales down): the
/// exact copy beside the ladder copy drawn as the GPU scales it, how
/// sharp each one's text is and how far apart their pixels are. Writes
/// the pictures to the temporary folder.
#[test]
#[ignore = "writes pictures to look at"]
fn a_ladder_copy_scaled_down_stays_sharp() {
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let set = card::project::load_set(&sample).unwrap();
    let cards: Vec<Card> = ["avalanche_riders", "counterspell", "bitterblossom"]
        .iter()
        .filter_map(|name| {
            Card::from_toml(&std::fs::read_to_string(sample.join(format!("card/{name}.toml"))).ok()?).ok()
        })
        .collect();
    assert_eq!(cards.len(), 3);
    for (scale, width) in [("1×", 169u32), ("2×", 357)] {
        let bucket = super::cell::bucket(width);
        let (h, bh) = (super::cell::height_of(width), super::cell::height_of(bucket));
        let mut side =
            image::RgbaImage::from_pixel(width * 3 + 16, (h + 8) * cards.len() as u32, image::Rgba([40, 44, 52, 255]));
        let (mut exact_sharp, mut ladder_sharp, mut two_sharp, mut diff, mut n) = (0., 0., 0., 0u64, 0u64);
        for (row, card) in cards.iter().enumerate() {
            let full = card_render::render(card, &set, &sample, &RenderOptions::default()).unwrap();
            let exact = store::downscale(&full, width, h);
            let copy = store::downscale(&full, bucket, bh);
            let ladder = as_gpu_draws(&copy, width, h);
            let two = store::downscale(&copy, width, h);
            exact_sharp += sharpness(&exact);
            ladder_sharp += sharpness(&ladder);
            two_sharp += sharpness(&two);
            for (a, b) in exact.pixels().zip(ladder.pixels()) {
                for c in 0..3 {
                    diff += (a[c] as i32 - b[c] as i32).unsigned_abs() as u64;
                    n += 1;
                }
            }
            let y = row as u32 * (h + 8);
            image::imageops::overlay(&mut side, &exact, 0, y.into());
            image::imageops::overlay(&mut side, &ladder, (width + 8).into(), y.into());
            image::imageops::overlay(&mut side, &two, (width * 2 + 16).into(), y.into());
        }
        let out = std::env::temp_dir().join(format!("card-ladder-{}.png", &scale[..1]));
        side.save(&out).unwrap();
        println!(
            "{scale}, {width} px shown from a {bucket} px copy: text sharpness {:.2} exact, {:.2} the copy as the \
             GPU scales it ({:.0}%), {:.2} the copy scaled smoothly ({:.0}%); mean difference {:.2} of 255; {}",
            exact_sharp / 3.,
            ladder_sharp / 3.,
            ladder_sharp / exact_sharp * 100.,
            two_sharp / 3.,
            two_sharp / exact_sharp * 100.,
            diff as f64 / n as f64,
            out.display()
        );
    }
}
