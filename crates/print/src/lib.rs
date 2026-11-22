//! Print-ready PDFs of a set, with no GPUI: a print run's generated print
//! (`print/<run>.toml`, [`card::print_run`]) in its order, groups one
//! after another with no page breaks, nine to a page at exactly 63 × 88
//! mm, from `card_render`'s 1488 × 2078 renders (about 600 dpi). Bleed,
//! crop marks, gaps and card backs follow the run's `[print]` settings.
//! Format and options: `docs/print-runs.md`.
//!
//! [`plan`] reads the run and says what will be printed (and what is
//! skipped) without drawing anything; [`write_pdf`] draws the cards and
//! writes the PDF.

pub mod bleed;
pub mod layout;
mod legacy;
mod pdf;
pub mod places;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::art_versions::ArtVersion;
use card::print_run::{self, Extra, PrintSettings, Run};
use card::{Card, SetMeta, project};

pub use legacy::plan_pick_order;

/// One different card printed.
#[derive(Clone, Debug)]
pub struct PlanCard {
    /// Its file name in `card/` without `.toml`.
    pub name: String,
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
        let arts = places::side_arts(root, &card);
        let versions = (0..card.sides())
            .map(|side| card.face(side).map(|face| card::art_versions::card_versions(root, &face)).unwrap_or_default())
            .collect();
        PlanCard { name: name.to_string(), card, arts, versions }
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
    /// The run's name as shown, and its file stem (for the PDF's name).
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

/// What a run is in a few words: `24 Play Boosters (seed 36591)`.
pub fn describe(run: &Run) -> String {
    let recipe = &run.recipe;
    let s = |n: u32| if n == 1 { "" } else { "s" };
    match recipe.kind {
        print_run::Kind::Sealed => format!(
            "Sealed: {} player{} × {} {}{} (seed {})",
            recipe.sealed.players,
            s(recipe.sealed.players),
            recipe.sealed.boosters,
            recipe.sealed.booster.label(),
            s(recipe.sealed.boosters),
            recipe.seed
        ),
        kind if kind.boosters() => {
            format!("{} {}{} (seed {})", recipe.booster.count, kind.label(), s(recipe.booster.count), recipe.seed)
        }
        print_run::Kind::Playset => format!("Playset: {} of each card", recipe.playset.copies),
        print_run::Kind::Pool => format!("Pool: {} per card by rarity", recipe.pool.counts.label()),
        _ if recipe.proxies.all > 0 => format!("Proxies: {} of each card", recipe.proxies.all),
        _ => format!("Proxies: {} cards listed", recipe.proxies.cards.len()),
    }
}

/// The plan for `run`'s generated print (the file's text `text`) in the
/// set at `root`, with its `[print]` settings or `settings` instead. Fails
/// if the text doesn't parse; an ungenerated run plans nothing.
pub fn plan_text(root: &Path, stem: &str, text: &str, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let (run, problems) = Run::parse(text).map_err(|err| anyhow::anyhow!("print/{stem}.toml: {err}"))?;
    let set = project::load_set(root)?;
    let settings = settings.unwrap_or(run.print.clone());
    let set_cards = print_run::generate::set_cards(root);
    let mut warnings: Vec<String> = print_run::check(&run, &problems, &set_cards)
        .into_iter()
        .filter(|w| !matches!(w, print_run::Warning::Missing(_) | print_run::Warning::Unused { note: true, .. }))
        .map(|w| w.to_string())
        .collect();
    let mut skipped = Vec::new();
    let mut cards: Vec<PlanCard> = Vec::new();
    let mut index: HashMap<String, Option<usize>> = HashMap::new();
    let mut copies = Vec::new();
    let mut groups = Vec::new();
    for (g, group) in run.generated.iter().flat_map(|generated| generated.groups.iter()).enumerate() {
        groups.push(group.label.clone());
        for (l, line) in group.cards.iter().enumerate() {
            let card = *index.entry(line.card.clone()).or_insert_with(|| {
                let path = card::folders::cards_dir(root).join(format!("{}.toml", line.card));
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
                            cards.push(PlanCard::read(root, &line.card, card));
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
    let title = if run.recipe.name.is_empty() { stem.to_string() } else { run.recipe.name.clone() };
    Ok(Plan {
        root: root.to_path_buf(),
        set,
        settings,
        title,
        stem: stem.to_string(),
        cards,
        copies,
        groups,
        boosters: run.recipe.kind.boosters(),
        what: describe(&run),
        skipped,
        warnings,
        back,
    })
}

/// [`plan_text`] for the run file `print/<stem>.toml`.
pub fn plan(root: &Path, stem: &str, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let path = print_run::path(root, stem);
    let text = std::fs::read_to_string(&path).map_err(|err| anyhow::anyhow!("{}: {err}", path.display()))?;
    plan_text(root, stem, &text, settings)
}

/// Where a run's PDF goes: `export/print/<code>-<run>-<paper>.pdf`.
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
/// writes the PDF to `out`.
pub fn write_pdf(plan: &Plan, out: &Path) -> anyhow::Result<Written> {
    let sheet = layout::Sheet::new(&plan.settings).map_err(anyhow::Error::msg)?;
    let images = render_images(plan, sheet.bleed)?;
    let back = match &plan.back {
        Some(path) => {
            let image = card::image_file::open(path).map_err(|err| anyhow::anyhow!("{}: {err}", path.display()))?;
            let (w, h) = card_render::RenderOptions { scale: 2, ..Default::default() }.size();
            Some(bleed::jpeg(&bleed::with_bleed(&bleed::cover(&image, w, h), sheet.bleed))?)
        }
        None => None,
    };
    let bytes = pdf::write(plan, &sheet, &images, back.as_ref())?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = out.with_extension("pdf.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, out)?;
    Ok(Written { path: out.to_path_buf(), bytes: bytes.len() as u64, pages: plan.pages() })
}

/// An embedded image: JPEG bytes and size in pixels.
pub(crate) struct Jpeg {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Each of the plan's images ([`Plan::images`]: a card with one of its
/// printed art versions, or a double-faced card's back) drawn at 1488 ×
/// 2078 with `bleed_mm` of bleed, as JPEG.
fn render_images(plan: &Plan, bleed_mm: f32) -> anyhow::Result<Vec<Jpeg>> {
    let (images, _) = plan.images();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = images.len().div_ceil(threads).max(1);
    let results: Vec<anyhow::Result<Jpeg>> = std::thread::scope(|scope| {
        let handles: Vec<_> = images
            .chunks(chunk)
            .map(|images| {
                scope.spawn(move || {
                    images
                        .iter()
                        .map(|&(card, art, face)| {
                            let opts =
                                card_render::RenderOptions { scale: 2, art_override: art.map(str::to_string), face };
                            let card = &plan.cards[card].card;
                            let image = card_render::render(card, &plan.set, &plan.root, &opts)?;
                            let image = bleed::with_bleed(&image, bleed_mm);
                            let (width, height) = image.dimensions();
                            Ok(Jpeg { data: bleed::jpeg(&image)?, width, height })
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("render thread panicked")).collect()
    });
    results.into_iter().collect()
}
