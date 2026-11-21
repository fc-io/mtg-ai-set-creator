//! `pickorder.toml` at the set root: the order cards are picked in limited
//! (best first) and the order and number of copies they are printed in,
//! plus the print settings. Format: `docs/pickorder.md`.
//!
//! ```toml
//! cards = [
//!   "4 counterspell",   # <copies> <card file in card/, without .toml>
//!   "2 serra_angel",
//! ]
//!
//! [print]
//! paper = "a4"
//! ```
//!
//! Without the file the order is every card in `card/` by file name,
//! [`DEFAULT_COUNT`] copies each ([`PickOrder::default_for`]). Edits made
//! here ([`edit`], [`sync`], [`rename`], [`set_print`]) keep the file's
//! comments and layout (`toml_edit`); a comment above an item moves with
//! its card.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Value};

use crate::project;

#[path = "pickorder_limited.rs"]
pub mod limited;
pub use limited::LimitedCounts;
#[path = "pickorder_packs.rs"]
pub mod packs;
#[path = "pickorder_sheets.rs"]
pub mod sheets;
pub use sheets::PrintOrder;

pub const FILE: &str = "pickorder.toml";
/// Copies of a card that the file doesn't say how many of.
pub const DEFAULT_COUNT: u32 = 4;
/// The most copies an item may ask for.
pub const MAX_COUNT: u32 = 999;

const HEADER: &str = "\
# Pick order for limited (best pick first) and the order cards are printed in.
# Each item is \"<copies> <card file in card/, without .toml>\"; 0 copies =
# listed but not printed. Cards added to card/ are appended with 4 copies.
# See docs/pickorder.md.
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The card's file name in `card/` without `.toml`.
    pub card: String,
    pub count: u32,
}

impl Entry {
    pub fn new(card: impl Into<String>, count: u32) -> Self {
        Entry { card: card.into(), count }
    }

    /// The item as written in the file: `4 counterspell`.
    pub fn to_item(&self) -> String {
        format!("{} {}", self.count, self.card)
    }

    /// Reads `4 counterspell`, `4x counterspell`, `counterspell` (that is,
    /// [`DEFAULT_COUNT`]) or `4 counterspell.toml`.
    pub fn parse(item: &str) -> Result<Entry, String> {
        let mut words = item.split_whitespace();
        let (first, second) = (words.next(), words.next());
        if words.next().is_some() {
            return Err("expected \"<copies> <card>\"".into());
        }
        let (count, card) = match (first, second) {
            (None, _) => return Err("empty item".into()),
            (Some(card), None) => (DEFAULT_COUNT, card),
            (Some(count), Some(card)) => {
                let digits = count.strip_suffix(['x', 'X']).unwrap_or(count);
                let count = digits.parse::<u32>().map_err(|_| format!("\"{count}\" is not a number of copies"))?;
                if count > MAX_COUNT {
                    return Err(format!("{count} copies is more than {MAX_COUNT}"));
                }
                (count, card)
            }
        };
        let card = card.strip_suffix(".toml").unwrap_or(card);
        if card.is_empty() || card.contains(['/', '\\']) {
            return Err(format!("\"{card}\" is not a card file name"));
        }
        Ok(Entry::new(card, count))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::A4, Paper::Letter];

    /// Width and height in millimetres, portrait.
    pub fn size_mm(self) -> (f32, f32) {
        match self {
            Paper::A4 => (210., 297.),
            Paper::Letter => (215.9, 279.4),
        }
    }

    /// As written in the file and in file names: `a4`, `letter`.
    pub fn key(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Letter => "letter",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "US Letter",
        }
    }

    pub fn parse(text: &str) -> Option<Paper> {
        match text.trim().to_ascii_lowercase().as_str() {
            "a4" => Some(Paper::A4),
            "letter" | "us-letter" | "us letter" | "usletter" => Some(Paper::Letter),
            _ => None,
        }
    }
}

/// The `[print]` table.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintSettings {
    pub paper: Paper,
    /// Printed past each card's cut line, in millimetres (0, 1 or 3 are usual).
    pub bleed_mm: f32,
    pub crop_marks: bool,
    /// Between cards, in millimetres.
    pub gap_mm: f32,
    /// A page of card backs after each page of fronts (`back.png`).
    pub backs: bool,
    /// The order copies are printed in ([`sheets::sequence`]).
    pub order: PrintOrder,
    /// What [`PrintOrder::Sheets`] and [`PrintOrder::Packs`] shuffle by.
    pub seed: u64,
    /// How many packs [`PrintOrder::Packs`] prints.
    pub packs: u32,
}

