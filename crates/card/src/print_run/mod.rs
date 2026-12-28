//! Print runs and boosters, as a factory makes them
//! (`docs/print-runs.md`): first **print runs**, finite physical cards
//! printed on sheets, one file each in the set's `print runs/` folder;
//! then **boosters** collated from those runs without replacement, one
//! file per booster job in `boosters/`.
//!
//! Both kinds of file have two layers:
//!
//! - the **recipe** ([`Recipe`]): small and hand-editable, with its print
//!   settings ([`PrintSettings`], `[print]`). A print run's says which
//!   cards are on its sheet and how often, and how many sheets
//!   ([`SheetParams`]); a booster file's says the booster type, which
//!   runs feed which slots ([`Recipe::sources`]), how many boosters and
//!   the extras ([`BoosterParams`], [`Extras`]);
//! - the **generated print** ([`Generated`], `[generated]`): a run's
//!   copies in sheet order (one group), or the boosters (a group each),
//!   as [`generate`] made them and maybe changed by hand since. The PDF
//!   prints this. A booster file's also keeps each run's content hash
//!   when generated, so it can tell when a run changed since
//!   ([`check`]).
//!
//! Generation is on request only and deterministic; the recipe's
//! [`recipe_hash`] tells whether the generated print is out of date.
//! Edits ([`edit`]) keep the file's comments.

use std::fmt;
use std::path::{Path, PathBuf};

pub mod boosters;
pub mod check;
pub mod collate;
pub mod content;
pub mod copy_line;
pub mod edit;
pub mod generate;
pub mod hand;
pub mod layout_migrate;
mod legacy;
pub mod migrate;
mod parse;
pub mod rarity;
pub mod runs;
mod settings;
pub mod sheets;
pub mod sizing;
pub mod templates;
pub mod trouble;

pub use check::{Warning, check};
pub use copy_line::{CopyLine, Extra};
pub use generate::{SetCard, generate};
pub use parse::{content_hash, recipe_hash};
pub use rarity::PoolCounts;
pub use settings::{Paper, PrintSettings, Quality};
pub use templates::Template;

/// The folder of a set's print runs.
pub const RUNS_DIR: &str = "print runs";
/// The folder of a set's booster files.
pub const BOOSTERS_DIR: &str = "boosters";
/// Boosters a new booster file collates: 8 players × 3.
pub const DEFAULT_BOOSTERS: u32 = 24;
pub const MAX_BOOSTERS: u32 = 999;
/// The most sheets a run prints.
pub const MAX_SHEETS: u32 = 999;
/// The most bleed or gap the settings take, in millimeters.
pub const MAX_BLEED_MM: f32 = 5.;
pub const MAX_GAP_MM: f32 = 10.;

/// What a file is: a print run, or boosters of one type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Physical cards on sheets (`print runs/`).
    #[default]
    PrintRun,
    /// 2024 on: 14 cards (1 R/M, 3 U, 6 C, 1 C or guest, land, 2 wildcards).
    PlayBooster,
    /// 2009–2023: 10 C, 3 U, 1 R/M, 1 basic land.
    DraftBooster,
    /// 1993–2008: 11 C, 3 U, 1 R (Time Spiral: a special slot).
    ClassicBooster,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::PrintRun, Kind::PlayBooster, Kind::DraftBooster, Kind::ClassicBooster];
    /// The booster types.
    pub const BOOSTERS: [Kind; 3] = [Kind::PlayBooster, Kind::DraftBooster, Kind::ClassicBooster];

    /// As written in the file: `play-booster`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::PrintRun => "print-run",
            Kind::PlayBooster => "play-booster",
            Kind::DraftBooster => "draft-booster",
            Kind::ClassicBooster => "classic-booster",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::PrintRun => "Print run",
            Kind::PlayBooster => "Play Booster",
            Kind::DraftBooster => "Draft Booster",
            Kind::ClassicBooster => "Classic Booster",
        }
    }

    pub fn parse(text: &str) -> Option<Kind> {
        let text = text.trim().to_ascii_lowercase();
        Kind::ALL.into_iter().find(|kind| kind.key() == text)
    }

    /// Whether the file is boosters (else a print run).
    pub fn boosters(self) -> bool {
        self != Kind::PrintRun
    }
}

