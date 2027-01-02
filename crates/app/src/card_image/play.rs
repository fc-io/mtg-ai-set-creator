//! The same card images for the deck builders and games, with Play Mode's
//! fallback for basic lands. Opt in here, not by window: a card's editor
//! can be open in Play Mode too.

use std::path::Path;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use gpui_kit::{AnyElement, App, Pixels, SharedString, Window};

use super::{Shared, view_opts};

pub fn view<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_side(card, set, root, width, 0, slot, window, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn view_side<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    face: usize,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    view_side_turned(card, set, root, width, face, 0, slot, window, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn view_side_turned<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    face: usize,
    turns: u8,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let opts = RenderOptions { play: true, face, ..Default::default() };
    view_opts(card.into(), set.into(), root, width, opts, turns, false, slot.into(), window, cx)
}

/// [`super::grid_view`] for the Constructed overview's cards, with Play
/// Mode's basic lands.
pub fn grid_view<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    slot: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let opts = RenderOptions { play: true, ..Default::default() };
    view_opts(card.into(), set.into(), root, width, opts, 0, true, slot.into(), window, cx)
}

#[test]
fn a_land_in_the_same_slot_switches_between_play_and_editor_images() {
    let root = tempfile::tempdir().unwrap();
    let card = card::game::setup::basic(4).1;
    let set = SetMeta::default();
    let editor = RenderOptions::default();
    let play = RenderOptions { play: true, ..Default::default() };
    let slot = SharedString::from("preview:forest");
    let mut state = super::State::default();
    let plain = state.key_now(&slot, &card, &set, root.path(), &editor);
    assert_ne!(state.key_now(&slot, &card, &set, root.path(), &play), plain);
    assert_eq!(state.key_now(&slot, &card, &set, root.path(), &editor), plain);
}
