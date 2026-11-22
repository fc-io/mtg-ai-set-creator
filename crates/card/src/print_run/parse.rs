//! Reading a print run or booster file ([`parse`]), the recipe's hash
//! ([`recipe_hash`]) and a run's content hash ([`content_hash`]).

use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::boosters::Slot;
use super::{
    BoosterCount, CopyLine, Generated, Group, Kind, MAX_BLEED_MM, MAX_BOOSTERS, MAX_GAP_MM, MAX_SHEETS, Order, Paper,
    PrintSettings, Problem, ProxyCards, ProxyFilter, Quality, Recipe, Run, SealedParams, Template,
    copy_line::MAX_COUNT,
};

/// The tables a print file may have.
const TOP_KEYS: [&str; 7] = ["sheet", "counts", "booster", "sources", "sealed", "extras", "print"];
/// Kinds from before boosters were collated from print runs (`print/`).
pub(super) const LEGACY_KINDS: [&str; 4] = ["sealed", "playset", "pool", "proxies"];

pub(super) struct Problems(pub Vec<Problem>);

impl Problems {
    pub(super) fn add(&mut self, key: impl Into<String>, reason: impl Into<String>) {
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

/// Reads a print run or booster file's text.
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
                None if value.as_str().is_some_and(|k| LEGACY_KINDS.contains(&k.trim())) => problems
                    .add(key, "a kind from before boosters were collated from print runs: open the set to migrate it"),
                None => problems.add(key, "expected print-run, play-booster, draft-booster or classic-booster"),
            },
            "template" => match value.as_str().and_then(Template::parse) {
                Some(template) => recipe.template = template,
                None => problems.add(key, format!("expected one of {}", Template::keys())),
            },
            "seed" => match value.as_integer() {
                Some(seed) if seed >= 0 => recipe.seed = seed as u64,
                _ => problems.add(key, "expected a whole number, 0 or more"),
            },
            "exclude" => recipe.exclude = strings(value, &mut problems, key),
            _ => problems.add(key, "unknown setting"),
        }
    }
    parse_sheet(&doc, &mut recipe, &mut problems);
    parse_booster(&doc, &mut recipe, &mut problems);
    if let Some(t) = table(&doc, "counts", &mut problems) {
        for (key, item) in t.iter() {
            let full = format!("counts.{key}");
            if let Some(n) = item.as_value().and_then(|v| number(v, &mut problems, &full, MAX_COUNT)) {
                recipe.counts.push((key.to_string(), n));
            }
        }
    }
    let print = parse_print(&doc, &mut problems);
    let generated = parse_generated(&doc, &mut problems);
    let hash = hash_doc(&doc);
    Ok((Run { recipe, print, generated, hash }, problems.0))
}

/// A print run's `[sheet]`.
fn parse_sheet(doc: &DocumentMut, recipe: &mut Recipe, problems: &mut Problems) {
    let Some(t) = table(doc, "sheet", problems) else { return };
    let sheet = &mut recipe.sheet;
    for (key, item) in t.iter() {
        let Some(value) = item.as_value() else { continue };
        let full = format!("sheet.{key}");
        match key {
            "sheets" => match number(value, problems, &full, MAX_SHEETS) {
                Some(n) if n > 0 => sheet.sheets = n,
                Some(_) => problems.add(full, "expected at least 1 sheet"),
                None => {}
            },
            "total" => {
                if let Some(n) = number(value, problems, &full, 999_999) {
                    sheet.total = n;
                }
            }
            "part" | "parts" => match number(value, problems, &full, 26) {
                Some(n) if n > 0 => {
                    if key == "part" {
                        sheet.part = n
                    } else {
                        sheet.parts = n
                    }
                }
                Some(_) => problems.add(full, "expected 1 or more"),
                None => {}
            },
            "order" => match value.as_str().and_then(Order::parse) {
                Some(order) => sheet.order = order,
                None => problems.add(full, "expected \"sheets\", \"rarity\", \"name\" or \"list\""),
            },
            "cards" => match value.as_array() {
                Some(array) => {
                    for line in array.iter() {
                        match line.as_str().map(CopyLine::parse) {
                            Some(Ok(copy)) => sheet.cards.push(copy),
                            Some(Err(reason)) => problems.add(&full, reason),
                            None => problems.add(&full, "expected strings such as \"4 counterspell\""),
                        }
                    }
                }
                None => problems.add(full, "expected a list such as [\"4 counterspell\"]"),
            },
            key if sheet.copies.get_mut(key).is_some() => {
                if let Some(n) = number(value, problems, &full, MAX_COUNT) {
                    *sheet.copies.get_mut(key).expect("a known key") = n;
                }
            }
            _ => problems.add(full, "unknown setting"),
        }
    }
    if sheet.part > sheet.parts {
        problems
            .add("sheet.part", format!("part {} of {}: there are only {} parts", sheet.part, sheet.parts, sheet.parts));
        sheet.part = 1;
    }
}

