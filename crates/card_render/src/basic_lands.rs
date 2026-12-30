//! The five ordinary basic lands' art, in `BASICS` order. Only Play Mode
//! uses it, after resolving the printing and its art as usual. This is not
//! a card field, a path in the set or part of a saved game.

use std::sync::LazyLock;

use card::draft::deck::BASICS;
use card::{Card, CardLayout, SetMeta};

use crate::RenderOptions;

pub(crate) const ART: [&[u8]; 5] = [
    include_bytes!("../basic-lands/plains.jpg"),
    include_bytes!("../basic-lands/island.jpg"),
    include_bytes!("../basic-lands/swamp.jpg"),
    include_bytes!("../basic-lands/mountain.jpg"),
    include_bytes!("../basic-lands/forest.jpg"),
];

pub(crate) static HASHES: LazyLock<[blake3::Hash; 5]> = LazyLock::new(|| ART.map(blake3::hash));

/// `card` has its final art, including any override or name-matched file.
pub(crate) fn fallback(card: &Card, set: &SetMeta, opts: &RenderOptions) -> Option<usize> {
    if !opts.play || card.art.is_some() || card.card_image.is_some() || !card.faces.is_empty() {
        return None;
    }
    let (types, subtype) = card::lang::dictionary::split_type_line(card.type_line.as_deref()?);
    if !types.eq_ignore_ascii_case("Basic Land") || card.card_layout() != CardLayout::Normal {
        return None;
    }
    let Some(kind) = subtype else {
        // A set printing can have just "Basic Land" for its type line.
        return card::decks::basic_index(card);
    };
    // The Limited builder gives its preset the localized name, keeping
    // the English type line. Require both, not just a land subtype.
    BASICS.iter().position(|&name| {
        kind.eq_ignore_ascii_case(name) && (card.name == name || card.name == set.locale.dict.type_line(name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layout, cache_key, render};
    use card::game::setup::basic;
    use image::{Rgba, RgbaImage};
    use std::path::Path;

    #[test]
    fn all_five_play_presets_draw_their_own_jpeg_as_art_only() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let set = SetMeta::default();
        let play = RenderOptions { play: true, ..Default::default() };
        for (i, name) in BASICS.into_iter().enumerate() {
            let (_, card) = basic(i);
            let file = format!("basic-lands/{}.jpg", name.to_ascii_lowercase());
            assert_eq!(image::guess_format(ART[i]).unwrap(), image::ImageFormat::Jpeg);
            assert!(HASHES[..i].iter().all(|other| *other != HASHES[i]), "duplicate landscape: {name}");
            // Rendering the same file as an ordinary illustration must
            // produce the same whole card, frame and text included.
            let own = RenderOptions { art_override: Some(file), ..Default::default() };
            let actual = render(&card, &set, root, &play).unwrap();
            let expected = render(&card, &set, root, &own).unwrap();
            assert!(actual == expected, "wrong art or changed frame: {name}");
            let editor = RenderOptions::default();
            assert_ne!(cache_key(&card, &set, root, &play), cache_key(&card, &set, root, &editor));
            assert!(actual != render(&card, &set, root, &editor).unwrap(), "placeholder: {name}");
        }
    }

    #[test]
    fn play_keeps_matched_art_assigned_art_overrides_and_finished_images() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("card art")).unwrap();
        let set = SetMeta::default();
        let mut card = basic(1).1;
        card.collector_number = Some("17".into());
        let mut opts = RenderOptions { play: true, ..Default::default() };
        let window = Layout::m15().art.window;
        let check = |card: &Card, opts: &RenderOptions, expected| {
            let drawn = render(card, &set, root, opts).unwrap();
            let middle = drawn.get_pixel((window.x + window.w / 2.) as u32, window.center_y() as u32);
            assert_eq!(*middle, Rgba(expected));
            let editor = RenderOptions { play: false, ..opts.clone() };
            assert_eq!(cache_key(card, &set, root, opts), cache_key(card, &set, root, &editor));
        };
        for (file, color) in [
            ("card art/Island.png", [210, 42, 42, 255]),
            ("chosen.png", [42, 210, 42, 255]),
            ("override.png", [42, 42, 210, 255]),
            ("scan.png", [220, 210, 42, 255]),
        ] {
            RgbaImage::from_pixel(16, 16, Rgba(color)).save(root.join(file)).unwrap();
        }
        check(&card, &opts, [210, 42, 42, 255]);
        card.art = Some("chosen.png".into());
        check(&card, &opts, [42, 210, 42, 255]);
        opts.art_override = Some("override.png".into());
        check(&card, &opts, [42, 42, 210, 255]);
        card.card_image = Some("scan.png".into());
        check(&card, &opts, [220, 210, 42, 255]);
    }

    #[test]
    fn recognizes_localized_limited_basics_but_not_lookalikes() {
        let set = SetMeta { locale: card::lang::Locale::built_in("sv"), ..Default::default() };
        let play = RenderOptions { play: true, ..Default::default() };
        for (i, name) in BASICS.into_iter().enumerate() {
            let mut land = basic(i).1;
            land.name = set.locale.dict.type_line(name);
            assert_ne!(land.name, name);
            assert_eq!(fallback(&land, &set, &play), Some(i));
            assert_eq!(fallback(&land, &set, &RenderOptions::default()), None);
            land.name = "Snowy Peak".into();
            assert_eq!(fallback(&land, &set, &play), None);
            land.name = name.into();
            land.collector_number = Some("17".into());
            assert_eq!(fallback(&land, &set, &play), Some(i));
            land.type_line = Some("Basic Land".into());
            assert_eq!(fallback(&land, &set, &play), Some(i));
            for kind in ["Land", "Nonbasic Land", "Creature", "Basic Land — Wastes"] {
                land.type_line = Some(kind.into());
                assert_eq!(fallback(&land, &set, &play), None);
            }
        }
    }
}
