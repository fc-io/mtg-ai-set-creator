//! Exports a set to a Cockatrice custom card database
//! (`<cockatrice_carddatabase version="4">`), the format Cockatrice reads
//! from its `customsets` folder. Field conventions follow Fredrik's
//! `mse_to_cockatrice.py`: rules text with the flavor text after a blank
//! line, mana costs without braces, the main type picked from the type line.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::cockatrice_ids::{self, SetIds};
use crate::mana::{self, ManaColor};
use crate::project::{self, slug};
use crate::{Card, CardLayout, SetMeta};

/// The folder exports go to: `<set>/export`.
pub const EXPORT_DIR: &str = "export";
/// The card images' folder inside [`EXPORT_DIR`].
pub const IMAGES_DIR: &str = "images";

/// `<set>/export/images/<card>.png`, the image `render` writes for a card.
pub fn image_path(root: &Path, card: &Card) -> PathBuf {
    root.join(EXPORT_DIR).join(IMAGES_DIR).join(format!("{}.png", slug(&card.name)))
}

/// The images an export of a set's cards writes, side by side: a card's
/// front at `<card>.png` ([`image_path`]), a double-faced card's back at
/// `<back>.png` (where the database's back side points), or at
/// `<card>-<back>.png` when another image of the export has that name too
/// (two cards transforming into faces of the same name, or a card named
/// as another's back), so each back is a file of its own.
pub struct ImagePaths {
    dir: PathBuf,
    /// How many images of the export would be named each slug.
    claims: HashMap<String, usize>,
}

impl ImagePaths {
    /// The images for `cards`, the whole set being exported.
    pub fn new(root: &Path, cards: &[Card]) -> Self {
        let mut claims = HashMap::<String, usize>::new();
        for card in cards {
            *claims.entry(slug(&card.name)).or_default() += 1;
            for face in 1..card.sides() {
                if let Some(side) = card.face(face) {
                    *claims.entry(slug(&side.name)).or_default() += 1;
                }
            }
        }
        ImagePaths { dir: root.join(EXPORT_DIR).join(IMAGES_DIR), claims }
    }

    /// The image of `card`'s side `face` (0 the front).
    pub fn side(&self, card: &Card, face: usize) -> PathBuf {
        let front = slug(&card.name);
        let name = match card.face(face).filter(|_| face > 0) {
            None => front,
            Some(side) => {
                let back = slug(&side.name);
                if self.claims.get(&back).copied().unwrap_or(0) > 1 { format!("{front}-{back}") } else { back }
            }
        };
        self.dir.join(format!("{name}.png"))
    }
}

/// The set code Cockatrice gets: the set's code in upper case letters and
/// digits, or one made from its name.
pub fn set_code(set: &SetMeta) -> String {
    let clean = |text: &str| -> String {
        text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
    };
    let code = clean(&set.code);
    let code = if code.is_empty() { clean(&set.name).chars().take(5).collect() } else { code };
    if code.is_empty() { "CSTM".into() } else { code.chars().take(8).collect() }
}

/// `{2}{W}{U}` → `2WU`, `{G/W}` → `G/W`, as the script writes them.
pub fn mana_cost(cost: &str) -> String {
    mana::symbols(cost).into_iter().map(|s| s.0).collect()
}

/// The card's colors as Cockatrice writes them: `WU`.
pub fn colors(card: &Card) -> String {
    card.colors()
        .into_iter()
        .map(|color| match color {
            ManaColor::White => 'W',
            ManaColor::Blue => 'U',
            ManaColor::Black => 'B',
            ManaColor::Red => 'R',
            ManaColor::Green => 'G',
        })
        .collect()
}

const MAIN_TYPES: [&str; 14] = [
    "Planeswalker",
    "Creature",
    "Land",
    "Artifact",
    "Enchantment",
    "Instant",
    "Sorcery",
    "Battle",
    "Conspiracy",
    "Phenomenon",
    "Plane",
    "Scheme",
    "Tribal",
    "Vanguard",
];