impl Default for PrintSettings {
    fn default() -> Self {
        PrintSettings {
            paper: Paper::A4,
            bleed_mm: 0.,
            crop_marks: true,
            gap_mm: 0.,
            backs: false,
            order: PrintOrder::Pick,
            seed: 0,
            packs: packs::DEFAULT_PACKS,
        }
    }
}

/// The most bleed or gap the settings take, in millimetres.
pub const MAX_BLEED_MM: f32 = 5.;
pub const MAX_GAP_MM: f32 = 10.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// An item that doesn't read as `<copies> <card>`; it is ignored.
    Invalid { item: String, reason: String },
    /// A card listed again; the first one counts.
    Duplicate(String),
    /// A listed card with no file in `card/`.
    Missing(String),
    /// A card in `card/` that isn't listed, so isn't printed.
    Unlisted(String),
    /// A `[print]` setting that isn't valid; the default is used.
    Setting { key: String, reason: String },
    /// A `[limited]` setting that isn't valid; the default is used.
    Limited { key: String, reason: String },
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::Invalid { item, reason } => write!(f, "\"{item}\": {reason}"),
            Warning::Duplicate(card) => write!(f, "{card} is listed more than once; the first counts"),
            Warning::Missing(card) => write!(f, "{card}: no such file in the card folder"),
            Warning::Unlisted(card) => write!(f, "{card} isn't in the pick order, so isn't printed"),
            Warning::Setting { key, reason } => write!(f, "print.{key}: {reason}"),
            Warning::Limited { key, reason } => write!(f, "limited.{key}: {reason}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PickOrder {
    pub entries: Vec<Entry>,
    pub print: PrintSettings,
    /// Copies per rarity for the limited default (`[limited]`).
    pub limited: LimitedCounts,
}

impl PickOrder {
    /// Every card in `cards` (file names without `.toml`, in order),
    /// [`DEFAULT_COUNT`] copies each.
    pub fn default_for(cards: &[String]) -> PickOrder {
        PickOrder {
            entries: cards.iter().map(|card| Entry::new(card.clone(), DEFAULT_COUNT)).collect(),
            ..Default::default()
        }
    }

    /// Reads the file's text. Invalid items and duplicates are dropped and
    /// reported; only TOML that doesn't parse at all is an error.
    pub fn parse(text: &str) -> Result<(PickOrder, Vec<Warning>), String> {
        let doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.message().trim().to_string())?;
        let mut warnings = Vec::new();
        let mut entries = Vec::new();
        let mut seen = HashSet::new();
        match doc.get("cards") {
            None => {}
            Some(item) => match item.as_array() {
                Some(array) => {
                    for value in array.iter() {
                        let Some(text) = value.as_str() else {
                            warnings.push(Warning::Invalid {
                                item: value.to_string().trim().to_string(),
                                reason: "not a string".into(),
                            });
                            continue;
                        };
                        match Entry::parse(text) {
                            Ok(entry) if !seen.insert(entry.card.clone()) => {
                                warnings.push(Warning::Duplicate(entry.card))
                            }
                            Ok(entry) => entries.push(entry),
                            Err(reason) => warnings.push(Warning::Invalid { item: text.to_string(), reason }),
                        }
                    }
                }
                None => return Err("`cards` must be an array of strings".into()),
            },
        }
        let print = parse_print(doc.get("print"), &mut warnings);
        let limited = limited::parse_limited(doc.get("limited"), &mut warnings);
        Ok((PickOrder { entries, print, limited }, warnings))
    }

    /// The whole file, written fresh with a comment on the format.
    pub fn to_toml(&self) -> String {
        let mut text = String::from(HEADER);
        text.push_str("cards = [\n");
        for entry in &self.entries {
            text.push_str(&format!("  {},\n", Value::from(entry.to_item())));
        }
        text.push_str("]\n\n");
        let p = &self.print;
        text.push_str(&format!(
            "[print]\n\
             paper = \"{}\"       # \"a4\" or \"letter\"\n\
             bleed_mm = {}        # printed past the cut line: 0, 1 or 3\n\
             crop_marks = {}\n\
             gap_mm = {}          # between cards\n\
             backs = {}       # a page of card backs (back.png) after each page\n\
             order = \"{}\"     # \"pick\" (the list's order), \"sheets\" (print runs by rarity) or \"packs\"\n",
            p.paper.key(),
            number(p.bleed_mm),
            p.crop_marks,
            number(p.gap_mm),
            p.backs,
            p.order.key(),
        ));
        if p.order.seeded() || p.seed != 0 {
            text.push_str(&format!("seed = {}         # shuffles \"sheets\" and \"packs\"\n", p.seed));
        }
        if p.order == PrintOrder::Packs || p.packs != packs::DEFAULT_PACKS {
            text.push_str(&format!("packs = {}          # Play Booster packs printed with \"packs\"\n", p.packs));
        }
        text.push_str(&limited::limited_table(&self.limited));
        text
    }

    /// How many cards are printed.
    pub fn total(&self) -> u32 {
        self.entries.iter().map(|entry| entry.count).sum()
    }

    /// Listed cards with no file and files not listed, given the cards in
    /// `card/`.
    pub fn check(&self, cards: &[String]) -> Vec<Warning> {
        let have: HashSet<&str> = cards.iter().map(String::as_str).collect();
        let listed: HashSet<&str> = self.entries.iter().map(|e| e.card.as_str()).collect();
        let mut warnings: Vec<Warning> = self
            .entries
            .iter()
            .filter(|entry| !have.contains(entry.card.as_str()))
            .map(|entry| Warning::Missing(entry.card.clone()))
            .collect();
        warnings.extend(
            cards.iter().filter(|card| !listed.contains(card.as_str())).map(|card| Warning::Unlisted(card.clone())),
        );
        warnings
    }
}

