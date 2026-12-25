//! A set as a `.mse-set`: its `set` file in MSE's format (Magic, the
//! chosen stylesheet, `set_info` from `set.toml`, a `card:` block per card
//! with the fields MSE's Magic game has) and the art shown on each card
//! as `image1`, `image2`, …, as MSE names them. What a card's `[mse]`
//! table kept from an import goes back in.

use std::path::{Path, PathBuf};

use card::frame_color::FrameColor;
use card::{Card, CardLayout, SetMeta, art_versions, cockatrice, project};

use crate::fields::{self, suffix};
use crate::frame::{from_mse, to_mse};
use crate::import::STASH;
use crate::tags;
use crate::tree::{self, Entry};
use crate::write::{Warning, plural};

/// The MSE file version written, as MSE 2 writes it.
pub const MSE_VERSION: &str = "2.0.2";
/// The stylesheet a set goes out with unless one is chosen.
pub const DEFAULT_STYLESHEET: &str = "m15";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    /// The set's stylesheet (`m15`, `m15-altered`); multi-face cards,
    /// planeswalkers, sagas and tokens get their own.
    pub stylesheet: String,
    /// Put each card's art in the package.
    pub art: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { stylesheet: DEFAULT_STYLESHEET.into(), art: true }
    }
}

/// What an export did.
#[derive(Clone, Debug, Default)]
pub struct ExportReport {
    pub path: PathBuf,
    pub cards: usize,
    pub images: usize,
    pub warnings: Vec<Warning>,
    /// Card files that don't parse, not exported.
    pub skipped: Vec<(PathBuf, String)>,
}

impl ExportReport {
    pub fn summary(&self) -> String {
        let mut text = format!("Exported {} and {}", plural(self.cards, "card"), plural(self.images, "image"));
        if !self.skipped.is_empty() {
            text.push_str(&format!(" ({} invalid card files skipped)", self.skipped.len()));
        }
        text
    }
}

/// The stylesheet a set exports with by default: the one it was imported
/// with (`[mse] stylesheet` in `set.toml`), else [`DEFAULT_STYLESHEET`].
pub fn default_stylesheet(set: &SetMeta) -> String {
    stash(&set.extra)
        .and_then(|stash| stash.get("stylesheet"))
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|style| !style.is_empty())
        .unwrap_or(DEFAULT_STYLESHEET)
        .to_string()
}

/// Writes the set at `root` to `out` (a `.mse-set` zip).
pub fn export(root: &Path, out: &Path, options: &ExportOptions) -> anyhow::Result<ExportReport> {
    let set = project::load_set(root)?;
    let (cards, skipped) = cockatrice::load_cards(root);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut warnings = Vec::new();
    // The set symbol, as MSE's symbol1.mse-symbol.
    let symbol = card::set_symbol::resolved(root, &set);
    if let Some(named) = set.extra.get("symbol").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty())
        && !card::paths::is_inside(named)
    {
        warnings.push(Warning {
            card: None,
            message: match card::paths::device_part(named) {
                Some(name) => format!(
                    "set.toml's symbol {named} is named {name}, a name Windows keeps for a device, so it isn't in \
                     the export: rename the file"
                ),
                None => format!("set.toml's symbol {named} is outside the set, so it isn't in the export"),
            },
        });
    }
    let mut symbol_file = None;
    if let Some(symbol) = &symbol {
        match std::fs::read(root.join(symbol)) {
            Ok(data) => {
                let (text, lost) = crate::symbol::mse_text_of_svg(&data);
                warnings.extend(lost.into_iter().map(|message| Warning { card: None, message }));
                if let Some(text) = text {
                    files.push((SYMBOL_FILE.to_string(), text.into_bytes()));
                    symbol_file = Some(SYMBOL_FILE);
                }
            }
            Err(err) => {
                warnings.push(Warning { card: None, message: format!("the set symbol {symbol} isn't read: {err}") })
            }
        }
    }
    let mut held_back: Vec<(String, card::links::OutsideLink)> = Vec::new();
    let mut left_out: Vec<(String, String)> = Vec::new();
    let text = set_text(&set, &cards, options, symbol_file, &mut warnings, |card, ix| {
        if !options.art {
            return None;
        }
        let face = card.face(ix)?;
        // Only an image inside the set goes in, never a file outside it,
        // nor one behind a link out of it nobody allowed on this computer.
        if let Some(link) = art_versions::art_link(root, &face) {
            held_back.push((face.name.clone(), link));
            return None;
        }
        let Some(art) = art_versions::copyable_art(root, &face) else {
            if let Some(art) = art_versions::primary_art(root, &face).filter(|art| root.join(art).exists()) {
                let why = match card::paths::device_part(&art) {
                    Some(name) => format!(
                        "is named {name}, a name Windows keeps for a device, so it isn't in the export: rename the file"
                    ),
                    None if card::paths::is_inside(&art) => "isn't an image, so it isn't in the export".into(),
                    None => "is outside the set, so it isn't in the export".into(),
                };
                left_out.push((face.name.clone(), format!("its art {art} {why}")));
            }
            return None;
        };
        let bytes = std::fs::read(root.join(&art)).ok()?;
        let name = format!("image{}", files.len() + 1);
        files.push((name.clone(), bytes));
        Some(name)
    });
    for (card, message) in left_out {
        warnings.push(Warning { card: Some(card), message });
    }
    for (card, link) in held_back {
        warnings.push(Warning { card: Some(card), message: format!("its art is left out: {}", link.refusal()) });
    }
    crate::package::write_zip(out, &text, &files)?;
    let images = files.len() - usize::from(symbol_file.is_some());
    Ok(ExportReport { path: out.to_path_buf(), cards: cards.len(), images, warnings, skipped })
}

