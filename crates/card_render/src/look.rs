//! Which of a template's frames a card is drawn with (`Look`, by frame
//! key) and how it combines them (`Scheme`): one look, a gold frame with
//! its colours' pinlines, a hybrid frame blended between up to five
//! looks, a coloured artifact (artifact trim round the colours' plates).
//! Land frames are tinted by the colours of mana the land makes.

use card::frame_color::Blend;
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

/// How a card's frame is made of looks: the colours' looks blended
/// (one look alone), drawn as they are or only in the pinlines of gold or
/// plain land plates; and a coloured artifact's trim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    /// One per colour, first first; at least one.
    pub looks: Vec<Look>,
    pub blend: Blend,
    /// The plates' frame key when the looks show only in the pinlines:
    /// `gold`, or `land` for a land with `multicolor` and colours.
    pub plates: Option<&'static str>,
    /// The frame key of the trim layers (`artifact`), the looks in their
    /// pinlines.
    pub trim: Option<&'static str>,
    /// The frame key the `neutral` layers (the plates) are drawn from,
    /// the looks in their pinlines: a hybrid's `neutral`, a two-colour
    /// land's `land`.
    pub neutral: Option<&'static str>,
}

impl Scheme {
    pub fn one(look: Look) -> Scheme {
        Scheme { looks: vec![look], blend: Blend::Horizontal, plates: None, trim: None, neutral: None }
    }

    /// The colours' own frames blended.
    pub fn colors(looks: Vec<Look>, blend: Blend) -> Scheme {
        let neutral = (looks.len() > 1).then_some("neutral");
        Scheme { looks, blend, plates: None, trim: None, neutral }
    }

    /// Gold plates with the colours' pinlines.
    pub fn gold(keys: &[&'static str], blend: Blend) -> Scheme {
        let looks = keys.iter().map(|key| Look::Plain(key)).collect();
        Scheme { plates: Some("gold"), neutral: None, ..Scheme::colors(looks, blend) }
    }
}

/// The frame key of a land in the colour of frame key `color` (`gold`
/// too): `land_u`, its plates, band and text box the colour's.
pub fn land_key(color: &str) -> &'static str {
    match color {
        "w" => "land_w",
        "u" => "land_u",
        "b" => "land_b",
        "r" => "land_r",
        "g" => "land_g",
        _ => "land_gold",
    }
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
    let keys = || color.colors.iter().map(|color| key_of(*color)).collect::<Vec<_>>();
    match color.frame {
        Frame::Land => {
            // Lands of three colours or more are gold, as printed
            // (Jungle Shrine), however their colours are given.
            if color.colors.len() > 2 && !color.gold {
                return Scheme::one(Look::Land("gold"));
            }
            if !color.colors.is_empty() {
                let looks: Vec<Look> = color.colors.iter().map(|color| Look::Land(key_of(*color))).collect();
                if color.gold {
                    return Scheme { plates: Some("land"), neutral: None, ..Scheme::colors(looks, color.blend) };
                }
                let neutral = (looks.len() > 1).then_some("land");
                return Scheme { neutral, ..Scheme::colors(looks, color.blend) };
            }
            let colors = if color.gold {
                None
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
                // Lands of three colours or more are gold, as printed.
                Some(many) if many.len() > 2 => Scheme::one(Look::Land("gold")),
                Some([one]) => Scheme::one(Look::Land(key_of(*one))),
                Some([a, b]) => Scheme {
                    neutral: Some("land"),
                    ..Scheme::colors(vec![Look::Land(key_of(*a)), Look::Land(key_of(*b))], Blend::Horizontal)
                },
                Some([]) => Scheme::one(Look::Plain("land")),
                _ => Scheme::one(Look::Land("gold")),
            }
        }
        Frame::Artifact if !color.colors.is_empty() || color.gold => {
            let scheme = match (color.colors.is_empty(), color.gold) {
                (true, _) => Scheme::one(Look::Plain("gold")),
                (false, true) => Scheme::gold(&keys(), color.blend),
                (false, false) => Scheme::colors(keys().into_iter().map(Look::Plain).collect(), color.blend),
            };
            Scheme { trim: Some("artifact"), ..scheme }
        }
        Frame::Multicolor if !color.colors.is_empty() => {
            if color.gold {
                Scheme::gold(&keys(), color.blend)
            } else {
                Scheme::colors(keys().into_iter().map(Look::Plain).collect(), color.blend)
            }
        }
        frame => Scheme::one(Look::Plain(frame_key(frame))),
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
        let colors = Scheme::colors(vec![Look::Land("g"), Look::Land("w")], Blend::Horizontal);
        // Its plates the land's, its colours in their bands.
        assert_eq!(scheme(&dual), Scheme { neutral: Some("land"), ..colors });
        let shrine = card("", "Land", "{T}: Add {R}, {G}, or {W}.");
        assert_eq!(scheme(&shrine), Scheme::one(Look::Land("gold")));
        let any = card("", "Land", "{T}: Add one mana of any color.");
        assert_eq!(land_colors(&any), None);
        let plain = card("", "Land", "{T}: Add {C}.");
        assert_eq!(scheme(&plain), Scheme::one(Look::Plain("land")));
    }

