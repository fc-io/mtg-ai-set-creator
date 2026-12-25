//! One print job, many PDFs: a booster run split every `split_every`
//! boosters, another run every `split_pages` pages ([`parts`]); and
//! writing them all with each different card drawn once for the whole
//! job ([`write_parts`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::layout::{PER_PAGE, Sheet};
use crate::render::{Job, Stage};
use crate::{Image, Jpeg, Plan, Written, bleed, pdf, places};

/// One PDF of a print job: its share of the plan's copies (the groups
/// keep their numbers, so booster numbers stay the run's), where it goes
/// and what it holds.
#[derive(Clone, Debug)]
pub struct Part {
    pub plan: Plan,
    pub path: PathBuf,
    /// `boosters 1–24`, `pages 1–36`; empty when the job is one file.
    pub label: String,
}

/// `path` with `-<suffix>` before `.pdf`.
fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{stem}-{suffix}.pdf"))
}

/// The plan's copies in `[from, to)` as a plan of their own.
fn sub_plan(plan: &Plan, from: usize, to: usize) -> Plan {
    Plan { copies: plan.copies[from..to].to_vec(), ..plan.clone() }
}

/// The PDFs `plan` prints as, written to `out` (a split job: `out` with
/// `-boosters-1-24` or `-pages-1-36` added). One part when the run's
/// `split_every` (booster runs) or `split_pages` (others) is 0 or the run
/// fits in one.
pub fn parts(plan: &Plan, out: &Path) -> Vec<Part> {
    let s = &plan.settings;
    // Copy ranges and their file suffixes and labels.
    let mut ranges: Vec<(usize, usize, String, String)> = Vec::new();
    if plan.boosters && s.split_every > 0 {
        let n = s.split_every as usize;
        let mut start = 0;
        while start < plan.copies.len() {
            let first = plan.copies[start].group;
            let last = first / n * n + n - 1;
            let end = plan.copies[start..].iter().position(|c| c.group > last).map_or(plan.copies.len(), |i| start + i);
            let top = plan.copies[end - 1].group;
            let (a, b) = (first + 1, top + 1);
            ranges.push((start, end, format!("boosters-{a}-{b}"), format!("boosters {a}–{b}")));
            start = end;
        }
    } else if !plan.boosters && s.split_pages > 0 {
        let per = s.split_pages as usize * PER_PAGE;
        let duplex = plan.duplex();
        // Each copy's places: its front, and without duplex backs its
        // other sides.
        let places = places::places(plan, duplex);
        let mut sizes = vec![0usize; plan.copies.len()];
        for place in &places {
            sizes[place.copy] += 1;
        }
        let (mut start, mut filled, mut page) = (0, 0, 0);
        let mut push = |start: usize, end: usize, filled: usize, page: &mut usize| {
            let pages = places::page_count(filled, duplex);
            let (a, b) = (*page + 1, *page + pages);
            ranges.push((start, end, format!("pages-{a}-{b}"), format!("pages {a}–{b}")));
            *page += pages;
        };
        for (copy, &size) in sizes.iter().enumerate() {
            if filled > 0 && filled + size > per {
                push(start, copy, filled, &mut page);
                (start, filled) = (copy, 0);
            }
            filled += size;
        }
        if filled > 0 {
            push(start, plan.copies.len(), filled, &mut page);
        }
    }
    if ranges.len() <= 1 {
        return vec![Part { plan: plan.clone(), path: out.to_path_buf(), label: String::new() }];
    }
    ranges
        .into_iter()
        .map(|(from, to, suffix, label)| Part { plan: sub_plan(plan, from, to), path: suffixed(out, &suffix), label })
        .collect()
}

/// Writes every part, drawing each different card of `plan` once for all
/// of them (each PDF embeds the images its pages use, once each).
/// Nothing is left behind when it fails or is canceled: the files are
/// written to `.pdf.tmp` and renamed at the end.
pub fn write_parts(plan: &Plan, parts: &[Part], job: &Job) -> anyhow::Result<Vec<Written>> {
    let sheet = Sheet::new(&plan.settings).map_err(anyhow::Error::msg)?;
    let (images, _) = plan.images();
    let jpegs = crate::render::render_images(plan, &images, sheet.bleed, job)?;
    let index: HashMap<Image, usize> = images.iter().enumerate().map(|(ix, image)| (*image, ix)).collect();
    let back = match &plan.back {
        Some(path) => {
            let image = card::image_file::open(path).map_err(|err| anyhow::anyhow!("{}: {err}", path.display()))?;
            let (w, h) = plan.settings.quality.card_px();
            Some(bleed::jpeg(&bleed::with_bleed(&bleed::cover(&image, w, h), sheet.bleed), plan.settings.jpeg())?)
        }
        None => None,
    };
    let total: usize = parts.iter().map(|p| p.plan.pages()).sum();
    let mut done = 0;
    let mut written = Vec::new();
    let mut tmps = Vec::new();
    let result = (|| -> anyhow::Result<()> {
        for part in parts {
            let (part_images, _) = part.plan.images();
            let used: Vec<&Jpeg> = part_images.iter().map(|image| &jpegs[index[image]]).collect();
            let bytes = pdf::write(&part.plan, &sheet, &used, back.as_ref(), &mut || {
                job.check()?;
                done += 1;
                job.report(Stage::Pages, done, total);
                Ok(())
            })?;
            if let Some(dir) = part.path.parent() {
                card::links::create_dir_all(dir)?;
            }
            // A new temporary file of its own, never one a set brought.
            let (tmp, mut file) = card::project::temp_file_beside(&part.path)?;
            tmps.push(tmp);
            std::io::Write::write_all(&mut file, &bytes)?;
            written.push(Written { path: part.path.clone(), bytes: bytes.len() as u64, pages: part.plan.pages() });
        }
        Ok(())
    })();
    if let Err(err) = result {
        for tmp in &tmps {
            std::fs::remove_file(tmp).ok();
        }
        return Err(err);
    }
    for (ix, (tmp, w)) in tmps.iter().zip(&written).enumerate() {
        if let Err(err) = std::fs::rename(tmp, &w.path) {
            // This one and the rest stay unwritten: none of theirs is left.
            for left in &tmps[ix..] {
                std::fs::remove_file(left).ok();
            }
            let name = w.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let before = match ix {
                0 => String::new(),
                n => format!(" ({n} of {} saved before it)", written.len()),
            };
            return Err(anyhow::Error::new(err).context(format!("Couldn't save {name}{before}")));
        }
    }
    Ok(written)
}