/// The card's main type, as Cockatrice sorts by: `Artifact Creature —
/// Golem` → `Creature`.
pub fn main_type(type_line: &str) -> String {
    let left = type_line.split(['—', '-']).next().unwrap_or("").trim();
    if let Some(def) = crate::card_types::Catalog::default().matching(left) {
        return def.name.clone();
    }
    let words: Vec<&str> = left.split_whitespace().collect();
    MAIN_TYPES
        .iter()
        .find(|major| words.iter().any(|w| w.eq_ignore_ascii_case(major)))
        .map(|major| major.to_string())
        .unwrap_or_else(|| left.to_string())
}

/// Which row of the table a card goes to: lands 0, creatures,
/// planeswalkers and battles 2, the rest 3.
fn table_row(main_type: &str) -> u8 {
    match main_type {
        "Land" => 0,
        "Creature" | "Planeswalker" | "Battle" => 2,
        _ => 3,
    }
}

/// Rules text (its italics tags dropped: Cockatrice shows plain text),
/// then the flavor text after a blank line.
fn text(card: &Card) -> String {
    let rules = crate::rules_markup::plain(card.rules_text.as_deref().unwrap_or(""));
    let rules = rules.trim();
    let flavor = card.flavor_text.as_deref().unwrap_or("").trim();
    match (rules.is_empty(), flavor.is_empty()) {
        (false, false) => format!("{rules}\n\n{flavor}"),
        (false, true) => rules.to_string(),
        (true, false) => flavor.to_string(),
        (true, true) => String::new(),
    }
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            ch => out.push(ch),
        }
    }
    out
}

fn element(out: &mut String, indent: &str, name: &str, value: &str) {
    if !value.is_empty() {
        out.push_str(&format!("{indent}<{name}>{}</{name}>\n", escape(value)));
    }
}

/// The database for `set` and `cards`. `picurl` gives the image URL of a
/// card's side (one of `cards`, and 0 for the front or a card that isn't
/// double-faced), if it has one. Without IDs, which only a set's files have
/// ([`export`]).
pub fn to_xml(set: &SetMeta, cards: &[Card], picurl: impl Fn(&Card, usize) -> Option<String>) -> String {
    write_xml(set, cards, picurl, |_, _| None)
}

/// [`to_xml`], with `uuid` giving the ID of a side of the card at an index
/// of `cards` ([`crate::cockatrice_ids`]).
pub(crate) fn write_xml(
    set: &SetMeta,
    cards: &[Card],
    picurl: impl Fn(&Card, usize) -> Option<String>,
    uuid: impl Fn(usize, usize) -> Option<String>,
) -> String {
    let code = set_code(set);
    let long_name = if set.name.trim().is_empty() { code.clone() } else { set.name.trim().to_string() };
    let release = set
        .extra
        .get("release_date")
        .and_then(|value| value.as_str().map(str::to_string).or_else(|| Some(value.to_string())))
        .unwrap_or_default();

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<cockatrice_carddatabase version=\"4\">\n  <sets>\n    <set>\n");
    element(&mut out, "      ", "name", &code);
    element(&mut out, "      ", "longname", &long_name);
    element(&mut out, "      ", "settype", "Custom");
    element(&mut out, "      ", "releasedate", &release);
    out.push_str("    </set>\n  </sets>\n  <cards>\n");

    for (ix, original) in cards.iter().enumerate() {
        // In the set's language: the names, types and texts drawn.
        let card = &*set.bind(original);
        let card = &*crate::lang::shown::with_shown_rules(card, set);
        for entry in entries(card, &set.locale) {
            let url = picurl(original, entry.face);
            write_card(&mut out, &code, ix, &entry, url, uuid(ix, entry.face));
        }
    }
    out.push_str("  </cards>\n</cockatrice_carddatabase>\n");
    out
}

/// The name the export of `card`'s set gives it, a double-faced card its
/// front's: what a deck for Cockatrice calls it ([`crate::deck_list`]).
pub fn exported_name(card: &Card, set: &SetMeta) -> String {
    let card = set.bind(card);
    entries(&card, &set.locale).first().map(|entry| entry.card.name.trim().to_owned()).unwrap_or_default()
}

/// Every name the export of `card`'s set gives it: a double-faced card has
/// one for each side.
pub(crate) fn exported_names(card: &Card, set: &SetMeta) -> Vec<String> {
    let entries = entries(&set.bind(card), &set.locale);
    entries.into_iter().map(|entry| entry.card.name.trim().to_owned()).collect()
}

