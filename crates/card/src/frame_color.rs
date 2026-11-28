//! A card's frame colour in full ([`FrameColor`]): the frame key, the
//! colours (up to five) a gold frame's pinlines, a hybrid frame's bands,
//! a land's tint or a coloured artifact's plates run between, and which
//! way they blend. A card's `color` field names one when the mana cost and
//! type line wouldn't give it, in Magic Set Editor's words: `blue` (one
//! frame), `blue, red` (a hybrid frame, blue on the left), `blue, red,
//! multicolor` (gold with blue-to-red pinlines), `white, blue, black`
//! (three bands), `blue, red, vertical` (blue at the top), `land, green`
//! (a land tinted green), `land, multicolor` (tinted gold), `artifact,
//! blue` (an artifact frame with blue plates and pinlines).
//! Documented in `docs/card-format.md`; drawn by `card_render::look`.

use crate::mana::{self, ManaColor, SymbolKind};
use crate::{Card, Frame};

/// The most colours a frame blends.
pub const MAX_COLORS: usize = 5;

/// Which way a frame's colours run into each other (MSE's words).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Blend {
    /// Left to right, in equal bands.
    #[default]
    Horizontal,
    /// Top to bottom, in equal bands.
    Vertical,
    /// Round the card clockwise from the top left: two colours side by
    /// side, a third along the bottom, a fourth bottom left, a fifth in a
    /// middle band (MSE's `radial`).
    Radial,
    /// Two colours laid over each other (MSE's symmetric overlay).
    Overlay,
}

