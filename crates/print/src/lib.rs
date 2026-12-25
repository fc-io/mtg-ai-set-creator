//! Print-ready PDFs of a set, with no GPUI: a booster file's boosters
//! (`boosters/<file>.toml`) or a print run's cards in sheet order (`print
//! runs/<run>.toml`, [`card::print_run`]), groups one after another with
//! no page breaks, nine to a page at exactly 63 × 88
//! mm, from `card_render`'s renders at the run's quality (600, 300 or 200
//! dpi). Bleed, crop marks, gaps, card backs and splitting into several
//! files follow the run's `[print]` settings.
//! Format and options: `docs/print-runs.md`.
//!
//! [`plan`] reads the run and says what will be printed (and what is
//! skipped) without drawing anything; [`parts`] says which files it
//! prints as and [`write_parts`] draws each different card once and
//! writes them ([`write_pdf`]: one file).

pub mod bleed;
pub mod layout;
mod pdf;
pub mod places;
pub mod render;
pub mod split;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::art_match::ArtFolders;
use card::art_versions::{self, ArtVersion};
use card::print_run::{self, Extra, PrintSettings, Run};
use card::{Card, SetMeta, project};
pub use render::{Cancelled, Job, Progress, Renders, Stage};
pub use split::{Part, parts, write_parts};

/// One different card printed.
#[derive(Clone, Debug)]
pub struct PlanCard {
    /// Its id ([`card::card_ids`]): its file name in `card/` without
    /// `.toml`, or its path there when several files share the name.
    pub name: String,
    /// Its card file.
    pub path: PathBuf,
    pub card: Card,
    /// Each side's art versions printed, in order ([`places::side_arts`]):
    /// `arts[0]` the front's, then a double-faced card's back's. Empty
    /// when a side has no art.
    pub arts: Vec<Vec<String>>,
    /// Each side's art versions on disk, to find `v<n>` by.
    pub versions: Vec<Vec<ArtVersion>>,
}

impl PlanCard {
    pub fn read(root: &Path, name: &str, card: Card) -> PlanCard {
        PlanCard::read_in(&ArtFolders::new(root), name, card)
    }

    /// [`PlanCard::read`] with the set's art folders read once for every
    /// card of a plan.
    pub fn read_in(art: &ArtFolders, name: &str, card: Card) -> PlanCard {
        let versions: Vec<Vec<ArtVersion>> = (0..card.sides())
            .map(|side| card.face(side).map(|face| art_versions::card_versions_in(art, &face)).unwrap_or_default())
            .collect();
        let arts = (0..card.sides())
            .map(|side| {
                let Some(face) = card.face(side) else { return Vec::new() };
                art_versions::printed_art_of(art, &face, &versions[side])
            })
            .collect();
        let path = card::folders::cards_dir(art.root()).join(format!("{name}.toml"));
        PlanCard { name: name.to_string(), path, card, arts, versions }
    }

    /// The art of side `side` for version `number` if it's on disk, else
    /// copy `copy` of the printed art.
    pub fn art(&self, side: usize, number: Option<u32>, copy: usize) -> Option<String> {
        let numbered = number.and_then(|n| self.versions.get(side)?.iter().find(|v| v.number == n));
        match numbered {
            Some(version) => Some(version.path.clone()),
            None => {
                self.arts.get(side).and_then(|arts| card::art_versions::art_for_copy(arts, copy)).map(str::to_string)
            }
        }
    }
}

/// One copy printed, in print order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanCopy {
    /// Its card, in [`Plan::cards`].
    pub card: usize,
    /// Each side's art (`None`: what the card shows).
    pub arts: Vec<Option<String>>,
    /// Its group, in [`Plan::groups`].
    pub group: usize,
    pub foil: bool,
    pub extra: Option<Extra>,
    /// Where it is in the generated print: group, line, copy of the line.
    pub line: (usize, usize, usize),
}

/// What a PDF will hold, before anything is drawn.
#[derive(Clone, Debug)]
pub struct Plan {
    pub root: PathBuf,
    pub set: SetMeta,
    pub settings: PrintSettings,
    /// The file's name as shown, and the PDF's base name: the booster
    /// file's stem, or `run-<stem>` for a print run.
    pub title: String,
    pub stem: String,
    pub cards: Vec<PlanCard>,
    pub copies: Vec<PlanCopy>,
    /// The groups' labels: `Booster 3`.
    pub groups: Vec<String>,
    /// Whether the groups are boosters (named in the footer).
    pub boosters: bool,
    /// What the run is, for the summary: `24 Play Boosters, seed 36591`.
    pub what: String,
    /// Cards that can't be printed, and why.
    pub skipped: Vec<String>,
    /// Everything else worth saying ([`card::print_run::check`]).
    pub warnings: Vec<String>,
    /// The card back, when backs are asked for and one is found.
    pub back: Option<PathBuf>,
}