/// The set symbol's file in a package, as MSE names it.
pub const SYMBOL_FILE: &str = "symbol1.mse-symbol";

/// The `set` file for `set` and `cards`, its symbol `symbol` (a file in
/// the package). `image` is asked for each face's image (card, face
/// index) and returns its file name in the package.
pub fn set_text(
    set: &SetMeta,
    cards: &[Card],
    options: &ExportOptions,
    symbol: Option<&str>,
    warnings: &mut Vec<Warning>,
    mut image: impl FnMut(&Card, usize) -> Option<String>,
) -> String {
    let set_stash = stash(&set.extra).cloned().unwrap_or_default();
    let stashed = |key: &str| set_stash.get(key).map(value_text).filter(|value| !value.trim().is_empty());
    let same_style = stashed("stylesheet").is_some_and(|style| style.trim() == options.stylesheet);

    let mut entries = vec![Entry::text("mse_version", MSE_VERSION), Entry::text("game", "magic")];
    if let Some(version) = stashed("game_version") {
        entries.push(Entry::text("game_version", version));
    }
    entries.push(Entry::text("stylesheet", options.stylesheet.clone()));
    if same_style && let Some(version) = stashed("stylesheet_version") {
        entries.push(Entry::text("stylesheet_version", version));
    }

    let mut info = vec![Entry::text("title", set.name.clone())];
    if !set.description.trim().is_empty() {
        info.push(Entry::text("description", set.description.trim().to_string()));
    }
    if !set.copyright.is_empty() {
        info.push(Entry::text("copyright", set.copyright.clone()));
    }
    info.push(Entry::text("set_code", cockatrice::set_code(set)));
    if let Some(symbol) = symbol {
        info.push(Entry::text("symbol", symbol));
    }
    if let Some(toml::Value::Table(extra)) = set_stash.get("set_info") {
        for (key, value) in extra {
            if !info.iter().any(|entry| &entry.key == key) && key != "symbol" {
                info.push(Entry::text(key, value_text(value)));
            }
        }
    }
    entries.push(Entry::block("set_info", info));
    if same_style && let Some(styling) = stashed("styling") {
        entries.push(raw_block("styling", &styling));
    }

    for card in cards {
        entries.push(card_entry(card, warnings, &mut image));
    }

    for keyword in &set.keywords {
        entries.push(crate::keywords::to_mse(keyword));
    }
    // Keywords an import before [[keywords]] kept as MSE wrote them.
    if let Some(toml::Value::Array(keywords)) = set_stash.get("keywords") {
        for keyword in keywords {
            let block = raw_block("keyword", &value_text(keyword));
            let name = tags::plain(block.str("keyword"));
            if !set.keywords.iter().any(|k| k.name == name) {
                entries.push(block);
            }
        }
    }
    for (key, value) in &set_stash {
        let known = ["stylesheet", "stylesheet_version", "game_version", "styling", "keywords", "set_info"];
        if !known.contains(&key.as_str()) {
            entries.push(stashed_entry(key, value));
        }
    }
    entries.push(Entry::block("version_control", vec![Entry::text("type", "none")]));
    entries.push(Entry::text("apprentice_code", ""));
    tree::write(&entries)
}

