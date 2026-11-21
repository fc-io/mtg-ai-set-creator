//! The printed look of a card's parts, drawn by [`crate::card_preview`]:
//! frame colours and textures, bevels, mana symbols, the set symbol in its
//! rarity's colours, the legendary crown and the art placeholder.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use card::mana::{ManaColor, Symbol, SymbolKind};
use card::{Frame, Rarity, texture};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The colours of a frame: the frame itself (light and dark, for its
/// gradient), the title and type bars, and the text box.
pub struct Palette {
    pub frame: (u32, u32),
    pub bar: u32,
    pub text_box: u32,
}

pub fn palette(frame: Frame) -> Palette {
    let (bar, text_box) = match frame {
        Frame::White => (0xf4f1e6, 0xfaf8f1),
        Frame::Blue => (0xc4d9ea, 0xdce8f1),
        Frame::Black => (0xc8c0bb, 0xdcd6d2),
        Frame::Red => (0xf0cdb9, 0xf5e3d8),
        Frame::Green => (0xc5d8bf, 0xdde9d7),
        Frame::Multicolor => (0xf3e4b2, 0xf7efd5),
        Frame::Colorless => (0xe3e5e7, 0xf0f1f2),
        Frame::Artifact => (0xd9d3cc, 0xe9e5e0),
        Frame::Land => (0xe4d6bd, 0xefe6d6),
    };
    Palette {
        frame: texture::frame_colors(frame),
        bar,
        text_box,
    }
}

pub fn hex(rgb: u32) -> Hsla {
    rgba(rgb << 8 | 0xff).into()
}

/// `hex` with an alpha.
fn hexa(rgb: u32, alpha: f32) -> Hsla {
    let mut color = hex(rgb);
    color.a = alpha;
    color
}

/// The PNG of a frame's texture, drawn once into a cache folder.
pub fn frame_texture(frame: Frame) -> Option<PathBuf> {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| std::env::temp_dir().join("mtg-ai-set-creator"));
    texture::cached_texture(dir, frame).ok()
}

/// A thin bevel: a light edge at the top left and a dark one at the
/// bottom right, inside the element, as the frame's printed relief.
pub fn bevel(depth: Pixels, strength: f32) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0., 0., 1., 0.45 * strength),
            offset: point(depth, depth),
            blur_radius: depth,
            spread_radius: px(0.),
            inset: true,
        },
        BoxShadow {
            color: hsla(0., 0., 0., 0.5 * strength),
            offset: point(-depth, -depth),
            blur_radius: depth,
            spread_radius: px(0.),
            inset: true,
        },
    ]
}

/// The fill of a mana symbol of one colour, as printed.
fn mana_fill(color: ManaColor) -> u32 {
    match color {
        ManaColor::White => 0xfbf7d8,
        ManaColor::Blue => 0xaad8f2,
        ManaColor::Black => 0xcbc2bf,
        ManaColor::Red => 0xf4a587,
        ManaColor::Green => 0x9bd3ae,
    }
}

/// The fill of generic, `{X}`, `{C}`, tap and other symbols.
const GREY: u32 = 0xcac5c0;

