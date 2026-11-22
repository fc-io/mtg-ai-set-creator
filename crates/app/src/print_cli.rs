//! `mtg-ai-set-creator print <set-dir> [<run>] [--paper a4|letter]
//! [--bleed mm] [--gap mm] [--crop-marks | --no-crop-marks] [--backs]
//! [--quality high|standard|draft] [--split-every n] [--stale-ok]
//! [--out file.pdf]`: a print run's PDFs without a window (the `print`
//! crate). Without `<run>` the set's only run; flags override the run's
//! `[print]` settings (`--split-every` splits booster runs by boosters,
//! others by pages). An out-of-date run (the recipe changed after
//! it was generated) is refused unless `--stale-ok`; an ungenerated one
//! always.

use std::path::PathBuf;

use card::print_run::{self, Paper, Quality, Run};

pub const USAGE: &str = "print <set-dir> [<run>] [--paper a4|letter] [--bleed mm] [--gap mm] [--crop-marks | --no-crop-marks] [--backs] [--quality high|standard|draft] [--split-every n] [--stale-ok] [--out file.pdf]";

/// Runs the subcommand with the arguments after `print`, and exits on
/// failure.
pub fn run(args: &[String]) {
    if let Err(err) = try_run(args) {
        eprintln!("print: {err:#}");
        std::process::exit(1);
    }
}

/// The run named `run` in the set at `root`, or the only one: its stem.
pub fn pick_run(root: &std::path::Path, run: Option<&str>) -> anyhow::Result<String> {
    let runs = print_run::runs(root);
    match run {
        Some(run) => {
            let stem = run.trim_end_matches(".toml").rsplit('/').next().unwrap_or(run).to_string();
            if !runs.contains(&stem) {
                anyhow::bail!(
                    "no run print/{stem}.toml (runs: {})",
                    if runs.is_empty() { "none".into() } else { runs.join(", ") }
                );
            }
            Ok(stem)
        }
        None => match runs.as_slice() {
            [only] => Ok(only.clone()),
            [] => anyhow::bail!(
                "the set has no print runs; make one with `mtg-ai-set-creator run <set-dir> new <name> --kind <kind>`"
            ),
            runs => anyhow::bail!("the set has {} runs; say which: {}", runs.len(), runs.join(", ")),
        },
    }
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let mut positional = Vec::new();
    let mut out = None;
    let mut stale_ok = false;
    let mut flags: Vec<(&str, Option<&str>)> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--paper" | "--bleed" | "--gap" | "--quality" | "--split-every" | "--out" => {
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
            "--stale-ok" => stale_ok = true,
            flag if flag.starts_with("--") => anyhow::bail!("unknown flag {flag}\nusage: mtg-ai-set-creator {USAGE}"),
            value if positional.len() < 2 => positional.push(value.to_string()),
            extra => anyhow::bail!("unexpected argument {extra}\nusage: mtg-ai-set-creator {USAGE}"),
        }
    }
    let root = PathBuf::from(positional.first().ok_or_else(|| anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}"))?);
    let stem = pick_run(&root, positional.get(1).map(String::as_str))?;
    let text = std::fs::read_to_string(print_run::path(&root, &stem))?;
    let (run, _) = Run::parse(&text).map_err(|err| anyhow::anyhow!("print/{stem}.toml: {err}"))?;
    if run.generated.is_none() {
        anyhow::bail!(
            "print/{stem}.toml isn't generated yet: `mtg-ai-set-creator run {} generate {stem}`",
            root.display()
        );
    }
    if run.out_of_date() && !stale_ok {
        anyhow::bail!(
            "print/{stem}.toml is out of date (its recipe changed after it was generated): regenerate it with \
             `mtg-ai-set-creator run {} generate {stem}`, or print it as it is with --stale-ok",
            root.display()
        );
    }
    let mut settings = run.print.clone();
    let mm = |flag: &str, value: &str, max: f32| -> anyhow::Result<f32> {
        match value.parse::<f32>() {
            Ok(mm) if (0. ..=max).contains(&mm) => Ok(mm),
            _ => anyhow::bail!("{flag} takes millimetres from 0 to {max}"),
        }
    };
    for (flag, value) in flags {
        match (flag, value) {
            ("--paper", Some(value)) => {
                settings.paper = Paper::parse(value).ok_or_else(|| anyhow::anyhow!("--paper is a4 or letter"))?
            }
            ("--bleed", Some(value)) => settings.bleed_mm = mm(flag, value, print_run::MAX_BLEED_MM)?,
            ("--gap", Some(value)) => settings.gap_mm = mm(flag, value, print_run::MAX_GAP_MM)?,
            ("--crop-marks", _) => settings.crop_marks = true,
            ("--no-crop-marks", _) => settings.crop_marks = false,
            ("--backs", _) => settings.backs = true,
            ("--quality", Some(value)) => {
                settings.quality =
                    Quality::parse(value).ok_or_else(|| anyhow::anyhow!("--quality is high, standard or draft"))?
            }
            ("--split-every", Some(value)) => {
                let n = value
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n <= print_run::MAX_BOOSTERS)
                    .ok_or_else(|| anyhow::anyhow!("--split-every takes a number from 0 (one file) to 999"))?;
                if run.recipe.kind.boosters() {
                    settings.split_every = n;
                } else {
                    settings.split_pages = n;
                }
            }
            _ => unreachable!("flags are checked above"),
        }
    }
    let plan = print::plan_text(&root, &stem, &text, Some(settings))?;
    println!("{}", plan.summary());
    if plan.total() == 0 {
        anyhow::bail!("nothing to print");
    }
    let out = out.unwrap_or_else(|| plan.default_out());
    let parts = print::parts(&plan, &out);
    eprintln!("Drawing {} cards at {} dpi…", plan.cards.len(), plan.settings.quality.dpi());
    let started = std::time::Instant::now();
    let written = print::write_parts(&plan, &parts, &print::Job::default())?;
    let seconds = started.elapsed().as_secs_f64();
    for w in &written {
        println!("Wrote {}: {} pages, {:.1} MB", w.path.display(), w.pages, w.bytes as f64 / 1_000_000.);
    }
    if written.len() > 1 {
        let pages: usize = written.iter().map(|w| w.pages).sum();
        let bytes: u64 = written.iter().map(|w| w.bytes).sum();
        println!("{} files, {pages} pages, {:.1} MB", written.len(), bytes as f64 / 1_000_000.);
    }
    println!("in {seconds:.1} s");
    Ok(())
}
