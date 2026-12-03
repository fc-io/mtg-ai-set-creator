//! The colours of the procedural frames the default template was baked
//! from: one `Look` per frame (the marble, pinline, plates, edges,
//! parchment, the P/T box and a leveler's band shading).

use card::{Frame, FrameEffect};

/// What the frame body is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// The marble of plain frames.
    Marble,
    /// A night sky with stars (a nyx frame).
    Nyx,
    /// The marble under drifts of frost (a snow frame).
    Snow,
    /// Grainy metal with long scratches (the artifact frame, as printed).
    Etched,
    /// Dark stone set with glossy black beads (the black frame, as
    /// printed).
    Beaded,
}

/// One frame's colours, measured on Scryfall's scans of printed M15
/// cards (docs/templates.md, "The default's colours").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub body: Body,
    /// The frame body's marble: its darkest tenth, middle and lightest
    /// tenth.
    pub stone: (u32, u32, u32),
    /// The size of the marble's features (1: about 100 canonical pixels).
    pub grain: f32,
    /// The coloured band round the plates, the art and the text box.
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
    /// A double-faced card's back (and a modal double-faced card's hint
    /// banner on the front): its plates, P/T box and text box.
    pub night_plate: u32,
    pub night_pt: u32,
    pub night_panel: u32,
}