/// A mana symbol `size` across: a circle in its colour with its number,
/// letter or glyph and a drop shadow, as printed. Hybrids are split
/// diagonally with a half for each; Phyrexian symbols carry the Φ;
/// `{C}` a diamond and `{S}` a snowflake.
pub fn mana_symbol(symbol: &Symbol, size: Pixels) -> Div {
    let circle = div()
        .relative()
        .flex_none()
        .size(size)
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .text_color(hex(0x111111))
        .text_size(size * 0.72)
        .font_weight(FontWeight::BOLD)
        .not_italic()
        .line_height(size)
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.85),
            offset: point(px(-0.6) * (size / px(10.)), size * 0.08),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: false,
        }]);
    // A half's label, in its corner of a split symbol.
    let corner = |label: String, top_left: bool| {
        let el = div()
            .absolute()
            .size(size * 0.55)
            .flex()
            .items_center()
            .justify_center()
            .text_size(size * 0.42)
            .line_height(size * 0.55)
            .child(label);
        if top_left {
            el.top(size * 0.04).left(size * 0.06)
        } else {
            el.bottom(size * 0.04).right(size * 0.06)
        }
    };
    let split = |a: u32, b: u32| {
        linear_gradient(
            135.,
            linear_color_stop(hex(a), 0.5),
            linear_color_stop(hex(b), 0.5),
        )
    };
    match symbol.kind() {
        SymbolKind::Color(color) => circle
            .bg(hex(mana_fill(color)))
            .child(color.letter().to_string()),
        SymbolKind::Hybrid(a, b) => circle
            .bg(split(mana_fill(a), mana_fill(b)))
            .child(corner(a.letter().to_string(), true))
            .child(corner(b.letter().to_string(), false)),
        SymbolKind::TwoHybrid(color) => circle
            .bg(split(GREY, mana_fill(color)))
            .child(corner("2".into(), true))
            .child(corner(color.letter().to_string(), false)),
        SymbolKind::Phyrexian(color) => circle
            .bg(hex(mana_fill(color)))
            .text_size(size * 0.8)
            .child("Φ"),
        SymbolKind::PhyrexianHybrid(a, b) => circle
            .bg(split(mana_fill(a), mana_fill(b)))
            .text_size(size * 0.8)
            .child("Φ"),
        SymbolKind::Colorless => circle.bg(hex(GREY)).text_size(size * 0.78).child("◇"),
        SymbolKind::Snow => circle.bg(hex(GREY)).text_size(size * 0.75).child("❄"),
        SymbolKind::Tap => circle.bg(hex(GREY)).child("T"),
        SymbolKind::Untap => circle.bg(hex(0x1a1a1a)).text_color(hex(0xffffff)).child("Q"),
        SymbolKind::Energy => circle.bg(hex(0x1a1a1a)).text_color(hex(0xf0c040)).child("ϟ"),
        SymbolKind::Generic(n) => circle
            .bg(hex(GREY))
            .when(n >= 10, |el| el.text_size(size * 0.58))
            .child(n.to_string()),
        SymbolKind::Variable(letter) => circle.bg(hex(GREY)).child(letter.to_string()),
        SymbolKind::Other => circle
            .bg(hex(GREY))
            .text_size(size * 0.5)
            .child(symbol.0.clone()),
    }
}

/// The set symbol's fill for a rarity: black for common, silver for
/// uncommon, gold for rare, orange-red for mythic, as gradients that catch
/// the light at the top.
fn rarity_fill(rarity: Rarity) -> (u32, u32) {
    match rarity {
        Rarity::Common => (0x2a2a2a, 0x0a0a0a),
        Rarity::Uncommon => (0xe4eef3, 0x7f949f),
        Rarity::Rare => (0xf3dd95, 0xa47e2c),
        Rarity::Mythic => (0xf7a14a, 0xc22e18),
        Rarity::Special => (0xc7a0e6, 0x6a3a91),
    }
}

/// The set symbol: its text on a gem in the rarity's colours, outlined in
/// black (in white for common, which is black itself).
pub fn set_symbol(text: String, rarity: Rarity, w: Pixels) -> Div {
    let (light, dark) = rarity_fill(rarity);
    let common = rarity == Rarity::Common;
    div()
        .flex_none()
        .px(w * 0.012)
        .rounded(w * 0.012)
        .bg(linear_gradient(
            180.,
            linear_color_stop(hex(light), 0.),
            linear_color_stop(hex(dark), 1.),
        ))
        .border(w * 0.003)
        .border_color(if common { hex(0xd8d8d8) } else { hex(0x000000) })
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.6),
            offset: point(px(0.), w * 0.003),
            blur_radius: w * 0.004,
            spread_radius: px(0.),
            inset: false,
        }])
        .text_color(if common { hex(0xffffff) } else { hex(0x111111) })
        .text_size(w * 0.03)
        .font_weight(FontWeight::BOLD)
        .child(text)
}