/// One `<card>` of the database: a card, or one side of a double-faced
/// card.
struct Entry {
    /// What is written: the card, a side, or a split or adventure card
    /// with its faces' fields joined.
    card: Card,
    /// The card or the side drawn (in English).
    image: Card,
    /// Which side `image` is, for `picurl`.
    face: usize,
    layout: &'static str,
    side: &'static str,
    /// The other side's name, for `<related attach="transform">`.
    related: Option<String>,
    token: bool,
    /// The colors: a double-faced card's back has its front's.
    colors: String,
    /// The main card type, from the English type line (`Creature`), for
    /// `maintype` and the table row whatever the language.
    main: String,
}

/// `face` with the name, type line and texts it is drawn with in
/// `locale` (as it is in English).
fn shown(face: &Card, locale: &crate::lang::Locale) -> Card {
    let mut shown = face.clone();
    if !locale.is_english() {
        shown.name = locale.name(face).to_string();
        shown.type_line = Some(locale.type_line(face)).filter(|t| !t.is_empty());
        shown.rules_text = Some(locale.rules(face).to_string()).filter(|t| !t.is_empty());
        shown.flavor_text = Some(locale.flavor(face).to_string()).filter(|t| !t.is_empty());
    }
    // A structured custom counter has no equivalent in Cockatrice XML.
    if let Some(value) = face.counter_value(0)
        && let Some(name) = face.definition(0).and_then(|d| d.counter_label(&locale.code))
    {
        let rules = shown.rules_text.as_deref().unwrap_or("");
        shown.rules_text = Some(format!("{name}: {value}\n{rules}"));
    }
    shown
}

/// The entries for `card`, as Cockatrice's own Oracle import makes them:
/// a double-faced card is one entry per side, linked as transforming
/// into each other; a split, adventure or flip card one entry named
/// `Fire // Ice` whose costs, types and texts are its faces' joined with
/// ` // ` (texts with a `---` line between).
fn entries(card: &Card, locale: &crate::lang::Locale) -> Vec<Entry> {
    let layout = card.card_layout();
    let token = layout == CardLayout::Token;
    let main_of = |face: &Card| {
        face.definition(0)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| main_type(face.type_line.as_deref().unwrap_or("").trim()))
    };
    if layout.double_faced() && card.face_count() > 1 {
        let faces = card.face_cards();
        let names: Vec<String> = faces.iter().map(|face| locale.name(face).trim().to_string()).collect();
        return faces
            .into_iter()
            .enumerate()
            .map(|(ix, face)| Entry {
                card: shown(&face, locale),
                main: main_of(&face),
                image: face,
                face: ix,
                layout: layout.name(),
                side: if ix == 0 { "front" } else { "back" },
                related: Some(names[if ix == 0 { 1 } else { 0 }].clone()),
                token,
                colors: colors(card),
            })
            .collect();
    }
    let front = card.face(0).unwrap_or_else(|| card.clone());
    let mut main = main_of(&front);
    let mut joined = shown(&front, locale);
    if matches!(layout, CardLayout::Split | CardLayout::Adventure | CardLayout::Flip) && card.face_count() > 1 {
        let english = card.face_cards();
        let faces: Vec<Card> = english.iter().map(|face| shown(face, locale)).collect();
        let join = |faces: &[Card], field: fn(&Card) -> Option<&str>, sep: &str| -> Option<String> {
            let parts: Vec<&str> = faces.iter().map(|f| field(f).unwrap_or("").trim()).collect();
            parts.iter().any(|p| !p.is_empty()).then(|| parts.join(sep))
        };
        main = main_type(&join(&english, |f| f.type_line.as_deref(), " // ").unwrap_or_default());
        joined.name = faces.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(" // ");
        joined.mana_cost = join(&faces, |f| f.mana_cost.as_deref(), " // ");
        joined.type_line = join(&faces, |f| f.type_line.as_deref(), " // ");
        joined.rules_text = Some(faces.iter().map(text).collect::<Vec<_>>().join("\n\n---\n\n"));
        joined.flavor_text = None;
    }
    vec![Entry {
        image: card.clone(),
        face: 0,
        card: joined,
        main,
        // The frame override is visual. Even a real planeswalker is a
        // normal single-sided card in Cockatrice.
        layout: layout.rules_name(),
        side: "front",
        related: None,
        token,
        colors: colors(card),
    }]
}

