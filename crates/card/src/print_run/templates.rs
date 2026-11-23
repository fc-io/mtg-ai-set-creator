//! Starting points: print run templates ([`Template`], [`run_text`]) and
//! new booster files ([`booster_text`]), as File ▸ New Print Run… and
//! New Boosters… and the CLI write them.

use toml_edit::Value;

use super::{Kind, PoolCounts, PrintSettings};

/// Where a print run started: its sheet's copies per rarity and order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Template {
    /// Each rare ×2, each mythic ×1, as on a rare sheet since Shards of Alara.
    RareMythic,
    Uncommon,
    Common,
    /// The first half of the commons (C1/C2-style split over two sheets).
    CommonA,
    /// The second half.
    CommonB,
    BasicLands,
    /// N of every card: a playset, proxies.
    All,
    /// A cube or sealed pool: 1 R/M, 2 U, 6 C of each.
    Cube,
    /// Listed cards only.
    #[default]
    Custom,
}

impl Template {
    pub const ALL: [Template; 9] = [
        Template::RareMythic,
        Template::Uncommon,
        Template::Common,
        Template::CommonA,
        Template::CommonB,
        Template::BasicLands,
        Template::All,
        Template::Cube,
        Template::Custom,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Template::RareMythic => "rare-mythic",
            Template::Uncommon => "uncommon",
            Template::Common => "common",
            Template::CommonA => "common-a",
            Template::CommonB => "common-b",
            Template::BasicLands => "basic-lands",
            Template::All => "all",
            Template::Cube => "cube",
            Template::Custom => "custom",
        }
    }

    pub fn parse(text: &str) -> Option<Template> {
        Template::ALL.into_iter().find(|t| t.key() == text.trim())
    }

    pub fn keys() -> String {
        Template::ALL.iter().map(|t| t.key()).collect::<Vec<_>>().join(", ")
    }

    /// The name a new run of it gets: `Rare sheet`.
    pub fn name(self) -> &'static str {
        match self {
            Template::RareMythic => "Rare sheet",
            Template::Uncommon => "Uncommon sheet",
            Template::Common => "Common sheet",
            Template::CommonA => "Common sheet A",
            Template::CommonB => "Common sheet B",
            Template::BasicLands => "Basic lands",
            Template::All => "All cards",
            Template::Cube => "Cube pool",
            Template::Custom => "Custom run",
        }
    }

    /// What it is, for the New Print Run… list.
    pub fn detail(self) -> &'static str {
        match self {
            Template::RareMythic => "each rare ×2, each mythic ×1 per sheet: the rare slot's sheet",
            Template::Uncommon => "each uncommon ×1 per sheet",
            Template::Common => "each common ×1 per sheet",
            Template::CommonA => "half the commons, mixed colours (with Common sheet B)",
            Template::CommonB => "the other half of the commons (with Common sheet A)",
            Template::BasicLands => "each basic land ×1 per sheet: the land slot's",
            Template::All => "4 of every card: a playset or proxies; prints on its own",
            Template::Cube => "1 R/M · 2 U · 6 C of each, striped: a cube or sealed pool",
            Template::Custom => "listed cards only",
        }
    }

    /// One sheet's copies per rarity.
    pub fn copies(self) -> PoolCounts {
        let none = PoolCounts::NONE;
        match self {
            Template::RareMythic => PoolCounts { rare: 2, mythic: 1, ..none },
            Template::Uncommon => PoolCounts { uncommon: 1, ..none },
            Template::Common | Template::CommonA | Template::CommonB => PoolCounts { common: 1, ..none },
            Template::BasicLands => PoolCounts { basic_land: 1, ..none },
            Template::All => PoolCounts { mythic: 4, rare: 4, uncommon: 4, common: 4, special: 4, basic_land: 0 },
            Template::Cube => PoolCounts { mythic: 1, rare: 1, uncommon: 2, common: 6, special: 1, basic_land: 0 },
            Template::Custom => none,
        }
    }

    /// `(part, parts)` for the commons split.
    pub fn part(self) -> Option<(u32, u32)> {
        match self {
            Template::CommonA => Some((1, 2)),
            Template::CommonB => Some((2, 2)),
            _ => None,
        }
    }

    /// The booster slot a run made from it feeds, for a new booster file.
    pub fn slot(self) -> Option<&'static str> {
        match self {
            Template::RareMythic => Some("rare"),
            Template::Uncommon => Some("uncommon"),
            Template::Common | Template::CommonA | Template::CommonB => Some("common"),
            Template::BasicLands => Some("land"),
            _ => None,
        }
    }

    /// The order it prints in: by name for N of every card, else striped.
    pub fn order(self) -> super::Order {
        match self {
            Template::All => super::Order::Name,
            Template::Custom => super::Order::List,
            _ => super::Order::Sheets,
        }
    }
}

fn mm(n: f32) -> Value {
    if n.fract() == 0. { Value::from(n as i64) } else { Value::from(n as f64) }
}