/// `[booster] count`: a number, or as many as the runs fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoosterCount {
    Count(u32),
    /// As many complete boosters as the runs' copies fill.
    Fill,
}

impl Default for BoosterCount {
    fn default() -> Self {
        BoosterCount::Count(DEFAULT_BOOSTERS)
    }
}

/// `[booster]`: the booster type's numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoosterParams {
    pub count: BoosterCount,
    /// A foil of any rarity replaces the last common in 1 booster in this
    /// many (draft and classic boosters); 0: none.
    pub foil_one_in: u32,
    /// Time Spiral's shape: 10 C, 3 U, 1 R, 1 special (timeshifted).
    pub special_slot: bool,
    /// Overrides the type's slots when not empty: custom boosters.
    pub slots: Vec<boosters::Slot>,
}

/// `[sealed]`: the boosters grouped per player ("Player 3 · Booster 2");
/// the count is players × boosters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SealedParams {
    pub players: u32,
    pub boosters: u32,
}

impl Default for SealedParams {
    fn default() -> Self {
        SealedParams { players: 8, boosters: 6 }
    }
}

/// The order a print run's copies print in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// Print sheets: rarity runs striped by color, from the seed
    /// ([`sheets`]), as boosters are collated from.
    #[default]
    Sheets,
    /// Rarity, color, name, as the overview groups; each card's copies together.
    Rarity,
    /// By card name.
    Name,
    /// `[sheet] cards` in their order, then the rest by name.
    List,
}

impl Order {
    pub const ALL: [Order; 4] = [Order::Sheets, Order::Rarity, Order::Name, Order::List];

    pub fn key(self) -> &'static str {
        match self {
            Order::Name => "name",
            Order::Rarity => "rarity",
            Order::Sheets => "sheets",
            Order::List => "list",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Order::Sheets => "Print sheets (striped)",
            Order::Rarity => "By rarity",
            Order::Name => "By name",
            Order::List => "As listed",
        }
    }

    pub fn parse(text: &str) -> Option<Order> {
        Order::ALL.into_iter().find(|o| o.key() == text.trim())
    }
}

/// A print run's `[sheet]`: what one sheet holds, and how many are printed.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetParams {
    /// How many of the sheet are printed.
    pub sheets: u32,
    /// When more than 0 and fewer than the sheets hold: the run stops
    /// after this many copies (a partial last sheet), shared out over the
    /// cards in proportion to their copies.
    pub total: u32,
    /// Copies of each card on one sheet, by rarity.
    pub copies: PoolCounts,
    /// With `parts` > 1: this run takes the `part`th of the cards its
    /// rarities select, dealt round-robin in rarity and color order
    /// (commons split over sheets A and B).
    pub part: u32,
    pub parts: u32,
    pub order: Order,
    /// Listed cards, each line's count its copies on one sheet; any card,
    /// tokens too.
    pub cards: Vec<CopyLine>,
}

impl Default for SheetParams {
    fn default() -> Self {
        SheetParams {
            sheets: 1,
            total: 0,
            copies: PoolCounts::NONE,
            part: 1,
            parts: 1,
            order: Order::Sheets,
            cards: Vec::new(),
        }
    }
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
    /// The run the basic lands come from (used up like any slot's); `None`:
    /// the set's basics, as many as needed, not from a run.
    pub lands_run: Option<String>,
    pub proxies: u32,
    pub proxy_cards: ProxyCards,
    /// The run the proxies come from, in its order; overrides `proxy_cards`.
    pub proxy_run: Option<String>,
}

/// Everything but `[print]` and `[generated]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipe {
    pub name: String,
    pub kind: Kind,
    /// A print run's template: where it started (shown in the tab).
    pub template: Template,
    pub seed: u64,
    /// Cards never printed (print runs).
    pub exclude: Vec<String>,
    /// A print run's sheet.
    pub sheet: SheetParams,
    /// A print run's per-card copies on one sheet, in the file's order.
    pub counts: Vec<(String, u32)>,
    pub booster: BoosterParams,
    /// Booster files: which print runs feed which slot (`common` →
    /// `["common-a", "common-b"]`), by slot key, in the file's order.
    pub sources: Vec<(String, Vec<String>)>,
    pub sealed: Option<SealedParams>,
    pub extras: Extras,
}

