//! Print runs: what to print and how, one file each in the set's `print/`
//! folder (`print/draft-night.toml`). Format and rules: `docs/print-runs.md`.
//!
//! A run file has two layers:
//!
//! - the **recipe** ([`Recipe`]): kind, parameters, seed, extras, small
//!   and hand-editable, with its print settings ([`PrintSettings`],
//!   `[print]`);
//! - the **generated print** ([`Generated`], `[generated]`): the copies,
//!   in groups (boosters, or one group), as [`generate`] made them from
//!   the recipe and maybe changed by hand since. The PDF prints this.
//!
//! Generation is on request only and deterministic ([`generate`]); the
//! recipe's [`recipe_hash`] tells whether the generated print is out of
//! date ([`check`]). Edits ([`edit`]) keep the file's comments.

use std::fmt;
use std::path::{Path, PathBuf};

pub mod boosters;
pub mod check;
pub mod copy_line;
pub mod edit;
pub mod generate;
pub mod hand;
pub mod migrate;
mod parse;
pub mod rarity;
pub mod sheets;

pub use check::{Warning, check};
pub use copy_line::{CopyLine, Extra};
pub use generate::{SetCard, generate};
pub use parse::recipe_hash;
pub use rarity::PoolCounts;

/// The folder of a set's runs.
pub const DIR: &str = "print";
/// The run a migrated pick order becomes.
pub const DEFAULT_RUN: &str = "default";
/// Boosters a new booster run prints: 8 players × 3.
pub const DEFAULT_BOOSTERS: u32 = 24;
pub const MAX_BOOSTERS: u32 = 999;
/// The most bleed or gap the settings take, in millimetres.
pub const MAX_BLEED_MM: f32 = 5.;
pub const MAX_GAP_MM: f32 = 10.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// 2024 on: 14 cards (1 R/M, 3 U, 6 C, 1 C or guest, land, 2 wildcards).
    #[default]
    PlayBooster,
    /// 2009–2023: 10 C, 3 U, 1 R/M, 1 basic land.
    DraftBooster,
    /// 1993–2008: 11 C, 3 U, 1 R.
    ClassicBooster,
    /// Boosters per player.
    Sealed,
    /// N of each card.
    Playset,
    /// Copies per rarity: a cube or sealed pool.
    Pool,
    /// N of each card, or a list.
    Proxies,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::PlayBooster,
        Kind::DraftBooster,
        Kind::ClassicBooster,
        Kind::Sealed,
        Kind::Playset,
        Kind::Pool,
        Kind::Proxies,
    ];
    /// The kinds a sealed run's boosters can be.
    pub const BOOSTERS: [Kind; 3] = [Kind::PlayBooster, Kind::DraftBooster, Kind::ClassicBooster];

    /// As written in the file: `play-booster`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::PlayBooster => "play-booster",
            Kind::DraftBooster => "draft-booster",
            Kind::ClassicBooster => "classic-booster",
            Kind::Sealed => "sealed",
            Kind::Playset => "playset",
            Kind::Pool => "pool",
            Kind::Proxies => "proxies",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::PlayBooster => "Play Booster",
            Kind::DraftBooster => "Draft Booster",
            Kind::ClassicBooster => "Classic Booster",
            Kind::Sealed => "Sealed",
            Kind::Playset => "Playset",
            Kind::Pool => "Pool",
            Kind::Proxies => "Proxies",
        }
    }

    pub fn parse(text: &str) -> Option<Kind> {
        let text = text.trim().to_ascii_lowercase();
        Kind::ALL.into_iter().find(|kind| kind.key() == text)
    }

    /// Whether the run prints boosters (sealed too).
    pub fn boosters(self) -> bool {
        !matches!(self, Kind::Playset | Kind::Pool | Kind::Proxies)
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

/// How finely the cards are drawn into the PDF: their pixels per card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// 600 dpi, 1488 × 2078: `card_render` at scale 2.
    High,
    /// 300 dpi, 744 × 1039: `card_render` at scale 1.
    #[default]
    Standard,
    /// 200 dpi, 496 × 693: scale 1, scaled down.
    Draft,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::High, Quality::Standard, Quality::Draft];

    /// As written in the file and on the command line: `standard`.
    pub fn key(self) -> &'static str {
        match self {
            Quality::High => "high",
            Quality::Standard => "standard",
            Quality::Draft => "draft",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quality::High => "High (600 dpi)",
            Quality::Standard => "Standard (300 dpi)",
            Quality::Draft => "Draft (200 dpi)",
        }
    }

    pub fn parse(text: &str) -> Option<Quality> {
        let text = text.trim().to_ascii_lowercase();
        Quality::ALL.into_iter().find(|q| q.key() == text)
    }

    pub fn dpi(self) -> u32 {
        match self {
            Quality::High => 600,
            Quality::Standard => 300,
            Quality::Draft => 200,
        }
    }

    /// A card's size in pixels without bleed.
    pub fn card_px(self) -> (u32, u32) {
        match self {
            Quality::High => (1488, 2078),
            Quality::Standard => (744, 1039),
            Quality::Draft => (496, 693),
        }
    }

    /// The JPEG quality used when `[print] jpeg_quality` isn't set.
    pub fn default_jpeg(self) -> u8 {
        match self {
            Quality::High => 92,
            Quality::Standard => 85,
            Quality::Draft => 80,
        }
    }
}

