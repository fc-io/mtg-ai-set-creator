//! Draws a card as one finished image, the way Cockatrice shows cards:
//! at a canonical 744 × 1039 (300 dpi; 1488 × 2078 at scale 2), composed
//! from a template's images, symbols, fonts and layouts (the set's
//! `template/` folder over the built-in default, [`Template`]), so the
//! output is the same on every machine. No GPUI. Design:
//! `docs/card-rendering.md`; templates: `docs/templates.md`.
//!
//! ```no_run
//! # fn main() -> anyhow::Result<()> {
//! let root = std::path::Path::new("examples/sample-set");
//! let set = card::project::load_set(root)?;
//! let text = std::fs::read_to_string(root.join("card/serra_angel.toml"))?;
//! let card = card::Card::from_toml(&text)?;
//! let image = card_render::render(&card, &set, root, &card_render::RenderOptions::default())?;
//! image.save("serra_angel.png")?;
//! # Ok(())
//! # }
//! ```

mod art;
pub mod bake;
mod basic_lands;
mod blend;
mod cache;
mod canvas;
mod class;
mod collector;
mod compose;
mod faces;
pub mod fit;
mod flip;
pub mod layout;
mod leveler;
mod look;
mod over;
pub mod parallel;
pub mod parts;
mod render;
mod serde_hash;
mod set_symbol;
mod sheet;
mod split;
pub mod svg_safe;
mod symbols;
pub mod template;
mod text;

use std::borrow::Cow;
use std::path::Path;

use card::{Card, SetMeta};
use image::RgbaImage;

pub use cache::{KeyFiles, SetKey, cache_key, cache_key_at, cache_key_with, set_key};
pub use class::level_line;
pub use faces::{chapter, drawn_face};
pub use layout::Layout;
pub use render::symbol_type_line;
pub use set_symbol::placement::Limits as SymbolLimits;
pub use set_symbol::{gem_preview as set_symbol_gem_preview, preview as set_symbol_preview};
pub use sheet::{symbol_sheet, symbol_sheet_with};
pub use symbols::symbol_svg;
pub use template::{Template, invalidate as invalidate_template};

/// Part of every cache key: bump it when the output changes. 22: center
/// the visible symbol on the original and support position adjustments.
pub const RENDERER_VERSION: u32 = 22;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    /// 1 for 744 × 1039, 2 for 1488 × 2078.
    pub scale: u32,
    /// Draw this art (relative to the project folder) instead of the
    /// card's own: one of its art versions, as the print cycles them.
    pub art_override: Option<String>,
    /// The side drawn: 0 the front, 1 a double-faced card's back
    /// ([`Card::sides`]). Other cards are always drawn whole.
    pub face: usize,
    /// Play Mode can fill an ordinary basic land's empty art window with
    /// a built-in illustration. Editors, exports and prints never do.
    pub play: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { scale: 1, art_override: None, face: 0, play: false }
    }
}

impl RenderOptions {
    /// The output size in pixels.
    pub fn size(&self) -> (u32, u32) {
        let layout = Layout::m15();
        (layout.width * self.scale, layout.height * self.scale)
    }
}

/// The card editor's live Preview draws the editable fields, even when
/// a finished image takes precedence for exports, decks and other views.
/// Leave normal art resolution (including the other faces) to the renderer.
pub fn native_preview(card: &Card) -> Card {
    let mut preview = card.clone();
    preview.card_image = None;
    preview
}

/// `card` with `art` set to the art drawn: the options' `art_override`,
/// else the card's `art`, else the image in `card art/` matching its name
/// ([`card::art_versions::primary_art`]).
pub fn resolved_card<'a>(card: &'a Card, root: &Path, opts: &RenderOptions) -> Cow<'a, Card> {
    resolved_card_in(card, &card::art_match::ArtFolders::new(root), opts)
}

