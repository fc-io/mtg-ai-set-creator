//! A card's frame colour in full ([`FrameColor`]): the frame key, and the
//! two colours a gold frame's pinlines, a hybrid frame's halves or a
//! land's tint run between. A card's `color` field names one when the
//! mana cost and type line wouldn't give it, in Magic Set Editor's words:
//! `blue` (one frame), `blue, red` (a hybrid frame, blue on the left),
//! `blue, red, multicolor` (gold with blue-to-red pinlines), `land, green`
//! (a land tinted green), `land, multicolor` (tinted gold).
//! Documented in `docs/card-format.md`; drawn by `card_render::look`.

use crate::mana::{self, ManaColor, SymbolKind};
use crate::{Card, Frame};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameColor {
    /// The frame key: a colour, multicolor (gold), colorless, artifact,
    /// land.
    pub frame: Frame,
    /// The colours drawn with it, left first: a gold or hybrid frame's
    /// two, a land's one or two. Empty for one plain frame (and a land
    /// whose tint comes from the mana it makes).
    pub colors: Vec<ManaColor>,
    /// The two colours split the whole frame (hybrid), not only the
    /// pinlines (gold).
    pub hybrid: bool,
    /// A land tinted gold: it makes any colour.
    pub any_color: bool,
}

impl FrameColor {
    /// One plain frame.
    pub fn plain(frame: Frame) -> FrameColor {
        FrameColor { frame, colors: Vec::new(), hybrid: false, any_color: false }
    }

    /// A `color` value, every word of which this app draws; `None` for an
    /// empty value or a word it doesn't (`vertical`, `radial`, an
    /// artifact frame with a colour).
    pub fn parse(text: &str) -> Option<FrameColor> {
        match Self::parse_lenient(text) {
            Some((color, dropped)) if dropped.is_empty() => Some(color),
            _ => None,
        }
    }

    /// [`FrameColor::parse`], drawing what it can: the frame colour and
    /// the words left out (`vertical`; `blue` in `artifact, blue`). `None`
    /// when no word names a frame.
    pub fn parse_lenient(text: &str) -> Option<(FrameColor, Vec<String>)> {
        let mut colors = Vec::new();
        let mut base: Option<Frame> = None;
        let mut gold = false;
        let mut dropped = Vec::new();
        for word in text.split(',').map(str::trim).filter(|word| !word.is_empty()) {
            let lower = word.to_ascii_lowercase();
            match Frame::parse(&lower) {
                Some(Frame::Multicolor) => gold = true,
                Some(frame @ (Frame::Land | Frame::Artifact | Frame::Colorless)) if base.is_none() => {
                    base = Some(frame)
                }
                Some(frame) if color_of(frame).is_some() => {
                    let color = color_of(frame).expect("a colour");
                    if !colors.contains(&color) {
                        colors.push(color);
                    }
                }
                // Hybrid frames blend left to right here; that's MSE's default.
                _ if lower == "horizontal" || lower == "hybrid" => {}
                _ => dropped.push(word.to_string()),
            }
        }
        let color = match base {
            Some(Frame::Land) => {
                if colors.len() > 2 || (gold && !colors.is_empty()) {
                    // A land of three colours, or gold and colours: tinted gold.
                    dropped.extend(colors.drain(..).map(|color| color_name(color).to_string()));
                    gold = true;
                }
                FrameColor { frame: Frame::Land, colors, hybrid: false, any_color: gold }
            }
            Some(frame) => {
                dropped.extend(colors.iter().map(|color| color_name(*color).to_string()));
                if gold {
                    dropped.push("multicolor".into());
                }
                FrameColor::plain(frame)
            }
            None => match colors.as_slice() {
                [] if gold => FrameColor::plain(Frame::Multicolor),
                [] => return None,
                [one] => {
                    if gold {
                        dropped.push("multicolor".into());
                    }
                    FrameColor::plain(frame_of(*one))
                }
                [_, _] => FrameColor { frame: Frame::Multicolor, colors, hybrid: !gold, any_color: false },
                _ => {
                    // Three colours or more: a plain gold frame.
                    if !gold {
                        dropped.push("hybrid of three colours".into());
                    }
                    FrameColor::plain(Frame::Multicolor)
                }
            },
        };
        Some((color, dropped))
    }

    /// The `color` value that names it: `blue`, `blue, red`, `blue, red,
    /// multicolor`, `land, green`, `land, multicolor`.
    pub fn name(&self) -> String {
        let mut words: Vec<&str> = Vec::new();
        if self.frame == Frame::Land {
            words.push("land");
        }
        words.extend(self.colors.iter().map(|color| color_name(*color)));
        let gold = (self.frame == Frame::Multicolor && !self.hybrid) || self.any_color;
        if gold {
            words.push(Frame::Multicolor.name());
        } else if words.is_empty() {
            words.push(self.frame.name());
        }
        words.join(", ")
    }

