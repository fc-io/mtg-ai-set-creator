//! `mtg-ai-set-creator generate-art`: new versions of cards' art from the
//! art backend the app would pick (`MTG_ART`; `docs/art.md`), without a
//! window. The images are written as the next free `card art/<card>-<n>.png`.
//!
//! - `generate-art <set-dir> <card.toml> [n] [--face 2]`: `n` images of
//!   one card, which keeps its art (`--face 2`: of its second face, a back
//!   or a split card's right half, named after that face; `--style <id>`:
//!   in that art style for this run, `docs/art-styles.md`);
//! - `generate-art <set-dir> --missing [--dry-run] [--parallel N]`: one
//!   image for every card without art (`card::art_missing`), `N` at a time
//!   ([`crate::art::batch`]); each new image becomes its card's art.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use card::{Card, art_missing, art_versions, project};

use crate::art::batch::{self, Batch, BatchItem, Status};
use crate::art::{ArtBackend, write_art};

pub const USAGE: &str = "generate-art <set-dir> <card.toml> [n] [--face N] [--style ID] | generate-art <set-dir> --missing [--dry-run] [--parallel N]";

/// Runs the subcommand with the arguments after `generate-art`, and exits
/// on failure.
pub fn run(args: &[String]) {
    let result = if args.iter().any(|arg| arg == "--missing") { run_missing(args) } else { try_run(args) };
    if let Err(err) = result {
        eprintln!("generate-art: {err:#}");
        std::process::exit(1);
    }
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let mut args = args.to_vec();
    let style = match args.iter().position(|arg| arg == "--style") {
        Some(at) => {
            let id = args.get(at + 1).cloned().ok_or_else(|| anyhow::anyhow!("--style takes a style id"))?;
            args.drain(at..at + 2);
            Some(id)
        }
        None => None,
    };
    let face = match args.iter().position(|arg| arg == "--face") {
        Some(at) => {
            let n = args.get(at + 1).and_then(|n| n.parse::<usize>().ok()).filter(|n| *n >= 1);
            let n = n.ok_or_else(|| anyhow::anyhow!("--face takes a face number, 1 for the front"))?;
            args.drain(at..at + 2);
            n - 1
        }
        None => 0,
    };
    let [root, card_file, rest @ ..] = args.as_slice() else {
        anyhow::bail!("usage: mtg-ai-set-creator {USAGE}");
    };
    let n: u32 = match rest {
        [] => 1,
        [n] => n.parse().ok().filter(|n| (1..=4).contains(n)).ok_or_else(|| anyhow::anyhow!("n is 1 to 4"))?,
        _ => anyhow::bail!("usage: mtg-ai-set-creator {USAGE}"),
    };
    let root = PathBuf::from(root);
    let path = Some(PathBuf::from(card_file))
        .filter(|path| path.is_file())
        .or_else(|| card::card_ids::card_path(&root, card_file))
        .unwrap_or_else(|| card::folders::cards_dir(&root).join(card_file));
    let whole = Card::from_toml(&std::fs::read_to_string(&path)?)?;
    let card = whole.face(face).ok_or_else(|| anyhow::anyhow!("{} has {} faces", whole.name, whole.face_count()))?;
    let set = project::load_set(&root)?;
    let backend = crate::art::choose_backend();
    if let Some(id) = &style {
        anyhow::ensure!(card::art_styles::find(&root, id).is_some(), "no art style {id} in the set or built in");
    }
    let request = crate::art::prompt::request_in(&card, &set, &root, style.as_deref(), n);
    let style = crate::art::prompt::resolve(&root, &card, &set, style.as_deref());
    eprintln!(
        "{} image{} of {} in {} with {}",
        n,
        if n == 1 { "" } else { "s" },
        card.name,
        style.id().unwrap_or("the set's art_style text"),
        backend.name()
    );
    if !request.references.is_empty() && !backend.takes_references() {
        eprintln!("{} draws from the prompt alone: the style's reference images are left out", backend.name());
    }
    let started = Instant::now();
    let generated = futures::executor::block_on(backend.generate(request))?;
    let base = art_versions::version_base_at(&root, &card, Some(&path));
    let first = art_versions::next_card_version_at(&root, &card, Some(&path));
    for (number, image) in (first..).zip(&generated.images) {
        let target = write_art(&root, &art_versions::numbered_path(&base, number, "png"), &image.bytes)?;
        println!("{target}");
    }
    eprintln!("{} in {:.1} s", generated.images.len(), started.elapsed().as_secs_f32());
    if let Some(failures) = generated.failures() {
        eprintln!("{failures}");
    }
    Ok(())
}