/// A booster file's `[booster]`, `[sources]`, `[sealed]` and `[extras]`.
fn parse_booster(doc: &DocumentMut, recipe: &mut Recipe, problems: &mut Problems) {
    if let Some(t) = table(doc, "booster", problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("booster.{key}");
            match key {
                "count" => match (value.as_integer(), value.as_str()) {
                    (Some(n), _) if (1..=MAX_BOOSTERS as i64).contains(&n) => {
                        recipe.booster.count = BoosterCount::Count(n as u32)
                    }
                    (_, Some("fill")) => recipe.booster.count = BoosterCount::Fill,
                    _ => problems.add(full, "expected a number of boosters from 1 to 999, or \"fill\""),
                },
                "foil_one_in" => {
                    if let Some(n) = number(value, problems, &full, 10_000) {
                        recipe.booster.foil_one_in = n;
                    }
                }
                "special_slot" => {
                    if let Some(on) = boolean(value, problems, &full) {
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
    if let Some(t) = table(doc, "sources", problems) {
        for (key, item) in t.iter() {
            let full = format!("sources.{key}");
            if !Slot::KEYS.contains(&key) {
                problems.add(full, format!("not a slot: expected one of {}", Slot::KEYS.join(", ")));
                continue;
            }
            let runs = match item.as_value() {
                Some(Value::String(run)) => vec![run.value().trim().to_string()],
                Some(value @ Value::Array(_)) => strings(value, problems, &full),
                _ => {
                    problems.add(full, "expected print run names, such as [\"common-a\", \"common-b\"]");
                    continue;
                }
            };
            recipe.sources.push((key.to_string(), runs.into_iter().filter(|r| !r.is_empty()).collect()));
        }
    }
    if let Some(t) = table(doc, "sealed", problems) {
        let mut sealed = SealedParams::default();
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("sealed.{key}");
            match key {
                "players" | "boosters" => match number(value, problems, &full, MAX_COUNT) {
                    Some(n) if n > 0 => {
                        if key == "players" {
                            sealed.players = n
                        } else {
                            sealed.boosters = n
                        }
                    }
                    Some(_) => problems.add(full, "expected at least 1"),
                    None => {}
                },
                _ => problems.add(full, "unknown setting"),
            }
        }
        if sealed.players * sealed.boosters > MAX_BOOSTERS {
            problems
                .add("sealed", format!("{} boosters is more than {MAX_BOOSTERS}", sealed.players * sealed.boosters));
        } else {
            recipe.sealed = Some(sealed);
        }
    }
    if let Some(t) = table(doc, "extras", problems) {
        for (key, item) in t.iter() {
            let Some(value) = item.as_value() else { continue };
            let full = format!("extras.{key}");
            let run_name = |value: &Value, problems: &mut Problems| match value.as_str() {
                Some(run) if run.trim().is_empty() => None,
                Some(run) => Some(run.trim().trim_end_matches(".toml").to_string()),
                None => {
                    problems.add(&full, "expected a print run's name, or \"\" for none");
                    None
                }
            };
            match key {
                "basic_lands" => {
                    if let Some(n) = number(value, problems, &full, 20) {
                        recipe.extras.basic_lands = n;
                    }
                }
                "lands_run" => recipe.extras.lands_run = run_name(value, problems),
                "proxies" => {
                    if let Some(n) = number(value, problems, &full, 20) {
                        recipe.extras.proxies = n;
                    }
                }
                "proxy_run" => recipe.extras.proxy_run = run_name(value, problems),
                "proxy_cards" => match value.as_str() {
                    Some(filter) => match ProxyFilter::parse(filter) {
                        Some(filter) => recipe.extras.proxy_cards = ProxyCards::Filter(filter),
                        None => problems
                            .add(full, "expected a list of cards, \"all\", \"uncommon+\", \"rare+\" or \"mythic\""),
                    },
                    None => recipe.extras.proxy_cards = ProxyCards::List(strings(value, problems, &full)),
                },
                _ => problems.add(full, "unknown setting"),
            }
        }
    }
}

pub(super) fn parse_print(doc: &DocumentMut, problems: &mut Problems) -> PrintSettings {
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

pub(super) fn parse_generated(doc: &DocumentMut, problems: &mut Problems) -> Option<Generated> {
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
            "runs" => match item.as_table_like() {
                Some(runs) => {
                    for (run, hash) in runs.iter() {
                        match hash.as_str() {
                            Some(hash) => generated.runs.push((run.to_string(), hash.to_string())),
                            None => problems.add(format!("generated.runs.{run}"), "expected the run's content hash"),
                        }
                    }
                }
                None => problems.add(full, "expected a table of run names and hashes"),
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

pub(super) fn hash_doc(doc: &DocumentMut) -> String {
    let mut canon = String::new();
    let mut keys: Vec<&str> = doc.iter().map(|(key, _)| key).filter(|k| *k != "print" && *k != "generated").collect();
    keys.sort();
    for key in keys {
        canon.push_str(key);
        canon.push('=');
        canon_item(&doc[key], &mut canon);
        canon.push(';');
    }
    fnv(&canon)
}

/// FNV-1a, 32 bits, as 8 hex digits: stable everywhere and plenty for
/// "did it change".
fn fnv(text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// The hash of a print run's physical cards: its generated copies in
/// order (labels, comments and `edited` don't count). What a booster
/// file keeps per run, to tell when a run changed since it was collated.
pub fn content_hash(generated: &Generated) -> String {
    let mut canon = String::new();
    for group in &generated.groups {
        for line in &group.cards {
            canon.push_str(&line.to_string());
            canon.push('\n');
        }
        canon.push(';');
    }
    fnv(&canon)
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