fn number(n: f32) -> String {
    if n.fract() == 0. { format!("{}", n as i64) } else { format!("{n}") }
}

fn parse_print(item: Option<&Item>, warnings: &mut Vec<Warning>) -> PrintSettings {
    let mut print = PrintSettings::default();
    let Some(table) = item.and_then(Item::as_table_like) else {
        return print;
    };
    let mut bad = |key: &str, reason: &str| warnings.push(Warning::Setting { key: key.into(), reason: reason.into() });
    for (key, value) in table.iter() {
        let float = value.as_float().or(value.as_integer().map(|n| n as f64));
        match key {
            "paper" => match value.as_str().and_then(Paper::parse) {
                Some(paper) => print.paper = paper,
                None => bad(key, "expected \"a4\" or \"letter\""),
            },
            "bleed_mm" => match float {
                Some(mm) if (0. ..=MAX_BLEED_MM as f64).contains(&mm) => print.bleed_mm = mm as f32,
                _ => bad(key, "expected millimetres from 0 to 5"),
            },
            "gap_mm" => match float {
                Some(mm) if (0. ..=MAX_GAP_MM as f64).contains(&mm) => print.gap_mm = mm as f32,
                _ => bad(key, "expected millimetres from 0 to 10"),
            },
            "crop_marks" => match value.as_bool() {
                Some(on) => print.crop_marks = on,
                None => bad(key, "expected true or false"),
            },
            "backs" => match value.as_bool() {
                Some(on) => print.backs = on,
                None => bad(key, "expected true or false"),
            },
            "order" => match value.as_str().and_then(PrintOrder::parse) {
                Some(order) => print.order = order,
                None => bad(key, "expected \"pick\", \"sheets\" or \"packs\""),
            },
            "seed" => match value.as_integer() {
                Some(seed) if seed >= 0 => print.seed = seed as u64,
                _ => bad(key, "expected a whole number, 0 or more"),
            },
            "packs" => match value.as_integer() {
                Some(n) if (1..=packs::MAX_PACKS as i64).contains(&n) => print.packs = n as u32,
                _ => bad(key, "expected a number of packs from 1 to 999"),
            },
            _ => bad(key, "unknown setting"),
        }
    }
    print
}

/// The set's cards as the file names it lists them by: `card/*.toml`
/// without `.toml`, by file name.
pub fn card_names(root: &Path) -> Vec<String> {
    project::card_files(root).iter().filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned())).collect()
}

pub fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// The order in effect for the set at `root`: its `pickorder.toml`, or the
/// default when there is none (then `exists` is false). The warnings
/// include listed cards with no file and cards not listed.
pub struct Effective {
    pub order: PickOrder,
    pub warnings: Vec<Warning>,
    pub exists: bool,
}

pub fn load(root: &Path) -> anyhow::Result<Effective> {
    let cards = card_names(root);
    match std::fs::read_to_string(path(root)) {
        Ok(text) => {
            let (order, mut warnings) = PickOrder::parse(&text).map_err(|err| anyhow::anyhow!("{FILE}: {err}"))?;
            warnings.extend(order.check(&cards));
            Ok(Effective { order, warnings, exists: true })
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Ok(Effective { order: PickOrder::default_for(&cards), warnings: Vec::new(), exists: false })
        }
        Err(err) => Err(err.into()),
    }
}

