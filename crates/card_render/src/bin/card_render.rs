//! `card-render <set-dir> <out-dir> [--scale 2] [--sheet sheet.png]
//! [card-file-stem …]`: draws every card of a set (or the named ones) to
//! `<out-dir>/<stem>.png`, so renders can be looked at without the app.
//! `--sheet` also lays them out side by side, at half size, in one image.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, bail};
use card_render::RenderOptions;

const USAGE: &str =
    "usage: card-render <set-dir> <out-dir> [--scale 1|2] [--sheet <file.png>] [card-file-stem …]";

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut positional = Vec::new();
    let mut scale = 1;
    let mut sheet = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scale" => {
                scale = args
                    .next()
                    .context(USAGE)?
                    .parse()
                    .context("--scale takes 1 or 2")?
            }
            "--sheet" => sheet = Some(PathBuf::from(args.next().context(USAGE)?)),
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => positional.push(arg),
        }
    }
    if positional.len() < 2 {
        bail!(USAGE);
    }
    let root = PathBuf::from(&positional[0]);
    let out = PathBuf::from(&positional[1]);
    let only = &positional[2..];
    std::fs::create_dir_all(&out)?;
    let set = card::project::load_set(&root)?;
    let opts = RenderOptions {
        scale,
        ..Default::default()
    };
    let mut images = Vec::new();
    for path in card::project::card_files(&root) {
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !only.is_empty() && !only.contains(&stem) {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        let card = match card::Card::from_toml(&text) {
            Ok(card) => card,
            Err(err) => {
                eprintln!("{}: {err}", path.display());
                continue;
            }
        };
        let start = Instant::now();
        let image = card_render::render(&card, &set, &root, &opts)?;
        let took = start.elapsed();
        let file = out.join(format!("{stem}.png"));
        image.save(&file)?;
        println!("{} ({} ms)", file.display(), took.as_millis());
        if sheet.is_some() {
            images.push(image);
        }
    }
    if let Some(sheet) = sheet {
        contact_sheet(&images).save(&sheet)?;
        println!("{}", sheet.display());
    }
    Ok(())
}

/// The images at half size in a grid about as wide as it is tall, on dark
/// grey.
fn contact_sheet(images: &[image::RgbaImage]) -> image::RgbaImage {
    let Some(first) = images.first() else {
        return image::RgbaImage::new(1, 1);
    };
    let (w, h) = (first.width() / 2, first.height() / 2);
    let gap = 16;
    let columns = (images.len() as f32).sqrt().ceil() as u32;
    let rows = (images.len() as u32).div_ceil(columns);
    let mut sheet = image::RgbaImage::from_pixel(
        columns * (w + gap) + gap,
        rows * (h + gap) + gap,
        image::Rgba([40, 42, 46, 255]),
    );
    for (i, image) in images.iter().enumerate() {
        let small = image::imageops::resize(image, w, h, image::imageops::FilterType::Lanczos3);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        image::imageops::overlay(
            &mut sheet,
            &small,
            (gap + column * (w + gap)) as i64,
            (gap + row * (h + gap)) as i64,
        );
    }
    sheet
}
