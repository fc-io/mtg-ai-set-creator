//! `mtg-ai-set-creator print <set-dir> [--paper a4|letter] [--bleed mm]
//! [--gap mm] [--crop-marks | --no-crop-marks] [--backs] [--order pick|sheets|packs]
//! [--packs n] [--seed n] [--out file.pdf]`:
//! the set's print PDF without a window (the `print` crate). Flags
//! override `pickorder.toml`'s `[print]` settings.

use std::path::PathBuf;

use card::pickorder::{self, Paper, PrintOrder};

pub const USAGE: &str = "print <set-dir> [--paper a4|letter] [--bleed mm] [--gap mm] [--crop-marks | --no-crop-marks] [--backs] [--order pick|sheets|packs] [--packs n] [--seed n] [--out file.pdf]";

/// Runs the subcommand with the arguments after `print`, and exits on
/// failure.
pub fn run(args: &[String]) {
    if let Err(err) = try_run(args) {
        eprintln!("print: {err:#}");
        std::process::exit(1);
    }
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let mut root = None;
    let mut out = None;
    let mut flags: Vec<(&str, Option<&str>)> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--paper" | "--bleed" | "--gap" | "--order" | "--packs" | "--seed" | "--out" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("{arg} needs a value\nusage: mtg-ai-set-creator {USAGE}"))?;
                if arg == "--out" {
                    out = Some(PathBuf::from(value));
                } else {
                    flags.push((arg, Some(value)));
                }
            }
            "--crop-marks" | "--no-crop-marks" | "--backs" => flags.push((arg, None)),
            flag if flag.starts_with("--") => anyhow::bail!("unknown flag {flag}\nusage: mtg-ai-set-creator {USAGE}"),
            path if root.is_none() => root = Some(PathBuf::from(path)),
            extra => anyhow::bail!("unexpected argument {extra}\nusage: mtg-ai-set-creator {USAGE}"),
        }
    }
    let root = root.ok_or_else(|| anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}"))?;
    let mut settings = pickorder::load(&root)?.order.print;
    let mm = |flag: &str, value: &str, max: f32| -> anyhow::Result<f32> {
        match value.parse::<f32>() {
            Ok(mm) if (0. ..=max).contains(&mm) => Ok(mm),
            _ => anyhow::bail!("{flag} takes millimetres from 0 to {max}"),
        }
    };
    // Whether an order was asked for: then --seed shuffles it rather than
    // switching to print sheets.
    let ordered = flags.iter().any(|(flag, _)| *flag == "--order" || *flag == "--packs");
    for (flag, value) in flags {
        match (flag, value) {
            ("--paper", Some(value)) => {
                settings.paper = Paper::parse(value).ok_or_else(|| anyhow::anyhow!("--paper is a4 or letter"))?
            }
            ("--bleed", Some(value)) => settings.bleed_mm = mm(flag, value, pickorder::MAX_BLEED_MM)?,
            ("--gap", Some(value)) => settings.gap_mm = mm(flag, value, pickorder::MAX_GAP_MM)?,
            ("--crop-marks", _) => settings.crop_marks = true,
            ("--no-crop-marks", _) => settings.crop_marks = false,
            ("--backs", _) => settings.backs = true,
            ("--order", Some(value)) => {
                settings.order =
                    PrintOrder::parse(value).ok_or_else(|| anyhow::anyhow!("--order is pick, sheets or packs"))?
            }
            ("--packs", Some(value)) => {
                settings.packs = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=pickorder::packs::MAX_PACKS).contains(n))
                    .ok_or_else(|| anyhow::anyhow!("--packs takes a number of packs from 1 to 999"))?;
                // A number of packs only means something for packs.
                settings.order = PrintOrder::Packs;
            }
            ("--seed", Some(value)) => {
                settings.seed = value.parse().map_err(|_| anyhow::anyhow!("--seed takes a whole number, 0 or more"))?;
                // A seed alone means print sheets; with --order or --packs,
                // it shuffles that order.
                if !ordered && !settings.order.seeded() {
                    settings.order = PrintOrder::Sheets;
                }
            }
            _ => {}
        }
    }
    let plan = print::plan(&root, Some(settings))?;
    eprintln!("{}", plan.summary());
    if plan.total() == 0 {
        anyhow::bail!("nothing to print");
    }
    let out = out.unwrap_or_else(|| print::default_out(&root, &plan.set, &plan.settings));
    let started = std::time::Instant::now();
    let written = print::write_pdf(&plan, &out)?;
    eprintln!(
        "{} pages, {:.1} MB, in {:.1} s",
        written.pages,
        written.bytes as f64 / 1_000_000.,
        started.elapsed().as_secs_f32()
    );
    println!("{}", written.path.display());
    Ok(())
}
