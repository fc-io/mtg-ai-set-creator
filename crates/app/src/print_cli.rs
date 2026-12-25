//! `mtg-ai-set-creator print <set-dir> [<file>] [--paper a4|letter]
//! [--bleed mm] [--gap mm] [--crop-marks | --no-crop-marks] [--backs]
//! [--quality high|standard|draft] [--split-every n] [--stale-ok]
//! [--out file.pdf]`: a booster file's boosters (booster order) or a print
//! run's cards (sheet order) as PDFs without a window (the `print`
//! crate). `<file>` is `boosters/<name>`, `print runs/<name>` or a name
//! (a booster file first); without it, the set's only file. Flags
//! override the file's `[print]` settings (`--split-every` splits
//! boosters by boosters, runs by pages). A file out of date (its recipe,
//! or a run its boosters came from, changed since) is refused unless
//! `--stale-ok`; an ungenerated one always.

use std::path::{Path, PathBuf};

use card::print_run::{self, Folder, Paper, Quality, Run};

pub const USAGE: &str = "print <set-dir> [<file>] [--paper a4|letter] [--bleed mm] [--gap mm] [--crop-marks | --no-crop-marks] [--backs] [--quality high|standard|draft] [--split-every n] [--stale-ok] [--out file.pdf]";

/// Runs the subcommand with the arguments after `print`, and exits on
/// failure.
pub fn run(args: &[String]) {
    crate::cli_args::exit_on_error("print", try_run(args));
}

/// The print file `name` names in the set at `root` (`boosters/<n>`,
/// `print runs/<n>` or `<n>`, a booster file first), or the only one.
pub fn pick_file(root: &Path, name: Option<&str>) -> anyhow::Result<PathBuf> {
    let Some(name) = name else {
        let all = print_run::all_paths(root);
        return match all.as_slice() {
            [only] => Ok(only.clone()),
            [] => anyhow::bail!(
                "the set has no print runs or boosters; make some with `mtg-ai-set-creator boosters <set-dir> new <name> --kind <kind>`"
            ),
            all => {
                let names: Vec<String> = all.iter().map(|p| card::paths::rel(root, p)).collect();
                anyhow::bail!("the set has {} print files; say which: {}", all.len(), names.join(", "))
            }
        };
    };
    let name = name.trim_end_matches(".toml");
    let (folders, stem): (&[Folder], &str) =
        if let Some(stem) = name.strip_prefix(&format!("{}/", print_run::BOOSTERS_DIR)) {
            (&[Folder::Boosters], stem)
        } else if let Some(stem) = name.strip_prefix(&format!("{}/", print_run::RUNS_DIR)) {
            (&[Folder::Runs], stem)
        } else {
            (&[Folder::Boosters, Folder::Runs], name)
        };
    match crate::runs_cli::named(root, folders, stem).as_slice() {
        [(folder, stem)] => Ok(print_run::path(root, *folder, stem)),
        _ => anyhow::bail!("no booster file or print run named {stem}"),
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
    let root = crate::cli_args::set_dir(
        positional.first().ok_or_else(|| anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}"))?,
    );
    let file = pick_file(&root, positional.get(1).map(String::as_str))?;
    let shown = card::paths::rel(&root, &file);
    let stem = card::print_run::stem_of(&file);
    let text = std::fs::read_to_string(&file)?;
    let (run, problems) = Run::parse(&text).map_err(|err| anyhow::anyhow!("{shown}: {err}"))?;
    let command = if run.recipe.kind.boosters() { "boosters" } else { "runs" };
    if run.generated.is_none() {
        anyhow::bail!("{shown} isn't generated yet: `mtg-ai-set-creator {command} {} generate {stem}`", root.display());
    }
    let cards = print_run::generate::set_cards(&root);
    let stale: Vec<String> = print_run::check(&run, &problems, &cards, &print::runs_of(&root, &run, &cards))
        .into_iter()
        .filter(print_run::Warning::stale)
        .map(|w| w.to_string())
        .collect();
    if !stale.is_empty() && !stale_ok {
        anyhow::bail!(
            "{shown} is out of date ({}): regenerate it with `mtg-ai-set-creator {command} {} generate {stem}`, \
             or print it as it is with --stale-ok",
            stale.join(" "),
            root.display()
        );
    }
    let mut settings = run.print.clone();
    let mm = |flag: &str, value: &str, max: f32| -> anyhow::Result<f32> {
        match value.parse::<f32>() {
            Ok(mm) if (0. ..=max).contains(&mm) => Ok(mm),
            _ => anyhow::bail!("{flag} takes millimeters from 0 to {max}"),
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
    let plan = print::plan_text(&root, &file, &text, Some(settings))?;
    println!("{}", plan.summary());
    if plan.total() == 0 {
        anyhow::bail!("nothing to print");
    }
    let out = out.unwrap_or_else(|| plan.default_out());
    let parts = print::parts(&plan, &out);
    eprintln!("Drawing {} cards at {} dpi…", plan.cards.len(), plan.settings.quality.dpi());
    let started = std::time::Instant::now();
    // Renders the app has on disk are read, not drawn again.
    let cache = crate::card_image::store::disk_dir();
    let renders = |card: &card::Card, set: &card::SetMeta, root: &Path, opts: &card_render::RenderOptions| {
        crate::render::from_disk_cache(cache.as_deref()?, card, set, root, opts)
    };
    let job = print::Job { renders: Some(&renders), ..print::Job::default() };
    let written = print::write_parts(&plan, &parts, &job)?;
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

#[cfg(all(test, unix))]
mod tests {
    /// The set a subcommand names is the app's whatever comes before it
    /// (`print --out x <set>`): a set without `set.toml` whose `print runs`
    /// links to someone's folder gets nothing written there. The folder was
    /// registered only when it came right after the subcommand's name.
    #[test]
    fn the_set_after_flags_is_the_subcommands_set() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("hostile"), dir.path().join("someones"));
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("print runs")).unwrap();
        let out = dir.path().join("out.pdf");
        let args = ["--out", out.to_str().unwrap(), root.to_str().unwrap()].map(String::from);
        assert!(super::try_run(&args).is_err(), "the set has no print runs");
        let written = card::project::atomic_write(&root.join("print runs/default.toml"), "name = \"x\"\n");
        assert!(written.is_err(), "written through the link");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    }
}
