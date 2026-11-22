//! Reading a run file ([`parse`]) and the recipe's hash ([`recipe_hash`]).

use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::boosters::Slot;
use super::{
    CopyLine, Generated, Group, Kind, MAX_BLEED_MM, MAX_BOOSTERS, MAX_GAP_MM, Mythics, Order, Paper, PrintSettings,
    Problem, ProxyCards, ProxyFilter, Quality, Recipe, Run, copy_line::MAX_COUNT,
};

/// The keys every run file may have at the top.
const TOP_KEYS: [&str; 12] =
    ["name", "kind", "seed", "exclude", "booster", "sealed", "playset", "pool", "proxies", "counts", "extras", "print"];

struct Problems(Vec<Problem>);

impl Problems {
    fn add(&mut self, key: impl Into<String>, reason: impl Into<String>) {
        self.0.push(Problem { key: key.into(), reason: reason.into() });
    }
}

fn number(value: &Value, problems: &mut Problems, key: &str, max: u32) -> Option<u32> {
    match value.as_integer() {
        Some(n) if (0..=max as i64).contains(&n) => Some(n as u32),
        _ => {
            problems.add(key, format!("expected a whole number from 0 to {max}"));
            None
        }
    }
}

fn boolean(value: &Value, problems: &mut Problems, key: &str) -> Option<bool> {
    let on = value.as_bool();
    if on.is_none() {
        problems.add(key, "expected true or false");
    }
    on
}

fn strings(value: &Value, problems: &mut Problems, key: &str) -> Vec<String> {
    match value.as_array() {
        Some(array) => array
            .iter()
            .filter_map(|item| {
                let text = item.as_str().map(|s| s.trim().trim_end_matches(".toml").to_string());
                if text.is_none() {
                    problems.add(key, "expected card file names");
                }
                text.filter(|s| !s.is_empty())
            })
            .collect(),
        None => {
            problems.add(key, "expected a list of card file names");
            Vec::new()
        }
    }
}

fn table<'a>(doc: &'a DocumentMut, key: &str, problems: &mut Problems) -> Option<&'a dyn TableLike> {
    let item = doc.get(key)?;
    let table = item.as_table_like();
    if table.is_none() {
        problems.add(key, "expected a table");
    }
    table
}

