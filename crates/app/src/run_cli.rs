//! `mtg-ai-set-creator run <set-dir> list | new | generate | check |
//! migrate`: print runs without a window (`docs/print-runs.md`).
//!
//! - `list`: each run, its kind, boosters or copies, pages and whether it
//!   is out of date;
//! - `new <name> --kind <kind> [--boosters n] [--players n] [--seed n]`:
//!   writes `print/<name>.toml` and generates it;
//! - `generate <run> [--reshuffle] [--dry-run]`: makes the generated print
//!   afresh (a new seed first with `--reshuffle`; `--dry-run` prints the
//!   result instead of writing it);
//! - `check <run>`: totals and warnings; exits 1 when it is out of date, not
//!   generated or has missing cards;
//! - `migrate`: moves `pickorder.toml` to `print/default.toml`, as opening
//!   the set in the app does.

use std::path::{Path, PathBuf};

use card::print_run::{self, Kind, Run, edit};

use crate::print_cli::pick_run;

pub const USAGE: &str = "run <set-dir> list | new <name> --kind <kind> [--boosters n] [--players n] [--seed n] | generate <run> [--reshuffle] [--dry-run] | check <run> | migrate";

/// Runs the subcommand with the arguments after `run`, and exits on
/// failure (or, for `check`, on a blocking warning).
pub fn run(args: &[String]) {
    match try_run(args) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(err) => {
            eprintln!("run: {err:#}");
            std::process::exit(1);
        }
    }
}

fn usage() -> anyhow::Error {
    anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}")
}

/// The value after `flag` in `args`.
fn flag<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|arg| arg == flag).and_then(|ix| args.get(ix + 1)).map(String::as_str)
}

fn number(args: &[String], name: &str, max: u32) -> anyhow::Result<Option<u32>> {
    match flag(args, name) {
        None => Ok(None),
        Some(value) => match value.parse::<u32>() {
            Ok(n) if (1..=max).contains(&n) => Ok(Some(n)),
            _ => anyhow::bail!("{name} takes a number from 1 to {max}"),
        },
    }
}

/// Whether all went well (for `check`: nothing blocks printing).
fn try_run(args: &[String]) -> anyhow::Result<bool> {
    let root = PathBuf::from(args.first().ok_or_else(usage)?);
    let rest = &args[1.min(args.len())..];
    match rest.first().map(String::as_str) {
        Some("list") => list(&root),
        Some("new") => new(&root, &rest[1..]),
        Some("generate") => generate(&root, &rest[1..]),
        Some("check") => check(&root, rest.get(1).map(String::as_str)),
        Some("migrate") => match print_run::migrate::migrate(&root)? {
            Some(migrated) => {
                println!("Wrote {} (pickorder.toml is in the archive)", migrated.run.display());
                Ok(true)
            }
            None => {
                println!("Nothing to migrate: no pickorder.toml, or print/ exists");
                Ok(true)
            }
        },
        _ => Err(usage()),
    }
}

fn read(root: &Path, stem: &str) -> anyhow::Result<(String, Run, Vec<print_run::Problem>)> {
    let text = std::fs::read_to_string(print_run::path(root, stem))?;
    let (run, problems) = Run::parse(&text).map_err(|err| anyhow::anyhow!("print/{stem}.toml: {err}"))?;
    Ok((text, run, problems))
}

fn list(root: &Path) -> anyhow::Result<bool> {
    let runs = print_run::runs(root);
    if runs.is_empty() {
        println!("No print runs. Make one: mtg-ai-set-creator run {} new <name> --kind play-booster", root.display());
    }
    for stem in runs {
        let (text, run, _) = read(root, &stem)?;
        let pages = print::plan_text(root, &stem, &text, None).map(|plan| plan.pages()).unwrap_or(0);
        let state = match (&run.generated, run.out_of_date()) {
            (None, _) => " · not generated",
            (Some(_), true) => " · out of date",
            (Some(g), false) if g.edited => " · edited",
            _ => "",
        };
        println!("{stem}: {} · {pages} page{}{state}", print::describe(&run), if pages == 1 { "" } else { "s" });
    }
    Ok(true)
}

fn new(root: &Path, args: &[String]) -> anyhow::Result<bool> {
    let name = args.first().filter(|name| !name.starts_with("--")).ok_or_else(usage)?;
    let kind = flag(args, "--kind")
        .map(|kind| Kind::parse(kind).ok_or_else(|| anyhow::anyhow!("--kind is one of {}", kinds())))
        .transpose()?
        .ok_or_else(|| anyhow::anyhow!("say which kind: --kind {}", kinds()))?;
    let boosters = number(args, "--boosters", print_run::MAX_BOOSTERS)?.unwrap_or(print_run::DEFAULT_BOOSTERS);
    let seed = match flag(args, "--seed") {
        Some(seed) => seed.parse::<u64>().map_err(|_| anyhow::anyhow!("--seed takes a whole number"))?,
        None => print_run::sheets::fresh_seed(),
    };
    let mut text = edit::new_run_text(name, kind, seed, boosters, &Default::default());
    if let Some(players) = number(args, "--players", print_run::copy_line::MAX_COUNT)? {
        if kind != Kind::Sealed {
            anyhow::bail!("--players is for --kind sealed");
        }
        text = edit::set_value(&text, &["sealed", "players"], edit::int(players)).map_err(anyhow::Error::msg)?;
    }
    let stem = print_run::free_stem(root, name);
    let path = print_run::path(root, &stem);
    std::fs::create_dir_all(print_run::dir(root))?;
    card::project::atomic_write(&path, &text)?;
    for note in print_run::generate::generate_file(root, &path)? {
        eprintln!("note: {note}");
    }
    println!("Wrote {}", path.display());
    check(root, Some(&stem))
}

fn kinds() -> String {
    Kind::ALL.iter().map(|k| k.key()).collect::<Vec<_>>().join(", ")
}

fn generate(root: &Path, args: &[String]) -> anyhow::Result<bool> {
    let stem = pick_run(root, args.first().filter(|arg| !arg.starts_with("--")).map(String::as_str))?;
    let (mut text, _, _) = read(root, &stem)?;
    if args.iter().any(|arg| arg == "--reshuffle") {
        let seed = print_run::sheets::fresh_seed();
        text = edit::set_value(&text, &["seed"], edit::int(seed as i64)).map_err(anyhow::Error::msg)?;
        eprintln!("seed {seed}");
    }
    let (text, notes) = print_run::generate::generate_text(root, &text).map_err(anyhow::Error::msg)?;
    for note in notes {
        eprintln!("note: {note}");
    }
    if args.iter().any(|arg| arg == "--dry-run") {
        print!("{text}");
        return Ok(true);
    }
    card::project::atomic_write(&print_run::path(root, &stem), &text)?;
    println!("Generated print/{stem}.toml");
    check(root, Some(&stem))
}

fn check(root: &Path, run: Option<&str>) -> anyhow::Result<bool> {
    let stem = pick_run(root, run)?;
    let (text, run, problems) = read(root, &stem)?;
    let cards = print_run::generate::set_cards(root);
    let warnings = print_run::check(&run, &problems, &cards);
    let plan = print::plan_text(root, &stem, &text, None)?;
    let totals = print::places::Totals::of(&plan.places(), plan.duplex());
    println!("{stem}: {} · {}", print::describe(&run), totals.line());
    for warning in &warnings {
        println!("  {} {warning}", if warning.blocks() { "✗" } else { "•" });
    }
    Ok(!warnings.iter().any(print_run::Warning::blocks))
}
