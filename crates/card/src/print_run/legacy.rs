//! Reading a print run file from before boosters were collated from
//! print runs (`print/<run>.toml`, kinds play-booster, draft-booster,
//! classic-booster, sealed, playset, pool and proxies), for
//! [`super::layout_migrate`]. Only what the migration keeps is read.

use toml_edit::{DocumentMut, Item, Value};

use super::parse::{Problems, hash_doc, parse_generated};
use super::{Generated, PoolCounts};

/// An old run file.
#[derive(Clone, Debug, Default)]
pub(super) struct OldRun {
    pub name: String,
    pub kind: String,
    pub seed: u64,
    pub exclude: Vec<String>,
    pub count: u32,
    pub foil_one_in: u32,
    pub special_slot: bool,
    /// `[booster] slots`, as written.
    pub slots: Vec<String>,
    pub mythics_excluded: bool,
    /// Sealed: players, boosters each, the booster kind.
    pub sealed: Option<(u32, u32, String)>,
    pub playset_copies: u32,
    pub playset_lands: u32,
    pub playset_order: String,
    pub pool: PoolCounts,
    pub pool_order: String,
    pub proxies_all: u32,
    pub proxies_cards: Vec<String>,
    pub proxies_order: String,
    pub counts: Vec<(String, u32)>,
    /// `[extras]`, as written (its keys are the same now).
    pub extras: Option<String>,
    /// `[print]`, as written.
    pub print: Option<String>,
    pub generated: Option<Generated>,
    /// Whether the generated print was made from this recipe.
    pub fresh: bool,
}

fn int(item: Option<&Item>) -> Option<u32> {
    item?.as_integer().filter(|n| *n >= 0).map(|n| n as u32)
}

fn text(item: Option<&Item>) -> Option<String> {
    item?.as_str().map(|s| s.trim().to_string())
}

fn strings(item: Option<&Item>) -> Vec<String> {
    item.and_then(Item::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).collect())
        .unwrap_or_default()
}

/// A table of the document as TOML text, header and all.
fn table_text(doc: &DocumentMut, key: &str) -> Option<String> {
    let item = doc.get(key)?.clone();
    let mut one = DocumentMut::new();
    one.insert(key, item);
    Some(one.to_string().trim().to_string() + "\n")
}

/// Reads an old run file's text; `None` when it isn't TOML or isn't an
/// old kind.
pub(super) fn parse(source: &str) -> Option<OldRun> {
    let doc: DocumentMut = source.parse().ok()?;
    let kind = text_of(&doc, "kind").unwrap_or_else(|| "play-booster".into());
    let known = ["play-booster", "draft-booster", "classic-booster", "sealed", "playset", "pool", "proxies"];
    if !known.contains(&kind.as_str()) {
        return None;
    }
    let mut old = OldRun {
        name: text_of(&doc, "name").unwrap_or_default(),
        kind,
        seed: doc.get("seed").and_then(Item::as_integer).map_or(0, |n| n.max(0) as u64),
        exclude: strings(doc.get("exclude")),
        count: 24,
        playset_copies: 4,
        playset_order: "name".into(),
        pool: PoolCounts::default(),
        pool_order: "sheets".into(),
        proxies_order: "list".into(),
        ..Default::default()
    };
    if let Some(b) = doc.get("booster") {
        old.count = int(b.get("count")).filter(|n| *n > 0).unwrap_or(24);
        old.foil_one_in = int(b.get("foil_one_in")).unwrap_or(0);
        old.special_slot = b.get("special_slot").and_then(Item::as_bool).unwrap_or(false);
        old.slots = strings(b.get("slots"));
        old.mythics_excluded = text(b.get("mythics")).as_deref() == Some("exclude");
    }
    if let Some(s) = doc.get("sealed") {
        old.sealed = Some((
            int(s.get("players")).filter(|n| *n > 0).unwrap_or(8),
            int(s.get("boosters")).filter(|n| *n > 0).unwrap_or(6),
            text(s.get("booster")).unwrap_or_else(|| "play-booster".into()),
        ));
    } else if old.kind == "sealed" {
        old.sealed = Some((8, 6, "play-booster".into()));
    }
    if let Some(p) = doc.get("playset") {
        old.playset_copies = int(p.get("copies")).unwrap_or(4);
        old.playset_lands = int(p.get("basic_lands")).unwrap_or(0);
        old.playset_order = text(p.get("order")).unwrap_or_else(|| "name".into());
    }
    if let Some(p) = doc.get("pool") {
        for key in PoolCounts::KEYS {
            if let Some(n) = int(p.get(key)) {
                *old.pool.get_mut(key).expect("a key") = n;
            }
        }
        old.pool_order = text(p.get("order")).unwrap_or_else(|| "sheets".into());
    }
    if let Some(p) = doc.get("proxies") {
        old.proxies_all = int(p.get("all")).unwrap_or(0);
        old.proxies_cards = strings(p.get("cards"));
        old.proxies_order = text(p.get("order")).unwrap_or_else(|| "list".into());
    }
    if let Some(counts) = doc.get("counts").and_then(Item::as_table_like) {
        old.counts = counts.iter().filter_map(|(k, v)| Some((k.to_string(), int(Some(v))?))).collect();
    }
    old.extras = table_text(&doc, "extras");
    old.print = table_text(&doc, "print");
    let mut problems = Problems(Vec::new());
    old.generated = parse_generated(&doc, &mut problems);
    old.fresh = old.generated.as_ref().is_some_and(|g| g.recipe == hash_doc(&doc));
    Some(old)
}

fn text_of(doc: &DocumentMut, key: &str) -> Option<String> {
    text(doc.get(key))
}

impl OldRun {
    pub fn boosters(&self) -> bool {
        !matches!(self.kind.as_str(), "playset" | "pool" | "proxies")
    }

    /// The booster kind its boosters are.
    pub fn booster_kind(&self) -> super::Kind {
        let kind = match &self.sealed {
            Some((_, _, kind)) if self.kind == "sealed" => kind.as_str(),
            _ => self.kind.as_str(),
        };
        super::Kind::parse(kind).filter(|k| k.boosters()).unwrap_or(super::Kind::PlayBooster)
    }
}