/// Writes the default `pickorder.toml` (every card, 4 copies, by file
/// name) if the set has none, and returns its path. Project creation and
/// the "Create pick order" command call this.
pub fn create(root: &Path) -> std::io::Result<PathBuf> {
    let path = path(root);
    if !path.exists() {
        project::atomic_write(&path, &PickOrder::default_for(&card_names(root)).to_toml())?;
    }
    Ok(path)
}

/// `text` with its `cards` items changed by `change`, the rest of the file
/// as it was. Each kept card keeps the comments and spacing around its
/// item; new items go on lines of their own. Invalid items and duplicates
/// are dropped, as [`PickOrder::parse`] ignores them.
pub fn edit(text: &str, change: impl FnOnce(&mut Vec<Entry>)) -> Result<String, String> {
    edit_renaming(text, &[], change)
}

/// Moves the item at `from` so it comes just before the item now at
/// `before` (`entries.len()` for the end), as a drop between two items
/// does. Whether the order changed.
pub fn move_before(entries: &mut Vec<Entry>, from: usize, before: usize) -> bool {
    if from >= entries.len() || before > entries.len() || before == from || before == from + 1 {
        return false;
    }
    let entry = entries.remove(from);
    entries.insert(if before > from { before - 1 } else { before }, entry);
    true
}

fn edit_renaming(text: &str, renames: &[(&str, &str)], change: impl FnOnce(&mut Vec<Entry>)) -> Result<String, String> {
    let (order, _) = PickOrder::parse(text)?;
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    let rename =
        |card: &str| renames.iter().find(|(from, _)| *from == card).map_or(card.to_string(), |(_, to)| to.to_string());
    let mut entries: Vec<Entry> =
        order.entries.into_iter().map(|entry| Entry::new(rename(&entry.card), entry.count)).collect();
    change(&mut entries);

    // What belongs to each card: the lines above its item (comments,
    // indentation) and the rest of its line after the comma (a comment).
    // In the file the latter is the start of the next item's prefix, or
    // of the array's trailing text after the last item.
    let mut own: HashMap<String, (String, String)> = HashMap::new();
    let (mut opening, mut closing) = (String::new(), String::new());
    if let Some(array) = doc.get("cards").and_then(Item::as_array) {
        let mut previous: Option<String> = None;
        // An invalid item's line end is dropped with it.
        let give_tail = |own: &mut HashMap<String, (String, String)>, previous: &Option<String>, tail: &str| {
            if let Some(own) = previous.as_ref().and_then(|card| own.get_mut(card)) {
                own.1 = tail.to_string();
            }
        };
        for (ix, value) in array.iter().enumerate() {
            let prefix = value.decor().prefix().and_then(|p| p.as_str()).unwrap_or("");
            let (tail, lead) = prefix.split_once('\n').unwrap_or(("", prefix));
            if ix > 0 {
                give_tail(&mut own, &previous, tail);
            } else {
                opening = tail.to_string();
            }
            previous = value.as_str().and_then(|text| Entry::parse(text).ok()).map(|entry| rename(&entry.card));
            if let Some(card) = &previous {
                own.entry(card.clone()).or_insert((lead.to_string(), String::new()));
            }
        }
        let trailing = array.trailing().as_str().unwrap_or("");
        let (tail, rest) = trailing.split_once('\n').unwrap_or(("", ""));
        if array.is_empty() {
            opening = tail.to_string();
        } else {
            give_tail(&mut own, &previous, tail);
        }
        closing = rest.to_string();
    }
    let mut array = Array::new();
    let mut tail = opening;
    for entry in &entries {
        let mut value = Value::from(entry.to_item());
        let (lead, next_tail) = own.remove(&entry.card).unwrap_or_else(|| ("  ".into(), String::new()));
        // Items of a one-line array go on lines of their own.
        let lead = if lead.trim().is_empty() && lead.len() < 2 { "  ".into() } else { lead };
        value.decor_mut().set_prefix(format!("{tail}\n{lead}"));
        value.decor_mut().set_suffix("");
        tail = next_tail;
        array.push_formatted(value);
    }
    array.set_trailing(format!("{tail}\n{closing}"));
    array.set_trailing_comma(!entries.is_empty());
    match doc.get_mut("cards").and_then(Item::as_value_mut) {
        Some(old) => {
            let old_decor = old.decor().clone();
            *old = Value::Array(array);
            *old.decor_mut() = old_decor;
        }
        None => {
            doc.insert("cards", Item::Value(Value::Array(array)));
        }
    }
    Ok(doc.to_string())
}