/// `image`'s index in `images`, added if it isn't there.
fn index_of<'a>(image: Image<'a>, images: &mut Vec<Image<'a>>) -> usize {
    match images.iter().position(|seen| *seen == image) {
        Some(ix) => ix,
        None => {
            images.push(image);
            images.len() - 1
        }
    }
}

/// One image printed: a card (its index in [`Plan::cards`]), the art drawn
/// (`None`: what the card shows) and its side (0 the front, 1 a
/// double-faced card's back).
pub type Image<'a> = (usize, Option<&'a str>, usize);

impl Plan {
    /// What each place on the front pages shows ([`places::places`]).
    pub fn places(&self) -> Vec<places::Place> {
        places::places(self, self.duplex())
    }

    /// How many cards are printed: every copy, and without duplex backs
    /// each double-faced card's back as a card of its own.
    pub fn total(&self) -> usize {
        self.places().len()
    }

    /// Whether backs are printed on back pages (`backs`, with a card back
    /// found): a double-faced card's back goes behind its front there.
    pub fn duplex(&self) -> bool {
        self.back.is_some()
    }

    /// Pages of fronts.
    pub fn front_pages(&self) -> usize {
        places::front_pages(self.total())
    }

    /// Pages in the PDF: fronts, and as many backs.
    pub fn pages(&self) -> usize {
        places::page_count(self.total(), self.duplex())
    }

    fn art(&self, copy: usize, side: usize) -> Option<&str> {
        self.copies[copy].arts.get(side).and_then(|art| art.as_deref())
    }

    /// What each place on the front pages shows: the places' cards, art
    /// and sides ([`Plan::places`]).
    pub fn printed(&self) -> Vec<Image<'_>> {
        self.places().into_iter().map(|p| (p.item, self.art(p.copy, p.side), p.side)).collect()
    }

    /// What goes behind each place with duplex backs: a double-faced
    /// card's back side, with its art for that copy.
    fn behind(&self) -> Vec<Option<Image<'_>>> {
        self.places().into_iter().map(|p| p.back.map(|side| (p.item, self.art(p.copy, side), side))).collect()
    }

    /// The different images to draw in the order first printed, and each
    /// printed place's image among them ([`Plan::printed`]); with duplex
    /// backs, double-faced cards' backs are among the images too
    /// ([`Plan::back_images`]).
    pub fn images(&self) -> (Vec<Image<'_>>, Vec<usize>) {
        let mut images: Vec<Image> = Vec::new();
        let slots = self.printed().into_iter().map(|image| index_of(image, &mut images)).collect();
        for back in self.behind().into_iter().flatten() {
            index_of(back, &mut images);
        }
        (images, slots)
    }

    /// With duplex backs, what goes behind each printed place: the index
    /// of its back side among `images` for a double-faced card, else
    /// `None` (the card back).
    pub fn back_images(&self, images: &[Image<'_>]) -> Vec<Option<usize>> {
        self.behind().into_iter().map(|back| back.and_then(|back| images.iter().position(|i| *i == back))).collect()
    }

    /// Where Print… and the CLI write this plan's PDF:
    /// `export/print/<code>-<run>-<paper>.pdf`.
    pub fn default_out(&self) -> PathBuf {
        default_out(&self.root, &self.set, &self.stem, &self.settings)
    }

    /// The summary shown before writing: one line of numbers, then what is
    /// skipped and any warnings.
    pub fn summary(&self) -> String {
        let s = &self.settings;
        let mut text = format!(
            "{} cards ({} different) on {} {} page{}, 63 × 88 mm, {} mm bleed, {}{}{}.",
            self.total(),
            self.cards.len(),
            self.pages(),
            s.paper.label(),
            if self.pages() == 1 { "" } else { "s" },
            fmt_mm(s.bleed_mm),
            if s.crop_marks { "crop marks" } else { "no crop marks" },
            if s.gap_mm > 0. { format!(", {} mm gaps", fmt_mm(s.gap_mm)) } else { String::new() },
            if self.back.is_some() { ", with backs" } else { "" },
        );
        if !self.what.is_empty() {
            text.push_str(&format!("\n{}", self.what));
        }
        if self.boosters {
            text.push_str(
                "\nBoosters print one after another with no page breaks; the footer names the boosters on each page.",
            );
        }
        if !self.skipped.is_empty() {
            text.push_str(&format!("\nSkipped {}:", self.skipped.len()));
            for line in &self.skipped {
                text.push_str(&format!("\n  • {line}"));
            }
        }
        for line in &self.warnings {
            text.push_str(&format!("\n  • {line}"));
        }
        text
    }
}

