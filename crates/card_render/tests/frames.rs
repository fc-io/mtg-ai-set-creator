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

// Spots on the frame (left, top middle, right, high up and low down), the
// title plate and the text box (left, middle, right, bottom); the frame's
// trim at the left edge.
const FRAME_LEFT: (u32, u32) = (36, 200);
const FRAME_TOP: (u32, u32) = (372, 36);
const FRAME_RIGHT: (u32, u32) = (708, 200);
const FRAME_LOW_LEFT: (u32, u32) = (36, 780);
const FRAME_LOW_RIGHT: (u32, u32) = (708, 780);
const TITLE_LEFT: (u32, u32) = (90, 100);
const TITLE_MIDDLE: (u32, u32) = (372, 70);
const TITLE_RIGHT: (u32, u32) = (640, 100);
const TEXT_LEFT: (u32, u32) = (90, 900);
const TEXT_MIDDLE: (u32, u32) = (372, 900);
const TEXT_RIGHT: (u32, u32) = (660, 900);
const TEXT_BOTTOM: (u32, u32) = (372, 930);
const TRIM: (u32, u32) = (36, 500);

#[test]
fn two_colours_left_and_right_or_top_and_bottom() {
    let refs = plain(&["white", "blue"], "Creature");
    let hybrid = drawn("white, blue", "Creature");
    assert_spots(
        &hybrid,
        &refs,
        &[(FRAME_LEFT, "white"), (FRAME_RIGHT, "blue"), (TEXT_LEFT, "white"), (TEXT_RIGHT, "blue")],
    );
    // Its plates neutral, as printed: the same at both ends, and neither
    // colour's.
    assert!(refs.iter().all(|(_, image)| distance(&hybrid, image, TITLE_MIDDLE) > 12));
    let (left, right) = (hybrid.get_pixel(TITLE_LEFT.0, TITLE_LEFT.1), hybrid.get_pixel(TITLE_RIGHT.0, TITLE_RIGHT.1));
    assert!(left.0.iter().zip(right.0).all(|(a, b)| a.abs_diff(b) < 24), "{left:?} {right:?}");
    assert_spots(
        &drawn("white, blue, vertical", "Creature"),
        &refs,
        &[(FRAME_LEFT, "white"), (FRAME_RIGHT, "white"), (TEXT_LEFT, "blue"), (TEXT_RIGHT, "blue")],
    );
    assert_spots(&drawn("white, blue, reversed", "Creature"), &refs, &[(FRAME_LEFT, "blue"), (FRAME_RIGHT, "white")]);
    // Overlaid, it is neither.
    let overlay = drawn("white, blue, overlay", "Creature");
    for (_, image) in &refs {
        assert!(distance(&overlay, image, FRAME_TOP) > 12);
    }
}

#[test]
fn three_colours_in_bands_and_round_the_card() {
    let refs = plain(&["green", "white", "blue"], "Creature");
    assert_spots(
        &drawn("green, white, blue", "Creature"),
        &refs,
        &[(FRAME_LEFT, "green"), (FRAME_TOP, "white"), (FRAME_RIGHT, "blue"), (TEXT_BOTTOM, "white")],
    );
    assert_spots(
        &drawn("green, white, blue, vertical", "Creature"),
        &refs,
        &[(FRAME_LEFT, "green"), (FRAME_RIGHT, "green"), (TEXT_BOTTOM, "blue")],
    );
    assert_spots(
        &drawn("green, white, blue, radial", "Creature"),
        &refs,
        &[(FRAME_LEFT, "green"), (FRAME_RIGHT, "white"), (FRAME_LOW_LEFT, "blue"), (FRAME_LOW_RIGHT, "blue")],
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
    let refs = plain(&["land, red", "land, green", "land, white", "land, multicolor"], "Land");
    // Gold, as printed (Jungle Shrine): gold plates and a plain text box.
    let gold = "land, multicolor";
    assert_spots(
        &drawn("land, red, green, white", "Land"),
        &refs,
        &[(TEXT_LEFT, gold), (TEXT_MIDDLE, gold), (TEXT_RIGHT, gold), (TITLE_MIDDLE, gold)],
    );
}

/// Blended frames drawn one after another with the same template (its
/// caches warm) are the same as each drawn with a template just loaded.
#[test]
fn blends_drawn_in_turn_match_fresh_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cards: Vec<Card> = [
        ("white, blue", "Creature", "{W}{U}"),
        ("white, blue, vertical", "Creature", "{W}{U}"),
        ("white, blue, overlay", "Creature", "{W}{U}"),
        ("green, white, blue, radial", "Legendary Creature", "{G}{W}{U}"),
        ("artifact, blue", "Artifact Creature", "{2}{U}"),
        ("land, red, green, white", "Land", ""),
        ("blue, white", "Creature", "{W/U}{W/U}"),
        ("white, blue", "Enchantment", "{W}{U}"),
    ]
    .iter()
    .map(|(color, types, cost)| {
        let mut card = Card::named("Blend");
        card.color = Some((*color).into());
        card.type_line = Some((*types).into());
        card.mana_cost = Some((*cost).into());
        card.rules_text = Some("Flying".into());
        card.power = Some("2".into());
        card.toughness = Some("2".into());
        card
    })
    .collect();
    let set = SetMeta::default();
    let draw = |card: &Card| card_render::render(card, &set, root, &RenderOptions::default()).unwrap();
    let in_turn: Vec<RgbaImage> = cards.iter().chain(&cards).map(draw).collect();
    for (i, card) in cards.iter().enumerate() {
        card_render::invalidate_template(root);
        let fresh = draw(card);
        assert!(fresh == in_turn[i] && fresh == in_turn[i + cards.len()], "card {i} differs");
    }
}
