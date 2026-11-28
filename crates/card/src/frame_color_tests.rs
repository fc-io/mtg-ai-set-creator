use super::*;
use ManaColor::*;

fn parse(text: &str) -> FrameColor {
    FrameColor::parse(text).unwrap_or_else(|| panic!("{text:?} parses"))
}

#[test]
fn reads_mse_frame_colours() {
    let gold = parse("blue, red, multicolor, horizontal");
    assert_eq!(
        gold,
        FrameColor { frame: Frame::Multicolor, colors: vec![Blue, Red], gold: true, blend: Blend::Horizontal }
    );
    assert_eq!(gold.name(), "blue, red, multicolor");
    let hybrid = parse("white, blue");
    assert!(hybrid.hybrid());
    assert_eq!(hybrid.name(), "white, blue");
    assert_eq!(parse("white, blue, hybrid").name(), "white, blue");
    assert_eq!(parse("red").name(), "red");
    assert_eq!(parse("gold").name(), "multicolor");
    let land = parse("land, multicolor");
    assert!(land.gold && land.frame == Frame::Land);
    assert_eq!(land.name(), "land, multicolor");
    assert_eq!(parse("land, green").name(), "land, green");
    assert_eq!(parse("land").name(), "land");
    assert_eq!(FrameColor::parse(""), None);
    assert_eq!(FrameColor::parse("plaid"), None);
    for text in [
        "blue, red",
        "blue, red, multicolor",
        "land, green",
        "land, white, blue",
        "artifact",
        "multicolor",
        "white, blue, vertical",
        "black, red, radial",
        "blue, red, overlay",
        "green, white, blue",
        "white, blue, black, red, green, multicolor, vertical",
        "artifact, blue",
        "artifact, blue, red, multicolor",
        "land, red, green, white",
        "blue, multicolor",
    ] {
        assert_eq!(parse(text).name(), text);
    }
}

#[test]
fn reads_blend_directions() {
    let vertical = parse("white, blue, vertical");
    assert_eq!(vertical.blend, Blend::Vertical);
    assert_eq!(vertical.colors, [White, Blue]);
    assert!(vertical.hybrid());
    assert_eq!(parse("Black, Red, Radial").blend, Blend::Radial);
    assert_eq!(parse("blue, red, overlay").blend, Blend::Overlay);
    // `reversed` turns the colours round; the name then says the order.
    let reversed = parse("white, blue, reversed");
    assert_eq!(reversed.colors, [Blue, White]);
    assert_eq!(reversed.name(), "blue, white");
    // Overlay is of two colours; with three it's dropped.
    let (three, dropped) = FrameColor::parse_lenient("white, blue, black, overlay").unwrap();
    assert_eq!((three.blend, dropped.as_slice()), (Blend::Horizontal, &["overlay".to_string()][..]));
    // A blend of one colour shows nothing, and isn't named.
    assert_eq!(parse("red, vertical").name(), "red");
}

#[test]
fn reads_many_colours_and_coloured_artifacts() {
    let three = parse("green, white, blue");
    assert_eq!(three.colors, [Green, White, Blue]);
    assert!(three.hybrid() && three.frame == Frame::Multicolor);
    let gold = parse("white, blue, black, red, green, multicolor");
    assert!(gold.gold && gold.colors.len() == 5);
    let artifact = parse("artifact, blue");
    assert_eq!((artifact.frame, artifact.colors.as_slice(), artifact.gold), (Frame::Artifact, &[Blue][..], false));
    assert!(!artifact.hybrid());
    assert!(parse("artifact, blue, red").hybrid());
    assert_eq!(parse("blue, artifact").name(), "artifact, blue");
    let land = parse("land, white, blue, black");
    assert_eq!((land.frame, land.colors.len(), land.gold), (Frame::Land, 3, false));
    // A colourless frame has no colours.
    let (plain, dropped) = FrameColor::parse_lenient("colorless, blue").unwrap();
    assert_eq!((plain, dropped), (FrameColor::plain(Frame::Colorless), vec!["blue".to_string()]));
}

#[test]
fn sorts_colours_as_cards_print_them() {
    let order = |colors: &[ManaColor]| print_order(colors);
    assert_eq!(order(&[Blue, White]), [White, Blue]);
    assert_eq!(order(&[White, Green]), [Green, White]);
    assert_eq!(order(&[Red, White]), [Red, White]);
    assert_eq!(order(&[Blue, Green]), [Green, Blue]);
    assert_eq!(order(&[White, Blue, Green]), [Green, White, Blue]);
    assert_eq!(order(&[Black, Red, Green]), [Black, Red, Green]);
    // Wedges: Abzan, Mardu, Temur, Jeskai, Sultai.
    assert_eq!(order(&[White, Black, Green]), [White, Black, Green]);
    assert_eq!(order(&[White, Black, Red]), [Red, White, Black]);
    assert_eq!(order(&[Blue, Red, Green]), [Green, Blue, Red]);
    assert_eq!(order(&[White, Blue, Red]), [Blue, Red, White]);
    assert_eq!(order(&[Blue, Black, Green]), [Black, Green, Blue]);
    assert_eq!(order(&[White, Blue, Black, Red, Green]), [White, Blue, Black, Red, Green]);
    assert_eq!(order(&[White, Blue, Black, Green]), [Green, White, Blue, Black]);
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
