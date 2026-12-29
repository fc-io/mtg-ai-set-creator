//! An MSE card (`card:` block) as a card file, and the set's `set_info`
//! as `set.toml`. What has no field here is kept in the card's `[mse]`
//! table (the set's, in `set.toml`), as MSE wrote it, so an export puts it
//! back; what is lost or changed is a warning.

use std::collections::BTreeSet;

use card::frame_color::FrameColor;
use card::{Card, CardLayout, Face, SetMeta, SplitKind};

use crate::fields::{self, suffix};
use crate::frame::from_mse;
use crate::package::Package;
use crate::tags;
use crate::tree::{self, Entry};

/// The table unknown MSE fields are kept in, in a card file and in
/// `set.toml`: `[mse]`.
pub const STASH: &str = "mse";

/// A card read from the package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Converted {
    pub card: Card,
    /// The card's images: (face index, file name in the package).
    pub images: Vec<(usize, String)>,
    /// What was lost or changed, for the report.
    pub warnings: Vec<String>,
    /// The MSE fields kept in `[mse]`.
    pub kept: Vec<String>,
}

/// Face fields: their base names, `_2`… for later faces.
const FACE_FIELDS: [&str; 14] = [
    "name",
    "casting_cost",
    "super_type",
    "sub_type",
    "rule_text",
    "flavor_text",
    "power",
    "toughness",
    "loyalty",
    "illustrator",
    "image",
    "card_color",
    "special_text",
    "chapter_text",
];

/// Fields read whatever the face: shared ones, and those MSE writes for
/// itself (times, the stylesheet's version, empty art slots).
const CARD_FIELDS: [&str; 8] = [
    "rarity",
    "custom_card_number",
    "border_color",
    "has_styling",
    "time_created",
    "time_modified",
    "stylesheet_version",
    "pt",
];

/// How many faces MSE's Magic templates have at most (`name_4`).
const MAX_FACES: usize = 4;

