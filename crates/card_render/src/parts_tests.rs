use std::path::Path;

use card::{Card, SetMeta};
use image::{Rgba, RgbaImage};

use crate::{Layout, RenderOptions, invalidate_template, render};

fn island() -> Card {
    Card::from_toml("name = \"Island\"\ntype_line = \"Basic Land — Island\"\nrules_text = \"({T}: Add {U}.)\"\n")
        .unwrap()
}

fn solid(path: &Path, rgba: [u8; 4]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Bigger than the nine-slice edges of any layer it is placed on.
    RgbaImage::from_pixel(256, 256, Rgba(rgba)).save(path).unwrap();
}

fn svg_disc(path: &Path, fill: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 32 32\"><circle cx=\"16\" cy=\"16\" r=\"16\" fill=\"{fill}\"/></svg>"
    );
    std::fs::write(path, svg).unwrap();
}

/// The pixel at the middle of the rules panel.
fn middle(card: &Card, root: &Path) -> [u8; 4] {
    invalidate_template(root);
    let image = render(card, &SetMeta::default(), root, &RenderOptions::default()).unwrap();
    let panel = Layout::m15().rules.panel;
    let (x, y) = (panel.x + panel.w / 2., panel.center_y());
    image.get_pixel(x as u32, y as u32).0
}

#[test]
fn override_then_set_template_then_default() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut card = island();
    let default = middle(&card, root);
    // The set's template replaces the default's big symbol...
    svg_disc(&root.join("template/symbols/land/u.svg"), "#ff0000");
    assert_eq!(middle(&card, root), [255, 0, 0, 255]);
    // ...the card's own override replaces the set's...
    solid(&root.join("template/cards/landsymbol-Island.png"), [0, 255, 0, 255]);
    assert_eq!(middle(&card, root), [0, 255, 0, 255]);
    // ...and `[parts]` picks another version of it.
    solid(&root.join("template/cards/landsymbol – island-2.png"), [255, 255, 0, 255]);
    assert_eq!(middle(&card, root), [0, 255, 0, 255], "the lowest version by default");
    card.parts.insert("landsymbol".into(), 2);
    assert_eq!(middle(&card, root), [255, 255, 0, 255]);
    // Another card's overrides don't apply.
    let mut plains = island();
    plains.name = "Plains Island".into();
    assert_eq!(middle(&plains, root), [255, 0, 0, 255]);
    assert_ne!(default, [255, 0, 0, 255]);
}

#[test]
fn a_mana_override_draws_wherever_the_symbol_does() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = Card::from_toml("name = \"Opt\"\nmana_cost = \"{U}\"\ntype_line = \"Instant\"\n").unwrap();
    svg_disc(&root.join("template/cards/mana-u-Opt.svg"), "#0000ff");
    invalidate_template(root);
    let image = render(&card, &SetMeta::default(), root, &RenderOptions::default()).unwrap();
    let cost = &Layout::m15().cost;
    let (x, y) = (cost.right - cost.diameter / 2., cost.center_y);
    assert_eq!(image.get_pixel(x as u32, y as u32).0, [0, 0, 255, 255]);
}

#[test]
fn a_layer_override_replaces_the_layer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = Card::from_toml("name = \"Shock\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n").unwrap();
    let before = middle(&card, root);
    solid(&root.join("template/cards/textbox_Shock.png"), [10, 20, 30, 255]);
    assert_eq!(middle(&card, root), [10, 20, 30, 255]);
    assert_ne!(before, [10, 20, 30, 255]);
}

#[test]
fn overrides_added_and_removed_between_renders_are_followed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut card = Card::from_toml("name = \"Shock\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n").unwrap();
    std::fs::create_dir_all(root.join("template/cards/red")).unwrap();
    let before = middle(&card, root);
    let pause = || std::thread::sleep(std::time::Duration::from_millis(20));
    pause();
    solid(&root.join("template/cards/red/textbox_Shock.png"), [10, 20, 30, 255]);
    assert_eq!(middle(&card, root), [10, 20, 30, 255], "added in a subfolder after a render");
    pause();
    solid(&root.join("template/cards/red/textbox_Shock-2.png"), [40, 50, 60, 255]);
    card.parts.insert("textbox".into(), 2);
    assert_eq!(middle(&card, root), [40, 50, 60, 255], "a second version, chosen");
    pause();
    std::fs::remove_file(root.join("template/cards/red/textbox_Shock-2.png")).unwrap();
    assert_eq!(middle(&card, root), [10, 20, 30, 255], "the chosen version removed");
    pause();
    std::fs::remove_file(root.join("template/cards/red/textbox_Shock.png")).unwrap();
    assert_eq!(middle(&card, root), before);
}