fn write_card(out: &mut String, code: &str, ix: usize, entry: &Entry, picurl: Option<String>, uuid: Option<String>) {
    let card = &entry.card;
    let cost = card.mana_cost.as_deref().unwrap_or("");
    let type_line = card.type_line.as_deref().unwrap_or("").trim();
    let main = entry.main.clone();
    let colors = &entry.colors;
    out.push_str("    <card>\n");
    element(out, "      ", "name", card.name.trim());
    element(out, "      ", "text", &text(card));
    out.push_str("      <prop>\n");
    element(out, "        ", "layout", entry.layout);
    element(out, "        ", "side", entry.side);
    element(out, "        ", "type", type_line);
    element(out, "        ", "maintype", &main);
    let costs: Vec<String> = cost.split(" // ").map(mana_cost).collect();
    element(out, "        ", "manacost", &costs.join(" // "));
    let cmc = if entry.side == "back" { 0 } else { entry.image.mana_value() };
    element(out, "        ", "cmc", &cmc.to_string());
    element(out, "        ", "colors", colors);
    element(out, "        ", "coloridentity", colors);
    if card.has_power_toughness() {
        let pt = card.pt_text();
        element(out, "        ", "pt", &pt);
    }
    element(out, "        ", "loyalty", card.loyalty.as_deref().unwrap_or(""));
    element(out, "        ", "defense", card.defense.as_deref().unwrap_or(""));
    out.push_str("      </prop>\n");

    let num = card.collector_number.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| (ix + 1).to_string());
    let mut attrs = format!("rarity=\"{}\" num=\"{}\"", card.rarity().name(), escape(num.trim()));
    if let Some(url) = picurl {
        attrs.push_str(&format!(" picurl=\"{}\"", escape(&url)));
    }
    if let Some(uuid) = uuid {
        attrs.push_str(&format!(" uuid=\"{}\"", escape(&uuid)));
    }
    out.push_str(&format!("      <set {attrs}>{}</set>\n", escape(code)));
    if let Some(related) = &entry.related {
        out.push_str(&format!("      <related attach=\"transform\">{}</related>\n", escape(related)));
    }
    if entry.token {
        element(out, "      ", "token", "1");
    }
    let table_row =
        if entry.image.definition(0).is_some_and(|d| d.attackable) { 2 } else { table_row(&main) }.to_string();
    element(out, "      ", "tablerow", &table_row);
    out.push_str("    </card>\n");
}

/// The set's cards in file order; files that don't parse are skipped and
/// returned with their error.
pub fn load_cards(root: &Path) -> (Vec<Card>, Vec<(PathBuf, String)>) {
    let (cards, errors) = load_files(root);
    (cards.into_iter().map(|(_, card)| card).collect(), errors)
}

/// Something of each of some files.
type OfFiles<T> = Vec<(PathBuf, T)>;

/// [`load_cards`], each with its file.
fn load_files(root: &Path) -> (OfFiles<Card>, OfFiles<String>) {
    let mut cards = Vec::new();
    let mut errors = Vec::new();
    for path in project::card_files(root) {
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Card::from_toml(&text).map_err(|e| e.to_string()))
        {
            Ok(card) => cards.push((path, card)),
            Err(err) => errors.push((path, err)),
        }
    }
    (cards, errors)
}

