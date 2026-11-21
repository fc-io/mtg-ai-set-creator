//! `gen-placeholder-art <project> [--force] [--versions N] [card ...]`:
//! draws placeholder art for every card without art: its `art` file, or
//! else an image in `art/` matching its name, which is drawn as
//! `card::art_versions::version_base` names it (with `--force`, every
//! card's art is redrawn). With `--versions N` it draws
//! versions 2 to N of each card's art as well (`serra_angel-2.png`, …; see
//! `card::art_versions`), in other hues. Card file names (`serra_angel`)
//! limit it to those cards.

use std::path::{Path, PathBuf};

use card::{Card, art, art_versions, project};

fn main() -> anyhow::Result<()> {
    let usage = "usage: gen-placeholder-art <project> [--force] [--versions N] [card ...]";
    let mut args = std::env::args().skip(1);
    let mut root = None;
    let mut force = false;
    let mut versions = 1;
    let mut only = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--force" => force = true,
            "--versions" => {
                versions = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| anyhow::anyhow!("{usage}"))?
            }
            _ if root.is_none() => root = Some(PathBuf::from(arg)),
            _ => only.push(arg),
        }
    }
    let root = root.ok_or_else(|| anyhow::anyhow!("{usage}"))?;
    for path in project::card_files(&root) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        if !only.is_empty() && !only.iter().any(|name| *name == stem) {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        let card = match Card::from_toml(&text) {
            Ok(card) => card,
            Err(err) => {
                eprintln!("skipping {}: {err}", path.display());
                continue;
            }
        };
        // Its art, or the file that would match its name.
        let art_path = &art_versions::primary_art(&root, &card)
            .unwrap_or_else(|| art_versions::version_base(&root, &card));
        write(&root.join(art_path), force, |target| {
            art::write_placeholder(target, &card.name, card.frame())
        })?;
        // Versions are named after version 1, whichever one `art` names.
        let (base, _) = art_versions::split_version(
            Path::new(art_path).file_stem().unwrap_or_default().to_str().unwrap_or_default(),
        );
        let folder = Path::new(art_path).parent().unwrap_or(Path::new(""));
        for version in 2..=versions {
            let target = root.join(folder).join(format!("{base}-{version}.png"));
            write(&target, force, |target| {
                art::write_placeholder_version(target, &card.name, card.frame(), version)
            })?;
        }
    }
    Ok(())
}

/// Draws `target` with `draw` unless it exists and `force` is off.
fn write(
    target: &Path,
    force: bool,
    draw: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    if target.exists() && !force {
        return Ok(());
    }
    draw(target)?;
    println!("wrote {}", target.display());
    Ok(())
}
