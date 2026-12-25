//! `mtg-ai-set-creator runs <set-dir> …` and `boosters <set-dir> …`: print
//! runs and booster files without a window (`docs/print-runs.md`).
//!
//! - `runs list | new <name> --template <t> [--sheets n] [--seed n] |
//!   generate [<run>] [--reshuffle] [--dry-run] | check [<run>] | migrate`;
//! - `boosters list | new <name> --kind <kind> [--boosters n | --fill]
//!   [--players n --per-player n] [--seed n] | generate [<file>]
//!   [--reshuffle] [--dry-run] | check [<file>] | size [<file>] <n>`.
//!
//! `check` exits 1 when the file isn't generated, is out of date, was
//! collated from a run changed since, or has missing cards.

use std::path::{Path, PathBuf};

use card::print_run::{self, Folder, Kind, Run, Template, edit};

use crate::cli_args::Args;

pub const RUNS_USAGE: &str = "runs <set-dir> list | new <name> --template <template> [--sheets n] [--seed n] | generate [<run>] [--reshuffle] [--dry-run] | check [<run>] | migrate";
pub const BOOSTERS_USAGE: &str = "boosters <set-dir> list | new <name> --kind <kind> [--boosters n | --fill] [--players n --per-player n] [--seed n] | generate [<file>] [--reshuffle] [--dry-run] | check [<file>] | size [<file>] <n>";

/// Runs `runs` (`folder` Runs) or `boosters` with the arguments after it,
/// and exits on failure (or, for `check`, on a blocking warning).
pub fn run(folder: Folder, args: &[String]) {
    let name = if folder == Folder::Runs { "runs" } else { "boosters" };
    match try_run(folder, args) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(err) => crate::cli_args::exit_on_error(name, Err(err)),
    }
}

fn usage(folder: Folder) -> anyhow::Error {
    anyhow::anyhow!("usage: mtg-ai-set-creator {}", if folder == Folder::Runs { RUNS_USAGE } else { BOOSTERS_USAGE })
}

fn number(args: &mut Args, name: &str, max: u32) -> anyhow::Result<Option<u32>> {
    args.number(name, 1..=max, || format!("{name} takes a number from 1 to {max}"))
}

/// The first positional argument, if any; no others, nor unknown flags.
fn at_most_one(args: Args, folder: Folder) -> anyhow::Result<Option<String>> {
    let mut words = args.positional()?;
    if words.len() > 1 {
        return Err(usage(folder));
    }
    Ok(words.pop())
}

/// Whether all went well (for `check`: nothing blocks printing).
fn try_run(folder: Folder, args: &[String]) -> anyhow::Result<bool> {
    let root = crate::cli_args::set_dir(args.first().ok_or_else(|| usage(folder))?);
    let rest = &args[1.min(args.len())..];
    let more = &rest[1.min(rest.len())..];
    // The app may have the set open: say so before changing its files.
    let writes = match rest.first().map(String::as_str) {
        Some("new" | "size" | "migrate") => true,
        Some("generate") => !more.iter().any(|arg| arg == "--dry-run"),
        _ => false,
    };
    if writes {
        crate::set_lock::warn_if_open(&root);
    }
    match rest.first().map(String::as_str) {
        Some("list") => list(&root, folder),
        Some("new") if folder == Folder::Runs => new_run(&root, more),
        Some("new") => new_boosters(&root, more),
        Some("generate") => generate(&root, folder, more),
        Some("check") => check(&root, folder, at_most_one(Args::new(more), folder)?.as_deref()),
        Some("size") if folder == Folder::Boosters => size(&root, more),
        Some("migrate") if folder == Folder::Runs => migrate(&root),
        _ => Err(usage(folder)),
    }
}