fn fmt_mm(mm: f32) -> String {
    if mm.fract() == 0. { format!("{}", mm as i64) } else { format!("{mm}") }
}

/// The card back for the set at `root`: `back.png` or `back.jpg` in
/// `assets/`, `template/` or the root, the first found.
pub fn find_back(root: &Path) -> Option<PathBuf> {
    ["assets", "template", ""]
        .iter()
        .flat_map(|dir| ["png", "jpg", "jpeg"].map(|ext| root.join(dir).join(format!("back.{ext}"))))
        .find(|path| path.is_file())
}

/// What a file is in a few words: `24 Draft Boosters (seed 36591)`,
/// `Rare sheet: 2R · 1M × 2 sheets`.
pub fn describe(run: &Run) -> String {
    let recipe = &run.recipe;
    let s = |n: u32| if n == 1 { "" } else { "s" };
    if !recipe.kind.boosters() {
        let sheet = &recipe.sheet;
        let mut on_sheet = Vec::new();
        if sheet.copies != print_run::PoolCounts::NONE {
            on_sheet.push(sheet.copies.label());
        }
        if !recipe.counts.is_empty() {
            let n = recipe.counts.len() as u32;
            on_sheet.push(format!("{n} card{} counted", s(n)));
        }
        if !sheet.cards.is_empty() {
            on_sheet.push(format!("{} listed", sheet.cards.len()));
        }
        let on_sheet = if on_sheet.is_empty() { "nothing".to_string() } else { on_sheet.join(" + ") };
        let mut what = format!("{on_sheet} per sheet × {} sheet{}", sheet.sheets, s(sheet.sheets));
        if sheet.total > 0 {
            what.push_str(&format!(", {} copies", sheet.total));
        }
        if sheet.parts > 1 {
            what.push_str(&format!(", part {} of {}", sheet.part, sheet.parts));
        }
        return what;
    }
    let made = run.generated.as_ref().map(|g| g.groups.len() as u32);
    let count = match (recipe.booster_count(), made) {
        (Some(n), _) => format!("{n}"),
        (None, Some(n)) => format!("{n} (fill)"),
        (None, None) => "As many as fit:".into(),
    };
    let n = recipe.booster_count().or(made).unwrap_or(2);
    let mut what = format!("{count} {}{} (seed {})", recipe.kind.label(), s(n), recipe.seed);
    if let Some(sealed) = recipe.sealed {
        what.push_str(&format!(", sealed {} × {}", sealed.players, sealed.boosters));
    }
    what
}

/// The runs a booster file uses, read for its warnings.
pub fn runs_of(
    root: &Path,
    run: &Run,
    cards: &[print_run::SetCard],
) -> Vec<Result<print_run::content::RunContent, String>> {
    if run.recipe.kind.boosters() {
        print_run::content::read_runs(root, &run.recipe.runs_used(), cards)
    } else {
        Vec::new()
    }
}

/// The plan for the print file at `file` (its text `text`) in the set at
/// `root`, with its `[print]` settings or `settings` instead. Fails if the
/// text doesn't parse; an ungenerated file plans nothing.
pub fn plan_text(root: &Path, file: &Path, text: &str, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let art = ArtFolders::new(root);
    plan_text_with(&art, &print_run::generate::set_cards_in(&art), file, text, settings)
}

