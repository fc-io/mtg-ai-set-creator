//! Changing a run file's text: the recipe's values ([`set_value`],
//! [`set_kind`], [`set_print`]), the generated print ([`set_generated`],
//! [`edit_generated`]) and cards renamed or deleted ([`rename_card`],
//! [`remove_card`]). The recipe keeps its comments and layout
//! (`toml_edit`); `[generated]` is machine-written and written afresh,
//! always last.

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use super::{CopyLine, Generated, Kind, PrintSettings, Run};

const GENERATED_HEADER: &str = "\
# The generated print: what the PDF prints, in order, one line per copy
# (\"<card>[ v<art>[/<back art>]][ foil][ +proxy | +land]\", \"4 <card>\" for
# four). Generate writes it; edit it by hand or in the Print Run tab.
";

/// `[generated]` as written fresh.
pub fn generated_text(generated: &Generated) -> String {
    let mut text = String::from(GENERATED_HEADER);
    text.push_str(&format!(
        "[generated]\nrecipe = {}\nedited = {}\n",
        Value::from(generated.recipe.as_str()),
        generated.edited
    ));
    for group in &generated.groups {
        text.push_str(&format!("\n[[generated.group]]\nlabel = {}\ncards = [\n", Value::from(group.label.as_str())));
        for line in &group.cards {
            text.push_str(&format!("  {},\n", Value::from(line.to_string())));
        }
        text.push_str("]\n");
    }
    text
}

fn parse_doc(text: &str) -> Result<DocumentMut, String> {
    text.parse().map_err(|err: toml_edit::TomlError| err.message().trim().to_string())
}

/// `doc` as text with `generated` after it.
fn with_generated(mut doc: DocumentMut, generated: Option<&Generated>) -> String {
    doc.remove("generated");
    let mut text = doc.to_string().trim_end().to_string();
    text.push('\n');
    if let Some(generated) = generated {
        text.push('\n');
        text.push_str(&generated_text(generated));
    }
    text
}

/// `text` with its `[generated]` section replaced by `generated`.
pub fn set_generated(text: &str, generated: &Generated) -> Result<String, String> {
    Ok(with_generated(parse_doc(text)?, Some(generated)))
}

/// Changes the recipe part of `text` with `change`, keeping `[generated]`
/// as it is (and last).
fn edit_recipe(text: &str, change: impl FnOnce(&mut DocumentMut)) -> Result<String, String> {
    let (run, _) = Run::parse(text)?;
    let mut doc = parse_doc(text)?;
    doc.remove("generated");
    change(&mut doc);
    Ok(with_generated(doc, run.generated.as_ref()))
}