/// [`resolved_card`] with the set's art folders already at hand.
pub(crate) fn resolved_card_in<'a>(
    card: &'a Card,
    folders: &card::art_match::ArtFolders,
    opts: &RenderOptions,
) -> Cow<'a, Card> {
    let art = match &opts.art_override {
        Some(art) => Some(art.clone()),
        None => card::art_versions::primary_art_in(folders, card),
    };
    if art == card.art {
        Cow::Borrowed(card)
    } else {
        let mut card = card.clone();
        card.art = art;
        Cow::Owned(card)
    }
}

/// Draws `card` of `set`, whose paths are relative to `root`, with the
/// set's template ([`Template::for_set`]: `root/template/` over the
/// default), and its art resolved by [`resolved_card`]: the side
/// `opts.face` of a double-faced card, both halves of a split card
/// (turned sideways, as a battle is), the rest on their layouts
/// (`faces.rs`; each face's art matches its own name). A card with a `card_image` that loads is that image,
/// cover-fitted to the canonical size with the corners clipped; otherwise
/// the frame is drawn. Missing art shows a placeholder with the card's
/// `art_prompt`, except for Play Mode's basic lands ([`RenderOptions::play`]).
pub fn render(card: &Card, set: &SetMeta, root: &Path, opts: &RenderOptions) -> anyhow::Result<RgbaImage> {
    render_with(card, set, root, &Template::for_set(root), opts)
}

