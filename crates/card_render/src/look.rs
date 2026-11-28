//! Which of a template's frames a card is drawn with (`Look`, by frame
//! key) and how it combines them (`Scheme`): one look, a gold frame with
//! the two colours' pinlines, or a hybrid frame split between two looks.
//! Land frames are tinted by the colours of mana the land makes.

use card::mana::{self, ManaColor};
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
    frame_key(card::frame_color::frame_of(color))
}

pub use card::frame_color::pair_order;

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

/// The scheme to draw `card` with, from its frame colour
/// ([`Card::frame_color`]: its `color` field, else its mana cost and type
/// line). A land with no colours of its own is tinted by the mana it makes.
pub fn scheme(card: &Card) -> Scheme {
    let color = card.frame_color();
    match color.frame {
        Frame::Land => {
            let colors = if color.any_color {
                None
            } else if !color.colors.is_empty() {
                Some(color.colors.clone())
            } else {
                land_colors(card).map(|colors| match colors.as_slice() {
                    [a, b] => {
                        let (a, b) = pair_order(*a, *b);
                        vec![a, b]
                    }
                    _ => colors,
                })
            };
            match colors.as_deref() {
                Some([one]) => Scheme::One(Look::Land(key_of(*one))),
                Some([a, b]) => Scheme::Split { left: Look::Land(key_of(*a)), right: Look::Land(key_of(*b)) },
                Some([]) => Scheme::One(Look::Plain("land")),
                _ => Scheme::One(Look::Land("gold")),
            }
        }
        Frame::Multicolor if color.colors.len() == 2 => {
            let (left, right) = (key_of(color.colors[0]), key_of(color.colors[1]));
            if color.hybrid {
                Scheme::Split { left: Look::Plain(left), right: Look::Plain(right) }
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
        assert_eq!(scheme(&dual), Scheme::Split { left: Look::Land("g"), right: Look::Land("w") });
        let any = card("", "Land", "{T}: Add one mana of any color.");
        assert_eq!(land_colors(&any), None);
        let plain = card("", "Land", "{T}: Add {C}.");
        assert_eq!(scheme(&plain), Scheme::One(Look::Plain("land")));
    }

    #[test]
    fn two_colours_are_gold_or_hybrid() {
        let gold = card("{U}{U}{R}", "Creature", "");
        assert_eq!(scheme(&gold), Scheme::Gold { left: "u", right: "r" });
        let hybrid = card("{2}{R/G}{R/G}", "Creature", "");
        assert!(matches!(scheme(&hybrid), Scheme::Split { left: Look::Plain("r"), .. }));
        let three = card("{U}{B}{R}", "Creature", "");
        assert_eq!(scheme(&three), Scheme::One(Look::Plain("gold")));
    }

    #[test]
    fn the_color_field_picks_two_colours() {
        // Rajang's back: no cost, MSE's "blue, red, multicolor, horizontal".
        let mut back = card("", "Legendary Creature — Ape Wizard", "");
        back.color = Some("blue, red, multicolor, horizontal".into());
        assert_eq!(scheme(&back), Scheme::Gold { left: "u", right: "r" });
        back.color = Some("red, blue".into());
        assert_eq!(scheme(&back), Scheme::Split { left: Look::Plain("r"), right: Look::Plain("u") });
        let mut land = card("", "Land", "{T}: Add {C}.");
        land.color = Some("land, multicolor".into());
        assert_eq!(scheme(&land), Scheme::One(Look::Land("gold")));
        land.color = Some("land, green".into());
        assert_eq!(scheme(&land), Scheme::One(Look::Land("g")));
    }
}