impl Recipe {
    /// The boosters asked for: players × boosters when sealed, the count,
    /// or `None` for as many as the runs fill (and for print runs).
    pub fn booster_count(&self) -> Option<u32> {
        if !self.kind.boosters() {
            return None;
        }
        match (self.sealed, self.booster.count) {
            (Some(sealed), _) => Some(sealed.players * sealed.boosters),
            (None, BoosterCount::Count(n)) => Some(n),
            (None, BoosterCount::Fill) => None,
        }
    }

    /// A print run's per-card override for `card`, if `[counts]` has one.
    pub fn count_of(&self, card: &str) -> Option<u32> {
        self.counts.iter().find(|(name, _)| name == card).map(|(_, n)| *n)
    }

    /// The runs a slot key lists in `[sources]`, if it has the key.
    pub fn listed_sources(&self, key: &str) -> Option<&[String]> {
        self.sources.iter().find(|(k, _)| k == key).map(|(_, runs)| runs.as_slice())
    }

    /// Every run a booster file uses: its sources and extras, each once,
    /// in order.
    pub fn runs_used(&self) -> Vec<String> {
        let mut runs: Vec<String> = Vec::new();
        let extra = [self.extras.lands_run.as_ref(), self.extras.proxy_run.as_ref()];
        for run in self.sources.iter().flat_map(|(_, runs)| runs.iter()).chain(extra.into_iter().flatten()) {
            if !runs.contains(run) {
                runs.push(run.clone());
            }
        }
        runs
    }

    /// The label of booster `ix` (0-based): `Booster 3`, or sealed's
    /// `Player 2 · Booster 1`.
    pub fn booster_label(&self, ix: usize) -> String {
        match self.sealed {
            Some(sealed) if sealed.boosters > 0 => {
                let per = sealed.boosters as usize;
                format!("Player {} · Booster {}", ix / per + 1, ix % per + 1)
            }
            _ => format!("Booster {}", ix + 1),
        }
    }
}

/// One group of the generated print: a booster, or a run's copies.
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
    /// Booster files: each run collated from and its [`content_hash`] then.
    pub runs: Vec<(String, String)>,
    pub groups: Vec<Group>,
}

impl Generated {
    pub fn copies(&self) -> u32 {
        self.groups.iter().map(Group::copies).sum()
    }
}

/// A print run or booster file read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub recipe: Recipe,
    pub print: PrintSettings,
    pub generated: Option<Generated>,
    /// [`recipe_hash`] of the file as it is.
    pub hash: String,
}

impl Run {
    /// Reads a file's text. Bad values are reported and their defaults
    /// used; only TOML that doesn't parse at all is an error.
    pub fn parse(text: &str) -> Result<(Run, Vec<Problem>), String> {
        parse::parse(text)
    }

    /// Whether the generated print was made from another recipe.
    pub fn out_of_date(&self) -> bool {
        self.generated.as_ref().is_some_and(|generated| generated.recipe != self.hash)
    }

    /// The name as shown: the recipe's, else `stem`.
    pub fn title(&self, stem: &str) -> String {
        if self.recipe.name.is_empty() { stem.to_string() } else { self.recipe.name.clone() }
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

/// Which of the two folders a file is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Folder {
    /// `print runs/`.
    Runs,
    /// `boosters/`.
    Boosters,
}

impl Folder {
    pub fn name(self) -> &'static str {
        match self {
            Folder::Runs => RUNS_DIR,
            Folder::Boosters => BOOSTERS_DIR,
        }
    }

    /// The folder a file of `kind` belongs in.
    pub fn of(kind: Kind) -> Folder {
        if kind.boosters() { Folder::Boosters } else { Folder::Runs }
    }
}