/// `--missing`: art for every card without any.
fn run_missing(args: &[String]) -> anyhow::Result<()> {
    let mut root = None;
    let mut dry_run = false;
    let mut parallel = batch::parallel_from_settings();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--missing" => {}
            "--dry-run" => dry_run = true,
            "--parallel" => {
                parallel = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| (1..=batch::MAX_PARALLEL).contains(n))
                    .ok_or_else(|| anyhow::anyhow!("--parallel is 1 to {}", batch::MAX_PARALLEL))?;
            }
            other if root.is_none() && !other.starts_with("--") => root = Some(PathBuf::from(other)),
            _ => anyhow::bail!("usage: mtg-ai-set-creator {USAGE}"),
        }
    }
    let root = root.ok_or_else(|| anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}"))?;
    let set = project::load_set(&root)?;
    let missing = art_missing::cards_without_art(&root);
    let backend = crate::art::choose_backend();
    let estimate = batch::estimate(missing.len(), backend.seconds_per_image(), parallel);
    eprintln!(
        "{} card{} without art; {} with {}, {} at a time, {}",
        missing.len(),
        if missing.len() == 1 { "" } else { "s" },
        if dry_run { "would draw one image each" } else { "drawing one image each" },
        backend.name(),
        parallel,
        batch::describe_duration(estimate),
    );
    for item in &missing {
        let file = item.path.strip_prefix(&root).unwrap_or(&item.path).display();
        let note =
            if item.has_prompt { "" } else { " (no art_prompt: drawn from its name, type line and flavor text)" };
        let face = if item.face > 0 { format!(" (face {})", item.face + 1) } else { String::new() };
        println!("{file}\t{}{face}{note}", item.name);
    }
    if dry_run || missing.is_empty() {
        return Ok(());
    }

    let started = Instant::now();
    let mut batch = Batch::new(missing, parallel);
    let total = batch.items.len();
    let job = |item: &BatchItem| draw(backend.clone(), root.clone(), set.clone(), item.card.clone(), item.face);
    futures::executor::block_on(batch::run_all(&mut batch, job, |batch, ix| {
        let item = &batch.items[ix];
        let finished = total - batch.counts().pending - batch.counts().running;
        match &item.status {
            Status::Done(art) => eprintln!("[{finished}/{total}] {}: {art}", item.name),
            Status::Failed(err) => eprintln!("[{finished}/{total}] {} failed: {err}", item.name),
            _ => {}
        }
    }));
    let counts = batch.counts();
    eprintln!("{} done, {} failed in {:.1} s", counts.done, counts.failed, started.elapsed().as_secs_f32());
    if counts.failed > 0 {
        anyhow::bail!("{} card{} got no art", counts.failed, if counts.failed == 1 { "" } else { "s" });
    }
    Ok(())
}

/// Draws one image for face `face` of the card at `path`, writes it as its
/// next version and makes it the face's art (shown and printed); returns
/// its path.
async fn draw(
    backend: Arc<dyn ArtBackend>,
    root: PathBuf,
    set: card::SetMeta,
    path: PathBuf,
    face: usize,
) -> Result<String, String> {
    let card = read_face(&path, face).map_err(|err| format!("{err:#}"))?;
    let generated =
        backend.generate(crate::art::prompt::request(&card, &set, &root, 1)).await.map_err(|err| format!("{err:#}"))?;
    let image = generated.images.first().ok_or("the art backend sent no images")?;
    adopt(&root, &path, face, &image.bytes).map_err(|err| format!("{err:#}"))
}

/// Face `face` of the card at `path`, as a card of its own.
fn read_face(path: &Path, face: usize) -> anyhow::Result<Card> {
    let card = Card::from_toml(&std::fs::read_to_string(path)?)?;
    card.face(face).ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))
}

/// Writes `bytes` as the next version of face `face` of the card at
/// `path` and points the face at it.
fn adopt(root: &Path, path: &Path, face: usize, bytes: &[u8]) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(path)?;
    let card = read_face(path, face)?;
    let number = art_versions::next_card_version_at(root, &card, Some(path));
    let target = art_versions::card_version_path_at(root, &card, number, Some(path));
    let target = write_art(root, &target, bytes)?;
    project::atomic_write(path, &art_versions::adopt_art_text(root, &text, face, &target)?)?;
    Ok(target)
}
