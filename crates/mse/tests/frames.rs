//! Blended frame colours out to MSE and back: vertical, radial and
//! overlay blends, three colours, coloured artifacts and lands of three
//! colours go out as MSE's `card_color` words and come back as the same
//! `color`, with no warnings.

use card::Card;
use mse::{ExportOptions, ImportOptions, Package};

const COLORS: [(&str, &str, &str); 9] = [
    ("Tidal Herald", "white, blue, vertical", "white, blue, hybrid, vertical"),
    ("Ashen Reveler", "black, red, radial", "black, red, hybrid, radial"),
    ("Prism Conflux", "blue, red, overlay", "blue, red, hybrid, overlay"),
    ("Bant Concord", "green, white, blue", "white, blue, green, hybrid, horizontal"),
    ("Bant Reversed", "blue, white, green", "white, blue, green, hybrid, horizontal, reversed"),
    ("Esper Arbiter", "white, blue, black, multicolor, radial", "white, blue, black, multicolor, radial"),
    ("Aether Thopterist", "artifact, blue", "blue, artifact"),
    ("Whirler Engine", "artifact, blue, red, multicolor", "blue, red, artifact, multicolor, horizontal"),
    ("Jungle Shrine", "land, red, green, white", "white, red, green, land, horizontal"),
];

#[test]
fn blended_frames_go_out_and_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Frames\"\ncode = \"FRM\"\n").unwrap();
    for (name, color, _) in COLORS {
        let types = if color.starts_with("land") { "Land" } else { "Creature" };
        let card = Card { color: Some(color.into()), type_line: Some(types.into()), ..Card::named(name) };
        card::project::create_card(&root, &card).unwrap();
    }
    let out = dir.path().join("frames.mse-set");
    let report = mse::export(&root, &out, &ExportOptions { art: false, ..Default::default() }).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let package = Package::read(&out).unwrap();
    for (name, _, mse_words) in COLORS {
        let card = package.cards().find(|card| card.str("name") == name).unwrap();
        assert_eq!(card.str("card_color"), mse_words, "{name}");
    }

    let again = dir.path().join("again");
    let report = mse::import(&out, &again, ImportOptions::default()).unwrap();
    let frame_warnings: Vec<_> = report.warnings.iter().filter(|w| w.message.contains("frame colour")).collect();
    assert!(frame_warnings.is_empty(), "{frame_warnings:?}");
    let cards = card::cockatrice::load_cards(&again).0;
    for (name, color, _) in COLORS {
        let card = cards.iter().find(|card| card.name == name).unwrap();
        assert_eq!(card.color.as_deref(), Some(color), "{name}");
    }
}

#[test]
fn mse_order_and_reversed_come_in_as_drawn() {
    use mse::frame::from_mse;
    // MSE draws white and green green first, Mardu red first.
    assert_eq!(from_mse("white, green, hybrid, horizontal").unwrap().0.name(), "green, white");
    assert_eq!(from_mse("white, green, hybrid, horizontal, reversed").unwrap().0.name(), "white, green");
    assert_eq!(from_mse("white, black, red, hybrid, vertical").unwrap().0.name(), "red, white, black, vertical");
}