/// One `card:` block.
fn card_entry(
    card: &Card,
    warnings: &mut Vec<Warning>,
    image: &mut impl FnMut(&Card, usize) -> Option<String>,
) -> Entry {
    let mut warn = |message: String| warnings.push(Warning { card: Some(card.name.clone()), message });
    let card_stash = stash(&card.extra).cloned().unwrap_or_default();
    let layout = card.card_layout();
    let mut out: Vec<Entry> = Vec::new();

    // The stylesheet: the one it was imported with if that lays it out the
    // same, else the one its layout needs.
    let stashed_style = card_stash.get("stylesheet").map(value_text).filter(|style| !style.trim().is_empty());
    let needed = fields::stylesheet_for(card);
    let keeps_stashed = stashed_style.as_deref().is_some_and(|style| {
        let dfc = needed.and_then(|(_, dfc)| dfc).unwrap_or("");
        let as_read = fields::layout_of_stylesheet(style, dfc).map(|(layout, _)| layout);
        as_read == needed.map(|_| layout) || (needed.is_none() && as_read.is_none())
    });
    let mut styling_data = card_stash.get("styling_data").map(value_text);
    if let Some(style) = stashed_style.as_ref().filter(|_| keeps_stashed) {
        out.push(Entry::text("stylesheet", style.trim().to_string()));
    } else if let Some((style, dfc)) = needed {
        out.push(Entry::text("stylesheet", style));
        if let Some(dfc) = dfc {
            styling_data = Some(format!("dfc_type: {dfc}"));
        }
    }
    if matches!(layout, CardLayout::Meld | CardLayout::Class) {
        warn(format!("MSE's Magic pack has no {} frame: exported with the set's stylesheet", layout.name()));
    }
    match &styling_data {
        Some(data) => {
            out.push(Entry::text("has_styling", "true"));
            out.push(raw_block("styling_data", data));
        }
        None => out.push(Entry::text("has_styling", "false")),
    }
    if let Some(notes) = card_stash.get("notes") {
        out.push(Entry::text("notes", value_text(notes)));
    }

    let faces = card.face_cards();
    let faces = &faces[..faces.len().min(4)];
    let per_face = |out: &mut Vec<Entry>, key: &str, value: &dyn Fn(&Card) -> String| {
        for (ix, face) in faces.iter().enumerate() {
            let value = value(face);
            if !value.is_empty() {
                out.push(Entry::text(&format!("{key}{}", suffix(ix)), value));
            }
        }
    };
    per_face(&mut out, "name", &|face| face.name.trim().to_string());
    per_face(&mut out, "casting_cost", &|face| crate::mana::to_mse(face.mana_cost.as_deref().unwrap_or("")));
    for ix in 0..faces.len() {
        let file = if card.face_wants_art(ix) { image(card, ix) } else { None };
        out.push(Entry::text(&format!("image{}", suffix(ix)), file.unwrap_or_default()));
    }
    for (ix, face) in faces.iter().enumerate() {
        let (super_type, sub_type) = fields::split_type_line(face.type_line.as_deref().unwrap_or(""));
        out.push(Entry::text(
            &format!("super_type{}", suffix(ix)),
            format!("<word-list-type>{super_type}</word-list-type>"),
        ));
        if !sub_type.is_empty() {
            out.push(Entry::text(&format!("sub_type{}", suffix(ix)), sub_type));
        }
    }

    let stashed_rarity = card_stash.get("rarity").map(value_text);
    let rarity = match stashed_rarity {
        Some(mse) if fields::rarity_from_mse(&mse).0 == card.rarity() => mse,
        _ => fields::rarity_to_mse(card.rarity()).to_string(),
    };
    if let Some(own) = card.rarity.as_deref()
        && card::Rarity::parse(own).is_none()
    {
        warn(format!("rarity “{own}” has no MSE rarity: exported as {rarity}"));
    }
    out.push(Entry::text("rarity", rarity));

    // Rules text, with a planeswalker's costs in loyalty_cost_N and a
    // saga's chapters in level_N_text.
    for (ix, face) in faces.iter().enumerate() {
        let s = suffix(ix);
        let rules = face.rules_text.as_deref().unwrap_or("").trim();
        if layout == CardLayout::Saga && ix == 0 {
            saga_fields(&mut out, rules, &face.name);
        } else if layout == CardLayout::Leveler && ix == 0 {
            if let Some(warning) = leveler_fields(&mut out, rules, &face.name) {
                warn(warning);
            }
        } else if ix == 0 && fields::stylesheet_for(card).is_some_and(|(style, _)| style == "m15-planeswalker") {
            let mut lines = Vec::new();
            for (n, line) in rules.lines().enumerate() {
                match fields::loyalty_cost(line) {
                    Some((cost, rest)) if n < 16 => {
                        out.push(Entry::text(&format!("loyalty_cost_{}", n + 1), cost));
                        lines.push(rest.to_string());
                    }
                    _ => lines.push(line.to_string()),
                }
            }
            out.push(Entry::text("rule_text", tags::to_mse(&lines.join("\n"), &face.name)));
        } else if !rules.is_empty() {
            // Only the card's own name is MSE's card name.
            let name = if ix == 0 { face.name.as_str() } else { "" };
            out.push(Entry::text(&format!("rule_text{s}"), tags::to_mse(rules, name)));
        }
        let flavor = face.flavor_text.as_deref().unwrap_or("").trim();
        out.push(Entry::text(&format!("flavor_text{s}"), tags::flavor_to_mse(flavor)));
    }
    per_face(&mut out, "power", &|face| face.power.clone().unwrap_or_default());
    per_face(&mut out, "toughness", &|face| face.toughness.clone().unwrap_or_default());
    // A battle's defense is MSE's loyalty.
    per_face(&mut out, "loyalty", &|face| face.loyalty.clone().or_else(|| face.defense.clone()).unwrap_or_default());
    per_face(&mut out, "illustrator", &|face| face.artist.clone().unwrap_or_default());
    // Only colors set on the card: a back face's borrowed one isn't. In
    // MSE's words and order (`frame::to_mse`), or as MSE wrote them if
    // they still say the same ("blue, red, multicolor, horizontal").
    let colors = std::iter::once(card.color.as_deref()).chain(card.faces.iter().map(|face| face.color.as_deref()));
    for (ix, color) in colors.take(faces.len()).enumerate() {
        let Some(color) = color.map(str::trim).filter(|color| !color.is_empty()) else { continue };
        let key = format!("card_color{}", suffix(ix));
        let drawn = FrameColor::parse_lenient(color).map(|(color, _)| color);
        let text = match card_stash.get(&key).map(value_text) {
            Some(raw) if drawn.is_some() && from_mse(&raw).map(|(color, _)| color) == drawn => raw,
            _ => match &drawn {
                Some(drawn) => {
                    let (text, warning) = to_mse(drawn);
                    if let Some(warning) = warning {
                        warn(warning);
                    }
                    text
                }
                None => color.to_string(),
            },
        };
        out.push(Entry::text(&key, text));
    }
    match card.border() {
        card::Border::Black => {}
        // MSE's border is a color; its choices as it writes them.
        card::Border::White => out.push(Entry::text("border_color", "rgb(255,255,255)")),
        card::Border::Silver => out.push(Entry::text("border_color", "rgb(200,200,200)")),
        card::Border::Borderless => warn("MSE's Magic frames have no borderless border: exported black".into()),
    }
    if let Some(number) = card.collector_number.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        out.push(Entry::text("custom_card_number", number));
    }
    if card.faces.len() > 3 {
        warn(format!("MSE cards have up to 4 faces: {} not exported", card.faces.len() - 3));
    }

    // What an import kept, unless written above. A kept frame color
    // only while the face still shows it.
    for (key, value) in &card_stash {
        if matches!(key.as_str(), "stylesheet" | "styling_data" | "rarity" | "notes" | "has_styling") {
            continue;
        }
        if let Some(ix) = color_face(key)
            && let Some((kept, _)) = from_mse(&value_text(value))
            && card.face(ix).is_none_or(|face| face.frame_color() != kept)
        {
            continue;
        }
        if !out.iter().any(|entry| &entry.key == key) {
            out.push(stashed_entry(key, value));
        }
    }
    Entry::block("card", out)
}