/// The print files `name` (a stem, without `.toml`) names among
/// `folders`: the first with that stem (`events/draft` in a subfolder),
/// else every file of that plain name in a subfolder.
pub fn named(root: &Path, folders: &[Folder], name: &str) -> Vec<(Folder, String)> {
    if let Some(&folder) = folders.iter().find(|&&folder| print_run::path(root, folder, name).is_file()) {
        return vec![(folder, name.to_string())];
    }
    folders
        .iter()
        .flat_map(|&folder| {
            let stems = print_run::stems(root, folder).into_iter();
            stems.filter(|stem| stem.rsplit('/').next() == Some(name)).map(move |stem| (folder, stem))
        })
        .collect()
}

/// The file named `name` in `folder` (its stem, `events/draft` in a
/// subfolder, or a plain name only one file has), or the only one: its
/// stem.
pub fn pick(root: &Path, folder: Folder, name: Option<&str>) -> anyhow::Result<String> {
    let stems = print_run::stems(root, folder);
    let dir = folder.name();
    match name {
        Some(name) => {
            let name = name.trim_end_matches(".toml");
            let name = name.strip_prefix(&format!("{dir}/")).unwrap_or(name);
            match named(root, &[folder], name).as_slice() {
                [(_, stem)] => Ok(stem.clone()),
                _ => anyhow::bail!(
                    "no {dir}/{name}.toml (there: {})",
                    if stems.is_empty() { "none".into() } else { stems.join(", ") }
                ),
            }
        }
        None => match stems.as_slice() {
            [only] => Ok(only.clone()),
            [] => anyhow::bail!("the set has no {dir}/ files yet"),
            stems => anyhow::bail!("{dir}/ has {} files; say which: {}", stems.len(), stems.join(", ")),
        },
    }
}

fn read(root: &Path, folder: Folder, stem: &str) -> anyhow::Result<(PathBuf, String, Run, Vec<print_run::Problem>)> {
    let path = print_run::path(root, folder, stem);
    let text = std::fs::read_to_string(&path)?;
    let (run, problems) = Run::parse(&text).map_err(|err| anyhow::anyhow!("{}/{stem}.toml: {err}", folder.name()))?;
    Ok((path, text, run, problems))
}

fn list(root: &Path, folder: Folder) -> anyhow::Result<bool> {
    let stems = print_run::stems(root, folder);
    if stems.is_empty() {
        match folder {
            Folder::Runs => println!(
                "No print runs. Make one: mtg-ai-set-creator runs {} new <name> --template rare-mythic",
                root.display()
            ),
            Folder::Boosters => println!(
                "No booster files. Make one: mtg-ai-set-creator boosters {} new <name> --kind draft-booster",
                root.display()
            ),
        }
    }
    let art = card::art_match::ArtFolders::new(root);
    let cards = print_run::generate::set_cards_in(&art);
    for stem in stems {
        let (path, text, run, problems) = read(root, folder, &stem)?;
        let pages = print::plan_text_with(&art, &cards, &path, &text, None).map(|plan| plan.pages()).unwrap_or(0);
        let warnings = print_run::check(&run, &problems, &cards, &print::runs_of(root, &run, &cards));
        let state = match &run.generated {
            None => " · not generated",
            Some(_) if warnings.iter().any(|w| matches!(w, print_run::Warning::RunChanged { .. })) => {
                " · a run changed since"
            }
            Some(_) if run.out_of_date() => " · out of date",
            Some(g) if g.edited => " · edited",
            _ => "",
        };
        let copies = run.generated.as_ref().map_or(0, |g| g.copies());
        println!(
            "{stem}: {} · {copies} cards · {pages} page{}{state}",
            print::describe(&run),
            if pages == 1 { "" } else { "s" }
        );
    }
    Ok(true)
}

fn seed(args: &mut Args) -> anyhow::Result<u64> {
    let whole = || anyhow::anyhow!("--seed takes a whole number");
    match args.value("--seed").map_err(|_| whole())? {
        Some(seed) => seed.parse::<u64>().map_err(|_| whole()),
        None => Ok(print_run::sheets::fresh_seed()),
    }
}

