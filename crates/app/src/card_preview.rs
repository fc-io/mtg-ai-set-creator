//! Draws a card as a printed Magic card: a rounded border, the frame in the
//! card's colour, the title bar with its mana cost, the art, the type line
//! with the set symbol in the rarity's colour, the text box, the P/T or
//! loyalty box and the artist and collector line.
//!
//! Every size is a fraction of the card's width, so the card scales as a
//! whole; it keeps the real card's 63×88 proportions.

use std::path::Path;

use card::mana::{self, Piece};
use card::{Border, Card, Frame, Rarity, SetMeta};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::card_style::{self, Palette, hex, mana_symbol, palette};

/// Width : height of a card, 63 mm × 88 mm.
pub const ASPECT: f32 = 63. / 88.;
/// The card's corner radius, as a fraction of its width.
pub const CORNER_RADIUS: f32 = 0.048;
/// The card text's typeface: a book face close to MPlantin, and to
/// Beleren for the title and type line in bold. macOS has it.
pub(crate) const CARD_FONT: &str = "Palatino";

/// One rules-text paragraph, with its symbols inline. A planeswalker's
/// loyalty ability (`+2: …`) starts with its cost in a badge.
fn paragraph(text: &str, size: Pixels, italic: bool) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .line_height(size * 1.25)
        .text_size(size);
    if italic {
        row = row.italic();
    }
    let pieces = mana::pieces(text);
    if loyalty_cost(text).is_none() && pieces.iter().all(|p| matches!(p, Piece::Text(_))) {
        // Plain text wraps as text does, without the word-by-word layout.
        return row.child(div().w_full().child(text.to_string()));
    }
    let space = size * 0.27;
    let mut rest = text;
    if let Some((cost, after)) = loyalty_cost(text) {
        row = row.child(
            div()
                .mr(size * 0.4)
                .px(size * 0.3)
                .rounded(size * 0.2)
                .bg(hex(0x1c1c1c))
                .text_color(hex(0xffffff))
                .font_weight(FontWeight::BOLD)
                .child(cost.to_string()),
        );
        rest = after;
    }
    // Each word or symbol, and whether a space follows it. The space is a
    // right margin, so that a wrapped line starts flush left.
    let mut tokens: Vec<(Div, bool)> = Vec::new();
    for piece in mana::pieces(rest) {
        match piece {
            Piece::Symbol(symbol) => {
                tokens.push((mana_symbol(&symbol, size * 0.85).mx(size * 0.04), false));
            }
            Piece::Text(text) => {
                if text.starts_with(char::is_whitespace)
                    && let Some(last) = tokens.last_mut()
                {
                    last.1 = true;
                }
                let words: Vec<&str> = text.split_whitespace().collect();
                let trailing = text.ends_with(char::is_whitespace);
                for (ix, word) in words.iter().enumerate() {
                    let space_after = ix + 1 < words.len() || trailing;
                    tokens.push((div().child(word.to_string()), space_after));
                }
            }
        }
    }
    for (token, space_after) in tokens {
        row = row.child(token.when(space_after, |el| el.mr(space)));
    }
    row
}

/// `+2: Draw…` → (`+2`, `Draw…`).
fn loyalty_cost(text: &str) -> Option<(&str, &str)> {
    let (cost, rest) = text.split_once(':')?;
    let mut chars = cost.chars();
    let sign = chars.next()?;
    let digits: String = chars.collect();
    let is_cost = matches!(sign, '+' | '-' | '−' | '0'..='9')
        && digits.chars().all(|c| c.is_ascii_digit() || c == 'X')
        && cost.len() <= 5;
    is_cost.then(|| (cost, rest.trim_start()))
}

