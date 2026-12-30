use super::*;
use card::set_symbol::appearance::preview;

const PADDED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
<rect x="45" y="5" width="49" height="51"/><rect width="100" height="100" fill-opacity="0"/></svg>"#;
const WIDE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="220" height="50">
<rect width="220" height="50"/></svg>"#;

fn bounds(pix: &Pixmap, s: f32) -> Box2 {
    let (mut x, mut y, mut right, mut bottom) = (pix.width(), pix.height(), 0, 0);
    for (i, p) in pix.pixels().iter().enumerate() {
        if p.alpha() < 32 {
            continue;
        }
        let (u, v) = (i as u32 % pix.width(), i as u32 / pix.width());
        x = x.min(u);
        y = y.min(v);
        right = right.max(u + 1);
        bottom = bottom.max(v + 1);
    }
    assert!(x < right && y < bottom);
    Box2 { x: x as f32 / s, y: y as f32 / s, w: (right - x) as f32 / s, h: (bottom - y) as f32 / s }
}

fn at(root: &Path, layout: &Layout, set: &SetMeta, s: f32) -> Box2 {
    let mut canvas = Canvas::new(layout.width, layout.height, s);
    let mut card = Card::named("Sentinel");
    card.rarity = Some("rare".into());
    on_plate(&mut canvas, &Template::for_set(root), layout, &card, set, root, None);
    bounds(&canvas.pix, s)
}

fn check_center(a: Box2, b: Box2, offset: [f32; 2], tolerance: f32) {
    let dx = b.x + b.w / 2. - (a.x + a.w / 2.);
    let dy = b.center_y() - a.center_y();
    assert!((dx - offset[0]).abs() <= tolerance && (dy - offset[1]).abs() <= tolerance, "{a:?} -> {b:?}: {dx}, {dy}");
}

#[test]
fn resize_or_swap_keeps_visible_ink_centered_on_the_original_not_the_viewbox() {
    for original in [None, Some(WIDE)] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        if let Some(svg) = original {
            card::set_symbol::install_default(root, svg).unwrap();
        }
        std::fs::write(root.join("padded.svg"), PADDED).unwrap();
        std::fs::write(root.join("wide.svg"), WIDE).unwrap();
        let template = Template::for_set(root);
        let layout = &template.regular;
        for s in [1., 2.] {
            let reference = at(root, layout, &SetMeta::default(), s);
            for rel in [None, Some("padded.svg"), Some("wide.svg")] {
                for size in [50, 75, 85, 100, 115] {
                    let set = preview(&SetMeta::default(), rel, size, [0, 0]);
                    check_center(reference, at(root, layout, &set, s), [0., 0.], 1. / s);
                }
            }
        }
    }
}

#[test]
fn nudges_move_visible_ink_and_respect_each_frame() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("padded.svg"), PADDED).unwrap();
    std::fs::write(root.join("wide.svg"), WIDE).unwrap();
    let t = Template::for_set(root);
    for name in ["m15", "planeswalker", "split", "battle", "aftermath_turned", "flip"] {
        let layout = t.layout_named(name);
        let reference = at(root, layout, &SetMeta::default(), 2.);
        let shifted = preview(&SetMeta::default(), Some("padded.svg"), 75, [-4, 2]);
        let k = layout.set_symbol.height / 43.;
        check_center(reference, at(root, layout, &shifted, 2.), [-4. * k, 2. * k], 0.6);
        for offset in [[20, 12], [-20, -12]] {
            let set = preview(&SetMeta::default(), Some("wide.svg"), 115, offset);
            let b = at(root, layout, &set, 2.);
            let plate = layout.type_line.plate;
            assert!(b.right() < plate.right() && b.y > plate.y && b.bottom() < plate.bottom(), "{name}: {b:?}");
        }
    }
}

#[test]
fn swatches_ignore_unequal_padding_for_all_rarities() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("padded.svg");
    std::fs::write(&file, PADDED).unwrap();
    use card::Rarity::*;
    for rarity in [Common, Uncommon, Rare, Mythic, Special] {
        let image = super::super::preview(tmp.path(), &file, rarity, 4.).unwrap();
        let b = bounds(&crate::art::to_pixmap(&image), 1.);
        assert!((b.x + b.w / 2. - image.width() as f32 / 2.).abs() <= 1.);
        assert!((b.center_y() - image.height() as f32 / 2.).abs() <= 1.);
    }
}

#[test]
fn a_long_type_line_does_not_overprint_the_symbol() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("wide.svg"), WIDE).unwrap();
    let set = preview(&SetMeta::default(), Some("wide.svg"), 100, [-20, 0]);
    let mut card = Card::named("Sentinel");
    card.type_line = Some("Artifact Creature — Construct".into());
    let (short, _) = crate::symbol_type_line(root, &set, &card, false).unwrap();
    card.type_line = Some(format!("Artifact Creature — {}", "Construct ".repeat(18)));
    let (long, _) = crate::symbol_type_line(root, &set, &card, false).unwrap();
    assert_ne!(short, long);
    // At 2× this covers the whole symbol and part of the gap to its left.
    let start = short.width() - 190;
    for y in 0..short.height() {
        for x in start..short.width() {
            assert_eq!(long.get_pixel(x, y), short.get_pixel(x, y), "type text at {x},{y}");
        }
    }
}

#[test]
fn comparison_only_tints_the_original_in_the_type_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("padded.svg"), PADDED).unwrap();
    let mut card = Card::named("Test");
    card.type_line = Some("Artifact Creature — Construct".into());
    let set = preview(&SetMeta::default(), Some("padded.svg"), 75, [-3, 1]);
    let key = crate::cache_key(&card, &set, root, &Default::default());
    let (plain, _) = crate::symbol_type_line(root, &set, &card, false).unwrap();
    let (overlay, _) = crate::symbol_type_line(root, &set, &card, true).unwrap();
    let changed: Vec<_> = plain.enumerate_pixels().filter(|(x, y, p)| *p != overlay.get_pixel(*x, *y)).collect();
    assert!(!changed.is_empty() && changed.iter().all(|(x, _, _)| *x > plain.width() - 170));
    assert_eq!(key, crate::cache_key(&card, &set, root, &Default::default()));
    assert_eq!(plain, crate::symbol_type_line(root, &set, &card, false).unwrap().0);
}