    /// The frame colour `card`'s mana cost and type line give it: a land
    /// frame for lands (tinted by the mana it makes when drawn), gold or
    /// hybrid for two colours (hybrid when every coloured symbol is a
    /// hybrid of the two), plain gold for more, artifact or colourless for
    /// none.
    pub fn derived(card: &Card) -> FrameColor {
        let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
        if types.contains("land") {
            return FrameColor::plain(Frame::Land);
        }
        let cost = card.mana_cost.as_deref().unwrap_or("");
        let colors = mana::colors(cost);
        match colors.as_slice() {
            [] if types.contains("artifact") => FrameColor::plain(Frame::Artifact),
            [] => FrameColor::plain(Frame::Colorless),
            [one] => FrameColor::plain(frame_of(*one)),
            [a, b] => {
                let (a, b) = pair_order(*a, *b);
                let hybrid = mana::symbols(cost).iter().all(|symbol| {
                    matches!(
                        symbol.kind(),
                        SymbolKind::Hybrid(..)
                            | SymbolKind::PhyrexianHybrid(..)
                            | SymbolKind::Generic(_)
                            | SymbolKind::Variable(_)
                            | SymbolKind::Colorless
                    )
                });
                FrameColor { frame: Frame::Multicolor, colors: vec![a, b], hybrid, any_color: false }
            }
            _ => FrameColor::plain(Frame::Multicolor),
        }
    }
}

impl Card {
    /// The frame colour drawn: its `color` field's ([`FrameColor::parse_lenient`]),
    /// else the one its mana cost and type line give ([`FrameColor::derived`]).
    pub fn frame_color(&self) -> FrameColor {
        match self.color.as_deref().and_then(FrameColor::parse_lenient) {
            Some((color, _)) => color,
            None => FrameColor::derived(self),
        }
    }
}

/// Two colours in the order cards print them: allied pairs round the
/// colour wheel (WU, UB, BR, RG, GW), enemy pairs WB, UR, BG, RW, GU.
pub fn pair_order(a: ManaColor, b: ManaColor) -> (ManaColor, ManaColor) {
    let (i, j) = (a as i32, b as i32);
    let (lo, hi) = if i < j { (a, b) } else { (b, a) };
    if (i - j).abs() >= 3 { (hi, lo) } else { (lo, hi) }
}

pub fn frame_of(color: ManaColor) -> Frame {
    match color {
        ManaColor::White => Frame::White,
        ManaColor::Blue => Frame::Blue,
        ManaColor::Black => Frame::Black,
        ManaColor::Red => Frame::Red,
        ManaColor::Green => Frame::Green,
    }
}

fn color_of(frame: Frame) -> Option<ManaColor> {
    Some(match frame {
        Frame::White => ManaColor::White,
        Frame::Blue => ManaColor::Blue,
        Frame::Black => ManaColor::Black,
        Frame::Red => ManaColor::Red,
        Frame::Green => ManaColor::Green,
        _ => return None,
    })
}

fn color_name(color: ManaColor) -> &'static str {
    frame_of(color).name()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ManaColor::*;

    #[test]
    fn reads_mse_frame_colours() {
        let gold = FrameColor::parse("blue, red, multicolor, horizontal").unwrap();
        assert_eq!(
            gold,
            FrameColor { frame: Frame::Multicolor, colors: vec![Blue, Red], hybrid: false, any_color: false }
        );
        assert_eq!(gold.name(), "blue, red, multicolor");
        let hybrid = FrameColor::parse("white, blue").unwrap();
        assert!(hybrid.hybrid);
        assert_eq!(hybrid.name(), "white, blue");
        assert_eq!(FrameColor::parse("red").unwrap().name(), "red");
        assert_eq!(FrameColor::parse("gold").unwrap().name(), "multicolor");
        let land = FrameColor::parse("land, multicolor").unwrap();
        assert!(land.any_color && land.frame == Frame::Land);
        assert_eq!(land.name(), "land, multicolor");
        assert_eq!(FrameColor::parse("land, green").unwrap().name(), "land, green");
        assert_eq!(FrameColor::parse("land").unwrap().name(), "land");
        assert_eq!(FrameColor::parse("white, blue, vertical"), None);
        let (color, dropped) = FrameColor::parse_lenient("white, blue, vertical").unwrap();
        assert!(color.hybrid && dropped == ["vertical"]);
        assert_eq!(FrameColor::parse("artifact, blue"), None);
        assert_eq!(FrameColor::parse(""), None);
        for text in ["blue, red", "blue, red, multicolor", "land, green", "land, white, blue", "artifact", "multicolor"]
        {
            assert_eq!(FrameColor::parse(text).unwrap().name(), text);
        }
    }

    #[test]
    fn derives_from_the_cost() {
        let card = |cost: &str, types: &str| Card {
            mana_cost: Some(cost.into()),
            type_line: Some(types.into()),
            ..Card::named("x")
        };
        let gold = FrameColor::derived(&card("{2}{U}{R}", "Creature"));
        assert_eq!(gold.name(), "blue, red, multicolor");
        assert_eq!(FrameColor::derived(&card("{R/G}{R/G}", "Creature")).name(), "red, green");
        assert_eq!(FrameColor::derived(&card("{W}{G}", "Creature")).name(), "green, white, multicolor");
        assert_eq!(FrameColor::derived(&card("{U}{B}{R}", "Creature")).name(), "multicolor");
        assert_eq!(FrameColor::derived(&card("", "Artifact")).name(), "artifact");
        let mut rajang = card("{2}{U}{R}", "Creature");
        rajang.color = Some("blue, red, multicolor, horizontal".into());
        assert_eq!(rajang.frame_color(), gold);
        assert_eq!(rajang.frame(), Frame::Multicolor);
    }
}
