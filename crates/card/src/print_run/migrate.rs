//! Moving a set from the pick order (`pickorder.toml`, before print runs)
//! to a print run or booster file:
//!
//! - `order = "packs"` → `boosters/default.toml`, Play Boosters, `count =
//!   packs`, the same seed, collated from print runs sized for them;
//! - otherwise → `print runs/default.toml` listing the cards (copies and
//!   order kept, 0-copy items dropped), `order = "sheets"` and the seed
//!   when it printed in print sheets, else in list order: the same cards
//!   in the same order;
//! - `[print]` minus `order`/`seed`/`packs` → the file's `[print]`.
//!
//! `pickorder.toml` then goes to the archive (`.mtg/archive/`), where
//! it can be restored from. The pick ranking itself is dropped.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Value};

use super::{Folder, Kind, PrintSettings, Template, edit, templates};

/// The file a migrated pick order becomes.
pub const DEFAULT_RUN: &str = "default";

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

/// The file a pick order becomes (not generated yet), and its folder.
pub fn run_text(legacy: &Legacy) -> (Folder, String) {
    if legacy.order.starts_with("pack") {
        let text =
            templates::booster_text("Default", Kind::PlayBooster, legacy.seed, Some(legacy.packs), &[], &legacy.print);
        return (Folder::Boosters, text);
    }
    let sheets = legacy.order.starts_with("sheet");
    let mut text = templates::run_text("Default", Template::Custom, legacy.seed, 1, &legacy.print);
    let lines: Vec<String> = legacy
        .cards
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, card)| format!("  {},\n", Value::from(format!("{count} {card}"))))
        .collect();
    text = text.replacen(
        "cards = []          # listed cards, copies per sheet: \"4 counterspell\"\n",
        &format!("cards = [           # from the old pickorder.toml, copies and order kept\n{}]\n", lines.concat()),
        1,
    );
    let order = if sheets { "sheets" } else { "list" };
    text = edit::set_value(&text, &["sheet", "order"], Value::from(order)).expect("a run parses");
    (Folder::Runs, text)
}

/// What [`migrate`] did.
#[derive(Clone, Debug)]
pub struct Migrated {
    pub run: PathBuf,
    pub notes: Vec<String>,
}

/// Whether the set at `root` has a pick order to migrate: `pickorder.toml`
/// and no print runs or boosters (nor the old `print/` folder).
pub fn needed(root: &Path) -> bool {
    root.join(LEGACY_FILE).is_file()
        && !root.join(super::layout_migrate::LEGACY_DIR).exists()
        && !super::dir(root, Folder::Runs).exists()
        && !super::dir(root, Folder::Boosters).exists()
}

/// Migrates the set at `root` if [`needed`]: writes and generates
/// `print runs/default.toml` (or `boosters/default.toml` and the runs
/// sized for it) and archives `pickorder.toml`. `None` if there was
/// nothing to do.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    if !needed(root) {
        return Ok(None);
    }
    crate::links::check_take(&root.join(LEGACY_FILE))?;
    let legacy = parse_legacy(&std::fs::read_to_string(root.join(LEGACY_FILE))?).map_err(anyhow::Error::msg)?;
    let (folder, text) = run_text(&legacy);
    let run = super::path(root, folder, DEFAULT_RUN);
    let notes;
    crate::links::create_dir_all(&super::dir(root, folder))?;
    if folder == Folder::Boosters {
        let cards = super::generate::set_cards(root);
        let sized = super::sizing::size(root, &text, legacy.packs, &cards).map_err(anyhow::Error::msg)?;
        crate::links::create_dir_all(&super::dir(root, Folder::Runs))?;
        for (path, text) in &sized.runs {
            crate::project::atomic_write(path, text)?;
        }
        crate::project::atomic_write(&run, &sized.boosters)?;
        notes = sized.notes;
    } else {
        let (text, n) = super::generate::generate_text(root, &text).map_err(anyhow::Error::msg)?;
        crate::project::atomic_write(&run, &text)?;
        notes = n;
    }
    crate::archive::Archive::new(root).archive(LEGACY_FILE, None, Vec::new())?;
    Ok(Some(Migrated { run, notes }))
}
