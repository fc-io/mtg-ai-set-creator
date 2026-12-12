//! `mtg-ai-set-creator import-mse` and `export-mse`: Magic Set Editor sets
//! in and out without a window (`docs/mse.md`), as File ▸ Import ▸ and
//! File ▸ Export ▸ Magic Set Editor Set do.
//!
//! - `import-mse <file.mse-set> <set-dir> [--conflict skip|rename|overwrite]
//!   [--no-art]`: the cards into the set at `set-dir`, a new set (with the
//!   default template, as `init` makes) if it has no `set.toml`; prints
//!   the report;
//! - `export-mse <set-dir> <file.mse-set> [--stylesheet <name>] [--no-art]`:
//!   the set as a `.mse-set` (the stylesheet: the set's from an import,
//!   else `m15`).

use std::path::PathBuf;

use anyhow::{anyhow, bail};
use mse::{Conflict, ExportOptions, ImportOptions};

use crate::mse_dialog::{Line, report_lines};

pub const IMPORT_USAGE: &str = "import-mse <file.mse-set> <set-dir> [--conflict skip|rename|overwrite] [--no-art]";
pub const EXPORT_USAGE: &str = "export-mse <set-dir> <file.mse-set> [--stylesheet NAME] [--no-art]";

/// Runs `import-mse` with the arguments after it, and exits on failure.
pub fn run_import(args: &[String]) {
    if let Err(err) = try_import(args) {
        eprintln!("import-mse: {err:#}");
        std::process::exit(1);
    }
}

/// Runs `export-mse` with the arguments after it, and exits on failure.
pub fn run_export(args: &[String]) {
    if let Err(err) = try_export(args) {
        eprintln!("export-mse: {err:#}");
        std::process::exit(1);
    }
}

/// Takes `--name value` out of `args`.
fn take_flag(args: &mut Vec<String>, name: &str) -> anyhow::Result<Option<String>> {
    let Some(at) = args.iter().position(|arg| arg == name) else { return Ok(None) };
    let value = args.get(at + 1).cloned().ok_or_else(|| anyhow!("{name} takes a value"))?;
    args.drain(at..at + 2);
    Ok(Some(value))
}

/// Takes the switch `name` out of `args`; whether it was there.
fn take_switch(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|arg| arg != name);
    args.len() != before
}

fn try_import(args: &[String]) -> anyhow::Result<()> {
    let mut args = args.to_vec();
    let conflict = match take_flag(&mut args, "--conflict")? {
        Some(text) => Conflict::parse(&text).ok_or_else(|| anyhow!("--conflict is skip, rename or overwrite"))?,
        None => Conflict::Skip,
    };
    let art = !take_switch(&mut args, "--no-art");
    let [file, root] = args.as_slice() else { bail!("usage: mtg-ai-set-creator {IMPORT_USAGE}") };
    let root = PathBuf::from(root);
    crate::set_lock::warn_if_open(&root);
    let report = mse::import(&PathBuf::from(file), &root, ImportOptions { conflict, art })?;
    if report.new_set {
        crate::project::init(&root, None, None)?;
        println!("{}: new set “{}”", root.display(), report.set_name);
    }
    println!("{}", report.summary());
    for line in report_lines(&report) {
        match line {
            Line::Heading(text) => println!("{text}:"),
            Line::Item(text) | Line::Warning(text) => println!("  {text}"),
        }
    }
    Ok(())
}

fn try_export(args: &[String]) -> anyhow::Result<()> {
    let mut args = args.to_vec();
    let stylesheet = take_flag(&mut args, "--stylesheet")?;
    let art = !take_switch(&mut args, "--no-art");
    let [root, out] = args.as_slice() else { bail!("usage: mtg-ai-set-creator {EXPORT_USAGE}") };
    let root = PathBuf::from(root);
    let set = card::project::load_set(&root)?;
    let options = ExportOptions { stylesheet: stylesheet.unwrap_or_else(|| mse::default_stylesheet(&set)), art };
    let report = mse::export(&root, &PathBuf::from(out), &options)?;
    for (file, err) in &report.skipped {
        eprintln!("skipped {}: {err}", file.display());
    }
    for warning in &report.warnings {
        eprintln!("{warning}");
    }
    println!("{}: {}", report.path.display(), report.summary());
    Ok(())
}
