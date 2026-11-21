//! What a card's frame looks like: the colours of each frame (`Look`) and
//! how a card combines them (`Scheme`): one look, a gold frame with the
//! two colours' pinlines, or a hybrid frame split between two looks. Land
//! frames are tinted by the colours of mana the land makes.

use card::mana::{self, ManaColor, SymbolKind};
use card::{Card, Frame};

use crate::canvas::mix;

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

    /// A land frame tinted toward the look of the colour it makes.
    fn land_of(color: Look) -> Look {
        let land = Look::of(Frame::Land);
        let pair = |a: (u32, u32), b: (u32, u32), t: f32| (mix(a.0, b.0, t), mix(a.1, b.1, t));
        Look {
            stone: (
                mix(land.stone.0, color.stone.0, 0.65),
                mix(land.stone.1, color.stone.1, 0.65),
                mix(land.stone.2, color.stone.2, 0.65),
            ),
            pinline: color.pinline,
            plate: pair(land.plate, color.plate, 0.5),
            edge: color.edge,
            panel: mix(land.panel, color.panel, 0.6),
        }
    }
}

/// How a card's frame is made of looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scheme {
    One(Look),
    /// A gold frame whose pinlines run from the left colour to the right.
    Gold { base: Look, left: Look, right: Look },
    /// The whole frame split, left colour to right.
    Split { left: Look, right: Look },
}

impl Scheme {
    /// The look for anything drawn in one piece (the P/T plate, the
    /// crown's left half): the base, or the left colour.
    pub fn main(&self) -> &Look {
        match self {
            Scheme::One(look) | Scheme::Gold { base: look, .. } => look,
            Scheme::Split { left, .. } => left,
        }
    }
}

fn look_of(color: ManaColor) -> Look {
    Look::of(match color {
        ManaColor::White => Frame::White,
        ManaColor::Blue => Frame::Blue,
        ManaColor::Black => Frame::Black,
        ManaColor::Red => Frame::Red,
        ManaColor::Green => Frame::Green,
    })
}

/// Two colours in the order cards print them: allied pairs round the
/// colour wheel (WU, UB, BR, RG, GW), enemy pairs WB, UR, BG, RW, GU.
pub fn pair_order(a: ManaColor, b: ManaColor) -> (ManaColor, ManaColor) {
    let (i, j) = (a as i32, b as i32);
    let (lo, hi) = if i < j { (a, b) } else { (b, a) };
    if (i - j).abs() >= 3 { (hi, lo) } else { (lo, hi) }
}

/// The colours of mana a land makes, guessed from its basic land types
/// and the symbols after "Add" in its rules text. `None` means any colour.
pub fn land_colors(card: &Card) -> Option<Vec<ManaColor>> {
    let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
    let rules = card.rules_text.as_deref().unwrap_or("");
    let lower = rules.to_ascii_lowercase();
    if lower.contains("any color") || lower.contains("any one color") {
        return None;
    }
    let mut colors = Vec::new();
    for (name, color) in [
        ("plains", ManaColor::White),
        ("island", ManaColor::Blue),
        ("swamp", ManaColor::Black),
        ("mountain", ManaColor::Red),
        ("forest", ManaColor::Green),
    ] {
        if types.split_whitespace().any(|word| word == name) {
            colors.push(color);
        }
    }
    // "Add {G} or {W}", "Add {U}{R}": each "Add" up to its sentence's end.
    for (at, _) in lower.match_indices("add ") {
        let clause = &rules[at..];
        let end = clause.find('.').unwrap_or(clause.len());
        colors.extend(mana::colors(&clause[..end]));
    }
    colors.sort();
    colors.dedup();
    Some(colors)
}

/// The scheme to draw `card` with.
pub fn scheme(card: &Card) -> Scheme {
    let frame = card.frame();
    let cost = card.mana_cost.as_deref().unwrap_or("");
    let colors = mana::colors(cost);
    match frame {
        Frame::Land => match land_colors(card).as_deref() {
            Some([one]) => Scheme::One(Look::land_of(look_of(*one))),
            Some([a, b]) => {
                let (a, b) = pair_order(*a, *b);
                Scheme::Split {
                    left: Look::land_of(look_of(a)),
                    right: Look::land_of(look_of(b)),
                }
            }
            Some([]) => Scheme::One(Look::of(Frame::Land)),
            _ => Scheme::One(Look::land_of(Look::of(Frame::Multicolor))),
        },
        Frame::Multicolor if colors.len() == 2 => {
            let (a, b) = pair_order(colors[0], colors[1]);
            let (left, right) = (look_of(a), look_of(b));
            // Hybrid costs: every coloured symbol is a hybrid of the two.
            let symbols = mana::symbols(cost);
            let hybrid = symbols.iter().all(|symbol| {
                matches!(
                    symbol.kind(),
                    SymbolKind::Hybrid(..)
                        | SymbolKind::PhyrexianHybrid(..)
                        | SymbolKind::Generic(_)
                        | SymbolKind::Variable(_)
                        | SymbolKind::Colorless
                )
            });
            if hybrid {
                Scheme::Split { left, right }
            } else {
                Scheme::Gold {
                    base: Look::of(Frame::Multicolor),
                    left,
                    right,
                }
            }
        }
        frame => Scheme::One(Look::of(frame)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(cost: &str, types: &str, rules: &str) -> Card {
        let mut card = Card::named("Test");
        card.mana_cost = Some(cost.into());
        card.type_line = Some(types.into());
        card.rules_text = Some(rules.into());
        card
    }

    #[test]
    fn pairs_print_in_wheel_order() {
        use ManaColor::*;
        assert_eq!(pair_order(Blue, White), (White, Blue));
        assert_eq!(pair_order(White, Green), (Green, White));
        assert_eq!(pair_order(Red, White), (Red, White));
        assert_eq!(pair_order(Blue, Green), (Green, Blue));
        assert_eq!(pair_order(Red, Blue), (Blue, Red));
    }

    #[test]
    fn lands_are_tinted_by_their_mana() {
        use ManaColor::*;
        let island = card("", "Basic Land — Island", "({T}: Add {U}.)");
        assert_eq!(land_colors(&island), Some(vec![Blue]));
        let dual = card("", "Land", "{T}: Add {G} or {W}.");
        assert_eq!(land_colors(&dual), Some(vec![White, Green]));
        assert!(matches!(scheme(&dual), Scheme::Split { left, .. } if left == Look::land_of(look_of(Green))));
        let any = card("", "Land", "{T}: Add one mana of any color.");
        assert_eq!(land_colors(&any), None);
        let plain = card("", "Land", "{T}: Add {C}.");
        assert_eq!(scheme(&plain), Scheme::One(Look::of(Frame::Land)));
    }

    #[test]
    fn two_colours_are_gold_or_hybrid() {
        let gold = card("{U}{U}{R}", "Creature", "");
        assert!(matches!(scheme(&gold), Scheme::Gold { left, right, .. }
            if left == Look::of(Frame::Blue) && right == Look::of(Frame::Red)));
        let hybrid = card("{2}{R/G}{R/G}", "Creature", "");
        assert!(matches!(scheme(&hybrid), Scheme::Split { left, .. } if left == Look::of(Frame::Red)));
        let three = card("{U}{B}{R}", "Creature", "");
        assert_eq!(scheme(&three), Scheme::One(Look::of(Frame::Multicolor)));
    }
}
