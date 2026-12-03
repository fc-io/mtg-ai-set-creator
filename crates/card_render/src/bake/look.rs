//! The colours of the procedural frames the default template was baked
//! from: one `Look` per frame (the marble, pinline, plates, edges,
//! parchment, the P/T box and a leveler's band tint).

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
    /// A leveler's darkest level band: the text box's colour times this
    /// (each channel over 255), as printed level up cards shade it toward
    /// the frame's colour.
    pub band: u32,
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
        // Measured on printed M15 levelers (white, blue, green) and Rise
        // of the Eldrazi's (black, red); the others from their frames.
        let band = match frame {
            Frame::White => 0xe3d6c2,
            Frame::Blue => 0xc2dbe8,
            Frame::Black => 0xc2bdb8,
            Frame::Red => 0xebc2a8,
            Frame::Green => 0xc7d9c7,
            Frame::Multicolor => 0xedd9ad,
            Frame::Artifact => 0xd0d8de,
            Frame::Colorless => 0xdbdbdb,
            Frame::Land => 0xe0d1bd,
        };
        Look { stone, pinline, plate, edge, panel, pt: pt(frame), band }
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
    fn times_scales_each_channel() {
        assert_eq!(times(0x808080, [0.5, 1., 2.]), 0x4080ff);
        assert_eq!(Look::of(Frame::Blue).pt_face(), times(0xdfeaf4, [0.736, 0.848, 0.900]));
    }
}
