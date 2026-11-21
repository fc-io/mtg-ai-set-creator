//! The layout spec: where every part of a frame goes, in canonical pixels
//! (744 × 1039). Layouts are data, `layouts/<name>.toml`.

use std::sync::LazyLock;

use serde::Deserialize;

/// `[x, y, width, height]` in canonical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(from = "[f32; 4]")]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<[f32; 4]> for Box2 {
    fn from([x, y, w, h]: [f32; 4]) -> Self {
        Box2 { x, y, w, h }
    }
}

impl Box2 {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.
    }

    /// The box shrunk by `by` on every side.
    pub fn inset(&self, by: f32) -> Box2 {
        Box2 {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2. * by,
            h: self.h - 2. * by,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Layout {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub corner_radius: f32,
    pub frame: Box2,
    pub frame_radius: f32,
    pub title: Line,
    pub cost: Cost,
    pub art: Art,
    pub type_line: Line,
    pub set_symbol: SetSymbol,
    pub rules: Rules,
    pub pt: Pt,
    pub collector: Collector,
}

/// A one-line text on a plate: the title and the type line.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Line {
    pub plate: Box2,
    pub text: Box2,
    pub size: f32,
    pub min_size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Cost {
    /// Where the last symbol ends.
    pub right: f32,
    pub center_y: f32,
    pub diameter: f32,
    pub gap: f32,
    /// The drop shadow's offset.
    pub shadow: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Art {
    pub window: Box2,
    pub borderless: Box2,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SetSymbol {
    pub right: f32,
    pub center_y: f32,
    pub height: f32,
    pub max_width: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Rules {
    /// The light panel the text sits on.
    pub panel: Box2,
    pub text: Box2,
    pub padding: f32,
    pub size: f32,
    pub min_size: f32,
    /// Line height, in ems.
    pub line_height: f32,
    /// Space between paragraphs, in ems.
    pub paragraph_gap: f32,
    /// Space between the rules and the flavor text (with the rule in its
    /// middle), in ems.
    pub flavor_gap: f32,
    pub loyalty_indent: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pt {
    pub plate: Box2,
    pub text: Box2,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Collector {
    #[serde(rename = "box")]
    pub area: Box2,
    pub size: f32,
}

/// The M15 layout file's text, part of the render cache key.
pub const M15_TOML: &str = include_str!("../layouts/m15.toml");

static M15: LazyLock<Layout> =
    LazyLock::new(|| toml::from_str(M15_TOML).expect("layouts/m15.toml parses"));

impl Layout {
    /// The M15 regular frame.
    pub fn m15() -> &'static Layout {
        &M15
    }

    /// The layout file's text, for cache keys. M15 is the only one so far.
    pub fn source(&self) -> &'static str {
        M15_TOML
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m15_parses_and_fits_the_card() {
        let m15 = Layout::m15();
        assert_eq!((m15.width, m15.height), (744, 1039));
        assert!((m15.corner_radius - 0.05 * 744.).abs() < 0.01);
        for b in [
            m15.title.text,
            m15.art.window,
            m15.type_line.text,
            m15.rules.text,
            m15.pt.plate,
        ] {
            assert!(
                b.x >= 0. && b.right() <= 744. && b.bottom() <= 1039.,
                "{b:?}"
            );
        }
        // Top to bottom: title, art, type line, rules.
        assert!(m15.title.text.bottom() <= m15.art.window.y);
        assert!(m15.art.window.bottom() <= m15.type_line.text.y);
        assert!(m15.type_line.text.bottom() <= m15.rules.text.y);
    }
}
