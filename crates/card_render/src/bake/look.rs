//! The colours of the procedural frames the default template was baked
//! from: one `Look` per frame (the marble, pinline, plates, edges and
//! parchment).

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
}

impl Look {
    /// The look of a one-coloured (or colourless) frame.
    pub fn of(frame: Frame) -> Look {
        let (stone, pinline, plate, edge, panel) = match frame {
            Frame::White => (
                (0xf2eedf, 0xc9c0a1, 0xfffcf2),
                0xb4a782,
                (0xfbf8ee, 0xdcd3b9),
                0x6f6550,
                0xf6f0de,
            ),
            Frame::Blue => (
                (0x2f86cc, 0x0b4580, 0x86bfec),
                0x7cb9e6,
                (0xd8e7f3, 0x95bbd8),
                0x123a5e,
                0xdfeaf4,
            ),
            Frame::Black => (
                (0x4d4745, 0x110f10, 0x857c79),
                0x9c938e,
                (0xd8d2cd, 0x9b928c),
                0x0d0b0b,
                0xdad5d1,
            ),
            Frame::Red => (
                (0xe56c3d, 0x962811, 0xf8ad87),
                0xf3a37c,
                (0xf7dbcc, 0xdc9b7f),
                0x5e1d0c,
                0xf4e0d5,
            ),
            Frame::Green => (
                (0x3f8f53, 0x113f22, 0x8ac795),
                0x86c290,
                (0xd7e8d0, 0x94bd8b),
                0x173b22,
                0xdfeada,
            ),
            Frame::Multicolor => (
                (0xe9c86e, 0x9c7322, 0xfdeeb6),
                0xf4dd90,
                (0xf9edc2, 0xd6b263),
                0x5e4613,
                0xf6edd2,
            ),
            Frame::Artifact => (
                (0xb4c0c9, 0x5f6d78, 0xe3eaef),
                0xd3dde4,
                (0xe6ebef, 0xa8b4be),
                0x36404a,
                0xe1e7eb,
            ),
            Frame::Colorless => (
                (0xdedede, 0x9f9f9f, 0xf6f6f6),
                0xeeeeee,
                (0xf2f2f2, 0xc3c3c3),
                0x505050,
                0xeeeeee,
            ),
            Frame::Land => (
                (0xae9068, 0x58412a, 0xd8c09b),
                0xd8c39c,
                (0xeee3cf, 0xc2a881),
                0x3d2c1b,
                0xece3d1,
            ),
        };
        Look {
            stone,
            pinline,
            plate,
            edge,
            panel,
        }
    }
}