/// [`plan_text`] for the set at `art`'s root, with its cards already read
/// ([`print_run::generate::set_cards_in`]) and its art folders read once
/// for every card: what the print run tab and the Print page use, which
/// need the cards for more than the plan.
pub fn plan_text_with(
    art: &ArtFolders,
    set_cards: &[print_run::SetCard],
    file: &Path,
    text: &str,
    settings: Option<PrintSettings>,
) -> anyhow::Result<Plan> {
    let root = art.root();
    let stem = print_run::stem_of(file);
    let shown = card::paths::rel(root, file);
    let (run, problems) = Run::parse(text).map_err(|err| anyhow::anyhow!("{shown}: {err}"))?;
    let set = project::load_set(root)?;
    let settings = settings.unwrap_or(run.print.clone());
    let runs = runs_of(root, &run, set_cards);
    let mut warnings: Vec<String> = print_run::check(&run, &problems, set_cards, &runs)
        .into_iter()
        .filter(|w| !matches!(w, print_run::Warning::Missing(_) | print_run::Warning::Ambiguous(_)))
        .map(|w| w.to_string())
        .collect();
    let mut skipped = Vec::new();
    let mut cards: Vec<PlanCard> = Vec::new();
    let mut index: HashMap<String, Option<usize>> = HashMap::new();
    let ids = card::card_ids::ids(root);
    let by_id: HashMap<&str, &print_run::SetCard> = set_cards.iter().map(|card| (card.name.as_str(), card)).collect();
    let mut copies = Vec::new();
    let mut groups = Vec::new();
    for (g, group) in run.generated.iter().flat_map(|generated| generated.groups.iter()).enumerate() {
        groups.push(group.label.clone());
        for (l, line) in group.cards.iter().enumerate() {
            let card = *index.entry(line.card.clone()).or_insert_with(|| {
                let (path, read) = match card::card_ids::lookup(&ids, &line.card) {
                    card::card_ids::Lookup::Found(id) => (id.path.clone(), by_id.get(id.id.as_str())),
                    _ => (card::folders::cards_dir(root).join(format!("{}.toml", line.card)), None),
                };
                // The caller read and parsed it already; the file only for
                // one that didn't, to say why.
                if let Some(set_card) = read {
                    let card = set_card.card.clone();
                    cards.push(PlanCard { path: path.clone(), ..PlanCard::read_in(art, &line.card, card) });
                    return Some(cards.len() - 1);
                }
                match std::fs::read_to_string(&path) {
                    Err(_) => {
                        skipped.push(format!(
                            "{}: no file {}/{}.toml",
                            line.card,
                            card::folders::cards_dir_name(root),
                            line.card
                        ));
                        None
                    }
                    Ok(text) => match Card::from_toml(&text) {
                        Ok(card) => {
                            cards.push(PlanCard { path: path.clone(), ..PlanCard::read_in(art, &line.card, card) });
                            Some(cards.len() - 1)
                        }
                        Err(err) => {
                            skipped.push(format!("{}: invalid TOML ({})", line.card, err.message().trim()));
                            None
                        }
                    },
                }
            });
            let Some(card) = card else { continue };
            for k in 0..line.count as usize {
                let plan_card = &cards[card];
                let arts = (0..plan_card.card.sides())
                    .map(|side| plan_card.art(side, if side == 0 { line.art } else { line.back_art }, k))
                    .collect();
                copies.push(PlanCopy { card, arts, group: g, foil: line.foil, extra: line.extra, line: (g, l, k) });
            }
        }
    }
    let back = if settings.backs {
        let back = find_back(root);
        if back.is_none() {
            warnings.push("backs asked for, but there is no back.png (assets/, template/ or the set folder)".into());
        }
        back
    } else {
        None
    };
    if let Err(err) = layout::Sheet::new(&settings) {
        anyhow::bail!(err);
    }
    let boosters = run.recipe.kind.boosters();
    Ok(Plan {
        root: root.to_path_buf(),
        set,
        settings,
        title: run.title(&stem),
        // A PDF name: `events/draft` prints as `events-draft`.
        stem: if boosters { stem.replace('/', "-") } else { format!("run-{}", stem.replace('/', "-")) },
        cards,
        copies,
        groups,
        boosters,
        what: describe(&run),
        skipped,
        warnings,
        back,
    })
}

/// [`plan_text`] for the print file at `file` (a print run or booster file).
pub fn plan(root: &Path, file: &Path, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let text = std::fs::read_to_string(file).map_err(|err| anyhow::anyhow!("{}: {err}", file.display()))?;
    plan_text(root, file, &text, settings)
}

/// Where a PDF goes: `export/print/<code>-<stem>-<paper>.pdf`.
pub fn default_out(root: &Path, set: &SetMeta, stem: &str, settings: &PrintSettings) -> PathBuf {
    let code = if set.code.trim().is_empty() { project::slug(&set.name) } else { set.code.trim().to_string() };
    let name = if stem.is_empty() { code } else { format!("{code}-{stem}") };
    root.join("export/print").join(format!("{name}-{}.pdf", settings.paper.key()))
}

/// What [`write_pdf`] wrote.
#[derive(Clone, Debug)]
pub struct Written {
    pub path: PathBuf,
    pub bytes: u64,
    pub pages: usize,
}

/// Draws the plan's cards (on as many threads as there are cores) and
/// writes one PDF to `out`, whatever the run's split settings.
pub fn write_pdf(plan: &Plan, out: &Path) -> anyhow::Result<Written> {
    let part = Part { plan: plan.clone(), path: out.to_path_buf(), label: String::new() };
    let mut written = write_parts(plan, &[part], &Job::default())?;
    Ok(written.remove(0))
}

/// An embedded image: JPEG bytes and size in pixels.
pub(crate) struct Jpeg {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
