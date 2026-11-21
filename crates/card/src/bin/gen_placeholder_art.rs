//! `gen-placeholder-art <project> [--force]`: draws placeholder art for
//! every card whose `art` file is missing (with `--force`, for every card
//! with `art`).

use std::path::PathBuf;

use card::{Card, art, project};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut root = None;
    let mut force = false;
    for arg in args.by_ref() {
        match arg.as_str() {
            "--force" => force = true,
            _ => root = Some(PathBuf::from(arg)),
        }
    }
    let root = root.ok_or_else(|| anyhow::anyhow!("usage: gen-placeholder-art <project> [--force]"))?;
    for path in project::card_files(&root) {
        let text = std::fs::read_to_string(&path)?;
        let card = match Card::from_toml(&text) {
            Ok(card) => card,
            Err(err) => {
                eprintln!("skipping {}: {err}", path.display());
                continue;
            }
        };
        let Some(art_path) = card.art.as_deref() else {
            continue;
        };
        let target = root.join(art_path);
        if target.exists() && !force {
            continue;
        }
        art::write_placeholder(&target, &card.name, card.frame())?;
        println!("wrote {}", target.display());
    }
    Ok(())
}