/// A `file://` URL for `path`.
pub fn file_url(path: &Path) -> String {
    let path = crate::platform::canonical_or_same(path);
    let mut url = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => url.push(byte as char),
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// Writes the set at `root` to `out` (default `<set>/export/<CODE>.xml`)
/// and returns the path written and the card files skipped. Cards whose
/// image is in `export/images/` ([`ImagePaths`]) point at it, and each has
/// its permanent ID ([`crate::cockatrice_ids`]) if the set has a history, or
/// the card one of Scryfall's.
pub fn export(root: &Path, out: Option<&Path>) -> anyhow::Result<(PathBuf, Vec<(PathBuf, String)>)> {
    let set = project::load_set(root)?;
    let (files, errors) = load_files(root);
    let (paths, cards): (Vec<PathBuf>, Vec<Card>) = files.into_iter().unzip();
    let images = ImagePaths::new(root, &cards);
    let set_ids = SetIds::of(root);
    let ids: HashMap<PathBuf, String> =
        crate::card_ids::ids(root).into_iter().map(|card| (card.path, card.id)).collect();
    let picurl = |card: &Card, face| {
        let image = images.side(card, face);
        image.exists().then(|| file_url(&image))
    };
    let uuid = |ix: usize, face| {
        let own = || Some(set_ids.as_ref()?.card(ids.get(&paths[ix])?, face));
        cockatrice_ids::scryfall(&set, &cards[ix], face).or_else(own)
    };
    let xml = write_xml(&set, &cards, picurl, uuid);
    let out = match out {
        Some(out) => out.to_path_buf(),
        None => root.join(EXPORT_DIR).join(format!("{}.xml", set_code(&set))),
    };
    project::atomic_write(&out, &xml)?;
    Ok((out, errors))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(toml: &str) -> Card {
        Card::from_toml(toml).unwrap()
    }

    #[test]
    fn planeswalker_frame_does_not_change_a_runes_type_or_counter_in_cockatrice() {
        let c = card("name='Stone'\ntype_line='Rune'\nlayout='planeswalker'\ngalder=3\nrules_text='−1: When hit.'");
        let xml = to_xml(&SetMeta::default(), &[c], |_, _| None);
        assert!(xml.contains("<layout>normal</layout>") && xml.contains("<maintype>Rune</maintype>"));
        assert!(xml.contains("<text>Galder: 3\n−1: When hit.</text>"));
        assert!(!xml.contains("<loyalty>3"));
    }

    #[test]
    fn legacy_rune_export_keeps_galder_readable_without_an_image() {
        let card = Card::from_toml("name = 'Stone'\ntype_line = 'Rune'\nstrength = 3\nrules_text = 'Burn.'").unwrap();
        let xml = to_xml(&SetMeta::default(), std::slice::from_ref(&card), |_, _| None);
        assert!(xml.contains("<text>Galder: 3\nBurn.</text>"));
        assert!(xml.contains("<tablerow>2</tablerow>"));
        assert!(!xml.contains("<loyalty>3") && !xml.contains("<defense>3"));
        let set = SetMeta { language: "sv".into(), locale: crate::lang::Locale::built_in("sv"), ..Default::default() };
        let sv = to_xml(&set, &[card], |_, _| None);
        assert!(sv.contains("<type>Runa</type>") && sv.contains("<maintype>Rune</maintype>"));
        assert!(sv.contains("<text>Galder: 3\nBurn.</text>"));
    }

    #[test]
    fn converts_fields() {
        assert_eq!(mana_cost("{2}{W}{U}"), "2WU");
        assert_eq!(mana_cost("{X}{G/W}"), "XG/W");
        let of = |toml: &str| colors(&Card::from_toml(&format!("name = \"A\"\n{toml}")).unwrap());
        assert_eq!(of("mana_cost = \"{1}{G/W}{U}\""), "WUG");
        assert_eq!(of("mana_cost = \"{0}\"\ncolor = \"red\""), "R");
        assert_eq!(of("mana_cost = \"{0}\"\ntype_line = \"Artifact\""), "");
        assert_eq!(main_type("Legendary Creature — Dragon"), "Creature");
        assert_eq!(main_type("Artifact Creature - Golem"), "Creature");
        assert_eq!(main_type("Legendary Planeswalker — Jace"), "Planeswalker");
        assert_eq!(main_type("Basic Land — Island"), "Land");
        assert_eq!(main_type("Artifact"), "Artifact");
        assert_eq!(main_type("Kindred Instant"), "Instant");
        assert_eq!(main_type("Legendary Rune"), "Rune");
        assert_eq!(main_type("Enchantment — Rune"), "Enchantment");
    }

    #[test]
    fn set_codes() {
        let set = |name: &str, code: &str| SetMeta { name: name.into(), code: code.into(), ..Default::default() };
        assert_eq!(set_code(&set("Alpha", "lea")), "LEA");
        assert_eq!(set_code(&set("My Cool Set", "")), "MYCOO");
        assert_eq!(set_code(&set("", "")), "CSTM");
    }

    #[test]
    fn writes_a_database() {
        let set = SetMeta { name: "Sample & Co".into(), code: "SMP".into(), ..Default::default() };
        let cards = vec![
            card(
                "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\n\
                 rarity = \"uncommon\"\ncollector_number = 2\nrules_text = \"Flying\\nVigilance\"\n\
                 flavor_text = \"Wings <of> light.\"\npower = 4\ntoughness = 4\n",
            ),
            card(
                "name = \"Jace\"\nmana_cost = \"{2}{U}{U}\"\ntype_line = \"Legendary Planeswalker — Jace\"\nloyalty = 3\nrarity = \"mythic\"\n",
            ),
        ];
        let xml = to_xml(&set, &cards, |card, _| (card.name == "Jace").then(|| "file:///tmp/jace.png".to_string()));
        assert!(xml.starts_with("<?xml"));
        assert!(xml.contains("<cockatrice_carddatabase version=\"4\">"));
        assert!(xml.contains("<longname>Sample &amp; Co</longname>"));
        assert!(xml.contains("<name>Serra Angel</name>"));
        assert!(xml.contains("<text>Flying\nVigilance\n\nWings &lt;of&gt; light.</text>"));
        assert!(xml.contains("<manacost>3WW</manacost>"));
        assert!(xml.contains("<cmc>5</cmc>"));
        assert!(xml.contains("<colors>W</colors>"));
        assert!(xml.contains("<maintype>Creature</maintype>"));
        assert!(xml.contains("<pt>4/4</pt>"));
        let spaced = card("name = \"Bear\"\ntype_line = \"Creature\"\npower = \" 2 \"\ntoughness = \"*\"\n");
        assert!(to_xml(&set, &[spaced], |_, _| None).contains("<pt>2/*</pt>"), "trimmed, as drawn");
        assert!(xml.contains("<set rarity=\"uncommon\" num=\"2\">SMP</set>"));
        assert!(xml.contains("<loyalty>3</loyalty>"));
        assert!(xml.contains("<set rarity=\"mythic\" num=\"2\" picurl=\"file:///tmp/jace.png\">SMP</set>"));
        assert!(xml.contains("<tablerow>2</tablerow>"));
        assert_eq!(xml.matches("<card>").count(), 2);
    }

    #[test]
    fn exports_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"T\"\ncode = \"tst\"\n").unwrap();
        project::create_card(dir.path(), &card("name = \"Sol Ring\"\nmana_cost = \"{1}\"\ntype_line = \"Artifact\"\n"))
            .unwrap();
        std::fs::write(dir.path().join("card/bad.toml"), "nope = ").unwrap();
        let image = image_path(dir.path(), &Card::named("Sol Ring"));
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        std::fs::write(&image, b"png").unwrap();
        let (out, errors) = export(dir.path(), None).unwrap();
        assert!(out.ends_with("export/TST.xml"));
        assert_eq!(errors.len(), 1);
        let xml = std::fs::read_to_string(out).unwrap();
        assert!(xml.contains("<name>Sol Ring</name>"));
        assert!(xml.contains("picurl=\"file://"));
        assert!(xml.contains("sol_ring.png"));
        assert!(xml.contains("<tablerow>3</tablerow>"));
        // A space (as in `card art/`) is percent-encoded.
        assert!(file_url(Path::new("/no such/card art/a b.png")).ends_with("/no%20such/card%20art/a%20b.png"));
    }

    #[test]
    fn writes_faces_as_cockatrice_does() {
        let delver = card(
            "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\ntype_line = \"Creature\"\n\n[[faces]]\nname = \"Aberration\"\ntype_line = \"Creature\"\n",
        );
        let fire = card(
            "name = \"Fire\"\nlayout = \"split\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant\"\nrules_text = \"Burn.\"\n\n[[faces]]\nname = \"Ice\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Instant\"\nrules_text = \"Tap.\"\n",
        );
        let soldier = card("name = \"Soldier\"\ntype_line = \"Token Creature — Soldier\"\n");
        let student = card(
            "name = \"Student\"\ntype_line = \"Creature\"\npower = \"1\"\ntoughness = \"1\"\nrules_text = \"Level up {W}\\nLEVEL 2-6\\n3/3\"\n",
        );
        let xml = to_xml(&SetMeta::default(), &[delver, fire, soldier, student], |card, face| {
            Some(format!("{}.png", card.face(face).unwrap().name))
        });
        assert!(xml.contains("<name>Aberration</name>"));
        assert!(xml.contains("<side>back</side>"));
        assert!(xml.contains("<related attach=\"transform\">Aberration</related>"));
        assert!(xml.contains("<related attach=\"transform\">Delver</related>"));
        assert!(xml.contains("picurl=\"Aberration.png\""));
        assert!(xml.contains("<name>Fire // Ice</name>"));
        assert!(xml.contains("<manacost>1R // 1U</manacost>"));
        assert!(xml.contains("<cmc>4</cmc>"));
        assert!(xml.contains("<text>Burn.\n\n---\n\nTap.</text>"));
        assert!(xml.contains("<colors>UR</colors>") || xml.contains("<colors>RU</colors>"));
        assert!(xml.contains("<token>1</token>"));
        assert!(xml.contains("<layout>token</layout>"));
        // A leveler as Cockatrice's own: its layout, its Oracle text.
        assert!(xml.contains("<layout>leveler</layout>"));
        assert!(xml.contains("<text>Level up {W}\nLEVEL 2-6\n3/3</text>"));
    }

    #[test]
    fn a_back_named_like_another_image_gets_its_cards_name_in_front() {
        let dfc = |front: &str, back: &str| {
            card(&format!(
                "name = \"{front}\"\nlayout = \"transform\"\ntype_line = \"Creature\"\n\n[[faces]]\nname = \"{back}\"\ntype_line = \"Creature\"\n"
            ))
        };
        let root = Path::new("/set");
        let cards = [
            dfc("Delver", "Aberration"),
            dfc("Pupil", "Aberration"),
            dfc("Moon Kid", "Wolf"),
            card("name = \"Wolf\"\n"),
            dfc("Bat", "Owl"),
        ];
        let paths = ImagePaths::new(root, &cards);
        let name = |card: &Card, face| paths.side(card, face).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(paths.side(&cards[0], 0), image_path(root, &cards[0]));
        assert_eq!(name(&cards[0], 1), "delver-aberration.png");
        assert_eq!(name(&cards[1], 1), "pupil-aberration.png");
        assert_eq!(name(&cards[2], 1), "moon_kid-wolf.png", "another card's front has the name");
        assert_eq!(name(&cards[3], 0), "wolf.png");
        assert_eq!(name(&cards[4], 1), "owl.png", "a back of its own keeps its name");
    }

    #[test]
    fn a_set_in_swedish_exports_its_names_types_and_texts() {
        let set = SetMeta { language: "sv".into(), locale: crate::lang::Locale::built_in("sv"), ..Default::default() };
        let angel = card(
            "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\nrules_text = \"Flying\"\npower = 4\ntoughness = 4\n\n\
             [lang.sv]\nname = \"Serraängel\"\nflavor_text = \"Ljus.\"\n",
        );
        let fire = card(
            "name = \"Fire\"\nlayout = \"split\"\ntype_line = \"Instant\"\nrules_text = \"Burn.\"\n\n[lang.sv]\nname = \"Eld\"\n\
             rules_text = \"Bränn.\"\n\n[[faces]]\nname = \"Ice\"\ntype_line = \"Sorcery\"\nrules_text = \"Tap.\"\n",
        );
        let xml = to_xml(&set, &[angel, fire], |card, face| Some(format!("{}.png", card.face(face).unwrap().name)));
        assert!(xml.contains("<name>Serraängel</name>"), "{xml}");
        assert!(xml.contains("<type>Varelse — Ängel</type>"));
        assert!(xml.contains("<maintype>Creature</maintype>"), "the English main type");
        assert!(xml.contains("<text>Flygande\n\nLjus.</text>"));
        assert!(xml.contains("picurl=\"Serra Angel.png\""), "the image by its English name");
        assert!(xml.contains("<name>Eld // Ice</name>"));
        assert!(xml.contains("<type>Omedelbar // Trolldom</type>"));
        assert!(xml.contains("<text>Bränn.\n\n---\n\nTap.</text>"));
        assert!(xml.contains("<maintype>Instant</maintype>"));
    }
}
