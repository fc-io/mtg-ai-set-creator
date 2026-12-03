//! `card-render <set-dir> <out-dir> [--scale 2] [--sheet sheet.png]
//! [--columns n] [--symbols symbols.png] [card-file-stem …]`: draws every
//! card of a set (or the named ones, in that order) to
//! `<out-dir>/<stem>.png`, and a double-faced card's back to
//! `<stem>-back.png`, so renders can be looked at without the app.
//! `--sheet` also lays them out side by side, at half size, in one image
//! (`--columns` across); `--symbols` writes the symbol test sheet (with
//! the set's template); `--repeat n` draws each card n times and reports
//! the last, for timing; `--art <path>` draws that art (relative to the
//! set) on every card instead of its own, as the print does for a card's
//! other art versions. A card that can't be read or drawn is reported and
//! the rest are still drawn; then the command fails, naming them.
//!
//! `card-render bake-template <dir>` writes the default template into
//! `<dir>`: the procedural frame, symbols and gems drawn to PNG and SVG at
//! 2× (how `template-default/` is made), and the hand-written files where
//! `<dir>` lacks them. Then optimise the PNGs: `oxipng -o max --strip
//! safe -r <dir>`.
//!
//! `card-render stock-history <repo> <file>` writes every file and TOML
//! value the default template has had in the repository's history (and
//! has now) to `<file>`: `crates/card_render/stock/history.toml`, by which
//! sets' old copies of the default are recognised. Run it after changing
//! `template-default/`.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, bail};
use card_render::RenderOptions;

const USAGE: &str = "usage: card-render <set-dir> <out-dir> [--scale 1|2] [--sheet <file.png>] [--columns <n>] [--symbols <file.png>] [--repeat <n>] [--art <path>] [card-file-stem …]\n       card-render bake-template <dir>\n       card-render stock-history <repo> <file>";

fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("bake-template") {
        let dir = PathBuf::from(std::env::args().nth(2).context(USAGE)?);
        let start = Instant::now();
        let written = card_render::bake::bake(&dir)?;
        println!("{} files in {} ({} ms)", written.len(), dir.display(), start.elapsed().as_millis());
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("stock-history") {
        let repo = PathBuf::from(std::env::args().nth(2).context(USAGE)?);
        let out = PathBuf::from(std::env::args().nth(3).context(USAGE)?);
        std::fs::write(&out, card_render::template::stock::history(&repo)?)?;
        println!("{}", out.display());
        return Ok(());
    }
    let mut args = std::env::args().skip(1);
    let mut positional = Vec::new();
    let mut scale = 1;
    let mut sheet = None;
    let mut columns = None;
    let mut symbols = None;
    let mut repeat = 1;
    let mut art_override = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--repeat" => {
                repeat = args.next().context(USAGE)?.parse::<u32>().context("--repeat takes a number")?.max(1)
            }
            "--scale" => scale = args.next().context(USAGE)?.parse().context("--scale takes 1 or 2")?,
            "--art" => art_override = Some(args.next().context(USAGE)?),
            "--sheet" => sheet = Some(PathBuf::from(args.next().context(USAGE)?)),
            "--columns" => {
                columns = Some(args.next().context(USAGE)?.parse::<u32>().context("--columns takes a number")?.max(1))
            }
            "--symbols" => symbols = Some(PathBuf::from(args.next().context(USAGE)?)),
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
    let opts = RenderOptions { scale, art_override, ..Default::default() };
    let template = card_render::Template::for_set(&root);
    if let Some(symbols) = symbols {
        card_render::symbol_sheet_with(&template, scale).save(&symbols)?;
        println!("{}", symbols.display());
    }
    let mut files = card::project::card_files(&root);
    let stem_of = |path: &PathBuf| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if !only.is_empty() {
        // In the order they were named.
        files.retain(|path| only.contains(&stem_of(path)));
        files.sort_by_key(|path| only.iter().position(|name| *name == stem_of(path)));
    }
    let mut images = Vec::new();
    let mut failed = Vec::new();
    for path in files {
        let stem = stem_of(&path);
        let text = std::fs::read_to_string(&path)?;
        let card = match card::Card::from_toml(&text) {
            Ok(card) => card,
            Err(err) => {
                eprintln!("{}: {err}", path.display());
                failed.push(stem);
                continue;
            }
        };
        // Every side: a double-faced card's back as <stem>-back.png.
        for face in 0..card.sides() {
            let opts = RenderOptions { face, ..opts.clone() };
            // With --repeat, the last of n renders: the template's images
            // are decoded and placed by then, as in the app.
            let mut took = Default::default();
            let mut image = None;
            let suffix = match face {
                0 => String::new(),
                1 => "-back".into(),
                n => format!("-face{}", n + 1),
            };
            for _ in 0..repeat {
                let start = Instant::now();
                let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    card_render::render_with(&card, &set, &root, &template, &opts)
                }));
                match drawn {
                    Ok(Ok(drawn)) => image = Some(drawn),
                    Ok(Err(err)) => eprintln!("{stem}{suffix}: {err:#}"),
                    // The panic's message is already on stderr.
                    Err(_) => eprintln!("{stem}{suffix}: the renderer panicked"),
                }
                took = start.elapsed();
            }
            let Some(image) = image else {
                failed.push(format!("{stem}{suffix}"));
                continue;
            };
            let file = out.join(format!("{stem}{suffix}.png"));
            image.save(&file)?;
            println!("{} ({} ms)", file.display(), took.as_millis());
            if sheet.is_some() {
                images.push(image);
            }
        }
    }
    if let Some(sheet) = sheet {
        contact_sheet(&images, columns).save(&sheet)?;
        println!("{}", sheet.display());
    }
    if !failed.is_empty() {
        bail!("could not draw {}", failed.join(", "));
    }
    Ok(())
}

/// The images at half size in a grid `columns` wide (by default about as
/// wide as it is tall), on dark grey.
fn contact_sheet(images: &[image::RgbaImage], columns: Option<u32>) -> image::RgbaImage {
    let Some(first) = images.first() else {
        return image::RgbaImage::new(1, 1);
    };
    let (w, h) = (first.width() / 2, first.height() / 2);
    let gap = 16;
    let columns = columns.unwrap_or((images.len() as f32).sqrt().ceil() as u32);
    let rows = (images.len() as u32).div_ceil(columns);
    let mut sheet =
        image::RgbaImage::from_pixel(columns * (w + gap) + gap, rows * (h + gap) + gap, image::Rgba([40, 42, 46, 255]));
    for (i, image) in images.iter().enumerate() {
        let small = image::imageops::resize(image, w, h, image::imageops::FilterType::Lanczos3);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        image::imageops::overlay(&mut sheet, &small, (gap + column * (w + gap)) as i64, (gap + row * (h + gap)) as i64);
    }
    sheet
}
