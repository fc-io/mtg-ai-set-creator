//! The layout overlay, for tuning `card_render`'s layout by eye: the
//! boxes of `layouts/m15.toml`, outlined and named over the preview, and,
//! if `<set>/reference/<card>.png` exists (a scan of a real card, say),
//! that image over the card at an adjustable opacity (onion skin).
//! `MTG_DEBUG_OVERLAY=1` starts with it on; the hidden command "Toggle
//! layout overlay" (`⌥⌘⇧L`) switches it, `⌥[` / `⌥]` change the opacity.

use std::path::Path;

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
    let on = std::env::var("MTG_DEBUG_OVERLAY").is_ok_and(|value| value != "0" && !value.is_empty());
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

/// `image` (a card `width` wide), with the overlay over it when it's on.
pub fn wrap(
    image: AnyElement,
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
    let layout = Layout::m15();
    let scale = f32::from(width) / layout.width as f32;
    let reference = card_path
        .file_stem()
        .map(|stem| root.join("reference").join(stem).with_extension("png"))
        .filter(|path| path.is_file());
    const COLORS: [u32; 6] = [0xff3b30, 0x34c759, 0x0a84ff, 0xffcc00, 0xff2dff, 0x00e5ff];
    let outlines = boxes(layout).into_iter().enumerate().map(|(ix, (name, b))| {
        let color = rgb(COLORS[ix % COLORS.len()]);
        div()
            .absolute()
            .left(px(scale * b.x))
            .top(px(scale * b.y))
            .w(px(scale * b.w))
            .h(px(scale * b.h))
            .border_1()
            .border_color(color)
            .child(
                div()
                    .absolute()
                    .top(px(-1.))
                    .left(px(-1.))
                    .px(px(2.))
                    .bg(color)
                    .text_color(rgb(0x000000))
                    .text_size(px(9.))
                    .line_height(px(11.))
                    .whitespace_nowrap()
                    .child(name),
            )
    });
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
        .child(
            div()
                .absolute()
                .bottom(px(-18.))
                .left_0()
                .text_size(px(10.))
                .text_color(rgb(0xaaaaaa))
                .child(format!(
                    "layout overlay · reference {:.0}% (⌥[ ⌥])",
                    opacity * 100.
                )),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Layout, boxes};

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
}