/// A back face's plates, P/T box and text box, measured on Innistrad
/// Remastered's and March of the Machine's transform backs (white, blue,
/// black, red, green and gold, two cards each); the artifact, colourless
/// and land ones, which have no printed sample, take their frame's band
/// colour darkened as the others are. The text box is the front's about
/// 0.85 as light.
fn night(frame: Frame, panel: u32) -> (u32, u32, u32) {
    let k = |k: f32| times(panel, [k; 3]);
    match frame {
        Frame::White => (0xaaa293, 0xa29989, 0xd6d1c5),
        Frame::Blue => (0x0c83a8, 0x20739a, 0xaac5d8),
        Frame::Black => (0x575251, 0x575251, 0xa8a6a2),
        Frame::Red => (0xb3503b, 0xc65a3f, 0xd4b0a2),
        Frame::Green => (0x2e5d37, 0x486e4b, 0xa7b9ad),
        Frame::Multicolor => (0xaa8c35, 0xab8d32, k(0.85)),
        Frame::Artifact => (0x6d8494, 0x6d8494, k(0.85)),
        Frame::Colorless => (0x858585, 0x858585, k(0.85)),
        Frame::Land => (0x7a6450, 0x7a6450, k(0.85)),
    }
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
    /// The look of a one-coloured (or colourless) frame. The frame body,
    /// band, plate and text box colours are the median of six printed
    /// commons per colour (M19, DOM, M20, ELD, KLD, ZNR), the body's at
    /// its 10th, 50th and 90th percentile of lightness; gold's band and
    /// text box are a three-colour card's (Korvold, ELD), the land's a
    /// colourless land's (Reliquary Tower, M19). Moved since toward the
    /// audit's current printings (docs/templates.md): blue's body cyan as
    /// on Counterspell (FDC) and Delver of Secrets (INR), white's a little
    /// darker and yellower (Serra Angel, FDN), the artifact's bluer (Sol
    /// Ring, TRC), black's plates darker (Dark Ritual, MSC) and gold's
    /// plates less saturated (Niv-Mizzet, OTC).
    pub fn of(frame: Frame) -> Look {
        let (stone, grain, pinline, plate, panel) = match frame {
            Frame::White => ((0xcabf98, 0xd1c79e, 0xdcd3ae), 0.6, 0xe9ebe6, 0xf3f5f3, 0xf5f5f0),
            Frame::Blue => ((0x1678b4, 0x43b1e4, 0x69bce5), 0.5, 0x0a5cb4, 0xbfd4ea, 0xd7e3f1),
            Frame::Black => ((0x0e0e0e, 0x252927, 0x72827f), 0.25, 0x373631, 0xb8afb2, 0xe7e5e9),
            Frame::Red => ((0xa71b1b, 0xbc3e31, 0xe18f76), 0.15, 0xd93e2d, 0xeec8bb, 0xeeddd8),
            Frame::Green => ((0x39694a, 0x5f8568, 0x95ad9a), 0.2, 0x1f6a43, 0xc2d0cd, 0xd5e1df),
            Frame::Multicolor => ((0xb19948, 0xcdb966, 0xebe092), 0.4, 0xe6cf5f, 0xd6c493, 0xe9e4c5),
            Frame::Artifact => ((0x5e7e90, 0x829dae, 0xa0c4da), 0.3, 0xdadde1, 0xced5e0, 0xd1dae3),
            Frame::Colorless => ((0x8a8a8b, 0xb1b1b2, 0xd6d6d7), 0.4, 0xdbdbe0, 0xd0cfd2, 0xe2e1e3),
            Frame::Land => ((0x614e42, 0xa38670, 0xefe0c7), 0.3, 0x9c9387, 0xd2cac8, 0xd2cbc9),
        };
        let edge = super::super::canvas::mix(pinline, 0x000000, 0.85);
        let (night_plate, night_pt, night_panel) = night(frame, panel);
        let body = match frame {
            Frame::Artifact => Body::Etched,
            Frame::Black => Body::Beaded,
            _ => Body::Marble,
        };
        Look {
            body,
            stone,
            grain,
            pinline,
            plate: (plate, plate),
            edge,
            panel,
            pt: pt(frame),
            band: band(frame),
            band_pt: band_pt(frame),
            night_plate,
            night_pt,
            night_panel,
        }
    }

    /// This look on a double-faced card's back: plates, P/T box and text
    /// box in their night colours.
    pub fn night(&self) -> Look {
        let ratio = |c: u32, of: u32| {
            let ch = |shift: u32| ((c >> shift) & 0xff) as f32 / ((of >> shift) & 0xff).max(1) as f32;
            [ch(16), ch(8), ch(0)]
        };
        Look {
            plate: (self.night_plate, self.night_plate),
            panel: self.night_panel,
            pt: ratio(self.night_pt, self.night_panel),
            ..*self
        }
    }

    /// A land's look in a colour's (or gold's): the land frame's body
    /// with the colour's band, plates and P/T box and a text box of its
    /// own, as printed lands have (measured on the Dominaria United basics
    /// and Dominaria's and Core 2019's dual lands; gold's on Jungle
    /// Shrine).
    pub fn land(color: Frame) -> Look {
        let (pinline, plate, panel) = match color {
            Frame::White => (0xe2dfe4, 0xeae9ef, 0xecdbb1),
            Frame::Blue => (0x2b63ae, 0xbacfee, 0xa9c1ea),
            Frame::Black => (0x393933, 0xb0abb2, 0xa19a9d),
            Frame::Red => (0xc93834, 0xe5c0b7, 0xdf8c74),
            Frame::Green => (0x2f6844, 0xb7c8cd, 0xb3cdc0),
            _ => (0xe9cc6d, 0xd5c18c, 0xeee7d0),
        };
        let own = Look::of(color);
        let edge = super::super::canvas::mix(pinline, 0x000000, 0.85);
        // A land's back has the colour's spell back's text box, as
        // printed (Valakut Stoneforge).
        let night_panel = own.night_panel;
        Look {
            pinline,
            plate: (plate, plate),
            panel,
            edge,
            night_plate: own.night_plate,
            night_pt: own.night_pt,
            night_panel,
            ..Look { pt: own.pt, ..Look::of(Frame::Land) }
        }
    }

    /// The plates of hybrid cards: neutral, the colours in their band
    /// (measured on Fireborn Knight and Kitchen Finks).
    pub fn neutral() -> Look {
        Look { plate: (0xcfcac8, 0xcfcac8), ..Look::of(Frame::Colorless) }
    }

    /// This look with `effect`, for a card of `frame` (`None`: a land in
    /// a colour, a hybrid's neutral plates). Measured on Scryfall's scans
    /// of printed cards, one per colour: nyx on Ghostblade Eidolon, Bident
    /// of Thassa, Doomwake Giant, Anax and Noble Quarry (the body's 10th
    /// and 50th percentile, the stars apart); snow on Search for Glory,
    /// Avalanche Caller, Draugr Necromancer, Tundra Fumarole and Blizzard
    /// Brawl (plates and text box near white, the colour in the band and
    /// showing through the frost); devoid (Eldrazi Displacer, Benthic
    /// Infiltrator, Complete Disregard, Crumble to Dust, Brood Monitor)
    /// keeps the colour's frame, drawn see-through. The other frames take
    /// their own colours the way the five's moved.
    pub fn with_effect(self, effect: FrameEffect, frame: Option<Frame>) -> Look {
        match effect {
            FrameEffect::Nyx => {
                let sky = match frame {
                    Some(Frame::White) => (0x58514b, 0x9d9886, 0xd0cdb2),
                    Some(Frame::Blue) => (0x263235, 0x6a7d80, 0x9da29d),
                    Some(Frame::Black) => (0x1b1025, 0x544368, 0x8c7889),
                    Some(Frame::Red) => (0x3a1410, 0xb03c2a, 0xd28a60),
                    Some(Frame::Green) => (0x1b2821, 0x627658, 0x9ca486),
                    _ => {
                        (times(self.stone.0, [0.35; 3]), times(self.stone.1, [0.62; 3]), times(self.stone.2, [0.7; 3]))
                    }
                };
                Look { body: Body::Nyx, stone: sky, grain: 0.5, ..self }
            }
            FrameEffect::Snow => {
                let (plate, panel) = match frame {
                    Some(Frame::White) => (0xf8f5f9, 0xf9f6f9),
                    Some(Frame::Blue) => (0xeaebf7, 0xfaf9fb),
                    Some(Frame::Black) => (0xe6dfe4, 0xf8f5f9),
                    Some(Frame::Red) => (0xf4e5e4, 0xf8f3f7),
                    Some(Frame::Green) => (0xefeef0, 0xf6f4f7),
                    _ => (super::super::canvas::mix(self.plate.0, 0xf6f4f8, 0.8), 0xf8f6f9),
                };
                Look { body: Body::Snow, plate: (plate, plate), panel, pt: [0.98, 0.98, 0.98], ..self }
            }
            // Paler, drawn see-through over the art (template.toml's
            // opacity), its veins the colour's.
            FrameEffect::Devoid => {
                let pale = |c: u32| super::super::canvas::mix(c, 0xcfccc6, 0.5);
                Look { stone: (pale(self.stone.0), pale(self.stone.1), pale(self.stone.2)), ..self }
            }
        }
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