/// [`render`] with `template`.
pub fn render_with(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    template: &Template,
    opts: &RenderOptions,
) -> anyhow::Result<RgbaImage> {
    let card = &*set.bind(card);
    let s = opts.scale.clamp(1, 4) as f32;
    let front = drawn_face(card, opts.face) == 0;
    let scan = card.card_image.as_deref().filter(|_| front).and_then(|path| art::load(&root.join(path)).ok());
    if let Some(image) = scan {
        let layout = &template.regular;
        let (w, h) = opts.size();
        let mut canvas = canvas::Canvas::new(layout.width, layout.height, s);
        canvas.blit(&art::to_pixmap(&art::cover(&image, w, h)), 0, 0, None);
        let mask = canvas.mask(&render::card_outline(layout));
        crate::over::apply_mask(&mut canvas.pix, &mask);
        return Ok(art::to_image(&canvas.pix));
    }
    // The rules text in the set's language with its reminders (before
    // the English reminders go into the English text), then the set's
    // keywords' reminder text after them.
    let card = &*card::lang::shown::with_shown_rules(card, set);
    let card = &*card::keywords::with_reminders(card, &set.keywords);
    let pixmap = faces::draw_card(card, set, root, template, s, opts);
    Ok(art::to_image(&pixmap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_overwritten_between_renders_is_drawn_anew() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let art = root.join("card art/Bear.png");
        std::fs::create_dir_all(art.parent().unwrap()).unwrap();
        let paint = |rgb: [u8; 3]| image::RgbImage::from_pixel(60, 40, image::Rgb(rgb)).save(&art).unwrap();
        let card = Card::from_toml("name = 'Bear'\ntype_line = 'Creature — Bear'\nmana_cost = '{1}{G}'").unwrap();
        let window = Layout::m15().art.window;
        let (x, y) = ((window.x + window.w / 2.) as u32, (window.y + window.h / 2.) as u32);
        let middle = |scale: u32| {
            let opts = RenderOptions { scale, ..RenderOptions::default() };
            *render(&card, &SetMeta::default(), root, &opts).unwrap().get_pixel(x * scale, y * scale)
        };
        paint([200, 30, 30]);
        assert_eq!(middle(1), image::Rgba([200, 30, 30, 255]));
        assert_eq!(middle(1), image::Rgba([200, 30, 30, 255]), "drawn again");
        std::thread::sleep(std::time::Duration::from_millis(20));
        paint([30, 30, 200]);
        assert_eq!(middle(1), image::Rgba([30, 30, 200, 255]), "overwritten");
        assert_eq!(middle(2), image::Rgba([30, 30, 200, 255]), "at another scale");
        std::fs::remove_file(&art).unwrap();
        assert_ne!(middle(1), image::Rgba([30, 30, 200, 255]), "removed: the placeholder");
    }

    #[test]
    fn rune_galder_draws_a_shield_and_the_value_changes_only_inside_it() {
        let mut card = Card::from_toml("name = 'Stone'\ntype_line = 'Rune'\nmana_cost = '{R}'").unwrap();
        let draw = |card: &Card| render(card, &SetMeta::default(), Path::new("."), &RenderOptions::default()).unwrap();
        let bare = draw(&card);
        card.extra.insert("galder".into(), 3i64.into());
        let three = draw(&card);
        card.extra.insert("galder".into(), 5i64.into());
        let five = draw(&card);
        let b = Layout::m15().shield();
        let mut shield = 0;
        let mut number = 0;
        for (x, y, p) in three.enumerate_pixels() {
            if x >= b.x as u32 && x < (b.x + b.w) as u32 && y >= b.y as u32 && y < (b.y + b.h) as u32 {
                shield += usize::from(p != bare.get_pixel(x, y));
                number += usize::from(p != five.get_pixel(x, y));
            } else {
                assert_eq!(p, five.get_pixel(x, y));
            }
        }
        assert!(shield > 1000 && number > 20, "shield: {shield}, number: {number}");
    }

    #[test]
    fn planeswalker_frame_places_a_runes_trigger_badge_and_galder_like_loyalty() {
        let root = tempfile::tempdir().unwrap();
        let set = SetMeta::default();
        let template = Template::for_set(root.path());
        let mut rune = Card::from_toml(
            "name='Stone'\ntype_line='Rune'\nmana_cost='{R}'\ngalder=3\nrules_text='−1: Whenever a source deals damage to this Rune, remove that many Galder counters from it.'"
        ).unwrap();
        assert!(template.layout_for(&rune).loyalty.is_none());
        rune.layout = Some("planeswalker".into());
        let mut walker = rune.clone();
        walker.layout = None;
        walker.type_line = Some("Planeswalker".into());
        walker.extra.remove("galder");
        walker.loyalty = Some("3".into());
        let frame = template.layout_for(&walker);
        assert!(std::ptr::eq(template.layout_for(&rune), frame));
        assert!(frame.rules.rows && frame.loyalty.is_some());
        assert!(Layout::m15().for_card(&rune).loyalty.is_some());
        assert!(parts::available(&rune, root.path()).iter().any(|k| k == "loyaltyminus"));
        let draw = |c| render(c, &set, root.path(), &RenderOptions::default()).unwrap();
        let reference = draw(&walker);
        let stone = draw(&rune);
        let shield = frame.shield();
        let panel = frame.rules.panel;
        // Match the printed shield and the strip spanning both sides of the
        // text panel's left edge, not just the layout name.
        for (x, y, pixel) in stone.enumerate_pixels() {
            let inside =
                |b: layout::Box2| (b.x..b.x + b.w).contains(&(x as f32)) && (b.y..b.y + b.h).contains(&(y as f32));
            if inside(shield) || ((panel.y..panel.y + panel.h).contains(&(y as f32)) && (x as f32) < frame.rules.text.x)
            {
                assert_eq!(pixel, reference.get_pixel(x, y), "at {x}, {y}");
            }
        }
    }

    #[test]
    fn changing_only_the_definition_invalidates_the_cache_and_updates_the_corner() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = card::card_types::create(root).unwrap();
        let card = Card::from_toml("name='Gate'\ntype_line='Fortress'\ndurability=5").unwrap();
        let options = RenderOptions::default();
        let draw = |set: &SetMeta| render(&card, set, root, &options).unwrap();
        let a = card::project::load_set(root).unwrap();
        let shield = draw(&a);
        let source = std::fs::read_to_string(&path).unwrap().replace("shield", "plate");
        std::fs::write(&path, source).unwrap();
        let b = card::project::load_set(root).unwrap();
        assert_ne!(
            crate::cache::cache_key(&card, &a, root, &options),
            crate::cache::cache_key(&card, &b, root, &options)
        );
        let plate = draw(&b);
        let blank = draw(&SetMeta::default());
        assert!(shield != plate && plate != blank && shield != blank);
    }

    #[test]
    fn renders_at_both_scales_with_clear_corners() {
        let card =
            Card::from_toml("name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Deal 3.\"")
                .unwrap();
        let set = SetMeta { code: "TST".into(), ..Default::default() };
        for scale in [1, 2] {
            let opts = RenderOptions { scale, ..Default::default() };
            let image = render(&card, &set, Path::new("."), &opts).unwrap();
            assert_eq!(image.dimensions(), opts.size());
            assert_eq!(image.get_pixel(0, 0)[3], 0, "corners are transparent");
            let (w, h) = image.dimensions();
            assert_eq!(image.get_pixel(w / 2, h / 2)[3], 255);
        }
    }

    #[test]
    fn native_preview_uses_the_illustration_and_live_fields_without_changing_the_override() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (file, color) in
            [("scan.png", [10, 200, 30, 255]), ("painting.png", [70, 50, 180, 255]), ("next.png", [180, 80, 40, 255])]
        {
            RgbaImage::from_pixel(64, 88, image::Rgba(color)).save(root.join(file)).unwrap();
        }
        let mut card = Card::named("Example");
        card.card_image = Some("scan.png".into());
        card.art = Some("painting.png".into());
        let draw = |c: &Card| render(c, &SetMeta::default(), root, &RenderOptions::default()).unwrap();
        let original = draw(&card);
        let first = draw(&native_preview(&card));
        assert_eq!(first.get_pixel(372, 260).0, [70, 50, 180, 255]);
        card.name = "Revised".into();
        assert!(first != draw(&native_preview(&card)));
        card.art = Some("next.png".into());
        assert_eq!(draw(&native_preview(&card)).get_pixel(372, 260).0, [180, 80, 40, 255]);
        assert!(original == draw(&card));
        assert_eq!(card.card_image.as_deref(), Some("scan.png"));
    }

    #[test]
    fn card_image_replaces_the_frame() {
        let dir = tempfile::tempdir().unwrap();
        RgbaImage::from_pixel(63, 88, image::Rgba([10, 200, 30, 255])).save(dir.path().join("scan.png")).unwrap();
        let mut card = Card::named("Scanned");
        card.card_image = Some("scan.png".into());
        let image = render(&card, &SetMeta::default(), dir.path(), &RenderOptions::default()).unwrap();
        assert_eq!(image.dimensions(), (744, 1039));
        assert_eq!(image.get_pixel(372, 500).0, [10, 200, 30, 255]);
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        // A missing file draws the card instead.
        card.card_image = Some("missing.png".into());
        let drawn = render(&card, &SetMeta::default(), dir.path(), &RenderOptions::default()).unwrap();
        assert_ne!(drawn.get_pixel(372, 500).0, [10, 200, 30, 255]);
    }

    #[test]
    fn a_jpeg_named_png_renders() {
        let dir = tempfile::tempdir().unwrap();
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(64, 48, image::Rgb([20, 40, 230]))
            .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/divination.jpg"), &jpeg).unwrap();
        std::fs::write(dir.path().join("art/divination-2.png"), &jpeg).unwrap();
        let mut card = Card::named("Divination");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        card.art = Some("art/divination.jpg".into());
        let named_right = render(&card, &set, dir.path(), &opts).unwrap();
        card.art = Some("art/divination-2.png".into());
        let misnamed = render(&card, &set, dir.path(), &opts).unwrap();
        assert!(misnamed == named_right, "drawn as the same JPEG");
        card.art = Some("art/missing.png".into());
        assert!(render(&card, &set, dir.path(), &opts).unwrap() != named_right, "not the placeholder");
        // The scan of a whole card too.
        std::fs::write(dir.path().join("scan.png"), &jpeg).unwrap();
        card.card_image = Some("scan.png".into());
        let scan = render(&card, &set, dir.path(), &opts).unwrap();
        let [r, g, b, _] = scan.get_pixel(372, 500).0;
        assert!(b > 200 && r < 60 && g < 80, "{:?}", (r, g, b));
    }
}
