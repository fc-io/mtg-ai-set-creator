//! Which of a template's frames a card is drawn with (`Look`, by frame
//! key) and how it combines them (`Scheme`): one look, a gold frame with
//! the two colours' pinlines, or a hybrid frame split between two looks.
//! Land frames are tinted by the colours of mana the land makes.

use card::mana::{self, ManaColor, SymbolKind};
use card::{Card, Frame};

use crate::template::frame_key;

/// One frame's images: a frame folder's, or the land frame's tinted
/// toward a colour's (the template's `land_tint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain(&'static str),
    Land(&'static str),
}

/// How a card's frame is made of looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    One(Look),
    /// A gold frame whose pinlines run from the left colour to the right.
    Gold {
        left: &'static str,
        right: &'static str,
    },
    /// The whole frame split, left colour to right.
    Split {
        left: Look,
        right: Look,
    },
}

fn key_of(color: ManaColor) -> &'static str {
    frame_key(match color {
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
    if (i - j).abs() >= 3 {
        (hi, lo)
    } else {
        (lo, hi)
    }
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
            Some([one]) => Scheme::One(Look::Land(key_of(*one))),
            Some([a, b]) => {
                let (a, b) = pair_order(*a, *b);
                Scheme::Split {
                    left: Look::Land(key_of(a)),
                    right: Look::Land(key_of(b)),
                }
            }
            Some([]) => Scheme::One(Look::Plain("land")),
            _ => Scheme::One(Look::Land("gold")),
        },
        Frame::Multicolor if colors.len() == 2 => {
            let (a, b) = pair_order(colors[0], colors[1]);
            let (left, right) = (key_of(a), key_of(b));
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
                Scheme::Split {
                    left: Look::Plain(left),
                    right: Look::Plain(right),
                }
            } else {
                Scheme::Gold { left, right }
            }
        }
        frame => Scheme::One(Look::Plain(frame_key(frame))),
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
        assert_eq!(
            scheme(&dual),
            Scheme::Split {
                left: Look::Land("g"),
                right: Look::Land("w")
            }
        );
        let any = card("", "Land", "{T}: Add one mana of any color.");
        assert_eq!(land_colors(&any), None);
        let plain = card("", "Land", "{T}: Add {C}.");
        assert_eq!(scheme(&plain), Scheme::One(Look::Plain("land")));
    }

    #[test]
    fn two_colours_are_gold_or_hybrid() {
        let gold = card("{U}{U}{R}", "Creature", "");
        assert_eq!(
            scheme(&gold),
            Scheme::Gold {
                left: "u",
                right: "r"
            }
        );
        let hybrid = card("{2}{R/G}{R/G}", "Creature", "");
        assert!(matches!(
            scheme(&hybrid),
            Scheme::Split {
                left: Look::Plain("r"),
                ..
            }
        ));
        let three = card("{U}{B}{R}", "Creature", "");
        assert_eq!(scheme(&three), Scheme::One(Look::Plain("gold")));
    }
}
