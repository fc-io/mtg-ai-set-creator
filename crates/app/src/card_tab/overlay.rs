//! The layout overlay, for tuning `card_render`'s layout by eye: the
//! boxes of the card's layout in the set's template, outlined and named
//! over the preview (each name where it overlaps no other, else on
//! hovering its box), and,
//! if `<set>/reference/<card>.png` exists (a scan of a real card, say),
//! that image over the card at an adjustable opacity (onion skin).
//! `MTG_DEBUG_OVERLAY=1` starts with it on; the hidden command "Toggle
//! layout overlay" (`⌥⌘⇧L`) switches it, `⌥[` / `⌥]` change the opacity.

use std::path::Path;

use card::Card;
use card_render::Template;
use card_render::layout::{Box2, Layout};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct LayoutOverlay {
    pub on: bool,
    /// The reference image's opacity.
    pub opacity: f32,
}

impl Global for LayoutOverlay {}

pub fn init(cx: &mut App) {
    let on = crate::settings::get_bool(crate::settings::Key::LayoutOverlay);
    cx.set_global(LayoutOverlay { on, opacity: 0.5 });
}

pub fn toggle(cx: &mut App) {
    if let Some(overlay) = cx.try_global::<LayoutOverlay>() {
        let on = !overlay.on;
        cx.global_mut::<LayoutOverlay>().on = on;
    }
}

/// Makes the reference image more (`delta` > 0) or less opaque.
pub fn change_opacity(delta: f32, cx: &mut App) {
    if cx.has_global::<LayoutOverlay>() {
        let overlay = cx.global_mut::<LayoutOverlay>();
        overlay.opacity = (overlay.opacity + delta).clamp(0., 1.);
    }
}

/// The named boxes of `layout`, in canonical pixels.
pub fn boxes(layout: &Layout) -> Vec<(&'static str, Box2)> {
    let cost = &layout.cost;
    let symbol = &layout.set_symbol;
    vec![
        ("frame", layout.frame),
        ("title plate", layout.title.plate),
        ("title", layout.title.text),
        (
            "cost",
            Box2 {
                x: cost.right - cost.diameter,
                y: cost.center_y - cost.diameter / 2.,
                w: cost.diameter,
                h: cost.diameter,
            },
        ),
        ("art", layout.art.window),
        ("type plate", layout.type_line.plate),
        ("type", layout.type_line.text),
        (
            "set symbol",
            Box2 {
                x: symbol.right - symbol.max_width,
                y: symbol.center_y - symbol.height / 2.,
                w: symbol.max_width,
                h: symbol.height,
            },
        ),
        ("rules panel", layout.rules.panel),
        ("rules", layout.rules.text),
        ("p/t plate", layout.pt.plate),
        ("p/t", layout.pt.text),
        ("collector", layout.collector.area),
    ]
}

/// A label's height and its width for `name`, in logical pixels: 9 px
/// text with 2 px padding (a generous 5.4 px per character).
const LABEL_H: f32 = 11.;

fn label_w(name: &str) -> f32 {
    name.chars().count() as f32 * 5.4 + 4.
}

/// Where each box's label goes, in the boxes' coordinates (logical
/// pixels on a card `w` × `h`): its top left, at the first of a box's
/// corners, inside then outside, where it overlaps no label placed
/// before it and stays on the card, smaller boxes placed first; `None`
/// if there's no such place (the label shows on hover).
pub fn place_labels(boxes: &[(&str, Box2)], w: f32, h: f32) -> Vec<Option<(f32, f32)>> {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| (boxes[a].1.w * boxes[a].1.h).total_cmp(&(boxes[b].1.w * boxes[b].1.h)));
    let mut placed: Vec<Box2> = Vec::new();
    let mut out = vec![None; boxes.len()];
    for ix in order {
        let (name, b) = boxes[ix];
        let lw = label_w(name);
        let inside = lw <= b.w && LABEL_H <= b.h;
        let (left, right, top, bottom) = (b.x, b.right() - lw, b.y, b.bottom() - LABEL_H);
        let mut spots = Vec::new();
        if inside {
            spots.extend([(left, top), (right, top), (left, bottom), (right, bottom)]);
        }
        let (above, below) = (b.y - LABEL_H, b.bottom());
        spots.extend([(left, above), (right, above), (left, below), (right, below)]);
        spots.extend([(b.x - lw, top), (b.right(), top), (b.x - lw, bottom), (b.right(), bottom)]);
        let free = spots.into_iter().map(|(x, y)| Box2 { x, y, w: lw, h: LABEL_H }).find(|spot| {
            spot.x >= 0.
                && spot.y >= 0.
                && spot.right() <= w
                && spot.bottom() <= h
                && placed.iter().all(|other| !overlaps(spot, other))
        });
        if let Some(spot) = free {
            out[ix] = Some((spot.x, spot.y));
            placed.push(spot);
        }
    }
    out
}

