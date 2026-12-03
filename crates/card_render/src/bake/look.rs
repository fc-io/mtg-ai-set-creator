//! The colours of the procedural frames the default template was baked
//! from: one `Look` per frame (the marble, pinline, plates, edges,
//! parchment, the P/T box and a leveler's band shading).

use card::Frame;

/// One frame's colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The frame body's marble: light, dark and the veins.
    pub stone: (u32, u32, u32),
    /// The thin coloured line round the plates, the art and the text box.
    pub pinline: u32,
    /// The title and type plates, top and bottom of their gradient.
    pub plate: (u32, u32),
    /// Dark outlines of plates and boxes.
    pub edge: u32,
    /// The text box's parchment.
    pub panel: u32,
    /// The P/T box's face (and a leveler's badge): the parchment times
    /// this, per channel.
    pub pt: [f32; 3],
    /// A leveler's darkest level band: the parchment times this.
    pub band: [f32; 3],
    /// The P/T box and badge on a leveler's darkest band: their face
    /// times this.
    pub band_pt: [f32; 3],
}

/// The P/T box's face over the text box, measured on printed M15 cards
/// (the median colour of each, on Scryfall's scans; docs/templates.md,
/// "The P/T box and level badge"): white, blue and green over 7 to 9
/// cards each, black and red over 2, gold over 3, artifact over 2 and
/// land over 2. Colourless (the Eldrazi frame) has no clean sample: it is
/// neutral at the artifact's lightness.
fn pt(frame: Frame) -> [f32; 3] {
    match frame {
        Frame::White => [0.966, 0.932, 0.893],
        Frame::Blue => [0.736, 0.848, 0.900],
        Frame::Black => [0.812, 0.782, 0.784],
        Frame::Red => [0.969, 0.881, 0.845],
        Frame::Green => [0.893, 0.909, 0.905],
        Frame::Multicolor => [0.839, 0.759, 0.527],
        Frame::Artifact => [0.896, 0.910, 0.922],
        Frame::Colorless => [0.907, 0.907, 0.907],
        Frame::Land => [1.015, 0.970, 1.014],
    }
}

/// Luminance of a colour ratio.
fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

/// A leveler's darkest band over the text box. White, blue and green are
/// measured on the printed M15 levelers (3, 2 and 3 cards). Only Rise of
/// the Eldrazi's old frame has black and red ones; M15 kept each colour's
/// Rise of the Eldrazi darkness (luminance 0.85, 0.83, 0.81 against
/// 0.87, 0.83, 0.76) and moved its hue as far as the colour's P/T box
/// moved between the frames, which predicts M15 blue and green to 0.02.
/// Black and red are made that way from their Rise of the Eldrazi bands
/// (0.806 0.749 0.713 and 0.926 0.725 0.601) and P/T boxes. The frames
/// with no leveler at all take the five's mean darkness (0.80) in the hue
/// of their own P/T box, as black's band, whose hue didn't move, has.
fn band(frame: Frame) -> [f32; 3] {
    match frame {
        Frame::White => [0.897, 0.836, 0.764],
        Frame::Blue => [0.755, 0.853, 0.904],
        Frame::Green => [0.773, 0.831, 0.767],
        Frame::Black => [0.783, 0.754, 0.755],
        Frame::Red => [0.930, 0.720, 0.613],
        other => {
            let pt = pt(other);
            let k = 0.803 / luma(pt);
            pt.map(|c| c * k)
        }
    }
}

/// How a leveler's darkest band darkens its P/T box and badge. Measured:
/// white and green take the band's own shading (0.880 0.830 0.794 and
/// 0.770 0.833 0.774 against their bands above); blue's go darker. The
/// others take their band's.
fn band_pt(frame: Frame) -> [f32; 3] {
    match frame {
        Frame::White => [0.880, 0.830, 0.794],
        Frame::Blue => [0.624, 0.811, 0.875],
        Frame::Green => [0.770, 0.833, 0.774],
        other => band(other),
    }
}

impl Look {
    /// The look of a one-coloured (or colourless) frame.
    pub fn of(frame: Frame) -> Look {
        let (stone, pinline, plate, edge, panel) = match frame {
            Frame::White => ((0xf2eedf, 0xc9c0a1, 0xfffcf2), 0xb4a782, (0xfbf8ee, 0xdcd3b9), 0x6f6550, 0xf6f0de),
            Frame::Blue => ((0x2f86cc, 0x0b4580, 0x86bfec), 0x7cb9e6, (0xd8e7f3, 0x95bbd8), 0x123a5e, 0xdfeaf4),
            Frame::Black => ((0x4d4745, 0x110f10, 0x857c79), 0x9c938e, (0xd8d2cd, 0x9b928c), 0x0d0b0b, 0xdad5d1),
            Frame::Red => ((0xe56c3d, 0x962811, 0xf8ad87), 0xf3a37c, (0xf7dbcc, 0xdc9b7f), 0x5e1d0c, 0xf4e0d5),
            Frame::Green => ((0x3f8f53, 0x113f22, 0x8ac795), 0x86c290, (0xd7e8d0, 0x94bd8b), 0x173b22, 0xdfeada),
            Frame::Multicolor => ((0xe9c86e, 0x9c7322, 0xfdeeb6), 0xf4dd90, (0xf9edc2, 0xd6b263), 0x5e4613, 0xf6edd2),
            Frame::Artifact => ((0xb4c0c9, 0x5f6d78, 0xe3eaef), 0xd3dde4, (0xe6ebef, 0xa8b4be), 0x36404a, 0xe1e7eb),
            Frame::Colorless => ((0xdedede, 0x9f9f9f, 0xf6f6f6), 0xeeeeee, (0xf2f2f2, 0xc3c3c3), 0x505050, 0xeeeeee),
            Frame::Land => ((0xae9068, 0x58412a, 0xd8c09b), 0xd8c39c, (0xeee3cf, 0xc2a881), 0x3d2c1b, 0xece3d1),
        };
        Look { stone, pinline, plate, edge, panel, pt: pt(frame), band: band(frame), band_pt: band_pt(frame) }
    }

    /// The P/T box's face colour.
    pub fn pt_face(&self) -> u32 {
        times(self.panel, self.pt)
    }
}

/// `color` times `k` per channel, clamped.
pub fn times(color: u32, k: [f32; 3]) -> u32 {
    let channel = |shift: u32, k: f32| ((((color >> shift) & 0xff) as f32 * k).round().clamp(0., 255.) as u32) << shift;
    channel(16, k[0]) | channel(8, k[1]) | channel(0, k[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_bands_are_as_dark_as_the_printed_ones() {
        // The derived frames' darkest band has the printed levelers' mean
        // darkness, and keeps its P/T box's hue.
        for frame in [Frame::Multicolor, Frame::Artifact, Frame::Colorless, Frame::Land] {
            assert!((luma(band(frame)) - 0.803).abs() < 0.001, "{frame:?}");
        }
        // The measured and derived five are all within the printed range.
        for frame in [Frame::White, Frame::Blue, Frame::Black, Frame::Red, Frame::Green] {
            let l = luma(band(frame));
            assert!((0.75..0.86).contains(&l), "{frame:?}: {l}");
        }
        assert_eq!(times(0x808080, [0.5, 1., 2.]), 0x4080ff);
    }
}