/// The text size, as a fraction of the card's width, at which the rules
/// and flavor text fit the text box: estimated from the lines each
/// paragraph wraps to, in a book face whose letters average about half
/// their size across.
fn fit_text_size(rules: &str, flavor: &str, has_stat_box: bool) -> f32 {
    let paragraphs: Vec<usize> = rules
        .lines()
        .chain(flavor.lines())
        .map(|line| line.trim().chars().count())
        .filter(|len| *len > 0)
        .collect();
    let room = if has_stat_box { 0.26 } else { 0.3 };
    let mut size: f32 = 0.045;
    while size > 0.024 {
        let per_line = (0.8 / (size * 0.48)).floor().max(1.);
        let lines: f32 = paragraphs
            .iter()
            .map(|len| (*len as f32 / per_line).ceil())
            .sum();
        let gaps = paragraphs.len().saturating_sub(1) as f32 * 0.35 + if flavor.is_empty() { 0. } else { 0.4 };
        if (lines * 1.25 + gaps) * size <= room {
            break;
        }
        size *= 0.94;
    }
    size
}

/// How wide `text` is in the card's bold face at `size`, measured from its
/// glyphs' advances.
fn bold_width(text: &str, size: Pixels, cx: &App) -> Pixels {
    let system = cx.text_system();
    let font_id = system.resolve_font(&font(CARD_FONT).bold());
    text.chars().fold(px(0.), |width, ch| {
        width
            + system
                .advance(font_id, size, ch)
                .map(|advance| advance.width)
                .unwrap_or(size * 0.6)
    })
}

/// `base`, made smaller if `text` would be wider than `room` in bold, as
/// the rules text shrinks to fit its box.
fn fit_line(text: &str, base: Pixels, room: Pixels, cx: &App) -> Pixels {
    // A little slack for kerning and rounding.
    let width = bold_width(text, base, cx) * 1.04;
    if width > room && width > px(0.) {
        (base * (room / width)).max(base * 0.45)
    } else {
        base
    }
}

/// A bar of the frame: the title bar or the type line.
fn bar(palette: &Palette, w: Pixels) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(w * 0.082)
        .px(w * 0.025)
        .mx(w * 0.004)
        .rounded(w * 0.018)
        .bg(linear_gradient(
            180.,
            linear_color_stop(hex(palette.bar), 0.),
            linear_color_stop(hex(palette.bar).blend(hsla(0., 0., 0., 0.08)), 1.),
        ))
        .border(w * 0.004)
        .border_color(hsla(0., 0., 0., 0.75))
        .shadow({
            let mut shadows = card_style::bevel(w * 0.003, 0.8);
            shadows.push(BoxShadow {
                color: hsla(0., 0., 0., 0.5),
                offset: point(px(0.), w * 0.004),
                blur_radius: w * 0.006,
                spread_radius: px(0.),
                inset: false,
            });
            shadows
        })
        .text_color(hex(0x111111))
        .font_family(CARD_FONT)
}