fn new_run(root: &Path, args: &[String]) -> anyhow::Result<bool> {
    let mut args = Args::new(args);
    let template = args
        .value("--template")?
        .map(|t| Template::parse(&t).ok_or_else(|| anyhow::anyhow!("--template is one of {}", Template::keys())))
        .transpose()?;
    let sheets = number(&mut args, "--sheets", print_run::MAX_SHEETS)?.unwrap_or(1);
    let seed = seed(&mut args)?;
    let name = at_most_one(args, Folder::Runs)?.ok_or_else(|| usage(Folder::Runs))?;
    let template = template.ok_or_else(|| anyhow::anyhow!("say which template: --template {}", Template::keys()))?;
    let text = print_run::templates::run_text(&name, template, seed, sheets, &Default::default());
    let stem = print_run::free_stem(root, Folder::Runs, &name);
    let path = print_run::run_path(root, &stem);
    card::links::create_dir_all(&print_run::dir(root, Folder::Runs))?;
    card::project::atomic_write(&path, &text)?;
    for note in print_run::generate::generate_file(root, &path)? {
        eprintln!("note: {note}");
    }
    println!("Wrote {}", path.display());
    check(root, Folder::Runs, Some(&stem))
}

fn new_boosters(root: &Path, args: &[String]) -> anyhow::Result<bool> {
    let mut args = Args::new(args);
    let kinds = || Kind::BOOSTERS.iter().map(|k| k.key()).collect::<Vec<_>>().join(", ");
    let kind = args
        .value("--kind")?
        .map(|k| {
            Kind::parse(&k).filter(|k| k.boosters()).ok_or_else(|| anyhow::anyhow!("--kind is one of {}", kinds()))
        })
        .transpose()?;
    let fill = args.switch("--fill");
    let count = number(&mut args, "--boosters", print_run::MAX_BOOSTERS)?;
    let players = number(&mut args, "--players", print_run::copy_line::MAX_COUNT)?;
    let each = number(&mut args, "--per-player", print_run::copy_line::MAX_COUNT)?;
    let seed = seed(&mut args)?;
    let name = at_most_one(args, Folder::Boosters)?.ok_or_else(|| usage(Folder::Boosters))?;
    let kind = kind.ok_or_else(|| anyhow::anyhow!("say which kind: --kind {}", kinds()))?;
    if fill && count.is_some() {
        anyhow::bail!("--boosters or --fill, not both");
    }
    let count = if fill { None } else { Some(count.unwrap_or(print_run::DEFAULT_BOOSTERS)) };
    let mut text = print_run::templates::booster_text(&name, kind, seed, count, &[], &Default::default());
    if players.is_some() || each.is_some() {
        text = edit::set_value(&text, &["sealed", "players"], edit::int(players.unwrap_or(8)))
            .map_err(anyhow::Error::msg)?;
        text = edit::set_value(&text, &["sealed", "boosters"], edit::int(each.unwrap_or(6)))
            .map_err(anyhow::Error::msg)?;
    }
    let stem = print_run::free_stem(root, Folder::Boosters, &name);
    let path = print_run::path(root, Folder::Boosters, &stem);
    card::links::create_dir_all(&print_run::dir(root, Folder::Boosters))?;
    card::project::atomic_write(&path, &text)?;
    println!(
        "Wrote {} (no print runs feed it yet: `boosters {} size {stem} <n>` makes them)",
        path.display(),
        root.display()
    );
    Ok(true)
}

fn generate(root: &Path, folder: Folder, args: &[String]) -> anyhow::Result<bool> {
    let mut args = Args::new(args);
    let (reshuffle, dry_run) = (args.switch("--reshuffle"), args.switch("--dry-run"));
    let stem = pick(root, folder, at_most_one(args, folder)?.as_deref())?;
    let (path, mut text, _, _) = read(root, folder, &stem)?;
    if reshuffle {
        let seed = print_run::sheets::fresh_seed();
        text = edit::set_value(&text, &["seed"], edit::int(seed as i64)).map_err(anyhow::Error::msg)?;
        eprintln!("seed {seed}");
    }
    let (text, notes) = print_run::generate::generate_text(root, &text).map_err(anyhow::Error::msg)?;
    for note in notes {
        eprintln!("note: {note}");
    }
    if dry_run {
        print!("{text}");
        return Ok(true);
    }
    card::project::atomic_write(&path, &text)?;
    println!("Generated {}/{stem}.toml", folder.name());
    check(root, folder, Some(&stem))
}

