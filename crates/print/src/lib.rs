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
pub mod places;

use std::path::{Path, PathBuf};

use card::pickorder::{self, PrintOrder, PrintSettings, Warning};
use card::{Card, SetMeta, project};

/// One card to print.
#[derive(Clone, Debug)]
pub struct PlanCard {
    /// Its file name in `card/` without `.toml`.
    pub name: String,
    pub card: Card,
    pub count: u32,
    /// Each side's art versions printed, in order ([`places::side_arts`]):
    /// `arts[0]` the front's, then a double-faced card's back's; the
    /// copies cycle through them. Empty when a side has no art.
    pub arts: Vec<Vec<String>>,
}

/// What a PDF will hold, before anything is drawn.
#[derive(Clone, Debug)]
pub struct Plan {
    pub root: PathBuf,
    pub set: SetMeta,
    pub settings: PrintSettings,
    /// The cards to print in order, each with its count (none with 0,
    /// except with `order = "packs"`, which ignores counts).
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
    /// What each place on the front pages shows ([`places::places`], as
    /// the Pick Order tab's previews count them).
    pub fn places(&self) -> Vec<places::Place> {
        let items: Vec<(u32, Option<&Card>)> = self.cards.iter().map(|c| (c.count, Some(&c.card))).collect();
        places::places(&items, &self.settings, self.duplex())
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

    /// The cards in print order, one per copy: the pick order, or print
    /// sheets from the seed ([`card::pickorder::sheets::sequence`], which
    /// the Print preview uses too).
    pub fn slots(&self) -> Vec<usize> {
        let items: Vec<(u32, Option<&Card>)> = self.cards.iter().map(|c| (c.count, Some(&c.card))).collect();
        pickorder::sheets::sequence_for(&items, &self.settings)
    }

    /// The art of side `side` of copy `copy` of card `card`.
    fn art(&self, card: usize, side: usize, copy: usize) -> Option<&str> {
        self.cards[card].arts.get(side).and_then(|arts| card::art_versions::art_for_copy(arts, copy))
    }

    /// Each slot's card and art: copies of a card cycle through its
    /// printed art versions ([`card::art_versions::art_for_copy`]).
    pub fn slot_arts(&self) -> Vec<(usize, Option<&str>)> {
        let copies = pickorder::sheets::copy_numbers(&self.slots());
        self.slots().into_iter().zip(copies).map(|(card, copy)| (card, self.art(card, 0, copy))).collect()
    }

    /// What each place on the front pages shows: the places' cards, art
    /// and sides ([`Plan::places`]).
    pub fn printed(&self) -> Vec<Image<'_>> {
        self.places().into_iter().map(|p| (p.item, self.art(p.item, p.side, p.copy), p.side)).collect()
    }

    /// What goes behind each place with duplex backs: a double-faced
    /// card's back side, with its art for that copy.
    fn behind(&self) -> Vec<Option<Image<'_>>> {
        self.places().into_iter().map(|p| p.back.map(|side| (p.item, self.art(p.item, side, p.copy), side))).collect()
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
        if s.order == PrintOrder::Packs {
            text.push_str(&format!(
                "\nAs {} Play Booster packs of 14 (seed {}): 1 rare or mythic, 3 uncommons, 7 commons, a land, 2 wildcards; counts ignored.",
                s.packs, s.seed
            ));
        }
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
            Warning::Missing(card) => {
                skipped.push(format!("{card}: no file {}/{card}.toml", card::folders::cards_dir_name(root)))
            }
            other => warnings.push(other.to_string()),
        }
    }
    let mut cards = Vec::new();
    for entry in &effective.order.entries {
        // Packs take every listed card, whatever its count.
        if entry.count == 0 && settings.order != PrintOrder::Packs {
            continue;
        }
        let path = card::folders::cards_dir(root).join(format!("{}.toml", entry.card));
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match Card::from_toml(&text) {
            Ok(card) => {
                let arts = places::side_arts(root, &card);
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
    Ok(Plan { root: root.to_path_buf(), set, settings, cards, skipped, warnings, back, from_file: effective.exists })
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
/// printed art versions, or a double-faced card's back) drawn at 1488 × 2078 with `bleed_mm` of bleed,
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
