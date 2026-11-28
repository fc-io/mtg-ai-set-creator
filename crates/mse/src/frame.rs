//! MSE's frame colour (`card_color`) and the card format's `color`. The
//! words are the same (`blue, red, multicolor, vertical`); the colours'
//! order isn't: MSE writes them in its choice order (white, blue, black,
//! red, green) and draws them in the order cards print them (GW, not WG;
//! wedges round the enemy wheel), turned round by `reversed`, where a card
//! file draws them in the order written.

use card::Frame;
use card::frame_color::{Blend, FrameColor, Words, color_name, print_order};
use card::mana::ManaColor;

/// MSE's `card_color` as the frame colour it draws, and the words left
/// out ([`FrameColor::parse_lenient`]). `None` when no word names a frame.
pub fn from_mse(text: &str) -> Option<(FrameColor, Vec<String>)> {
    let words = Words::read(text);
    let mut colors = print_order(&words.colors);
    if words.reversed {
        colors.reverse();
    }
    // In our words, the colours in the order drawn.
    let mut ours: Vec<&str> = words.base.map(Frame::name).into_iter().collect();
    ours.extend(colors.iter().map(|color| color_name(*color)));
    if words.gold {
        ours.push(Frame::Multicolor.name());
    }
    if let Some(blend) = words.blend {
        ours.push(blend.name());
    }
    let (color, mut dropped) = FrameColor::parse_lenient(&ours.join(", "))?;
    dropped.splice(0..0, words.dropped);
    Some((color, dropped))
}

/// `color` in MSE's words, in its order (`blue, red, multicolor,
/// horizontal`), and a warning when MSE can't draw its colours in that
/// order (three colours or more, neither as cards print them nor the
/// reverse): they go out as cards print them.
pub fn to_mse(color: &FrameColor) -> (String, Option<String>) {
    let mut words: Vec<&str> = Vec::new();
    let mut sorted = color.colors.clone();
    sorted.sort();
    words.extend(sorted.iter().map(|color| color_name(*color)));
    match color.frame {
        Frame::Artifact | Frame::Land => words.push(color.frame.name()),
        Frame::Multicolor => {}
        frame if color.colors.is_empty() => words.push(frame.name()),
        _ => {}
    }
    if color.gold || (color.frame == Frame::Multicolor && color.colors.is_empty()) {
        words.push(Frame::Multicolor.name());
    } else if color.frame == Frame::Multicolor && color.hybrid() {
        words.push("hybrid");
    }
    let mut warning = None;
    if color.colors.len() >= 2 {
        words.push(color.blend.name());
        let printed = print_order(&color.colors);
        if color.blend != Blend::Overlay && color.colors != printed {
            let mut reversed = printed.clone();
            reversed.reverse();
            if color.colors == reversed {
                words.push("reversed");
            } else {
                warning = Some(format!(
                    "frame colours {} go to MSE in the order it draws them, {}",
                    letters(&color.colors),
                    letters(&printed)
                ));
            }
        }
    }
    (words.join(", "), warning)
}

fn letters(colors: &[ManaColor]) -> String {
    colors.iter().map(|color| color.letter()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ManaColor::*;

    fn ours(mse: &str) -> String {
        let (color, dropped) = from_mse(mse).unwrap();
        assert!(dropped.is_empty(), "{mse}: {dropped:?}");
        color.name()
    }

    fn theirs(ours: &str) -> String {
        let (text, warning) = to_mse(&FrameColor::parse(ours).unwrap());
        assert_eq!(warning, None, "{ours}");
        text
    }

    #[test]
    fn reads_mse_words_in_the_order_mse_draws() {
        assert_eq!(ours("blue, red, multicolor, horizontal"), "blue, red, multicolor");
        // MSE writes white before green and draws green on the left.
        assert_eq!(ours("white, green, hybrid, horizontal"), "green, white");
        assert_eq!(ours("white, green, hybrid, horizontal, reversed"), "white, green");
        assert_eq!(ours("white, blue, hybrid, vertical"), "white, blue, vertical");
        assert_eq!(ours("black, red, hybrid, radial"), "black, red, radial");
        assert_eq!(ours("blue, red, hybrid, overlay"), "blue, red, overlay");
        assert_eq!(ours("white, blue, green, hybrid, horizontal"), "green, white, blue");
        assert_eq!(ours("white, black, red, multicolor, radial"), "red, white, black, multicolor, radial");
        assert_eq!(ours("blue, artifact"), "artifact, blue");
        assert_eq!(ours("blue, red, artifact, multicolor, horizontal"), "artifact, blue, red, multicolor");
        assert_eq!(ours("white, red, green, land, horizontal"), "land, red, green, white");
        assert_eq!(ours("land, multicolor"), "land, multicolor");
        assert_eq!(ours("artifact"), "artifact");
        let (color, dropped) = from_mse("white, blue, black, hybrid, overlay").unwrap();
        assert_eq!((color.colors, dropped), (vec![White, Blue, Black], vec!["overlay".to_string()]));
    }

    #[test]
    fn writes_mse_words() {
        assert_eq!(theirs("blue, red, multicolor"), "blue, red, multicolor, horizontal");
        assert_eq!(theirs("green, white"), "white, green, hybrid, horizontal");
        assert_eq!(theirs("white, green"), "white, green, hybrid, horizontal, reversed");
        assert_eq!(theirs("white, blue, vertical"), "white, blue, hybrid, vertical");
        assert_eq!(theirs("red, blue, overlay"), "blue, red, hybrid, overlay");
        assert_eq!(theirs("green, white, blue"), "white, blue, green, hybrid, horizontal");
        assert_eq!(theirs("artifact, blue"), "blue, artifact");
        assert_eq!(theirs("artifact, blue, red, multicolor"), "blue, red, artifact, multicolor, horizontal");
        assert_eq!(theirs("land, red, green, white, radial"), "white, red, green, land, radial");
        assert_eq!(theirs("land, multicolor"), "land, multicolor");
        assert_eq!(theirs("blue"), "blue");
        assert_eq!(theirs("multicolor"), "multicolor");
        let (text, warning) = to_mse(&FrameColor::parse("white, green, blue").unwrap());
        assert_eq!(text, "white, blue, green, hybrid, horizontal");
        assert!(warning.unwrap().contains("GWU"));
    }

    #[test]
    fn round_trips() {
        for ours_text in [
            "blue, red, multicolor",
            "green, white",
            "white, green",
            "black, red, radial",
            "blue, red, overlay",
            "green, white, blue, vertical",
            "blue, white, green",
            "white, blue, black, red, green, multicolor",
            "artifact, blue",
            "land, red, green, white",
            "land, green, multicolor",
        ] {
            assert_eq!(ours(&theirs(ours_text)), ours_text);
        }
    }
}