    #[test]
    fn two_colours_are_gold_or_hybrid() {
        let gold = card("{U}{U}{R}", "Creature", "");
        assert_eq!(scheme(&gold), Scheme::gold(&["u", "r"], Blend::Horizontal));
        let hybrid = card("{2}{R/G}{R/G}", "Creature", "");
        assert_eq!(scheme(&hybrid).looks, [Look::Plain("r"), Look::Plain("g")]);
        assert_eq!(scheme(&hybrid).neutral, Some("neutral"));
        assert_eq!(scheme(&gold).neutral, None);
        let three = card("{U}{B}{R}", "Creature", "");
        assert_eq!(scheme(&three), Scheme::one(Look::Plain("gold")));
    }

    #[test]
    fn the_color_field_picks_two_colours() {
        // Rajang's back: no cost, MSE's "blue, red, multicolor, horizontal".
        let mut back = card("", "Legendary Creature — Ape Wizard", "");
        back.color = Some("blue, red, multicolor, horizontal".into());
        assert_eq!(scheme(&back), Scheme::gold(&["u", "r"], Blend::Horizontal));
        back.color = Some("red, blue".into());
        assert_eq!(scheme(&back), Scheme::colors(vec![Look::Plain("r"), Look::Plain("u")], Blend::Horizontal));
        let mut land = card("", "Land", "{T}: Add {C}.");
        land.color = Some("land, multicolor".into());
        assert_eq!(scheme(&land), Scheme::one(Look::Land("gold")));
        land.color = Some("land, green".into());
        assert_eq!(scheme(&land), Scheme::one(Look::Land("g")));
    }

    #[test]
    fn blends_many_colours_and_coloured_artifacts() {
        let mut card = card("", "Creature", "");
        card.color = Some("white, blue, vertical".into());
        assert_eq!(scheme(&card), Scheme::colors(vec![Look::Plain("w"), Look::Plain("u")], Blend::Vertical));
        card.color = Some("green, white, blue".into());
        assert_eq!(scheme(&card).looks, [Look::Plain("g"), Look::Plain("w"), Look::Plain("u")]);
        card.color = Some("white, blue, black, multicolor, radial".into());
        assert_eq!(scheme(&card), Scheme::gold(&["w", "u", "b"], Blend::Radial));
        card.color = Some("artifact, blue".into());
        let artifact = scheme(&card);
        assert_eq!((artifact.looks.as_slice(), artifact.trim), (&[Look::Plain("u")][..], Some("artifact")));
        card.color = Some("artifact, blue, red, multicolor".into());
        assert_eq!(scheme(&card), Scheme { trim: Some("artifact"), ..Scheme::gold(&["u", "r"], Blend::Horizontal) });
        let mut land = card.clone();
        land.type_line = Some("Land".into());
        land.color = Some("land, red, green, white".into());
        // Three colours or more: gold, as printed.
        assert_eq!(scheme(&land), Scheme::one(Look::Land("gold")));
        land.color = Some("land, red, green, multicolor".into());
        assert_eq!(scheme(&land).plates, Some("land"));
    }
}
