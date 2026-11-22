//! Moving a set from the pick order (`pickorder.toml`, before print runs)
//! to `print/default.toml`, generated so it prints what the old PDF did:
//!
//! - `order = "packs"` → `play-booster`, `count = packs`, the same seed;
//! - otherwise → `proxies` with the list (copies and order kept, 0-copy
//!   items dropped), `order = "sheets"` and the seed when it printed in
//!   print sheets, else in list order;
//! - `[print]` minus `order`/`seed`/`packs` → the run's `[print]`.
//!
//! `pickorder.toml` then goes to the archive (`.mtg/archive/`), where
//! it can be restored from. The pick ranking itself is dropped.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Value};

use super::{DEFAULT_RUN, Kind, PrintSettings, edit};

/// The old pick order's file.
pub const LEGACY_FILE: &str = "pickorder.toml";

/// What the old file said that the run keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legacy {
    /// `(copies, card)`, in order.
    pub cards: Vec<(u32, String)>,
    pub print: PrintSettings,
    /// `pick`, `sheets` or `packs`.
    pub order: String,
    pub seed: u64,
    pub packs: u32,
}

/// Reads a `pickorder.toml`; bad items are skipped, as it did.
pub fn parse_legacy(text: &str) -> Result<Legacy, String> {
    let doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.message().trim().to_string())?;
    let mut legacy = Legacy { order: "pick".into(), packs: super::DEFAULT_BOOSTERS, ..Default::default() };
    let mut seen = std::collections::HashSet::new();
    for item in doc.get("cards").and_then(Item::as_array).into_iter().flat_map(|a| a.iter()) {
        let Some(text) = item.as_str() else { continue };
        let words: Vec<&str> = text.split_whitespace().collect();
        let (count, card) = match words.as_slice() {
            [card] => (4, *card),
            [count, card] => match count.trim_end_matches(['x', 'X']).parse::<u32>() {
                Ok(count) => (count, *card),
                Err(_) => continue,
            },
            _ => continue,
        };
        let card = card.trim_end_matches(".toml").to_string();
        if seen.insert(card.clone()) {
            legacy.cards.push((count, card));
        }
    }
    if let Some(print) = doc.get("print").and_then(Item::as_table_like) {
        let get = |key: &str| print.get(key).and_then(Item::as_value);
        let float = |value: &Value| value.as_float().or(value.as_integer().map(|n| n as f64));
        if let Some(paper) = get("paper").and_then(Value::as_str).and_then(super::Paper::parse) {
            legacy.print.paper = paper;
        }
        if let Some(mm) = get("bleed_mm").and_then(float) {
            legacy.print.bleed_mm = (mm as f32).clamp(0., super::MAX_BLEED_MM);
        }
        if let Some(mm) = get("gap_mm").and_then(float) {
            legacy.print.gap_mm = (mm as f32).clamp(0., super::MAX_GAP_MM);
        }
        if let Some(on) = get("crop_marks").and_then(Value::as_bool) {
            legacy.print.crop_marks = on;
        }
        if let Some(on) = get("backs").and_then(Value::as_bool) {
            legacy.print.backs = on;
        }
        if let Some(order) = get("order").and_then(Value::as_str) {
            legacy.order = order.trim().to_ascii_lowercase();
        }
        if let Some(seed) = get("seed").and_then(Value::as_integer) {
            legacy.seed = seed.max(0) as u64;
        }
        if let Some(packs) = get("packs").and_then(Value::as_integer) {
            legacy.packs = packs.clamp(1, super::MAX_BOOSTERS as i64) as u32;
        }
    }
    Ok(legacy)
}

/// The run file a pick order becomes (not generated yet).
pub fn run_text(legacy: &Legacy) -> String {
    if legacy.order.starts_with("pack") {
        // The old packs drew from the listed cards only: [`migrate`]
        // excludes the rest.
        return edit::new_run_text("Default", Kind::PlayBooster, legacy.seed, legacy.packs, &legacy.print);
    }
    let sheets = legacy.order.starts_with("sheet");
    let mut text = edit::new_run_text("Default", Kind::Proxies, legacy.seed, 0, &legacy.print);
    let lines: Vec<String> = legacy
        .cards
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, card)| format!("  {},\n", Value::from(format!("{count} {card}"))))
        .collect();
    let order = if sheets { "sheets" } else { "list" };
    text = text.replacen(
        "cards = []          # \"4 counterspell\"\n",
        &format!(
            "cards = [           # from the old pickorder.toml, copies and order kept\n{}]\n\
             order = \"{order}\"      # \"list\" (as listed) or \"sheets\" (striped by rarity and colour, from the seed)\n",
            lines.concat()
        ),
        1,
    );
    text
}

/// What [`migrate`] did.
#[derive(Clone, Debug)]
pub struct Migrated {
    pub run: PathBuf,
    pub notes: Vec<String>,
}

/// Whether the set at `root` has a pick order to migrate: `pickorder.toml`
/// and no `print/` folder.
pub fn needed(root: &Path) -> bool {
    root.join(LEGACY_FILE).is_file() && !super::dir(root).exists()
}

/// Migrates the set at `root` if [`needed`]: writes and generates
/// `print/default.toml` and archives `pickorder.toml`. `None` if there
/// was nothing to do.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    if !needed(root) {
        return Ok(None);
    }
    let legacy = parse_legacy(&std::fs::read_to_string(root.join(LEGACY_FILE))?).map_err(anyhow::Error::msg)?;
    let mut text = run_text(&legacy);
    if legacy.order.starts_with("pack") {
        let listed: std::collections::HashSet<&str> = legacy.cards.iter().map(|(_, c)| c.as_str()).collect();
        let unlisted: Vec<String> =
            super::card_names(root).into_iter().filter(|c| !listed.contains(c.as_str())).collect();
        if !unlisted.is_empty() {
            let array: toml_edit::Array = unlisted.iter().map(String::as_str).collect();
            text = edit::set_value(&text, &["exclude"], Value::Array(array)).map_err(anyhow::Error::msg)?;
        }
    }
    let run = super::path(root, DEFAULT_RUN);
    std::fs::create_dir_all(super::dir(root))?;
    let (text, notes) = super::generate::generate_text(root, &text).map_err(anyhow::Error::msg)?;
    crate::project::atomic_write(&run, &text)?;
    crate::archive::Archive::new(root).archive(LEGACY_FILE, None, Vec::new())?;
    Ok(Some(Migrated { run, notes }))
}
