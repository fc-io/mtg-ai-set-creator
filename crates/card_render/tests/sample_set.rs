//! Every card of the sample set (`examples/sample-set`), every side, drawn
//! by the `card-render` CLI as the app would draw it: the command must
//! succeed and each image must be a whole card, not a blank one. A card
//! that can't be drawn (an error or a panic, a split or aftermath half, a
//! meld back) fails here, with the CLI's message.

use std::path::{Path, PathBuf};
use std::process::Command;

use image::RgbaImage;

fn sample_set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set")
}

/// Why `image` isn't a drawn card, if it isn't: the wrong size, see-through
/// inside its corners, or one flat colour.
fn not_a_card(image: &RgbaImage) -> Option<String> {
    let (w, h) = image.dimensions();
    if (w, h) != (744, 1039) {
        return Some(format!("{w}×{h}, not 744×1039"));
    }
    // Inside the rounded corners every pixel is opaque.
    let inner = (w / 10..w * 9 / 10).flat_map(|x| (h / 10..h * 9 / 10).map(move |y| (x, y)));
    let mut sum = 0f64;
    let mut squares = 0f64;
    let mut n = 0f64;
    for (x, y) in inner {
        let p = image.get_pixel(x, y);
        if p[3] < 250 {
            return Some(format!("see-through at {x},{y}"));
        }
        let lum = 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
        sum += lum;
        squares += lum * lum;
        n += 1.;
    }
    let spread = (squares / n - (sum / n).powi(2)).max(0.).sqrt();
    (spread < 20.).then(|| format!("nearly one colour (spread {spread:.1})"))
}

#[test]
fn every_sample_card_draws_on_every_side() {
    let root = sample_set();
    let out = tempfile::tempdir().unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_card-render")).arg(&root).arg(out.path()).output().unwrap();
    assert!(
        run.status.success(),
        "card-render failed:\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let files = card::project::card_files(&root);
    assert!(files.len() >= 30, "the sample set has its cards");
    let mut problems = Vec::new();
    let mut sides = 0;
    for path in files {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let card = card::Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for face in 0..card.sides() {
            let name = match face {
                0 => format!("{stem}.png"),
                1 => format!("{stem}-back.png"),
                n => format!("{stem}-face{}.png", n + 1),
            };
            sides += 1;
            match image::open(out.path().join(&name)) {
                Ok(image) => {
                    if let Some(why) = not_a_card(&image.into_rgba8()) {
                        problems.push(format!("{name}: {why}"));
                    }
                }
                Err(err) => problems.push(format!("{name}: {err}")),
            }
        }
    }
    assert!(problems.is_empty(), "{} of {sides} sides not drawn:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn a_blank_image_is_not_a_card() {
    let clear = RgbaImage::new(744, 1039);
    assert!(not_a_card(&clear).unwrap().starts_with("see-through"));
    let flat = RgbaImage::from_pixel(744, 1039, image::Rgba([30, 30, 30, 255]));
    assert!(not_a_card(&flat).unwrap().starts_with("nearly one colour"));
    assert!(not_a_card(&RgbaImage::new(10, 10)).is_some());
}