fn overlaps(a: &Box2, b: &Box2) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// `image` (side `side` of `card`, `width` wide), with the overlay over
/// it when it's on.
#[allow(clippy::too_many_arguments)] // The image, the card it shows, and GPUI's window and context.
pub fn wrap(
    image: AnyElement,
    card: &Card,
    side: usize,
    card_path: &Path,
    root: &Path,
    width: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(overlay) = cx.try_global::<LayoutOverlay>().filter(|overlay| overlay.on) else {
        return image;
    };
    let opacity = overlay.opacity;
    let (_, _, width) = crate::card_image::pixel_size(width, window.scale_factor());
    let height = crate::card_image::height_for(width);
    let template = Template::for_set(root);
    let face = card.face(card_render::drawn_face(card, side)).unwrap_or_else(|| card.clone());
    let layout = template.layout_for(&face);
    let scale = f32::from(width) / layout.width as f32;
    let reference = card_path
        .file_stem()
        .map(|stem| root.join("reference").join(stem).with_extension("png"))
        .filter(|path| path.is_file());
    const COLORS: [u32; 6] = [0xff3b30, 0x34c759, 0x0a84ff, 0xffcc00, 0xff2dff, 0x00e5ff];
    let named: Vec<(&str, Box2)> = boxes(layout)
        .into_iter()
        .map(|(name, b)| (name, Box2 { x: scale * b.x, y: scale * b.y, w: scale * b.w, h: scale * b.h }))
        .collect();
    let spots = place_labels(&named, f32::from(width), f32::from(height));
    let outlines = named.iter().enumerate().map(|(ix, &(_, b))| {
        let color = rgb(COLORS[ix % COLORS.len()]);
        div()
            .absolute()
            .left(px(b.x))
            .top(px(b.y))
            .w(px(b.w))
            .h(px(b.h))
            .border_1()
            .border_color(color)
            .when(spots[ix].is_none(), |el| el.group(SharedString::from(format!("overlay-box-{ix}"))))
    });
    // Labels after every outline, so none is drawn under another's box.
    let labels = named.iter().enumerate().map(|(ix, &(name, b))| {
        let color = rgb(COLORS[ix % COLORS.len()]);
        let (x, y) = spots[ix].unwrap_or((b.x, b.y));
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .px(px(2.))
            .bg(color)
            .text_color(rgb(0x000000))
            .text_size(px(9.))
            .line_height(px(LABEL_H))
            .whitespace_nowrap()
            .when(spots[ix].is_none(), |el| {
                el.invisible().group_hover(SharedString::from(format!("overlay-box-{ix}")), |style| style.visible())
            })
            .child(name)
    });
    let caption = match reference {
        Some(_) => format!("layout overlay · reference {:.0}% ({})", opacity * 100., crate::keys::label("alt-[ alt-]")),
        None => "layout overlay".to_string(),
    };
    div()
        .relative()
        .w(width)
        .h(height)
        .child(image)
        .when_some(reference, |el, path| {
            el.child(
                crate::live_image::file_img(path, cx)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(width)
                    .h(height)
                    .rounded(crate::card_image::corner_radius(width))
                    .opacity(opacity),
            )
        })
        .children(outlines)
        .children(labels)
        .child(div().absolute().bottom(px(-18.)).left_0().text_size(px(10.)).text_color(rgb(0xaaaaaa)).child(caption))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{LABEL_H, Layout, boxes, label_w, overlaps, place_labels};
    use card_render::layout::Box2;

    #[test]
    fn every_box_lies_on_the_card() {
        let layout = Layout::m15();
        for (name, b) in boxes(layout) {
            assert!(
                b.x >= 0. && b.y >= 0. && b.right() <= layout.width as f32 && b.bottom() <= layout.height as f32,
                "{name}: {b:?}"
            );
        }
    }

    #[test]
    fn labels_dont_overlap_at_100_percent() {
        let layout = Layout::m15();
        let scale = 360. / layout.width as f32;
        let named: Vec<(&str, Box2)> = boxes(layout)
            .into_iter()
            .map(|(name, b)| (name, Box2 { x: scale * b.x, y: scale * b.y, w: scale * b.w, h: scale * b.h }))
            .collect();
        let spots = place_labels(&named, 360., layout.height as f32 * scale);
        let labels: Vec<Box2> = named
            .iter()
            .zip(&spots)
            .filter_map(|((name, _), spot)| spot.map(|(x, y)| Box2 { x, y, w: label_w(name), h: LABEL_H }))
            .collect();
        assert!(labels.len() >= named.len() - 2, "{spots:?}");
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                assert!(!overlaps(a, b), "{a:?} {b:?}");
            }
        }
    }
}