/// `[print]` as written fresh. `boosters`: split by boosters, else pages.
pub fn print_table(print: &PrintSettings, boosters: bool) -> String {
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

/// `[sheet]` for `template` with `sheets` sheets.
pub fn sheet_table(template: Template, sheets: u32) -> String {
    let c = template.copies();
    let mut text = format!(
        "[sheet]\nsheets = {sheets}          # how many of this sheet are printed\n\
         total = 0           # more than 0: stop after this many copies (a partial last sheet)\n\
         # copies of each card on one sheet, by rarity\n\
         mythic = {}\nrare = {}\nuncommon = {}\ncommon = {}\nspecial = {}\nbasic_land = {}\n",
        c.mythic, c.rare, c.uncommon, c.common, c.special, c.basic_land
    );
    if let Some((part, parts)) = template.part() {
        text.push_str(&format!(
            "part = {part}            # this run takes part {part} of {parts} of those cards (mixed colours)\nparts = {parts}\n"
        ));
    }
    text.push_str(&format!(
        "order = \"{}\"     # \"sheets\" (striped by colour), \"rarity\", \"name\" or \"list\"\n\
         cards = []          # listed cards, copies per sheet: \"4 counterspell\"\n",
        template.order().key()
    ));
    text
}

/// A new print run's file: `template`'s sheet, `[print]`, not generated yet.
pub fn run_text(name: &str, template: Template, seed: u64, sheets: u32, print: &PrintSettings) -> String {
    format!(
        "# A print run (docs/print-runs.md): physical cards printed on sheets. Boosters\n\
         # are collated from runs (boosters/); a run also prints on its own, in sheet\n\
         # order. The generated print under [generated] is what's printed.\n\
         name = {}\nkind = \"print-run\"\ntemplate = \"{}\"   # where it started: {}\n\
         seed = {seed}         # the sheet order\nexclude = []            # cards never printed\n\n{}\n\
         [counts]            # per card: copies on one sheet, overriding its rarity's\n\n{}",
        Value::from(name),
        template.key(),
        Template::keys(),
        sheet_table(template, sheets),
        print_table(print, false)
    )
}

/// A new booster file's `[sources]`: each of `runs` (stem and template, in
/// order) whose template feeds a slot, under that slot's key.
pub fn matching_sources(runs: impl IntoIterator<Item = (String, Template)>) -> Vec<(String, Vec<String>)> {
    let mut sources: Vec<(String, Vec<String>)> = Vec::new();
    for (stem, template) in runs {
        let Some(slot) = template.slot() else { continue };
        match sources.iter_mut().find(|(k, _)| k == slot) {
            Some((_, runs)) => runs.push(stem),
            None => sources.push((slot.to_string(), vec![stem])),
        }
    }
    sources
}

/// `[sources]` as written: each slot key and its runs.
pub fn sources_table(sources: &[(String, Vec<String>)]) -> String {
    let mut text = String::from("[sources]           # which print runs (print runs/) feed which slot\n");
    for (key, runs) in sources {
        let array: toml_edit::Array = runs.iter().map(String::as_str).collect();
        text.push_str(&format!("{key} = {array}\n"));
    }
    text
}

/// The `[booster]` table of a new booster file of `kind`.
fn booster_table(kind: Kind, count: Option<u32>) -> String {
    let count = match count {
        Some(n) => format!("{n}"),
        None => "\"fill\"".into(),
    };
    let mut text = format!("[booster]\ncount = {count}          # boosters, or \"fill\": as many as the runs fill\n");
    match kind {
        Kind::DraftBooster => {
            text.push_str("foil_one_in = 0     # 6: a foil of any rarity replaces a common in 1 booster in 6\n")
        }
        Kind::ClassicBooster => text.push_str(
            "foil_one_in = 0     # 100: a foil replaces a common in 1 booster in 100\n\
             special_slot = false # Time Spiral: 10 C, 3 U, 1 R, 1 special\n",
        ),
        _ => {}
    }
    text.push_str(
        "slots = []          # custom slots, overriding the type's: [\"rare\", \"uncommon 3\", \"common 10\"]\n",
    );
    text
}

const EXTRAS: &str = "[extras]            # per booster, after its cards\nbasic_lands = 0\n\
                      lands_run = \"\"       # the run they come from; \"\": the set's basics\nproxies = 0\n\
                      proxy_cards = []     # cards, or \"all\", \"uncommon+\", \"rare+\", \"mythic\"\n\
                      proxy_run = \"\"       # or a run they come from, in its order\n";

/// A new booster file: `kind` with `count` boosters (`None`: fill),
/// collated from `sources`, not generated yet.
pub fn booster_text(
    name: &str,
    kind: Kind,
    seed: u64,
    count: Option<u32>,
    sources: &[(String, Vec<String>)],
    print: &PrintSettings,
) -> String {
    format!(
        "# Boosters (docs/print-runs.md), collated from print runs without replacement:\n\
         # each physical copy goes in one booster at most. The generated boosters\n\
         # under [generated] are what's printed.\n\
         name = {}\nkind = \"{}\"   # play-booster | draft-booster | classic-booster\nseed = {seed}\n\n{}\n{}\n{EXTRAS}\n{}",
        Value::from(name),
        kind.key(),
        booster_table(kind, count),
        sources_table(sources),
        print_table(print, true)
    )
}