/// Reads one `card:` block; `None` for a card without a name.
pub fn convert_card(entry: &Entry, package: &Package) -> Option<Converted> {
    let get = |key: &str| entry.str(key);
    let name = tags::plain(get("name"));
    if name.is_empty() {
        return None;
    }
    let mut out = Converted::default();
    let mut used: BTreeSet<String> = CARD_FIELDS.iter().map(|key| key.to_string()).collect();
    for ix in 0..MAX_FACES {
        for field in FACE_FIELDS {
            used.insert(format!("{field}{}", suffix(ix)));
        }
    }

    // The layout, from the card's stylesheet (else the set's) and its option.
    let set_style = tree::get(&package.set, "stylesheet").map_or("", |e| e.value.trim());
    let card_style = get("stylesheet").trim();
    let style = if card_style.is_empty() { set_style } else { card_style };
    let dfc_type = entry
        .get("styling_data")
        .map(|data| data.str("dfc_type").to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let styling = tree::get(&package.set, "styling")?;
            Some(styling.get(&format!("magic-{style}"))?.str("dfc_type").to_string())
        })
        .unwrap_or_default();
    let faces_named = (1..MAX_FACES).filter(|ix| !tags::plain(get(&format!("name{}", suffix(*ix)))).is_empty()).max();
    let (mut layout, split_kind) = match fields::layout_of_stylesheet(style, &dfc_type) {
        Some((layout, kind)) => (Some(layout), kind),
        None => (None, None),
    };
    if layout.is_none() && faces_named.is_some() {
        layout = Some(CardLayout::Transform);
        out.warnings.push(format!(
            "has a second face ({}) but a one-face stylesheet ({style}): read as a transform card",
            tags::plain(get("name_2"))
        ));
    }
    let face_count = match layout {
        Some(layout) if layout.faces() > 1 || layout == CardLayout::Battle => faces_named.map_or(1, |ix| ix + 1),
        _ => 1,
    };

    let keywords = crate::keywords::of_package(package);
    let mut card = Card::named(name.clone());
    let front = read_face(entry, 0, layout, &keywords, &mut out);
    card.mana_cost = front.mana_cost;
    card.color = front.color;
    card.type_line = front.type_line;
    card.rules_text = front.rules_text;
    card.flavor_text = front.flavor_text;
    card.power = front.power;
    card.toughness = front.toughness;
    card.loyalty = front.loyalty;
    card.defense = front.defense;
    card.artist = front.artist;
    for ix in 1..face_count {
        let mut face = read_face(entry, ix, layout, &keywords, &mut out);
        if face.artist == card.artist {
            face.artist = None;
        }
        card.faces.push(face);
    }
    // MSE writes the frame color it shows; it's only kept where the
    // face's own mana cost and type line wouldn't give it.
    let derived = |name: &str, cost: &Option<String>, types: &Option<String>| {
        let card = Card { mana_cost: cost.clone(), type_line: types.clone(), ..Card::named(name) };
        FrameColor::derived(&card)
    };
    let parsed = |color: &Option<String>| color.as_deref().and_then(FrameColor::parse_lenient).map(|(color, _)| color);
    if parsed(&card.color) == Some(derived(&card.name, &card.mana_cost, &card.type_line)) {
        card.color = None;
    }
    for face in &mut card.faces {
        if parsed(&face.color) == Some(derived(&face.name, &face.mana_cost, &face.type_line)) {
            face.color = None;
        }
    }
    // MSE's words as it wrote them, where they aren't ours ("blue, red,
    // multicolor, horizontal"; "white, green, hybrid", drawn green
    // first), are kept.
    for ix in 0..MAX_FACES {
        let key = format!("card_color{}", suffix(ix));
        let raw = tags::plain(get(&key));
        if !raw.is_empty() && from_mse(&raw).is_none_or(|(color, dropped)| !dropped.is_empty() || color.name() != raw) {
            used.remove(&key);
        }
    }
    if face_count == 1 && faces_named.is_some() {
        out.warnings.push(format!(
            "its second face ({}) isn't read: a {} card has one face",
            tags::plain(get("name_2")),
            style
        ));
    }

    let (rarity, lossy) = fields::rarity_from_mse(get("rarity"));
    card.rarity = Some(rarity.name().to_string());
    if lossy {
        out.warnings.push(format!("rarity “{}” is {} here", get("rarity").trim(), rarity.name()));
        used.remove("rarity");
    }
    card.collector_number = Some(get("custom_card_number").trim().to_string()).filter(|n| !n.is_empty());
    // MSE's border is a color, its choices written as rgb().
    match get("border_color").replace(' ', "").to_ascii_lowercase().as_str() {
        "" | "black" | "rgb(0,0,0)" => {}
        "white" | "rgb(255,255,255)" => card.border = Some("white".into()),
        "silver" | "rgb(200,200,200)" => card.border = Some("silver".into()),
        _ => {
            used.remove("border_color");
            out.warnings.push(format!("border “{}” is black here (kept in [mse])", get("border_color").trim()));
        }
    }

    // The layout field only when the type line wouldn't say it.
    if let Some(layout) = layout {
        let inferred = Card { layout: None, ..card.clone() }.card_layout();
        if layout != inferred {
            card.layout = Some(layout.name().to_string());
        }
        if layout == CardLayout::Split && split_kind == Some(SplitKind::Aftermath) {
            card.split_kind = Some("aftermath".into());
        }
    }
    if layout == Some(CardLayout::Saga) {
        for n in 1..=20 {
            used.insert(format!("level_{n}_text"));
        }
    }
    if layout == Some(CardLayout::Leveler) {
        for key in ["level_1", "level_2", "level_2_text", "level_3_text"] {
            used.insert(key.to_string());
        }
    }
    if card.loyalty.is_some() || (1..=16).any(|n| !get(&format!("loyalty_cost_{n}")).is_empty()) {
        for n in 1..=16 {
            used.insert(format!("loyalty_cost_{n}"));
        }
    }

    // Images, for the faces that want art of their own.
    for ix in 0..face_count.max(1) {
        let file = get(&format!("image{}", suffix(ix))).trim();
        if file.is_empty() {
            continue;
        }
        if !card.face_wants_art(ix) {
            out.warnings.push(format!(
                "image{} isn't used: a {} card has one art",
                suffix(ix),
                card.card_layout().name()
            ));
        } else if package.files.contains_key(file) {
            out.images.push((ix, file.to_string()));
        } else {
            out.warnings.push(format!("its image {file} isn't in the package"));
        }
    }

    // Everything else that has a value goes in [mse].
    let mut stash = toml::Table::new();
    for field in &entry.nested {
        let empty = field.value.trim().is_empty() || field.value.trim() == "<i-flavor></i-flavor>";
        if used.contains(&field.key) || empty || stash.contains_key(&field.key) {
            continue;
        }
        if field.key == "styling_data" && get("has_styling").trim() != "true" {
            continue;
        }
        if field.key.starts_with("image") || field.key.starts_with("mainframe_image") {
            // An image of a face this card doesn't have.
            continue;
        }
        stash.insert(field.key.clone(), toml::Value::String(field.value.clone()));
        out.kept.push(field.key.clone());
    }
    if lossy {
        stash.insert("rarity".into(), toml::Value::String(get("rarity").trim().to_string()));
    }
    if !stash.is_empty() {
        card.extra.insert(STASH.into(), toml::Value::Table(stash));
    }
    out.card = card;
    Some(out)
}

