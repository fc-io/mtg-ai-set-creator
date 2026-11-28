//! Changing a print run or booster file's text: the recipe's values
//! ([`set_value`], [`set_template`], [`set_sources`], [`set_print`]), the
//! generated print ([`set_generated`],
//! [`edit_generated`]), cards renamed or deleted ([`rename_card`],
//! [`rename_cards`], [`remove_card`]) and runs renamed ([`rename_run`]). The recipe keeps its comments and layout
//! (`toml_edit`); `[generated]` is machine-written and written afresh,
//! always last.

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use super::{CopyLine, Generated, PrintSettings, Run, Template};

const GENERATED_HEADER: &str = "\
# The generated print: what the PDF prints, in order, one line per copy
# (\"<card>[ v<art>[/<back art>]][ foil][ +proxy | +land]\", \"4 <card>\" for
# four). Generate writes it; edit it by hand or in the tab. A booster file's
# runs = {…} are the print runs' content hashes when it was collated.
";

/// `[generated]` as written fresh.
pub fn generated_text(generated: &Generated) -> String {
    let mut text = String::from(GENERATED_HEADER);
    text.push_str(&format!(
        "[generated]\nrecipe = {}\nedited = {}\n",
        Value::from(generated.recipe.as_str()),
        generated.edited
    ));
    if !generated.runs.is_empty() {
        let mut runs = toml_edit::InlineTable::new();
        for (run, hash) in &generated.runs {
            runs.insert(run, Value::from(hash.as_str()));
        }
        text.push_str(&format!("runs = {runs}\n"));
    }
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
    if let Some(first) = tables.first()
        && !doc.get(first).is_some_and(Item::is_table)
    {
        // A new table goes before [print], so the recipe stays together.
        let mut new = Table::new();
        if let Some(print) = doc.get_mut("print").and_then(Item::as_table_mut)
            && let Some(at) = print.position()
        {
            new.set_position(Some(at));
            print.set_position(Some(at + 1));
        }
        doc.insert(first, Item::Table(new));
    }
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

/// A list of strings as a TOML value.
pub fn strings(items: &[String]) -> Value {
    Value::Array(items.iter().map(String::as_str).collect())
}

/// `text` (a print run) with `template` set: its sheet's copies per
/// rarity, part and order; sheets, total, counts and cards kept.
pub fn set_template(text: &str, template: Template) -> Result<String, String> {
    edit_recipe(text, |doc| {
        put(doc, &["template"], Value::from(template.key()));
        let c = template.copies();
        for key in super::PoolCounts::KEYS {
            put(doc, &["sheet", key], int(c.get(key)));
        }
        match template.part() {
            Some((part, parts)) => {
                put(doc, &["sheet", "part"], int(part));
                put(doc, &["sheet", "parts"], int(parts));
            }
            None => {
                if let Some(sheet) = doc.get_mut("sheet").and_then(Item::as_table_mut) {
                    sheet.remove("part");
                    sheet.remove("parts");
                }
            }
        }
        put(doc, &["sheet", "order"], Value::from(template.order().key()));
        // Before [print], so the recipe stays together.
        if let Some(print) = doc.remove("print") {
            doc.insert("print", print);
        }
    })
}

/// `text` (a booster file) with `[sources] <slot> = runs`; no runs takes
/// the key out (the slot then falls back: `docs/print-runs.md`).
pub fn set_sources(text: &str, slot: &str, runs: &[String]) -> Result<String, String> {
    if runs.is_empty() {
        return remove_value(text, &["sources", slot]);
    }
    let value = strings(runs);
    edit_recipe(text, |doc| {
        put(doc, &["sources", slot], value);
        if let Some(print) = doc.remove("print") {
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
/// drops it): `exclude`, `[extras] proxy_cards`, `[sheet] cards` and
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
    if let Some(array) = doc.get_mut("sheet").and_then(|t| t.get_mut("cards")).and_then(Item::as_array_mut) {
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

/// `text` with each card `(from, to)` of `renames` renamed at once, so
/// one's new name can be another's old one; `None` if it names none.
pub fn rename_cards(text: &str, renames: &[(String, String)]) -> Option<String> {
    change_cards(text, &|card| renames.iter().find(|(from, _)| from == card).map(|(_, to)| Some(to.clone())))
}

/// `text` without the card `card` (out of the recipe's lists and the
/// generated print); `None` if it doesn't name it.
pub fn remove_card(text: &str, card: &str) -> Option<String> {
    change_cards(text, &|name| (name == card).then_some(None))
}

/// `text` (a booster file) with the run `from` named `to` everywhere: its
/// `[sources]`, `lands_run`, `proxy_run` and the runs it was collated from.
/// A file that was up to date stays so (its recipe hash follows). `None`
/// if it doesn't name `from`.
pub fn rename_run(text: &str, from: &str, to: &str) -> Option<String> {
    let (run, _) = Run::parse(text).ok()?;
    let mut doc = parse_doc(text).ok()?;
    doc.remove("generated");
    let mut changed = false;
    let mut rename = |value: &mut Value| {
        if value.as_str() == Some(from) {
            let decor = value.decor().clone();
            *value = Value::from(to);
            *value.decor_mut() = decor;
            changed = true;
        }
    };
    if let Some(sources) = doc.get_mut("sources").and_then(Item::as_table_like_mut) {
        for (_, item) in sources.iter_mut() {
            match item.as_value_mut() {
                Some(Value::Array(runs)) => runs.iter_mut().for_each(&mut rename),
                Some(value) => rename(value),
                None => {}
            }
        }
    }
    if let Some(extras) = doc.get_mut("extras").and_then(Item::as_table_like_mut) {
        for key in ["lands_run", "proxy_run"] {
            if let Some(value) = extras.get_mut(key).and_then(Item::as_value_mut) {
                rename(value);
            }
        }
    }
    let mut generated = run.generated;
    if let Some(generated) = &mut generated {
        for (name, _) in generated.runs.iter_mut().filter(|(name, _)| name == from) {
            *name = to.to_string();
            changed = true;
        }
        if super::parse::recipe_hash(text).as_deref() == Some(generated.recipe.as_str()) {
            generated.recipe = super::parse::hash_doc(&doc);
        }
    }
    changed.then(|| with_generated(doc, generated.as_ref()))
}