/// The legendary crown: a crescent arc rising from behind the title bar
/// into the border, in the frame's colours, with a filigree line along it
/// and a curl at each end. `w` is the frame's width; `top` is where the
/// title bar starts, below the frame's top.
pub fn legendary_crown(frame: Frame, w: Pixels, top: Pixels) -> impl IntoElement {
    let (light, dark) = texture::frame_colors(frame);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let x = |f: f32| bounds.origin.x + bounds.size.width * f;
            let y = |dy: Pixels| bounds.origin.y + top + dy;
            let feet = (0.16, 0.84);
            // The crescent: its outer edge peaks in the border, its inner
            // edge hides behind the title bar.
            let crescent = |mut band: PathBuilder| {
            band.move_to(point(x(feet.0), y(w * 0.012)));
            band.cubic_bezier_to(
                point(x(0.5), y(-w * 0.052)),
                point(x(0.28), y(-w * 0.01)),
                point(x(0.38), y(-w * 0.052)),
            );
            band.cubic_bezier_to(
                point(x(feet.1), y(w * 0.012)),
                point(x(0.62), y(-w * 0.052)),
                point(x(0.72), y(-w * 0.01)),
            );
            band.cubic_bezier_to(
                point(x(0.5), y(w * 0.004)),
                point(x(0.68), y(w * 0.004)),
                point(x(0.6), y(w * 0.004)),
            );
            band.cubic_bezier_to(
                point(x(feet.0), y(w * 0.012)),
                point(x(0.4), y(w * 0.004)),
                point(x(0.32), y(w * 0.004)),
            );
            band.close();
            band
            };
            if let Ok(path) = crescent(PathBuilder::fill()).build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        180.,
                        linear_color_stop(hex(light), 0.),
                        linear_color_stop(hex(dark), 1.),
                    ),
                );
            }
            if let Ok(path) = crescent(PathBuilder::stroke(w * 0.003)).build() {
                window.paint_path(path, hexa(0x000000, 0.75));
            }
            // The filigree: a fine light line inside the band, curling
            // in at both ends.
            let mut filigree = PathBuilder::stroke(w * 0.002);
            filigree.move_to(point(x(0.25), y(-w * 0.004)));
            filigree.cubic_bezier_to(
                point(x(0.21), y(w * 0.002)),
                point(x(0.23), y(-w * 0.012)),
                point(x(0.2), y(-w * 0.008)),
            );
            filigree.move_to(point(x(0.25), y(-w * 0.004)));
            filigree.cubic_bezier_to(
                point(x(0.5), y(-w * 0.036)),
                point(x(0.34), y(-w * 0.03)),
                point(x(0.42), y(-w * 0.036)),
            );
            filigree.cubic_bezier_to(
                point(x(0.75), y(-w * 0.004)),
                point(x(0.58), y(-w * 0.036)),
                point(x(0.66), y(-w * 0.03)),
            );
            filigree.cubic_bezier_to(
                point(x(0.79), y(w * 0.002)),
                point(x(0.77), y(-w * 0.012)),
                point(x(0.8), y(-w * 0.008)),
            );
            if let Ok(path) = filigree.build() {
                window.paint_path(path, hexa(0xffffff, 0.55));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// What the art box shows without art: a gradient in the frame's colours
/// with the art prompt in small italics.
pub fn art_placeholder(frame: Frame, prompt: Option<&str>, w: Pixels) -> Div {
    let (light, dark) = texture::frame_colors(frame);
    let text_color = match frame {
        Frame::White | Frame::Colorless | Frame::Multicolor | Frame::Land => hexa(0x1a1a1a, 0.8),
        _ => hexa(0xffffff, 0.85),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(w * 0.012)
        .p(w * 0.06)
        .bg(linear_gradient(
            150.,
            linear_color_stop(hex(light), 0.),
            linear_color_stop(hex(dark), 1.),
        ))
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.45),
            offset: point(px(0.), px(0.)),
            blur_radius: w * 0.08,
            spread_radius: px(0.),
            inset: true,
        }])
        .text_color(text_color)
        .font_family(crate::card_preview::CARD_FONT)
        .child(
            div()
                .text_size(w * 0.026)
                .font_weight(FontWeight::BOLD)
                .not_italic()
                .opacity(0.7)
                .child("NO ART YET"),
        )
        .when_some(prompt.filter(|p| !p.trim().is_empty()), |el, prompt| {
            el.child(
                div()
                    .text_size(w * 0.03)
                    .line_height(w * 0.04)
                    .italic()
                    .text_center()
                    .child(prompt.trim().to_string()),
            )
        })
}

/// A foil's shimmer over a card `w` wide: a rainbow tint whose hues drift
/// and a band of light sweeping across, repeating every few seconds.
pub fn foil_overlay(w: Pixels) -> impl IntoElement {
    let band = w * 0.4;
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(w * 0.048)
        .overflow_hidden()
        .with_animation(
            "foil-shimmer",
            Animation::new(Duration::from_millis(4200)).repeat(),
            move |el, t| {
                let hue = |offset: f32| (t + offset).fract();
                let half = |from: f32, to: f32| {
                    div().h_full().w(band / 2.).bg(linear_gradient(
                        90.,
                        linear_color_stop(hsla(0., 0., 1., from), 0.),
                        linear_color_stop(hsla(0., 0., 1., to), 1.),
                    ))
                };
                el.bg(linear_gradient(
                    125.,
                    linear_color_stop(hsla(hue(0.), 0.85, 0.7, 0.11), 0.),
                    linear_color_stop(hsla(hue(0.45), 0.85, 0.65, 0.11), 1.),
                ))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .left(-band + (w + band * 2.) * t)
                        .flex()
                        .flex_row()
                        .child(half(0., 0.3))
                        .child(half(0.3, 0.)),
                )
            },
        )
}