/// The face whose frame color `key` is (`card_color_2` → 1).
fn color_face(key: &str) -> Option<usize> {
    let rest = key.strip_prefix("card_color")?;
    match rest {
        "" => Some(0),
        _ => rest.strip_prefix('_')?.parse::<usize>().ok().filter(|n| *n >= 2).map(|n| n - 1),
    }
}

/// A saga's text as MSE's saga frame has it: the reminder in
/// `chapter_text`, each `I — …` line in the next `level_N_text`, the whole
/// as printed in `special_text`.
fn saga_fields(out: &mut Vec<Entry>, rules: &str, name: &str) {
    let mut reminder = Vec::new();
    let mut chapters = Vec::new();
    for line in rules.lines() {
        match fields::saga_chapter(line) {
            Some((_, text)) => chapters.push(text),
            None if chapters.is_empty() => reminder.push(line),
            None => {}
        }
    }
    out.push(Entry::text("special_text", tags::to_mse(rules, name)));
    out.push(Entry::text("chapter_text", tags::to_mse(&reminder.join("\n"), name)));
    for (n, text) in chapters.iter().enumerate() {
        out.push(Entry::text(&format!("level_{}_text", n + 1), tags::to_mse(text, name)));
    }
}

/// A leveler's text as MSE's m15-leveler has it: the card's own text in
/// `rule_text`, the first two levels' ranges in `level_1`, `level_2`,
/// their P/T in `power_2`/`toughness_2`, `power_3`/`toughness_3` and their
/// text in `level_2_text`, `level_3_text`. The frame has two level bands:
/// later levels go in the last band's text as Oracle lines, with a
/// warning.
fn leveler_fields(out: &mut Vec<Entry>, rules: &str, name: &str) -> Option<String> {
    let leveler = card::leveler::parse(rules);
    out.push(Entry::text("rule_text", tags::to_mse(&leveler.base, name)));
    for (ix, level) in leveler.levels.iter().take(2).enumerate() {
        let n = ix + 2;
        out.push(Entry::text(&format!("level_{}", ix + 1), level.label.clone()));
        let mut text = level.text.clone();
        if ix == 1 && leveler.levels.len() > 2 {
            let rest = card::leveler::Leveler { base: text, levels: leveler.levels[2..].to_vec() };
            text = card::leveler::to_rules(&rest);
        }
        out.push(Entry::text(&format!("level_{n}_text"), tags::to_mse(&text, name)));
        for (key, value) in [("power", &level.power), ("toughness", &level.toughness)] {
            if let Some(value) = value {
                out.push(Entry::text(&format!("{key}_{n}"), value.clone()));
            }
        }
    }
    (leveler.levels.len() > 2).then(|| {
        format!(
            "MSE's leveler frame has two level bands: {} more level(s) are in the last band's text",
            leveler.levels.len() - 2
        )
    })
}

/// The keys whose value is a block of keys in MSE's Magic files, not text
/// (`styling_data:` and `chop_bottom: 7` under it).
const BLOCK_KEYS: [&str; 5] = ["styling_data", "extra_data", "styling", "keyword", "version_control"];

/// A block of keys kept as its text (one tab less), as a block again.
fn raw_block(key: &str, text: &str) -> Entry {
    Entry::block(key, tree::parse(text))
}

/// A kept field: a block for [`BLOCK_KEYS`], else text.
fn stashed_entry(key: &str, value: &toml::Value) -> Entry {
    if BLOCK_KEYS.contains(&key) { raw_block(key, &value_text(value)) } else { Entry::text(key, value_text(value)) }
}

/// The `[mse]` table of a card's or set's unknown fields.
fn stash(extra: &toml::Table) -> Option<&toml::Table> {
    extra.get(STASH).and_then(toml::Value::as_table)
}

/// A stashed value as MSE text: a string as it is, else its TOML.
fn value_text(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
