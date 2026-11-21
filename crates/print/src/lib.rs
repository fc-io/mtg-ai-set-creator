//! Print-ready PDFs of a set, with no GPUI: the cards in the set's pick
//! order (`pickorder.toml`, [`card::pickorder`]), each as many times as
//! its count, in the pick order or in print sheets (`[print] order`), nine to a page at exactly 63 × 88 mm, from `card_render`'s
//! 1488 × 2078 renders (about 600 dpi). Bleed, crop marks, gaps and card
//! backs follow the file's `[print]` settings. Format and options:
//! `docs/pickorder.md`.
//!
//! [`plan`] reads the set and says what will be printed (and what is
//! skipped) without drawing anything; [`write_pdf`] draws the cards and
//! writes the PDF.

pub mod bleed;
pub mod layout;
mod pdf;

use std::path::{Path, PathBuf};

use card::pickorder::{self, PrintOrder, PrintSettings, Warning};
use card::{Card, SetMeta, project};

/// One card to print.
#[derive(Clone, Debug)]
pub struct PlanCard {
    /// Its file name in `cards/` without `.toml`.
    pub name: String,
    pub card: Card,
    pub count: u32,
    /// The art versions printed, in order ([`card::art_versions::printed_art`]);
    /// the copies cycle through them. Empty when the card has no art.
    pub arts: Vec<String>,
}

/// What a PDF will hold, before anything is drawn.
#[derive(Clone, Debug)]
pub struct Plan {
    pub root: PathBuf,
    pub set: SetMeta,
    pub settings: PrintSettings,
    /// The cards to print in order, each with its count (none with 0).
    pub cards: Vec<PlanCard>,
    /// Listed cards that can't be printed, and why.
    pub skipped: Vec<String>,
    /// Everything else worth saying: cards not listed, bad items.
    pub warnings: Vec<String>,
    /// The card back, when backs are asked for and one is found.
    pub back: Option<PathBuf>,
    /// Whether the set has a `pickorder.toml` (else the default order).
    pub from_file: bool,
}

impl Plan {
    /// How many cards are printed.
    pub fn total(&self) -> usize {
        self.cards.iter().map(|card| card.count as usize).sum()
    }

    /// Pages of fronts.
    pub fn front_pages(&self) -> usize {
        self.total().div_ceil(layout::PER_PAGE)
    }

    /// Pages in the PDF: fronts, and as many backs.
    pub fn pages(&self) -> usize {
        self.front_pages() * if self.back.is_some() { 2 } else { 1 }
    }

    /// The cards in print order, one per copy: the pick order, or print
    /// sheets from the seed ([`card::pickorder::sheets::sequence`], which
    /// the Print preview uses too).
    pub fn slots(&self) -> Vec<usize> {
        let items: Vec<(u32, Option<&Card>)> = self.cards.iter().map(|c| (c.count, Some(&c.card))).collect();
        pickorder::sheets::sequence(&items, self.settings.order, self.settings.seed)
    }

    /// Each slot's card and art: copies of a card cycle through its
    /// printed art versions ([`card::art_versions::art_for_copy`]).
    pub fn slot_arts(&self) -> Vec<(usize, Option<&str>)> {
        let mut copies = vec![0; self.cards.len()];
        self.slots()
            .into_iter()
            .map(|card| {
                let copy = copies[card];
                copies[card] += 1;
                (card, card::art_versions::art_for_copy(&self.cards[card].arts, copy))
            })
            .collect()
    }

    /// The different images to draw, as (card, art) in the order first
    /// printed, and each slot's image among them.
    pub fn images(&self) -> (Vec<(usize, Option<&str>)>, Vec<usize>) {
        let mut images: Vec<(usize, Option<&str>)> = Vec::new();
        let slots = self
            .slot_arts()
            .into_iter()
            .map(|image| match images.iter().position(|seen| *seen == image) {
                Some(ix) => ix,
                None => {
                    images.push(image);
                    images.len() - 1
                }
            })
            .collect();
        (images, slots)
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
        if s.order == PrintOrder::Sheets {
            text.push_str(&format!(
                "\nIn print-sheet order (seed {}): rares and mythics, uncommons, then commons, each run striped by colour.",
                s.seed
            ));
        }
        if !self.from_file {
            text.push_str("\nNo pickorder.toml: every card 4 times, by file name.");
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

/// What printing the set at `root` will do, with its `[print]` settings
/// or `settings` instead. Fails only if `pickorder.toml` doesn't parse.
pub fn plan(root: &Path, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let effective = pickorder::load(root)?;
    let set = project::load_set(root)?;
    let settings = settings.unwrap_or(effective.order.print.clone());
    let mut skipped = Vec::new();
    let mut warnings = Vec::new();
    for warning in &effective.warnings {
        match warning {
            Warning::Missing(card) => skipped.push(format!("{card}: no file cards/{card}.toml")),
            other => warnings.push(other.to_string()),
        }
    }
    let mut cards = Vec::new();
    for entry in &effective.order.entries {
        if entry.count == 0 {
            continue;
        }
        let path = root.join(project::CARDS_DIR).join(format!("{}.toml", entry.card));
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match Card::from_toml(&text) {
            Ok(card) => {
                let arts = card::art_versions::printed_art(root, &card);
                cards.push(PlanCard { name: entry.card.clone(), card, count: entry.count, arts })
            }
            Err(err) => skipped.push(format!("{}: invalid TOML ({})", entry.card, err.message().trim())),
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
    Ok(Plan {
        root: root.to_path_buf(),
        set,
        settings,
        cards,
        skipped,
        warnings,
        back,
        from_file: effective.exists,
    })
}

/// Where the app and the CLI write a set's PDF: `export/print/<code>-<paper>.pdf`.
pub fn default_out(root: &Path, set: &SetMeta, settings: &PrintSettings) -> PathBuf {
    let code = if set.code.trim().is_empty() { project::slug(&set.name) } else { set.code.trim().to_string() };
    root.join("export/print").join(format!("{code}-{}.pdf", settings.paper.key()))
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
            let image = image::open(path).map_err(|err| anyhow::anyhow!("{}: {err}", path.display()))?;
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
/// printed art versions) drawn at 1488 × 2078 with `bleed_mm` of bleed,
/// as JPEG.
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
                        .map(|&(card, art)| {
                            let opts = card_render::RenderOptions { scale: 2, art_override: art.map(str::to_string) };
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
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("render thread panicked"))
            .collect()
    });
    results.into_iter().collect()
}
