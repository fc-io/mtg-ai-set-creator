//! The cache's choices, without a window.

use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{RenderImage, SharedString};
use image::RgbaImage;

use super::{FULL_BUDGET, KEY_FRESH, SYNC_BUDGET, State, catching, closest_larger, render_image, store};

fn state_with_full(key: blake3::Hash, width: u32) -> State {
    let mut full = store::FullImages::new(FULL_BUDGET);
    full.insert(key, Arc::new(RgbaImage::from_pixel(width, width * 4 / 3, image::Rgba([10, 20, 30, 255]))));
    State { full: Some(full), ..Default::default() }
}

fn copy(width: u32) -> Arc<RenderImage> {
    Arc::new(render_image(RgbaImage::new(width, width * 4 / 3)))
}

#[test]
fn a_panic_while_drawing_is_an_error_with_its_message() {
    let err = catching::<()>(|| panic!("no halves")).unwrap_err();
    assert_eq!(err.to_string(), "the renderer panicked: no halves");
    let err = catching::<()>(|| panic!("{} halves", 2)).unwrap_err();
    assert_eq!(err.to_string(), "the renderer panicked: 2 halves");
    assert_eq!(catching(|| Ok(3)).unwrap(), 3);
}

/// A view's key follows its card, set and options at once, and the
/// set's files once they change (or a moment later).
#[test]
fn a_views_key_follows_what_it_draws_and_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let card = card::Card::from_toml("name = \"Bolt\"\nart = \"card art/bolt.png\"\n").unwrap();
    let set = card::SetMeta::default();
    let opts = card_render::RenderOptions::default();
    let slot: SharedString = "preview:bolt".into();
    let mut state = State::default();
    let first = state.key_for(&slot, &card, &set, root, &opts);
    assert_eq!(first, card_render::cache_key(&card, &set, root, &opts));
    assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);

    // The card, the set, the options: a new key at once.
    let mut edited = card.clone();
    edited.rules_text = Some("Deal 3.".into());
    let key = state.key_for(&slot, &edited, &set, root, &opts);
    assert_eq!(key, card_render::cache_key(&edited, &set, root, &opts));
    assert_ne!(key, first);
    let renamed = card::SetMeta { name: "Other".into(), ..set.clone() };
    assert_eq!(
        state.key_for(&slot, &card, &renamed, root, &opts),
        card_render::cache_key(&card, &renamed, root, &opts)
    );
    let back = card_render::RenderOptions { face: 1, ..opts.clone() };
    assert_eq!(state.key_for(&slot, &card, &set, root, &back), card_render::cache_key(&card, &set, root, &back));
    assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);

    // The art file comes: the same until the watcher says so.
    image::RgbImage::new(4, 3).save(root.join("card art/bolt.png")).unwrap();
    let drawn = card_render::cache_key(&card, &set, root, &opts);
    assert_ne!(drawn, first);
    assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);
    state.files_epoch += 1;
    assert_eq!(state.key_for(&slot, &card, &set, root, &opts), drawn);

    // Without the watcher: once the key is a moment old.
    std::fs::remove_file(root.join("card art/bolt.png")).unwrap();
    state.keys.get_mut(&slot).unwrap().at -= KEY_FRESH;
    assert_eq!(state.key_for(&slot, &card, &set, root, &opts), first);
}

#[test]
fn closest_larger_prefers_the_nearest_width_at_or_above() {
    assert_eq!(closest_larger(&[200, 720, 1000], 700), Some(720));
    assert_eq!(closest_larger(&[200, 720], 720), Some(720));
    assert_eq!(closest_larger(&[200, 352], 720), None);
}

#[test]
fn a_full_render_in_memory_shows_at_once_and_as_bgra() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 40);
    let slot: SharedString = "preview:a".into();
    let (image, exact) = state.stand_in(key, 30, &slot);
    let image = image.expect("made from the full render");
    assert!(!exact, "the full render's size, not the size wanted");
    assert_eq!(image.as_bytes(0).unwrap()[..4], [30, 20, 10, 255]);
    assert_eq!(state.slots.get(&slot), Some(&(key, 40)));
    // Wider than the full render: that copy is the one wanted.
    let (_, exact) = state.stand_in(key, 60, &"preview:b".into());
    assert!(exact);
    assert!(state.sized.contains_key(&(key, 60)));
}

#[test]
fn the_sync_budget_stops_making_copies_within_a_frame() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 40);
    state.sync_frame = Some(Instant::now());
    state.sync_spent = SYNC_BUDGET;
    assert_eq!(state.stand_in(key, 30, &"preview:a".into()).0.map(|_| ()), None);
}

#[test]
fn stand_in_prefers_a_larger_copy_then_the_full_render_then_a_smaller_copy() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 800);
    state.insert_sized((key, 300), copy(300));
    state.insert_sized((key, 1000), copy(1000));
    state.stand_in(key, 720, &"a".into());
    assert_eq!(state.slots[&SharedString::from("a")], (key, 1000));

    state.sized.remove(&(key, 1000));
    state.stand_in(key, 720, &"b".into());
    assert_eq!(state.slots[&SharedString::from("b")], (key, 800), "from the full render");

    let mut state = State::default();
    state.insert_sized((key, 300), copy(300));
    state.stand_in(key, 720, &"c".into());
    assert_eq!(state.slots[&SharedString::from("c")], (key, 300));
}

#[test]
fn a_copy_no_view_shows_leaves_the_gpu_but_stays_in_memory() {
    let (a, b) = (blake3::hash(b"a"), blake3::hash(b"b"));
    let mut state = State::default();
    state.insert_sized((a, 100), copy(100));
    state.insert_sized((b, 100), copy(100));
    state.to_drop.clear();
    state.show("tab".into(), (a, 100));
    state.show("tab".into(), (b, 100));
    assert_eq!(state.to_drop.len(), 1, "a left the GPU");
    assert!(state.sized.contains_key(&(a, 100)), "and is still there to show again");
}

#[test]
fn a_view_waits_then_fades_its_first_image_in_once() {
    let mut state = State::default();
    let slot: SharedString = "preview:a".into();
    assert!(state.wait(&slot).1, "first draw of the wait");
    assert!(!state.wait(&slot).1);
    let fade = state.arrived(&slot, 100);
    assert!(fade.is_some());
    assert_eq!(state.arrived(&slot, 100), fade, "the same fade while it runs");
    assert!(state.arrived(&"preview:b".into(), 100).is_none(), "no wait, no fade");
}
