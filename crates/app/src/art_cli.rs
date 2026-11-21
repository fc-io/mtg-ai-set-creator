//! `mtg-ai-set-creator generate-art <set-dir> <card.toml> [n]`: new
//! versions of a card's art from the art backend the app would pick
//! (`MTG_ART`; `docs/art.md`), without a window. The images are written as
//! the next free `art/<card>-<n>.png`; the card keeps its art.

use std::path::{Path, PathBuf};
use std::time::Instant;

use card::{Card, art_versions, project};

pub const USAGE: &str = "generate-art <set-dir> <card.toml> [n]";

/// Runs the subcommand with the arguments after `generate-art`, and exits
/// on failure.
pub fn run(args: &[String]) {
    if let Err(err) = try_run(args) {
        eprintln!("generate-art: {err:#}");
        std::process::exit(1);
    }
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let [root, card_file, rest @ ..] = args else {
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
        .unwrap_or_else(|| root.join(project::CARDS_DIR).join(card_file));
    let card = Card::from_toml(&std::fs::read_to_string(&path)?)?;
    let set = project::load_set(&root)?;
    let backend = crate::art::choose_backend();
    let request = crate::art::prompt::request(&card, &set, n);
    eprintln!("{} image{} of {} with {}", n, if n == 1 { "" } else { "s" }, card.name, backend.name());
    let started = Instant::now();
    let images = futures::executor::block_on(backend.generate(request))?;
    let base = crate::art::version_base(&root, &card);
    let first = art_versions::next_card_version(&root, &card);
    for (number, image) in (first..).zip(&images) {
        let target = art_versions::numbered_path(&base, number, "png");
        write(&root.join(&target), &image.bytes)?;
        println!("{target}");
    }
    eprintln!("{} in {:.1} s", images.len(), started.elapsed().as_secs_f32());
    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("png.partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}