/// Reads a run file's text.
pub(super) fn parse(text: &str) -> Result<(Run, Vec<Problem>), String> {
    let doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.message().trim().to_string())?;
    let mut problems = Problems(Vec::new());
    let mut recipe = Recipe::default();
    for (key, item) in doc.iter() {
        let Some(value) = item.as_value() else {
            if !TOP_KEYS.contains(&key) && key != "generated" {
                problems.add(key, "unknown table");
            }
            continue;
        };
        match key {
            "name" => match value.as_str() {
                Some(name) => recipe.name = name.trim().to_string(),
                None => problems.add(key, "expected a string"),
            },
            "kind" => match value.as_str().and_then(Kind::parse) {
                Some(kind) => recipe.kind = kind,
                None => problems.add(
                    key,
                    "expected play-booster, draft-booster, classic-booster, sealed, playset, pool or proxies",
                ),
            },
            "seed" => match value.as_integer() {
                Some(seed) if seed >= 0 => recipe.seed = seed as u64,
                _ => problems.add(key, "expected a whole number, 0 or more"),
            },
            "exclude" => recipe.exclude = strings(value, &mut problems, key),
            _ => problems.add(key, "unknown setting"),
        }
    }
    if let Some(t) = table(&doc, "booster", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("booster.{key}");
            match key {
                "count" => match value.as_integer() {
                    Some(n) if (1..=MAX_BOOSTERS as i64).contains(&n) => recipe.booster.count = n as u32,
                    _ => problems.add(full, "expected a number of boosters from 1 to 999"),
                },
                "foil_one_in" => {
                    if let Some(n) = number(value, &mut problems, &full, 10_000) {
                        recipe.booster.foil_one_in = n;
                    }
                }
                "mythics" => match value.as_str() {
                    Some("as-rare") => recipe.booster.mythics = Mythics::AsRare,
                    Some("exclude") => recipe.booster.mythics = Mythics::Exclude,
                    _ => problems.add(full, "expected \"as-rare\" or \"exclude\""),
                },
                "special_slot" => {
                    if let Some(on) = boolean(value, &mut problems, &full) {
                        recipe.booster.special_slot = on;
                    }
                }
                "slots" => match value.as_array() {
                    Some(array) => {
                        for slot in array.iter() {
                            match slot.as_str().map(Slot::parse_spec) {
                                Some(Ok(slots)) => recipe.booster.slots.extend(slots),
                                Some(Err(reason)) => problems.add(&full, reason),
                                None => problems.add(&full, "expected strings such as \"common 10\""),
                            }
                        }
                    }
                    None => problems.add(full, "expected a list such as [\"rare\", \"uncommon 3\", \"common 10\"]"),
                },
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
    if let Some(t) = table(&doc, "sealed", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("sealed.{key}");
            match key {
                "players" => match number(value, &mut problems, &full, MAX_COUNT) {
                    Some(n) if n > 0 => recipe.sealed.players = n,
                    Some(_) => problems.add(full, "expected at least 1 player"),
                    None => {}
                },
                "boosters" => match number(value, &mut problems, &full, MAX_COUNT) {
                    Some(n) if n > 0 => recipe.sealed.boosters = n,
                    Some(_) => problems.add(full, "expected at least 1 booster"),
                    None => {}
                },
                "booster" => match value.as_str().and_then(Kind::parse).filter(|k| Kind::BOOSTERS.contains(k)) {
                    Some(kind) => recipe.sealed.booster = kind,
                    None => problems.add(full, "expected play-booster, draft-booster or classic-booster"),
                },
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
    let order = |value: &Value, problems: &mut Problems, full: &str, allowed: &[Order]| {
        let order = value.as_str().and_then(Order::parse).filter(|o| allowed.contains(o));
        if order.is_none() {
            let keys: Vec<String> = allowed.iter().map(|o| format!("\"{}\"", o.key())).collect();
            problems.add(full, format!("expected {}", keys.join(" or ")));
        }
        order
    };
    if let Some(t) = table(&doc, "playset", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("playset.{key}");
            match key {
                "copies" => {
                    if let Some(n) = number(value, &mut problems, &full, MAX_COUNT) {
                        recipe.playset.copies = n;
                    }
                }
                "basic_lands" => {
                    if let Some(n) = number(value, &mut problems, &full, MAX_COUNT) {
                        recipe.playset.basic_lands = n;
                    }
                }
                "order" => {
                    if let Some(o) = order(value, &mut problems, &full, &[Order::Name, Order::Rarity]) {
                        recipe.playset.order = o;
                    }
                }
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
    if let Some(t) = table(&doc, "pool", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("pool.{key}");
            if key == "order" {
                if let Some(o) = order(value, &mut problems, &full, &[Order::Sheets, Order::Rarity]) {
                    recipe.pool.order = o;
                }
            } else if recipe.pool.counts.get_mut(key).is_some() {
                if let Some(n) = number(value, &mut problems, &full, MAX_COUNT) {
                    *recipe.pool.counts.get_mut(key).expect("a known key") = n;
                }
            } else {
                problems.add(full, "unknown setting");
            }
        }
    }
    recipe.proxies.order = Order::List;
    if let Some(t) = table(&doc, "proxies", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("proxies.{key}");
            match key {
                "all" => {
                    if let Some(n) = number(value, &mut problems, &full, MAX_COUNT) {
                        recipe.proxies.all = n;
                    }
                }
                "cards" => match value.as_array() {
                    Some(array) => {
                        for line in array.iter() {
                            match line.as_str().map(CopyLine::parse) {
                                Some(Ok(copy)) => recipe.proxies.cards.push(copy),
                                Some(Err(reason)) => problems.add(&full, reason),
                                None => problems.add(&full, "expected strings such as \"4 counterspell\""),
                            }
                        }
                    }
                    None => problems.add(full, "expected a list such as [\"4 counterspell\"]"),
                },
                "order" => {
                    if let Some(o) = order(value, &mut problems, &full, &[Order::List, Order::Sheets]) {
                        recipe.proxies.order = o;
                    }
                }
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
    if let Some(t) = table(&doc, "counts", &mut problems) {
        for (key, item) in t.iter() {
            let full = format!("counts.{key}");
            if let Some(n) = item.as_value().and_then(|v| number(v, &mut problems, &full, MAX_COUNT)) {
                recipe.counts.push((key.to_string(), n));
            }
        }
    }
    if let Some(t) = table(&doc, "extras", &mut problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("extras.{key}");
            match key {
                "basic_lands" => {
                    if let Some(n) = number(value, &mut problems, &full, 20) {
                        recipe.extras.basic_lands = n;
                    }
                }
                "proxies" => {
                    if let Some(n) = number(value, &mut problems, &full, 20) {
                        recipe.extras.proxies = n;
                    }
                }
                "proxy_cards" => match value.as_str() {
                    Some(filter) => match ProxyFilter::parse(filter) {
                        Some(filter) => recipe.extras.proxy_cards = ProxyCards::Filter(filter),
                        None => problems
                            .add(full, "expected a list of cards, \"all\", \"uncommon+\", \"rare+\" or \"mythic\""),
                    },
                    None => recipe.extras.proxy_cards = ProxyCards::List(strings(value, &mut problems, &full)),
                },
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
    let print = parse_print(&doc, &mut problems);
    let generated = parse_generated(&doc, &mut problems);
    let hash = hash_doc(&doc);
    Ok((Run { recipe, print, generated, hash }, problems.0))
}

fn parse_print(doc: &DocumentMut, problems: &mut Problems) -> PrintSettings {
    let mut print = PrintSettings::default();
    let Some(t) = table(doc, "print", problems) else { return print };
    for (key, item) in t.iter() {
        let Some(value) = item.as_value() else { continue };
        let full = format!("print.{key}");
        let float = value.as_float().or(value.as_integer().map(|n| n as f64));
        match key {
            "paper" => match value.as_str().and_then(Paper::parse) {
                Some(paper) => print.paper = paper,
                None => problems.add(full, "expected \"a4\" or \"letter\""),
            },
            "bleed_mm" => match float {
                Some(mm) if (0. ..=MAX_BLEED_MM as f64).contains(&mm) => print.bleed_mm = mm as f32,
                _ => problems.add(full, "expected millimetres from 0 to 5"),
            },
            "gap_mm" => match float {
                Some(mm) if (0. ..=MAX_GAP_MM as f64).contains(&mm) => print.gap_mm = mm as f32,
                _ => problems.add(full, "expected millimetres from 0 to 10"),
            },
            "crop_marks" => {
                if let Some(on) = boolean(value, problems, &full) {
                    print.crop_marks = on;
                }
            }
            "backs" => {
                if let Some(on) = boolean(value, problems, &full) {
                    print.backs = on;
                }
            }
            "quality" => match value.as_str().and_then(Quality::parse) {
                Some(quality) => print.quality = quality,
                None => problems.add(full, "expected \"high\", \"standard\" or \"draft\""),
            },
            "jpeg_quality" => match value.as_integer() {
                Some(n) if (1..=100).contains(&n) => print.jpeg_quality = Some(n as u8),
                _ => problems.add(full, "expected a whole number from 1 to 100"),
            },
            "split_every" | "split_pages" => match value.as_integer() {
                Some(n) if (0..=MAX_BOOSTERS as i64).contains(&n) => {
                    if key == "split_every" {
                        print.split_every = n as u32;
                    } else {
                        print.split_pages = n as u32;
                    }
                }
                _ => problems.add(full, "expected a whole number from 0 (one file) to 999"),
            },
            _ => problems.add(full, "unknown setting"),
        }
    }
    print
}

fn parse_generated(doc: &DocumentMut, problems: &mut Problems) -> Option<Generated> {
    let t = table(doc, "generated", problems)?;
    let mut generated = Generated::default();
    for (key, item) in t.iter() {
        let full = format!("generated.{key}");
        match key {
            "recipe" => match item.as_str() {
                Some(hash) => generated.recipe = hash.to_string(),
                None => problems.add(full, "expected the recipe's hash"),
            },
            "edited" => match item.as_bool() {
                Some(on) => generated.edited = on,
                None => problems.add(full, "expected true or false"),
            },
            "group" => {
                let groups: Vec<&dyn TableLike> = match item {
                    Item::ArrayOfTables(array) => array.iter().map(|t| t as &dyn TableLike).collect(),
                    Item::Value(Value::Array(array)) => {
                        array.iter().filter_map(Value::as_inline_table).map(|t| t as &dyn TableLike).collect()
                    }
                    _ => {
                        problems.add(full, "expected [[generated.group]] tables");
                        Vec::new()
                    }
                };
                for (ix, group) in groups.into_iter().enumerate() {
                    let label = group.get("label").and_then(Item::as_str).unwrap_or("").to_string();
                    let mut cards = Vec::new();
                    if let Some(array) = group.get("cards").and_then(Item::as_array) {
                        for (line_ix, line) in array.iter().enumerate() {
                            match line.as_str().map(CopyLine::parse) {
                                Some(Ok(copy)) => cards.push(copy),
                                Some(Err(reason)) => {
                                    problems.add(format!("generated.group[{}].cards[{}]", ix + 1, line_ix + 1), reason)
                                }
                                None => problems.add(format!("generated.group[{}].cards", ix + 1), "expected strings"),
                            }
                        }
                    }
                    generated.groups.push(Group { label, cards });
                }
            }
            _ => problems.add(full, "unknown setting"),
        }
    }
    Some(generated)
}

/// The hash of a run file's recipe: everything but `[print]` and
/// `[generated]`, so comments, layout and key order don't count. 8 hex
/// digits; `None` if the text isn't TOML.
pub fn recipe_hash(text: &str) -> Option<String> {
    text.parse::<DocumentMut>().ok().map(|doc| hash_doc(&doc))
}

fn hash_doc(doc: &DocumentMut) -> String {
    let mut canon = String::new();
    let mut keys: Vec<&str> = doc.iter().map(|(key, _)| key).filter(|k| *k != "print" && *k != "generated").collect();
    keys.sort();
    for key in keys {
        canon.push_str(key);
        canon.push('=');
        canon_item(&doc[key], &mut canon);
        canon.push(';');
    }
    // FNV-1a, 32 bits: stable everywhere and plenty for "did it change".
    let mut hash: u32 = 0x811c_9dc5;
    for byte in canon.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn canon_item(item: &Item, out: &mut String) {
    match item {
        Item::Value(value) => canon_value(value, out),
        Item::Table(t) => canon_table(t, out),
        Item::ArrayOfTables(array) => {
            out.push('[');
            for t in array.iter() {
                canon_table(t, out);
                out.push(',');
            }
            out.push(']');
        }
        Item::None => {}
    }
}

fn canon_table(t: &dyn TableLike, out: &mut String) {
    let mut keys: Vec<&str> = t.iter().map(|(k, _)| k).collect();
    keys.sort();
    out.push('{');
    for key in keys {
        out.push_str(key);
        out.push('=');
        canon_item(t.get(key).expect("a key of the table"), out);
        out.push(',');
    }
    out.push('}');
}

fn canon_value(value: &Value, out: &mut String) {
    match value {
        Value::Array(array) => {
            out.push('[');
            for v in array.iter() {
                canon_value(v, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::InlineTable(t) => canon_table(t, out),
        Value::String(s) => out.push_str(&format!("{:?}", s.value())),
        Value::Integer(n) => out.push_str(&n.value().to_string()),
        Value::Float(n) => out.push_str(&n.value().to_string()),
        Value::Boolean(b) => out.push_str(&b.value().to_string()),
        Value::Datetime(d) => out.push_str(&d.value().to_string()),
    }
}