#[test]
fn available_parts_and_their_sources() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = island();
    let parts = super::available(&card, root);
    for part in ["frame", "border", "window", "title", "type", "textbox", "setsymbol", "landsymbol", "mana-t", "mana-u"]
    {
        assert!(parts.contains(&part.to_string()), "{part} in {parts:?}");
    }
    assert!(!parts.contains(&"pt".to_string()) && !parts.contains(&"crown".to_string()));
    let set = SetMeta::default();
    let (svg, ext) = super::source(&card, &set, root, "landsymbol").unwrap();
    assert_eq!(ext, "svg");
    assert!(String::from_utf8_lossy(&svg).contains("<svg"));
    let (png, ext) = super::source(&card, &set, root, "textbox").unwrap();
    assert_eq!(ext, "png");
    let image = image::load_from_memory(&png).unwrap();
    let panel = Layout::m15().rules.panel;
    assert!(image.width() as f32 >= panel.w * 2. - 1., "at the template's 2× scale");
}

/// A set from someone else names a file outside it, in its template's
/// manifest or as its set symbol, with `..` or a full path: Override Part
/// never starts a part from it, so its content never lands in the set
/// (from where the history records it and a sync pushes it).
#[test]
fn a_part_never_starts_from_a_file_outside_the_set() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("template")).unwrap();
    let secret = dir.path().join("secret.svg");
    std::fs::write(&secret, "token = \"SECRET\"\n").unwrap();
    let full = secret.to_string_lossy().replace('\\', "/");
    std::fs::write(
        root.join("template/template.toml"),
        format!("[loyalty]\nplus = \"../../secret.svg\"\nminus = \"{full}\"\nzero = \"../../secret.svg\"\n"),
    )
    .unwrap();
    let walker =
        Card::from_toml("name = \"Jace\"\ntype_line = \"Legendary Planeswalker — Jace\"\nloyalty = \"3\"\n").unwrap();
    let mut set = SetMeta::default();
    invalidate_template(&root);
    let mut leaked = Vec::new();
    for symbol in ["../secret.svg", full.as_str()] {
        set.extra.insert("symbol".into(), toml::Value::String(symbol.into()));
        for part in ["loyaltyplus", "loyaltyminus", "loyaltyzero", "setsymbol"] {
            let source = crate::parts::source(&walker, &set, &root, part);
            if source.as_ref().is_some_and(|(bytes, _)| bytes.windows(6).any(|w| w == b"SECRET")) {
                leaked.push(format!("{part} (symbol {symbol})"));
            }
        }
    }
    assert!(leaked.is_empty(), "started from the file outside the set: {leaked:?}");
}

/// A template behind a link out of the set nobody allowed on this
/// computer: drawn as before, but Override Part copies nothing from it.
#[cfg(unix)]
#[test]
fn a_part_never_starts_from_a_linked_template_nobody_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    let shared = dir.path().join("shared template");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
    svg_disc(&shared.join("loyalty/plus.svg"), "#123456");
    std::fs::write(shared.join("template.toml"), "[loyalty]\nplus = \"loyalty/plus.svg\"\n").unwrap();
    std::os::unix::fs::symlink(&shared, root.join("template")).unwrap();
    let walker =
        Card::from_toml("name = \"Jace\"\ntype_line = \"Legendary Planeswalker — Jace\"\nloyalty = \"3\"\n").unwrap();
    invalidate_template(&root);
    let set = SetMeta::default();
    let source = crate::parts::source(&walker, &set, &root, "loyaltyplus");
    assert!(source.is_none_or(|(bytes, _)| !String::from_utf8_lossy(&bytes).contains("#123456")), "copied");
    let link = crate::parts::source_link(&walker, &set, &root, "loyaltyplus").expect("why not");
    assert_eq!(link.key.link, "template");
    card::links::allow(link.key);
    let (bytes, ext) = crate::parts::source(&walker, &set, &root, "loyaltyplus").unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("#123456") && ext == "svg");
}