/// `<root>/print runs` or `<root>/boosters`.
pub fn dir(root: &Path, folder: Folder) -> PathBuf {
    root.join(folder.name())
}

/// `<root>/<folder>/<stem>.toml`.
pub fn path(root: &Path, folder: Folder, stem: &str) -> PathBuf {
    dir(root, folder).join(format!("{stem}.toml"))
}

/// `<root>/print runs/<run>.toml`.
pub fn run_path(root: &Path, run: &str) -> PathBuf {
    path(root, Folder::Runs, run)
}

/// The folder a print file is in — a `.toml` in a set's `print runs/` or
/// `boosters/`, or in a subfolder of one at any depth — or `None` for any
/// other file.
pub fn folder_of(path: &Path) -> Option<Folder> {
    Some(located(path)?.0)
}

/// The folder a print file is in and that folder's path.
fn located(path: &Path) -> Option<(Folder, &Path)> {
    if path.extension().is_none_or(|ext| ext != "toml")
        || path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'))
    {
        return None;
    }
    let is_dir = |name: &std::ffi::OsStr| name == RUNS_DIR || name == BOOSTERS_DIR;
    let dir = crate::folders::content_ancestor(path, is_dir)?;
    let folder = if dir.file_name()? == RUNS_DIR { Folder::Runs } else { Folder::Boosters };
    dir.parent().is_some_and(|root| root.join(crate::project::SET_FILE).is_file()).then_some((folder, dir))
}

/// Whether `path` is a print run or booster file.
pub fn is_print_file(path: &Path) -> bool {
    folder_of(path).is_some()
}

/// The set a print file belongs to.
pub fn root_of(path: &Path) -> PathBuf {
    match located(path) {
        Some((_, dir)) => dir.parent().unwrap_or(Path::new(".")).to_path_buf(),
        None => path.parent().and_then(Path::parent).unwrap_or(Path::new(".")).to_path_buf(),
    }
}

/// What a print file goes by (booster files name the runs they use this
/// way): its path in `print runs/` or `boosters/` without `.toml`, so
/// `draft-night`, or `events/draft-night` in a subfolder. Its file stem
/// for a file in no such folder.
pub fn stem_of(path: &Path) -> String {
    located(path)
        .and_then(|(_, dir)| crate::folders::rel_id(dir, path))
        .or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

/// The files' stems ([`stem_of`]) in one of the set's folders and its
/// subfolders, by path.
pub fn stems(root: &Path, folder: Folder) -> Vec<String> {
    let dir = dir(root, folder);
    crate::folders::files_under(&dir)
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|path| crate::folders::rel_id(&dir, path))
        .collect()
}

/// The set's print runs, as file stems.
pub fn runs(root: &Path) -> Vec<String> {
    stems(root, Folder::Runs)
}

/// The set's booster files, as file stems.
pub fn booster_files(root: &Path) -> Vec<String> {
    stems(root, Folder::Boosters)
}

/// Every print file of the set: runs, then booster files.
pub fn all_paths(root: &Path) -> Vec<PathBuf> {
    [Folder::Runs, Folder::Boosters]
        .into_iter()
        .flat_map(|folder| stems(root, folder).into_iter().map(move |stem| path(root, folder, &stem)))
        .collect()
}

/// `Draft night` as a file stem: `draft-night`; accented letters as
/// their plain ones ([`crate::fold`]: `Draftkväll` → `draftkvall`).
pub fn slug(name: &str) -> String {
    let base: String = crate::fold::fold(name.trim())
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if base.is_empty() { "run".to_string() } else { base }
}

/// A file stem for `name` not already in `folder`: `draft-night`, `draft-night-2`.
pub fn free_stem(root: &Path, folder: Folder, name: &str) -> String {
    let base = slug(name);
    (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|stem| !path(root, folder, stem).exists())
        .expect("a free name")
}

/// The set's cards as their ids ([`crate::card_ids`]: the file stem, or
/// the path in `card/` when several files share it), by path.
pub fn card_names(root: &Path) -> Vec<String> {
    crate::card_ids::ids(root).into_iter().map(|card| card.id).collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_collate;
