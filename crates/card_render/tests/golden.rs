//! Golden tests: every card in `tests/golden/card` is drawn and compared
//! with `tests/golden/expected/<card>.png` (a double-faced card's back with
//! `<card>-back.png`); the same for `tests/golden-sv`, a set drawn in
//! Swedish (`language = "sv"`, its cards' `[lang.sv]`). A render passes when its SSIM
//! is at least 0.995 and no more than 0.1% of its pixels differ by over
//! 8/255 in a channel. A failure writes `tests/golden/out/<card>.actual.png`
//! and `<card>.diff.png` (changed pixels in red). `UPDATE_GOLDEN=1 cargo
//! test -p card_render --test golden` accepts the new renders.

use std::path::{Path, PathBuf};

use card_render::RenderOptions;
use image::{Rgba, RgbaImage};

const MIN_SSIM: f64 = 0.995;
const MAX_CHANGED: f64 = 0.001;
const TOLERANCE: u8 = 8;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// The pixels that differ by more than `TOLERANCE`, as a share of all,
/// and an image of them: red where changed, the expected image faded
/// elsewhere.
fn changed(expected: &RgbaImage, actual: &RgbaImage) -> (f64, RgbaImage) {
    let mut count = 0usize;
    let diff = RgbaImage::from_fn(expected.width(), expected.height(), |x, y| {
        let (a, b) = (expected.get_pixel(x, y), actual.get_pixel(x, y));
        if a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > TOLERANCE) {
            count += 1;
            Rgba([255, 0, 0, 255])
        } else {
            let grey = ((a[0] as u32 + a[1] as u32 + a[2] as u32) / 3 / 3 + 170) as u8;
            Rgba([grey, grey, grey, 255])
        }
    });
    (count as f64 / (expected.width() * expected.height()) as f64, diff)
}

#[test]
fn renders_match_the_goldens() {
    check_goldens(&root(), 8);
}

#[test]
fn swedish_renders_match_the_goldens() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden-sv");
    assert_eq!(card::project::load_set(&root).unwrap().locale.code, "sv");
    check_goldens(&root, 6);
}

/// Draws every side of every card of the set at `root` (at least `min`
/// cards) and compares it with its golden, or saves it as the golden with
/// `UPDATE_GOLDEN`.
fn check_goldens(root: &Path, min: usize) {
    let set = card::project::load_set(root).unwrap();
    let update = std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v != "0");
    let out = root.join("out");
    let mut failures = Vec::new();
    let files = card::project::card_files(root);
    assert!(files.len() >= min, "fixtures are missing");
    // Every side: a double-faced card's back is `<card>-back.png`.
    let sides = files.iter().flat_map(|path| {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let card = card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
        (0..card.sides()).map(move |face| {
            let stem = if face == 0 { stem.clone() } else { format!("{stem}-back") };
            (stem, card.clone(), face)
        })
    });
    for (stem, card, face) in sides {
        let opts = RenderOptions { face, ..Default::default() };
        let actual = card_render::render(&card, &set, root, &opts).unwrap();
        let golden = root.join("expected").join(format!("{stem}.png"));
        if update {
            actual.save(&golden).unwrap();
            continue;
        }
        let Ok(expected) = image::open(&golden).map(|image| image.into_rgba8()) else {
            failures.push(format!("{stem}: no golden (run with UPDATE_GOLDEN=1)"));
            continue;
        };
        if expected.dimensions() != actual.dimensions() {
            failures.push(format!("{stem}: size {:?}, golden {:?}", actual.dimensions(), expected.dimensions()));
            continue;
        }
        let ssim = image_compare::rgba_hybrid_compare(&expected, &actual).unwrap().score;
        let (share, diff) = changed(&expected, &actual);
        if ssim < MIN_SSIM || share > MAX_CHANGED {
            std::fs::create_dir_all(&out).unwrap();
            actual.save(out.join(format!("{stem}.actual.png"))).unwrap();
            diff.save(out.join(format!("{stem}.diff.png"))).unwrap();
            failures.push(format!("{stem}: SSIM {ssim:.4}, {:.3}% of pixels changed", share * 100.));
        }
    }
    assert!(failures.is_empty(), "renders differ from the goldens (see {}):\n{}", out.display(), failures.join("\n"));
}

#[test]
fn renders_at_twice_the_size() {
    let root = root();
    let set = card::project::load_set(&root).unwrap();
    let path = root.join("card/red_bolt.toml");
    let card = card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let opts = RenderOptions { scale: 2, ..Default::default() };
    let big = card_render::render(&card, &set, &root, &opts).unwrap();
    assert_eq!(big.dimensions(), (1488, 2078));
    // Half of it looks like the 1× render.
    let small = card_render::render(&card, &set, &root, &RenderOptions::default()).unwrap();
    let half = image::imageops::resize(&big, 744, 1039, image::imageops::FilterType::Triangle);
    let ssim = image_compare::rgba_hybrid_compare(&small, &half).unwrap().score;
    assert!(ssim > 0.9, "2× differs from 1×: SSIM {ssim}");
}