/// Sets `value` at `path` (`["booster", "count"]`), keeping the comment
/// beside it; makes the table if need be.
fn put(doc: &mut DocumentMut, path: &[&str], value: Value) {
    let (key, tables) = path.split_last().expect("a key");
    let mut table: &mut Table = doc.as_table_mut();
    for name in tables {
        if !table.get(name).is_some_and(Item::is_table) {
            table.insert(name, Item::Table(Table::new()));
        }
        table = table[*name].as_table_mut().expect("just made a table");
    }
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// `text` with `value` at `path`, as the Print Run tab's header writes it.
pub fn set_value(text: &str, path: &[&str], value: impl Into<Value>) -> Result<String, String> {
    let value = value.into();
    edit_recipe(text, |doc| put(doc, path, value))
}

/// `text` without the value at `path`.
pub fn remove_value(text: &str, path: &[&str]) -> Result<String, String> {
    edit_recipe(text, |doc| {
        let (key, tables) = path.split_last().expect("a key");
        let mut table: &mut Table = doc.as_table_mut();
        for name in tables {
            match table.get_mut(name).and_then(Item::as_table_mut) {
                Some(t) => table = t,
                None => return,
            }
        }
        table.remove(key);
    })
}

/// A whole number as a TOML value.
pub fn int(n: impl Into<i64>) -> Value {
    Value::from(n.into())
}

fn mm(n: f32) -> Value {
    if n.fract() == 0. { Value::from(n as i64) } else { Value::from(n as f64) }
}

/// The kind's own table as written fresh (with `booster_count` boosters).
pub fn kind_table(kind: Kind, booster_count: u32) -> String {
    match kind {
        Kind::PlayBooster => format!("[booster]\ncount = {booster_count}\n"),
        Kind::DraftBooster => format!(
            "[booster]\ncount = {booster_count}\nfoil_one_in = 0     # 6: a foil of any rarity replaces a common in 1 booster in 6\n"
        ),
        Kind::ClassicBooster => format!(
            "[booster]\ncount = {booster_count}\nfoil_one_in = 0     # 100: a foil replaces a common in 1 booster in 100\n\
             mythics = \"as-rare\"  # or \"exclude\"\n\
             special_slot = false # Time Spiral: 10 C, 3 U, 1 R, 1 special\n"
        ),
        Kind::Sealed => "[sealed]\nplayers = 8\nboosters = 6\nbooster = \"play-booster\"\n".into(),
        Kind::Playset => "[playset]\ncopies = 4\nbasic_lands = 0     # copies of each basic land\norder = \"name\"      # or \"rarity\"\n".into(),
        Kind::Pool => "[pool]\nmythic = 1\nrare = 1\nuncommon = 2\ncommon = 6\nspecial = 1\nbasic_land = 0\n\
                       order = \"sheets\"    # \"sheets\" (striped by colour) or \"rarity\"\n"
            .into(),
        Kind::Proxies => "[proxies]\nall = 0             # N of every card; 0 uses cards\ncards = []          # \"4 counterspell\"\n".into(),
    }
}

const EXTRAS: &str = "[extras]            # per booster, after its cards\nbasic_lands = 0\nproxies = 0\n\
                      proxy_cards = []     # cards, or \"all\", \"uncommon+\", \"rare+\", \"mythic\"\n";

fn print_table(print: &PrintSettings, boosters: bool) -> String {
    let split = if boosters {
        format!("split_every = {}     # a PDF per this many boosters; 0: one PDF\n", print.split_every)
    } else {
        format!("split_pages = {}     # a PDF per this many pages; 0: one PDF\n", print.split_pages)
    };
    format!(
        "[print]\npaper = \"{}\"       # \"a4\" or \"letter\"\nbleed_mm = {}        # printed past the cut line: 0, 1 or 3\n\
         crop_marks = {}\ngap_mm = {}          # between cards\nbacks = {}       # a page of card backs (back.png) after each page\n\
         quality = \"{}\"  # \"high\" (600 dpi), \"standard\" (300 dpi) or \"draft\" (200 dpi)\n{split}",
        print.paper.key(),
        mm(print.bleed_mm),
        print.crop_marks,
        mm(print.gap_mm),
        print.backs,
        print.quality.key(),
    )
}

/// A new run's file: the recipe for `kind` with its defaults, `[print]`,
/// no generated print yet.
pub fn new_run_text(name: &str, kind: Kind, seed: u64, booster_count: u32, print: &PrintSettings) -> String {
    let mut text = format!(
        "# A print run (docs/print-runs.md): the recipe, then the generated print\n\
         # under [generated], which Generate writes and the PDF prints.\n\
         name = {}\nkind = \"{}\"   # play-booster | draft-booster | classic-booster | sealed | playset | pool | proxies\n\
         seed = {seed}\nexclude = []            # cards never drawn\n\n",
        Value::from(name),
        kind.key()
    );
    text.push_str(&kind_table(kind, booster_count));
    if kind.boosters() {
        text.push('\n');
        text.push_str(EXTRAS);
    }
    text.push('\n');
    text.push_str(&print_table(print, kind.boosters()));
    text
}

fn table_from(text: &str) -> Vec<(String, Item)> {
    let doc: DocumentMut = text.parse().expect("a table written here");
    doc.iter().map(|(key, item)| (key.to_string(), item.clone())).collect()
}

/// `text` with `kind` set, and the kind's table (and for boosters,
/// `[extras]`) added with its defaults if the file has none.
pub fn set_kind(text: &str, kind: Kind) -> Result<String, String> {
    edit_recipe(text, |doc| {
        put(doc, &["kind"], Value::from(kind.key()));
        let mut add = kind_table(kind, super::DEFAULT_BOOSTERS);
        if kind.boosters() {
            add.push_str(EXTRAS);
        }
        // Before [print], so the recipe stays together.
        let print = doc.remove("print");
        for (key, item) in table_from(&add) {
            if !doc.contains_key(&key) {
                doc.insert(&key, item);
            }
        }
        if let Some(print) = print {
            doc.insert("print", print);
        }
    })
}

/// `text` with its `[print]` table set to `print`, other keys and
/// comments kept.
pub fn set_print(text: &str, print: &PrintSettings) -> Result<String, String> {
    edit_recipe(text, |doc| {
        put(doc, &["print", "paper"], Value::from(print.paper.key()));
        put(doc, &["print", "bleed_mm"], mm(print.bleed_mm));
        put(doc, &["print", "crop_marks"], Value::from(print.crop_marks));
        put(doc, &["print", "gap_mm"], mm(print.gap_mm));
        put(doc, &["print", "backs"], Value::from(print.backs));
        put(doc, &["print", "quality"], Value::from(print.quality.key()));
        let print_table = doc.get_mut("print").and_then(Item::as_table_mut).expect("just written");
        match print.jpeg_quality {
            Some(q) => put(doc, &["print", "jpeg_quality"], Value::from(q as i64)),
            None => {
                print_table.remove("jpeg_quality");
            }
        }
        // The split keys only once they're used.
        for (key, n) in [("split_every", print.split_every), ("split_pages", print.split_pages)] {
            let present = doc.get("print").and_then(Item::as_table).is_some_and(|t| t.contains_key(key));
            if n > 0 || present {
                put(doc, &["print", key], int(n));
            }
        }
    })
}

/// `text` with the generated print changed by `change` and marked edited.
/// An error if there is no generated print.
pub fn edit_generated(text: &str, change: impl FnOnce(&mut Generated)) -> Result<String, String> {
    let (run, _) = Run::parse(text)?;
    let mut generated = run.generated.ok_or("nothing generated yet")?;
    let before = generated.clone();
    change(&mut generated);
    if generated == before {
        return Ok(text.to_string());
    }
    generated.edited = true;
    set_generated(text, &generated)
}

/// Every card-naming string in the recipe, changed by `change` (`None`
/// drops it): `exclude`, `[extras] proxy_cards`, `[proxies] cards` and
/// `[counts]`' keys. Whether anything changed.
fn recipe_cards(doc: &mut DocumentMut, change: &dyn Fn(&str) -> Option<Option<String>>) -> bool {
    let mut changed = false;
    let mut fix_array = |array: &mut Array, lines: bool| {
        let mut keep = Vec::new();
        for value in array.iter() {
            let Some(text) = value.as_str() else {
                keep.push(value.clone());
                continue;
            };
            let card = if lines { CopyLine::parse(text).ok().map(|l| l.card) } else { Some(text.to_string()) };
            match card.as_deref().and_then(change) {
                None => keep.push(value.clone()),
                Some(new) => {
                    changed = true;
                    if let Some(new) = new {
                        let text = if lines {
                            let mut line = CopyLine::parse(text).expect("parsed above");
                            line.card = new;
                            line.to_string()
                        } else {
                            new
                        };
                        let mut value2 = Value::from(text);
                        *value2.decor_mut() = value.decor().clone();
                        keep.push(value2);
                    }
                }
            }
        }
        if changed {
            let trailing = array.trailing().clone();
            let comma = array.trailing_comma();
            array.clear();
            for value in keep {
                array.push_formatted(value);
            }
            array.set_trailing(trailing);
            array.set_trailing_comma(comma);
        }
    };
    if let Some(array) = doc.get_mut("exclude").and_then(Item::as_array_mut) {
        fix_array(array, false);
    }
    if let Some(array) = doc.get_mut("extras").and_then(|t| t.get_mut("proxy_cards")).and_then(Item::as_array_mut) {
        fix_array(array, false);
    }
    if let Some(array) = doc.get_mut("proxies").and_then(|t| t.get_mut("cards")).and_then(Item::as_array_mut) {
        fix_array(array, true);
    }
    if let Some(counts) = doc.get_mut("counts").and_then(Item::as_table_mut) {
        let keys: Vec<String> = counts.iter().map(|(k, _)| k.to_string()).collect();
        for key in keys {
            if let Some(new) = change(&key) {
                changed = true;
                let item = counts.remove(&key).expect("a key");
                if let Some(new) = new {
                    counts.insert(&new, item);
                }
            }
        }
    }
    changed
}

fn change_cards(text: &str, change: &dyn Fn(&str) -> Option<Option<String>>) -> Option<String> {
    let (run, _) = Run::parse(text).ok()?;
    let mut doc = parse_doc(text).ok()?;
    doc.remove("generated");
    let mut changed = recipe_cards(&mut doc, change);
    let generated = run.generated.map(|mut generated| {
        for group in &mut generated.groups {
            group.cards.retain_mut(|line| match change(&line.card) {
                None => true,
                Some(new) => {
                    changed = true;
                    match new {
                        Some(new) => {
                            line.card = new;
                            true
                        }
                        None => false,
                    }
                }
            });
        }
        generated
    });
    changed.then(|| with_generated(doc, generated.as_ref()))
}

/// `text` with the card `from` renamed `to` everywhere (recipe and
/// generated print); `None` if it doesn't name `from`.
pub fn rename_card(text: &str, from: &str, to: &str) -> Option<String> {
    change_cards(text, &|card| (card == from).then(|| Some(to.to_string())))
}

/// `text` without the card `card` (out of the recipe's lists and the
/// generated print); `None` if it doesn't name it.
pub fn remove_card(text: &str, card: &str) -> Option<String> {
    change_cards(text, &|name| (name == card).then_some(None))
}