/// The `[print]` table: how the generated print goes on paper.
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
    pub quality: Quality,
    /// 1–100; `None`: the quality's default ([`Quality::default_jpeg`]).
    pub jpeg_quality: Option<u8>,
    /// Booster runs: a PDF per this many boosters; 0: one PDF.
    pub split_every: u32,
    /// Other runs: a PDF per this many pages of fronts; 0: one PDF.
    pub split_pages: u32,
}

impl Default for PrintSettings {
    fn default() -> Self {
        PrintSettings {
            paper: Paper::A4,
            bleed_mm: 0.,
            crop_marks: true,
            gap_mm: 0.,
            backs: false,
            quality: Quality::Standard,
            jpeg_quality: None,
            split_every: 0,
            split_pages: 0,
        }
    }
}

impl PrintSettings {
    /// The JPEG quality the cards are written at.
    pub fn jpeg(&self) -> u8 {
        self.jpeg_quality.unwrap_or(self.quality.default_jpeg())
    }
}

/// Mythics in a classic booster, from before they existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mythics {
    /// Drawn as rares, as often as each rare.
    #[default]
    AsRare,
    /// Never drawn.
    Exclude,
}

/// `[booster]`: the booster kinds' (and sealed's boosters') numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct BoosterParams {
    pub count: u32,
    /// A foil of any rarity replaces a common in 1 booster in this many
    /// (draft and classic boosters); 0: none.
    pub foil_one_in: u32,
    pub mythics: Mythics,
    /// Time Spiral's shape: 10 C, 3 U, 1 R, 1 special (timeshifted).
    pub special_slot: bool,
    /// Overrides the kind's slots when not empty.
    pub slots: Vec<boosters::Slot>,
}