fn check(root: &Path, folder: Folder, name: Option<&str>) -> anyhow::Result<bool> {
    let stem = pick(root, folder, name)?;
    let (path, text, run, problems) = read(root, folder, &stem)?;
    let art = card::art_match::ArtFolders::new(root);
    let cards = print_run::generate::set_cards_in(&art);
    let warnings = print_run::check(&run, &problems, &cards, &print::runs_of(root, &run, &cards));
    let plan = print::plan_text_with(&art, &cards, &path, &text, None)?;
    let totals = print::places::Totals::of(&plan.places(), plan.duplex());
    println!("{stem}: {} · {}", print::describe(&run), totals.line());
    for warning in &warnings {
        println!("  {} {warning}", if warning.blocks() { "✗" } else { "•" });
    }
    if folder == Folder::Runs {
        let used = print_run::content::used_by(root, &stem);
        if used.is_empty() {
            println!("  used by no booster file");
        } else {
            let names: Vec<String> = used.iter().map(|(s, _)| format!("boosters/{s}.toml")).collect();
            println!("  used by {}", names.join(", "));
        }
    }
    Ok(!warnings.iter().any(print_run::Warning::blocks))
}

fn size(root: &Path, args: &[String]) -> anyhow::Result<bool> {
    let words = Args::new(args).positional()?;
    let (name, n) = match words.as_slice() {
        [n] => (None, n.as_str()),
        [name, n] => (Some(name.as_str()), n.as_str()),
        _ => return Err(usage(Folder::Boosters)),
    };
    let n: u32 = n
        .parse()
        .ok()
        .filter(|n| (1..=print_run::MAX_BOOSTERS).contains(n))
        .ok_or_else(|| anyhow::anyhow!("size takes a number of boosters from 1 to 999"))?;
    let stem = pick(root, Folder::Boosters, name)?;
    let (path, text, _, _) = read(root, Folder::Boosters, &stem)?;
    let cards = print_run::generate::set_cards(root);
    let sized = print_run::sizing::size(root, &text, n, &cards).map_err(anyhow::Error::msg)?;
    card::links::create_dir_all(&print_run::dir(root, Folder::Runs))?;
    for (run, run_text) in &sized.runs {
        card::project::atomic_write(run, run_text)?;
    }
    card::project::atomic_write(&path, &sized.boosters)?;
    println!("Sized for {n} boosters:");
    for r in &sized.sizing.runs {
        let made = if r.new.is_some() { " (new)" } else { "" };
        let cut = if r.total > 0 { format!(", stopping at {}", r.total) } else { String::new() };
        println!(
            "  {}/{}.toml{made}: {} copies = {} sheet{} of {}{cut}",
            print_run::RUNS_DIR,
            r.stem,
            r.need,
            r.sheets,
            if r.sheets == 1 { "" } else { "s" },
            r.per_sheet
        );
    }
    for note in &sized.notes {
        eprintln!("note: {note}");
    }
    check(root, Folder::Boosters, Some(&stem))
}

fn migrate(root: &Path) -> anyhow::Result<bool> {
    let mut did = false;
    if let Some(migrated) = print_run::migrate::migrate(root)? {
        println!("Wrote {} (pickorder.toml is in the archive)", migrated.run.display());
        did = true;
    }
    if let Some(migrated) = print_run::layout_migrate::migrate(root)? {
        for path in &migrated.written {
            println!("Wrote {}", path.display());
        }
        println!("Archived {}", migrated.archived.join(", "));
        for note in &migrated.notes {
            eprintln!("note: {note}");
        }
        did = true;
    }
    if !did {
        println!("Nothing to migrate: no pickorder.toml or print/ folder");
    }
    Ok(true)
}

#[cfg(test)]
#[path = "runs_cli_tests.rs"]
mod tests;