/// One face's fields (`_2` for the second), as a [`Face`].
fn read_face(
    entry: &Entry,
    ix: usize,
    layout: Option<CardLayout>,
    keywords: &[card::keywords::Keyword],
    out: &mut Converted,
) -> Face {
    let s = suffix(ix);
    let get = |key: &str| entry.str(&format!("{key}{s}"));
    let some = |text: String| Some(text).filter(|text| !text.is_empty());
    let super_type = tags::plain(get("super_type"));
    let types = fields::join_type_line(&super_type, &tags::plain(get("sub_type")));
    let mut rules = if layout == Some(CardLayout::Saga) {
        saga_text(entry, &s)
    } else if layout == Some(CardLayout::Leveler) && ix == 0 {
        leveler_text(entry, keywords)
    } else {
        rules(&crate::keywords::strip_auto_reminders(get("rule_text"), keywords))
    };
    if ix == 0 {
        let mainframe = rules.is_empty()
            && layout.is_none()
            && super_type.split_whitespace().any(|word| word.eq_ignore_ascii_case("planeswalker"));
        let mut lines = if mainframe {
            planeswalker_abilities(entry, keywords)
        } else {
            rules.lines().map(str::to_string).collect()
        };
        add_loyalty_costs(entry, &mut lines);
        if mainframe {
            lines.retain(|line| !line.is_empty());
        }
        rules = lines.join("\n");
    }
    let loyalty = some(tags::plain(get("loyalty")));
    let battle = types.to_ascii_lowercase().contains("battle");
    let color = tags::plain(get("card_color"));
    let parsed = from_mse(&color);
    match &parsed {
        None if !color.is_empty() => out
            .warnings
            .push(format!("frame color “{color}”{} is drawn from the mana cost here (kept in [mse])", face_label(ix))),
        Some((drawn, dropped)) if !dropped.is_empty() => out.warnings.push(format!(
            "frame color “{color}”{} is drawn as “{}” here, without {} (kept in [mse])",
            face_label(ix),
            drawn.name(),
            dropped.join(", ")
        )),
        _ => {}
    }
    let frame = parsed.map(|(color, _)| color.name());
    Face {
        name: tags::plain(get("name")),
        mana_cost: some(cost(get("casting_cost"))),
        color: frame,
        type_line: some(types),
        rules_text: some(rules),
        flavor_text: some(text(get("flavor_text"))),
        power: some(tags::plain(get("power"))),
        toughness: some(tags::plain(get("toughness"))),
        loyalty: if battle { None } else { loyalty.clone() },
        defense: if battle { loyalty } else { None },
        artist: some(tags::plain(get("illustrator"))),
        ..Default::default()
    }
}

/// A casting cost as braces; one in braces already stays.
fn cost(value: &str) -> String {
    let raw = tags::plain(value);
    if raw.contains('{') { raw } else { crate::mana::from_mse(&raw) }
}

fn face_label(ix: usize) -> String {
    if ix == 0 { String::new() } else { format!(" (face {})", ix + 1) }
}

/// Tagged multi-line text as a card file's: tags dropped, symbols in
/// braces, each line's trailing spaces and blank lines at the ends gone.
fn text(value: &str) -> String {
    tidy(&tags::from_mse(value))
}

/// [`text`] for rules text: MSE's `<i>` kept as italics.
fn rules(value: &str) -> String {
    tidy(&tags::rules_from_mse(value))
}

fn tidy(plain: &str) -> String {
    let lines: Vec<&str> = plain.split('\n').map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').trim().to_string()
}