impl Default for BoosterParams {
    fn default() -> Self {
        BoosterParams {
            count: DEFAULT_BOOSTERS,
            foil_one_in: 0,
            mythics: Mythics::AsRare,
            special_slot: false,
            slots: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SealedParams {
    pub players: u32,
    pub boosters: u32,
    /// Any booster kind.
    pub booster: Kind,
}

impl Default for SealedParams {
    fn default() -> Self {
        SealedParams { players: 8, boosters: 6, booster: Kind::PlayBooster }
    }
}

/// The order of a non-booster run's copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// By card name (playset, proxies with `all`).
    #[default]
    Name,
    /// Rarity, colour, name, as the overview groups.
    Rarity,
    /// Print sheets: rarity runs striped by colour, from the seed ([`sheets`]).
    Sheets,
    /// The order of `[proxies] cards`.
    List,
}

impl Order {
    pub fn key(self) -> &'static str {
        match self {
            Order::Name => "name",
            Order::Rarity => "rarity",
            Order::Sheets => "sheets",
            Order::List => "list",
        }
    }

    pub fn parse(text: &str) -> Option<Order> {
        [Order::Name, Order::Rarity, Order::Sheets, Order::List].into_iter().find(|o| o.key() == text.trim())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaysetParams {
    pub copies: u32,
    /// Copies of each basic land.
    pub basic_lands: u32,
    pub order: Order,
}

impl Default for PlaysetParams {
    fn default() -> Self {
        PlaysetParams { copies: 4, basic_lands: 0, order: Order::Name }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoolParams {
    pub counts: PoolCounts,
    pub order: Order,
}

impl Default for PoolParams {
    fn default() -> Self {
        PoolParams { counts: PoolCounts::default(), order: Order::Sheets }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProxiesParams {
    /// N of every card; 0 uses `cards`.
    pub all: u32,
    pub cards: Vec<CopyLine>,
    /// `list` (default) or `sheets` (a migrated pick order printed in print sheets).
    pub order: Order,
}

/// What a booster's proxies are drawn from.
#[derive(Clone, Debug, PartialEq)]
pub enum ProxyCards {
    /// These cards, dealt round-robin over the boosters.
    List(Vec<String>),
    /// Cards of at least this rarity, drawn by the seed.
    Filter(ProxyFilter),
}

impl Default for ProxyCards {
    fn default() -> Self {
        ProxyCards::List(Vec::new())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyFilter {
    All,
    UncommonPlus,
    RarePlus,
    Mythic,
}

impl ProxyFilter {
    pub fn key(self) -> &'static str {
        match self {
            ProxyFilter::All => "all",
            ProxyFilter::UncommonPlus => "uncommon+",
            ProxyFilter::RarePlus => "rare+",
            ProxyFilter::Mythic => "mythic",
        }
    }

    pub fn parse(text: &str) -> Option<ProxyFilter> {
        [ProxyFilter::All, ProxyFilter::UncommonPlus, ProxyFilter::RarePlus, ProxyFilter::Mythic]
            .into_iter()
            .find(|f| f.key() == text.trim())
    }
}

/// `[extras]`: added at the end of every booster.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub basic_lands: u32,
    pub proxies: u32,
    pub proxy_cards: ProxyCards,
}

/// Everything but `[print]` and `[generated]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipe {
    pub name: String,
    pub kind: Kind,
    pub seed: u64,
    /// Cards never drawn.
    pub exclude: Vec<String>,
    pub booster: BoosterParams,
    pub sealed: SealedParams,
    pub playset: PlaysetParams,
    pub pool: PoolParams,
    pub proxies: ProxiesParams,
    /// Per-card copies for the non-booster kinds, in the file's order.
    pub counts: Vec<(String, u32)>,
    pub extras: Extras,
}

impl Recipe {
    /// Boosters the run prints (0 for the other kinds).
    pub fn booster_count(&self) -> u32 {
        match self.kind {
            Kind::Sealed => self.sealed.players * self.sealed.boosters,
            kind if kind.boosters() => self.booster.count,
            _ => 0,
        }
    }

    /// The kind a booster is: the run's, or sealed's `booster`.
    pub fn booster_kind(&self) -> Kind {
        if self.kind == Kind::Sealed { self.sealed.booster } else { self.kind }
    }

    /// The per-card override for `card`, if `[counts]` has one.
    pub fn count_of(&self, card: &str) -> Option<u32> {
        self.counts.iter().find(|(name, _)| name == card).map(|(_, n)| *n)
    }
}

/// One group of the generated print: a booster, or all the copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub label: String,
    pub cards: Vec<CopyLine>,
}

impl Group {
    /// Copies in the group (compact lines counted out).
    pub fn copies(&self) -> u32 {
        self.cards.iter().map(|line| line.count).sum()
    }
}

/// `[generated]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Generated {
    /// [`recipe_hash`] when generated.
    pub recipe: String,
    /// Changed by hand since.
    pub edited: bool,
    pub groups: Vec<Group>,
}

impl Generated {
    pub fn copies(&self) -> u32 {
        self.groups.iter().map(Group::copies).sum()
    }
}

/// A run file read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub recipe: Recipe,
    pub print: PrintSettings,
    pub generated: Option<Generated>,
    /// [`recipe_hash`] of the file as it is.
    pub hash: String,
}

impl Run {
    /// Reads a run file's text. Bad values are reported and their defaults
    /// used; only TOML that doesn't parse at all is an error.
    pub fn parse(text: &str) -> Result<(Run, Vec<Problem>), String> {
        parse::parse(text)
    }

    /// Whether the generated print was made from another recipe.
    pub fn out_of_date(&self) -> bool {
        self.generated.as_ref().is_some_and(|generated| generated.recipe != self.hash)
    }
}

/// A value in the file that doesn't read; its default is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// `booster.count`, `generated.group[2].cards[5]`.
    pub key: String,
    pub reason: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.key, self.reason)
    }
}

/// `<root>/print`.
pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// `<root>/print/<run>.toml`.
pub fn path(root: &Path, run: &str) -> PathBuf {
    dir(root).join(format!("{run}.toml"))
}

/// Whether `path` is a run file: a `.toml` directly in a set's `print/`.
pub fn is_run_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
        && path.parent().and_then(Path::file_name).is_some_and(|name| name == DIR)
        && path.parent().and_then(Path::parent).is_some_and(|root| root.join(crate::project::SET_FILE).is_file())
}

/// The set's runs, as file stems, by name.
pub fn runs(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir(root)) else { return Vec::new() };
    let mut runs: Vec<String> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension()? == "toml" { Some(path.file_stem()?.to_string_lossy().into_owned()) } else { None }
        })
        .collect();
    runs.sort();
    runs
}

/// A file stem for a run named `name`: `Draft night` → `draft-night`,
/// not one already in `print/`.
pub fn free_stem(root: &Path, name: &str) -> String {
    let base: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if base.is_empty() { "run".to_string() } else { base };
    (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|stem| !path(root, stem).exists())
        .expect("a free name")
}

/// The set's cards as their file stems, by file name.
pub fn card_names(root: &Path) -> Vec<String> {
    crate::project::card_files(root)
        .iter()
        .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .collect()
}

#[cfg(test)]
mod tests;