/// The card, `w` wide and `w / ASPECT` tall. `root` is the project folder
/// that `art` is relative to; the set gives the set symbol when the card
/// has none. `cx` measures the title and type line, which shrink to fit.
pub fn render_card(card: &Card, set: &SetMeta, root: &Path, w: Pixels, cx: &App) -> Div {
    let frame = card.frame();
    let palette = palette(frame);
    let h = w / ASPECT;
    let borderless = card.border() == Border::Borderless;
    let border_fill: Background = match card.border() {
        Border::Black => hex(0x0d0d0d).into(),
        Border::White => hex(0xf4f4f4).into(),
        Border::Silver => linear_gradient(
            160.,
            linear_color_stop(hex(0xeceef0), 0.),
            linear_color_stop(hex(0x9ba1a7), 1.),
        ),
        Border::Borderless => hex(palette.frame.1).into(),
    };
    // Light borders have a thin black keyline around the frame.
    let keyline = matches!(card.border(), Border::White | Border::Silver);
    // The collector line sits on the frame: dark on the light frames.
    let footer_color = match frame {
        Frame::White | Frame::Colorless => hex(0x222222),
        _ => hex(0xf0f0f0),
    };
    let border = if borderless { px(0.) } else { w * 0.042 };
    // The width inside a bar: the card less its border and the bar's
    // margins and padding.
    let bar_room = w - border * 2. - w * (0.004 + 0.025) * 2.;

    let is_legendary = card
        .type_line
        .as_deref()
        .is_some_and(|types| types.to_ascii_lowercase().contains("legendary"));

    // Title bar: name and mana cost.
    let cost = mana::symbols(card.mana_cost.as_deref().unwrap_or(""));
    let cost_width = w * 0.056 * cost.len() as f32;
    let title = bar(&palette, w)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(fit_line(&card.name, w * 0.054, bar_room - cost_width - w * 0.01, cx))
                .font_weight(FontWeight::BOLD)
                .child(card.name.clone()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_none()
                .gap(w * 0.006)
                .children(cost.iter().map(|symbol| mana_symbol(symbol, w * 0.05))),
        );

    // Art box.
    // Borderless art runs to the card's sides.
    let art = div()
        .when(!borderless, |el| el.mx(w * 0.022).border(w * 0.004))
        .when(borderless, |el| el.border_y(w * 0.004))
        .h(if borderless { w * 0.68 } else { w * 0.64 })
        .flex_none()
        .border_color(hsla(0., 0., 0., 0.8))
        .bg(hex(0x222222))
        .overflow_hidden()
        .child(match card.art.as_deref() {
            Some(art) if root.join(art).exists() => crate::live_image::file_img(root.join(art), cx)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            _ => card_style::art_placeholder(frame, card.art_prompt.as_deref(), w)
                .into_any_element(),
        });

    // Type line and set symbol.
    let symbol_text = card
        .set_symbol
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| set.code.clone());
    let symbol_width = bold_width(&symbol_text, w * 0.03, cx) + w * (0.024 + 0.006);
    let type_line = bar(&palette, w)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(fit_line(
                    card.type_line.as_deref().unwrap_or(""),
                    w * 0.046,
                    bar_room - symbol_width - w * 0.015,
                    cx,
                ))
                .font_weight(FontWeight::BOLD)
                .child(card.type_line.clone().unwrap_or_default()),
        )
        .child(card_style::set_symbol(symbol_text, card.rarity(), w));

    // Text box: rules, then flavor in italics, shrinking for long text.
    let rules = card.rules_text.clone().unwrap_or_default();
    let flavor = card.flavor_text.clone().unwrap_or_default();
    let has_stat_box = card.loyalty.is_some() || card.has_power_toughness();
    let text_size = fit_text_size(&rules, &flavor, has_stat_box) * w;
    let mut text_box = div()
        .flex_1()
        .min_h_0()
        .mx(w * 0.022)
        .px(w * 0.03)
        .py(w * 0.02)
        .flex()
        .flex_col()
        .gap(text_size * 0.35)
        .bg(hex(palette.text_box))
        .border(w * 0.004)
        .border_color(hsla(0., 0., 0., 0.6))
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.18),
            offset: point(px(0.), px(0.)),
            blur_radius: w * 0.02,
            spread_radius: px(0.),
            inset: true,
        }])
        .overflow_hidden()
        .when(has_stat_box, |el| el.pb(w * 0.045))
        .font_family(CARD_FONT)
        .text_color(hex(0x111111));
    let only_reminder = rules.trim().starts_with('(') && flavor.is_empty();
    if only_reminder || (rules.lines().count() == 1 && rules.len() < 30 && flavor.is_empty()) {
        // Short text sits in the middle, as on basic lands and vanilla cards.
        text_box = text_box.justify_center();
    }
    for line in rules.lines().filter(|line| !line.trim().is_empty()) {
        let italic = line.trim_start().starts_with('(');
        text_box = text_box.child(paragraph(line.trim(), text_size, italic));
    }
    if !flavor.is_empty() {
        if !rules.is_empty() {
            text_box = text_box.child(
                div()
                    .mx(w * 0.05)
                    .h(px(1.))
                    .flex_none()
                    .bg(hsla(0., 0., 0., 0.35)),
            );
        }
        for line in flavor.lines().filter(|line| !line.trim().is_empty()) {
            text_box = text_box.child(paragraph(line.trim(), text_size, true));
        }
    }

    // Footer: artist and collector number, and the P/T or loyalty box.
    // Empty parts (no collector number, no set code) are left out.
    let rarity = match card.rarity() {
        Rarity::Common => "C",
        Rarity::Uncommon => "U",
        Rarity::Rare => "R",
        Rarity::Mythic => "M",
        Rarity::Special => "S",
    };
    let collector = [
        card.collector_number.as_deref().unwrap_or("").trim(),
        set.code.trim(),
        rarity,
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let footer = div()
        .h(w * 0.075)
        .px(w * 0.03)
        .flex()
        .flex_col()
        .justify_center()
        .text_size(w * 0.025)
        .line_height(w * 0.03)
        .text_color(footer_color)
        .child(collector)
        .when_some(card.artist.clone(), |el, artist| {
            el.child(format!("Illus. {artist}"))
        });

    let stat_box = if let Some(loyalty) = card.loyalty.clone() {
        Some(
            div()
                .w(w * 0.13)
                .h(w * 0.1)
                .rounded_b(w * 0.05)
                .rounded_t(w * 0.012)
                .bg(hex(0x1a1a1a))
                .border(w * 0.005)
                .border_color(hex(0xc8c8c8))
                .text_color(hex(0xffffff))
                .child(loyalty),
        )
    } else if card.has_power_toughness() {
        Some(
            div()
                .w(w * 0.19)
                .h(w * 0.08)
                .rounded(w * 0.018)
                .bg(hex(palette.bar))
                .border(w * 0.005)
                .border_color(hex(0x111111))
                .text_color(hex(0x111111))
                .child(format!(
                    "{}/{}",
                    card.power.clone().unwrap_or_default(),
                    card.toughness.clone().unwrap_or_default()
                )),
        )
    } else {
        None
    };
    let stat_box = stat_box.map(|el| {
        div()
            .absolute()
            .right(border + w * 0.03)
            .bottom(border + w * 0.035)
            .child(
                el.flex()
                    .items_center()
                    .justify_center()
                    .font_family(CARD_FONT)
                    .font_weight(FontWeight::BOLD)
                    .text_size(w * 0.055),
            )
    });

    let inner_radius = if borderless { w * CORNER_RADIUS } else { w * 0.022 };
    let inner = div()
        .size_full()
        .flex()
        .flex_col()
        .gap(w * 0.012)
        .pt(if borderless { w * 0.04 } else { w * 0.022 })
        .relative()
        .rounded(inner_radius)
        .when(keyline, |el| el.border(w * 0.003).border_color(hex(0x111111)))
        .bg(linear_gradient(
            160.,
            linear_color_stop(hex(palette.frame.0), 0.),
            linear_color_stop(hex(palette.frame.1), 1.),
        ))
        .when_some(card_style::frame_texture(frame), |el, texture| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(inner_radius)
                    .overflow_hidden()
                    .child(img(texture).size_full().object_fit(ObjectFit::Fill)),
            )
        })
        .child(
            // The frame's bevel, over the texture.
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(inner_radius)
                .shadow(card_style::bevel(w * 0.005, 1.)),
        )
        .when(is_legendary, |el| {
            el.child(card_style::legendary_crown(
                frame,
                w,
                if borderless { w * 0.04 } else { w * 0.022 },
            ))
        })
        .child(title)
        .child(art)
        .child(type_line)
        .child(text_box)
        .child(footer);

    div()
        .relative()
        .flex_none()
        .w(w)
        .h(h)
        .p(border)
        .rounded(w * CORNER_RADIUS)
        .bg(border_fill)
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.55),
            offset: point(px(0.), w * 0.02),
            blur_radius: w * 0.06,
            spread_radius: px(0.),
            inset: false,
        }])
        .child(inner)
        .children(stat_box)
}

#[cfg(test)]
mod tests {
    use super::loyalty_cost;

    #[test]
    fn finds_loyalty_costs() {
        assert_eq!(loyalty_cost("+2: Look."), Some(("+2", "Look.")));
        assert_eq!(loyalty_cost("−12: Exile."), Some(("−12", "Exile.")));
        assert_eq!(loyalty_cost("0: Draw."), Some(("0", "Draw.")));
        assert_eq!(loyalty_cost("Flying"), None);
        assert_eq!(loyalty_cost("Whenever you draw: x"), None);
    }
}
