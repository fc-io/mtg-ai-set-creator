//! Blended frames drawn: each sampled spot of a card whose `color` blends
//! colours looks most like the same spot on the card drawn in the colour
//! that should show there (left and right, top and bottom, round the
//! card, three bands; a coloured artifact's trim and plates; a land's).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use card::Card;
use card::project::SetMeta;
use card_render::RenderOptions;
use image::RgbaImage;

static DRAWN: LazyLock<Mutex<HashMap<(String, String), RgbaImage>>> = LazyLock::new(Default::default);

/// A card with `color`, of type `types`, at scale 1 (744 × 1039).
fn drawn(color: &str, types: &str) -> RgbaImage {
    let key = (color.to_string(), types.to_string());
    if let Some(image) = DRAWN.lock().unwrap().get(&key) {
        return image.clone();
    }
    let mut card = Card::named("Blend");
    card.color = Some(color.into());
    card.type_line = Some(types.into());
    card.rules_text = Some("Flying".into());
    let image = card_render::render(&card, &SetMeta::default(), Path::new("."), &RenderOptions::default()).unwrap();
    DRAWN.lock().unwrap().insert(key, image.clone());
    image
}

fn distance(a: &RgbaImage, b: &RgbaImage, (x, y): (u32, u32)) -> u32 {
    let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
    p.0.iter().zip(q.0).map(|(a, b)| a.abs_diff(b) as u32).sum()
}

/// Asserts that `blend` at each spot looks most like the reference card
/// named for it among `references`.
fn assert_spots(blend: &RgbaImage, references: &[(&str, RgbaImage)], spots: &[((u32, u32), &str)]) {
    for &(spot, want) in spots {
        let nearest = references.iter().min_by_key(|(_, image)| distance(blend, image, spot)).unwrap().0;
        let all: Vec<_> = references.iter().map(|(name, image)| (*name, distance(blend, image, spot))).collect();
        assert_eq!(nearest, want, "at {spot:?}: {all:?}");
    }
}

fn plain(colors: &[&'static str], types: &str) -> Vec<(&'static str, RgbaImage)> {
    colors.iter().map(|color| (*color, drawn(color, types))).collect()
}

// Spots on the title plate (left, middle, right) and the text box (top,
// bottom), and the frame's trim at the left edge.
const TITLE_LEFT: (u32, u32) = (55, 100);
const TITLE_MIDDLE: (u32, u32) = (372, 70);
const TITLE_RIGHT: (u32, u32) = (680, 80);
const TEXT_LEFT: (u32, u32) = (90, 900);
const TEXT_RIGHT: (u32, u32) = (660, 900);
const TEXT_BOTTOM: (u32, u32) = (372, 930);
const TRIM: (u32, u32) = (36, 500);

#[test]
fn two_colours_left_and_right_or_top_and_bottom() {
    let refs = plain(&["white", "blue"], "Creature");
    assert_spots(
        &drawn("white, blue", "Creature"),
        &refs,
        &[(TITLE_LEFT, "white"), (TITLE_RIGHT, "blue"), (TEXT_LEFT, "white"), (TEXT_RIGHT, "blue")],
    );
    assert_spots(
        &drawn("white, blue, vertical", "Creature"),
        &refs,
        &[(TITLE_LEFT, "white"), (TITLE_RIGHT, "white"), (TEXT_LEFT, "blue"), (TEXT_RIGHT, "blue")],
    );
    assert_spots(&drawn("white, blue, reversed", "Creature"), &refs, &[(TITLE_LEFT, "blue"), (TITLE_RIGHT, "white")]);
    // Overlaid, it is neither.
    let overlay = drawn("white, blue, overlay", "Creature");
    for (_, image) in &refs {
        assert!(distance(&overlay, image, TITLE_MIDDLE) > 12);
    }
}

#[test]
fn three_colours_in_bands_and_round_the_card() {
    let refs = plain(&["green", "white", "blue"], "Creature");
    assert_spots(
        &drawn("green, white, blue", "Creature"),
        &refs,
        &[(TITLE_LEFT, "green"), (TITLE_MIDDLE, "white"), (TITLE_RIGHT, "blue"), (TEXT_BOTTOM, "white")],
    );
    assert_spots(
        &drawn("green, white, blue, vertical", "Creature"),
        &refs,
        &[(TITLE_LEFT, "green"), (TITLE_RIGHT, "green"), (TEXT_BOTTOM, "blue")],
    );
    assert_spots(
        &drawn("green, white, blue, radial", "Creature"),
        &refs,
        &[(TITLE_LEFT, "green"), (TITLE_RIGHT, "white"), (TEXT_BOTTOM, "blue")],
    );
}

#[test]
fn coloured_artifacts_keep_the_artifact_trim() {
    let refs = plain(&["artifact", "blue"], "Artifact Creature");
    assert_spots(
        &drawn("artifact, blue", "Artifact Creature"),
        &refs,
        &[(TRIM, "artifact"), (TITLE_MIDDLE, "blue"), (TEXT_LEFT, "blue")],
    );
}

#[test]
fn lands_of_three_colours() {
    let refs = plain(&["land, red", "land, green", "land, white"], "Land");
    assert_spots(
        &drawn("land, red, green, white", "Land"),
        &refs,
        &[(TITLE_LEFT, "land, red"), (TITLE_MIDDLE, "land, green"), (TITLE_RIGHT, "land, white")],
    );
}