/// A saga's text: MSE's `special_text` (the chapters as printed), else its
/// reminder (`chapter_text`) and one `I — …` line per `level_N_text`.
fn saga_text(entry: &Entry, s: &str) -> String {
    let special = rules(entry.str(&format!("special_text{s}")));
    if !special.is_empty() {
        return special;
    }
    let mut lines = vec![rules(entry.str(&format!("chapter_text{s}")))];
    for n in 1..=20 {
        let chapter = rules(entry.str(&format!("level_{n}_text")));
        if !chapter.is_empty() {
            lines.push(format!("{} — {chapter}", fields::roman(n)));
        }
    }
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

/// A leveler's text as a card file has it (`card::leveler`): MSE's
/// m15-leveler has the card's own text in `rule_text`, then two level
/// bands, each its range in `level_1`/`level_2`, its P/T in
/// `power_2`/`toughness_2`, `power_3`/`toughness_3` and its text in
/// `level_2_text`/`level_3_text`. Older frames use `rule_text_2` and
/// `rule_text_3` for those bands, not for separate faces.
fn leveler_text(entry: &Entry, keywords: &[card::keywords::Keyword]) -> String {
    let rules_of = |key: &str| rules(&crate::keywords::strip_auto_reminders(entry.str(key), keywords));
    let mut lines = vec![rules_of("rule_text")];
    for n in 2..=3 {
        let label = tags::plain(entry.str(&format!("level_{}", n - 1)));
        let mut text = rules_of(&format!("level_{n}_text"));
        if text.is_empty() {
            text = rules_of(&format!("rule_text_{n}"));
        }
        let (power, toughness) =
            (tags::plain(entry.str(&format!("power_{n}"))), tags::plain(entry.str(&format!("toughness_{n}"))));
        if label.is_empty() && text.is_empty() && power.is_empty() && toughness.is_empty() {
            continue;
        }
        lines.push(format!("LEVEL {}", label.trim_start_matches("LEVEL").trim()));
        if !power.is_empty() || !toughness.is_empty() {
            lines.push(format!("{power}/{toughness}"));
        }
        lines.push(text);
    }
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

/// Mainframe planeswalkers can have no rule_text. Take the printed block
/// once, or the individual boxes. Empty boxes still count for cost numbering.
fn planeswalker_abilities(entry: &Entry, keywords: &[card::keywords::Keyword]) -> Vec<String> {
    let read = |key: &str| rules(&crate::keywords::strip_auto_reminders(entry.str(key), keywords));
    let printed = read("special_text");
    let mut abilities: Vec<String> = if printed.is_empty() {
        (1..=16).map(|n| read(&format!("level_{n}_text"))).collect()
    } else {
        printed.lines().map(str::to_string).collect()
    };
    // MSE prints costs as "[-2]: …". Leave other bracketed text alone.
    for line in &mut abilities {
        if let Some((cost, rest)) = line.strip_prefix('[').and_then(|s| s.split_once("]:")) {
            let plain = format!("{cost}: {}", rest.trim_start());
            if fields::loyalty_cost(&plain).is_some() {
                *line = plain;
            }
        }
    }
    abilities
}

/// Add loyalty_cost_N to ability N unless the cost was already printed.
fn add_loyalty_costs(entry: &Entry, lines: &mut [String]) {
    for (ix, line) in lines.iter_mut().take(16).enumerate() {
        if line.is_empty() || fields::loyalty_cost(line).is_some() {
            continue;
        }
        let cost = tags::plain(entry.str(&format!("loyalty_cost_{}", ix + 1)));
        if !cost.is_empty() {
            *line = format!("{cost}: {line}");
        }
    }
}

/// Top-level keys MSE writes for itself, not kept.
const SET_NOISE: [&str; 6] = ["mse_version", "game", "card", "version_control", "apprentice_code", "set_info"];

/// The set's metadata from `set_info`: `title` is the name (else
/// `fallback_name`), `set_code` the code, `description`, `copyright` a
/// field of its own, custom keywords its `[[keywords]]`
/// ([`crate::keywords`]); the rest of `set_info` and the set's
/// stylesheet and styling go in `[mse]`. Returns warnings too.
pub fn convert_set(package: &Package, fallback_name: &str) -> (SetMeta, Vec<String>) {
    let mut warnings = Vec::new();
    let info = tree::get(&package.set, "set_info").cloned().unwrap_or_default();
    let title = tags::plain(info.str("title"));
    let mut set = SetMeta {
        name: if title.is_empty() { fallback_name.to_string() } else { title },
        code: tags::plain(info.str("set_code")),
        description: text(info.str("description")),
        ..Default::default()
    };
    if set.code.is_empty() {
        set.code = card::cockatrice::set_code(&set);
    }
    set.copyright = tags::plain(info.str("copyright"));
    let mut stash = toml::Table::new();
    let mut info_stash = toml::Table::new();
    for field in &info.nested {
        // The symbol becomes the set's symbol.svg (`crate::write`).
        if !matches!(field.key.as_str(), "title" | "set_code" | "description" | "copyright" | "symbol")
            && !field.value.trim().is_empty()
        {
            info_stash.insert(field.key.clone(), toml::Value::String(field.value.clone()));
        }
    }
    for entry in &package.set {
        if SET_NOISE.contains(&entry.key.as_str()) || entry.value.trim().is_empty() {
            continue;
        }
        if entry.key == "keyword" {
            let (keyword, lost) = crate::keywords::from_mse(entry);
            warnings.extend(lost);
            if !keyword.name.is_empty() && !set.keywords.iter().any(|k| k.name == keyword.name) {
                set.keywords.push(keyword);
            }
        } else if !stash.contains_key(&entry.key) {
            stash.insert(entry.key.clone(), toml::Value::String(entry.value.clone()));
        }
    }
    if !info_stash.is_empty() {
        stash.insert("set_info".into(), toml::Value::Table(info_stash));
    }
    if !stash.is_empty() {
        set.extra.insert(STASH.into(), toml::Value::Table(stash));
    }
    (set, warnings)
}