/// `text` with every card in `cards` that it doesn't list appended at the
/// end, [`DEFAULT_COUNT`] copies each; `None` if it lists them all (or
/// doesn't parse). Cards listed without a file stay: they show as missing.
pub fn sync(text: &str, cards: &[String]) -> Option<String> {
    let (order, _) = PickOrder::parse(text).ok()?;
    let listed: HashSet<&str> = order.entries.iter().map(|e| e.card.as_str()).collect();
    let new: Vec<&String> = cards.iter().filter(|card| !listed.contains(card.as_str())).collect();
    if new.is_empty() {
        return None;
    }
    edit(text, |entries| entries.extend(new.into_iter().map(|card| Entry::new(card.clone(), DEFAULT_COUNT)))).ok()
}

/// `text` with the card `from` renamed `to` (file names without
/// `.toml`); `None` if it doesn't list `from`.
pub fn rename(text: &str, from: &str, to: &str) -> Option<String> {
    let (order, _) = PickOrder::parse(text).ok()?;
    if !order.entries.iter().any(|entry| entry.card == from) {
        return None;
    }
    // If `to` is listed already (the watcher appended it), keep one item.
    edit_renaming(text, &[(from, to)], |entries| {
        let mut seen = HashSet::new();
        entries.retain(|entry| seen.insert(entry.card.clone()));
    })
    .ok()
}

/// `text` without the card `card`; `None` if it doesn't list it.
pub fn remove(text: &str, card: &str) -> Option<String> {
    let (order, _) = PickOrder::parse(text).ok()?;
    if !order.entries.iter().any(|entry| entry.card == card) {
        return None;
    }
    edit(text, |entries| entries.retain(|entry| entry.card != card)).ok()
}

/// `text` with its `[print]` table set to `print`, other keys and comments
/// kept.
pub fn set_print(text: &str, print: &PrintSettings) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    if !doc.get("print").is_some_and(Item::is_table) {
        doc.insert("print", Item::Table(toml_edit::Table::new()));
    }
    let table = doc["print"].as_table_mut().expect("just made a table");
    let mm = |n: f32| -> Value { if n.fract() == 0. { Value::from(n as i64) } else { Value::from(n as f64) } };
    let set =
        |table: &mut toml_edit::Table, key: &str, value: Value| match table.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(key, Item::Value(value));
            }
        };
    set(table, "paper", Value::from(print.paper.key()));
    set(table, "bleed_mm", mm(print.bleed_mm));
    set(table, "crop_marks", Value::from(print.crop_marks));
    set(table, "gap_mm", mm(print.gap_mm));
    set(table, "backs", Value::from(print.backs));
    set_order_keys(table, print.order, print.seed, print.packs);
    Ok(doc.to_string())
}

/// `text` with `[print] order` (and `seed`, when given) set, the rest of
/// the file as it was: what Limited default, Reset to default, the order
/// toggle and Reshuffle write.
pub fn set_print_order(text: &str, order: PrintOrder, seed: Option<u64>) -> Result<String, String> {
    set_print_run(text, order, seed, None)
}

/// [`set_print_order`], and the number of packs when given (Play Booster
/// packs, `pickorder --packs`).
pub fn set_print_run(text: &str, order: PrintOrder, seed: Option<u64>, packs: Option<u32>) -> Result<String, String> {
    let (parsed, _) = PickOrder::parse(text)?;
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    if !doc.get("print").is_some_and(Item::is_table) {
        doc.insert("print", Item::Table(toml_edit::Table::new()));
    }
    let table = doc["print"].as_table_mut().expect("just made a table");
    let packs = packs.unwrap_or(parsed.print.packs).clamp(1, packs::MAX_PACKS);
    set_order_keys(table, order, seed.unwrap_or(parsed.print.seed), packs);
    Ok(doc.to_string())
}

/// `order`, and `seed` and `packs` if they matter (sheets, packs) or are
/// there already.
fn set_order_keys(table: &mut toml_edit::Table, order: PrintOrder, seed: u64, packs: u32) {
    let has_seed = table.contains_key("seed");
    let has_packs = table.contains_key("packs");
    let mut set = |key: &str, value: Value| match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    };
    set("order", Value::from(order.key()));
    if order.seeded() || has_seed {
        set("seed", Value::from(seed.min(i64::MAX as u64) as i64));
    }
    if order == PrintOrder::Packs || has_packs {
        set("packs", Value::from(packs as i64));
    }
}

#[cfg(test)]
#[path = "pickorder_tests.rs"]
mod tests;