impl Blend {
    pub fn parse(word: &str) -> Option<Blend> {
        Some(match word {
            "horizontal" => Blend::Horizontal,
            "vertical" => Blend::Vertical,
            "radial" => Blend::Radial,
            "overlay" => Blend::Overlay,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Blend::Horizontal => "horizontal",
            Blend::Vertical => "vertical",
            Blend::Radial => "radial",
            Blend::Overlay => "overlay",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameColor {
    /// The frame key: a colour, multicolor (gold), colorless, artifact,
    /// land.
    pub frame: Frame,
    /// The colours drawn with it, first first (left, top, top left): a
    /// gold or hybrid frame's, a land's, a coloured artifact's. Empty for
    /// one plain frame (and a land whose tint comes from the mana it
    /// makes).
    pub colors: Vec<ManaColor>,
    /// Gold plates: the colours only in the pinlines (a gold frame, a
    /// land's or an artifact's with `multicolor`), or with no colours a
    /// land tinted gold.
    pub gold: bool,
    /// How the colours blend.
    pub blend: Blend,
}

impl FrameColor {
    /// One plain frame.
    pub fn plain(frame: Frame) -> FrameColor {
        FrameColor { frame, colors: Vec::new(), gold: false, blend: Blend::Horizontal }
    }

    /// The colours split the whole frame (or a coloured artifact's
    /// plates), not only the pinlines.
    pub fn hybrid(&self) -> bool {
        self.colors.len() >= 2 && !self.gold && matches!(self.frame, Frame::Multicolor | Frame::Artifact)
    }

    /// A `color` value, every word of which this app draws; `None` for an
    /// empty value or a word it doesn't.
    pub fn parse(text: &str) -> Option<FrameColor> {
        match Self::parse_lenient(text) {
            Some((color, dropped)) if dropped.is_empty() => Some(color),
            _ => None,
        }
    }

    /// [`FrameColor::parse`], drawing what it can: the frame colour and
    /// the words left out (`overlay` with three colours; `blue` in
    /// `colorless, blue`). `None` when no word names a frame. Colours
    /// keep the order written; `reversed` turns them round.
    pub fn parse_lenient(text: &str) -> Option<(FrameColor, Vec<String>)> {
        let words = Words::read(text);
        let mut dropped = words.dropped;
        let mut colors = words.colors;
        if words.reversed {
            colors.reverse();
        }
        let gold = words.gold;
        let blend = match words.blend {
            Some(Blend::Overlay) if colors.len() > 2 => {
                dropped.push("overlay".into());
                Blend::Horizontal
            }
            Some(blend) => blend,
            None => Blend::Horizontal,
        };
        let color = match words.base {
            Some(frame @ (Frame::Land | Frame::Artifact)) => FrameColor { frame, colors, gold, blend },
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
                [one] if !gold => FrameColor::plain(frame_of(*one)),
                // Two or more, or one with `multicolor` (gold with its
                // pinlines).
                _ => FrameColor { frame: Frame::Multicolor, colors, gold, blend },
            },
        };
        Some((color.tidy(), dropped))
    }

    /// The blend only where it shows: with two colours or more.
    fn tidy(mut self) -> FrameColor {
        if self.colors.len() < 2 {
            self.blend = Blend::Horizontal;
        }
        self
    }

    /// The `color` value that names it: `blue`, `blue, red`, `blue, red,
    /// multicolor`, `white, blue, black, vertical`, `land, green`, `land,
    /// multicolor`, `artifact, blue`.
    pub fn name(&self) -> String {
        let mut words: Vec<&str> = Vec::new();
        if matches!(self.frame, Frame::Land | Frame::Artifact) {
            words.push(self.frame.name());
        }
        words.extend(self.colors.iter().map(|color| color_name(*color)));
        if self.gold {
            words.push(Frame::Multicolor.name());
        } else if words.is_empty() {
            words.push(self.frame.name());
        }
        if self.colors.len() >= 2 && self.blend != Blend::Horizontal {
            words.push(self.blend.name());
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
            [_, _] => {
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
                FrameColor {
                    frame: Frame::Multicolor,
                    colors: print_order(&colors),
                    gold: !hybrid,
                    blend: Blend::Horizontal,
                }
            }
            _ => FrameColor::plain(Frame::Multicolor),
        }
    }
}

/// A `color` value's words, sorted out.
pub struct Words {
    /// Land, artifact or colorless: the first named.
    pub base: Option<Frame>,
    /// In the order written, each once.
    pub colors: Vec<ManaColor>,
    pub gold: bool,
    pub hybrid: bool,
    pub blend: Option<Blend>,
    pub reversed: bool,
    /// Words that aren't the card format's, and a second base.
    pub dropped: Vec<String>,
}

impl Words {
    pub fn read(text: &str) -> Words {
        let mut words = Words {
            base: None,
            colors: Vec::new(),
            gold: false,
            hybrid: false,
            blend: None,
            reversed: false,
            dropped: Vec::new(),
        };
        for word in text.split(',').map(str::trim).filter(|word| !word.is_empty()) {
            let lower = word.to_ascii_lowercase();
            if let Some(blend) = Blend::parse(&lower) {
                // MSE allows one; the first counts.
                words.blend.get_or_insert(blend);
                continue;
            }
            match Frame::parse(&lower) {
                Some(Frame::Multicolor) => words.gold = true,
                Some(frame @ (Frame::Land | Frame::Artifact | Frame::Colorless)) if words.base.is_none() => {
                    words.base = Some(frame)
                }
                Some(frame) if color_of(frame).is_some() => {
                    let color = color_of(frame).expect("a colour");
                    if !words.colors.contains(&color) {
                        words.colors.push(color);
                    }
                }
                _ if lower == "hybrid" => words.hybrid = true,
                _ if lower == "reversed" => words.reversed = true,
                _ => words.dropped.push(word.to_string()),
            }
        }
        words.colors.truncate(MAX_COLORS);
        words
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
    match print_order(&[a, b]).as_slice() {
        [a, b] => (*a, *b),
        _ => (a, b),
    }
}

/// Colours in the order cards print them, as MSE sorts them: round the
/// wheel (WUBRG) from the one after the widest gap, so allied pairs and
/// shards run WU, GW, BRG, and enemy pairs WB, RW; wedges go round the
/// wheel of enemies (WBGUR): WBG, RWB, URG.
pub fn print_order(colors: &[ManaColor]) -> Vec<ManaColor> {
    use ManaColor::*;
    let mut set: Vec<ManaColor> = colors.to_vec();
    set.sort();
    set.dedup();
    let wedge = matches!(
        set.as_slice(),
        [White, Blue, Red] | [White, Black, Red] | [White, Black, Green] | [Blue, Black, Green] | [Blue, Red, Green]
    );
    let wheel = if wedge { [White, Black, Green, Blue, Red] } else { [White, Blue, Black, Red, Green] };
    let at = |color: &ManaColor| wheel.iter().position(|c| c == color).expect("on the wheel");
    set.sort_by_key(at);
    let span = |start: usize| {
        let first = at(&set[start]);
        let last = at(&set[(start + set.len() - 1) % set.len()]);
        (last + 5 - first) % 5
    };
    let Some(start) = (0..set.len()).min_by_key(|&start| span(start)) else {
        return set;
    };
    set.rotate_left(start);
    set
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

pub fn color_name(color: ManaColor) -> &'static str {
    frame_of(color).name()
}

#[cfg(test)]
#[path = "frame_color_tests.rs"]
mod tests;
