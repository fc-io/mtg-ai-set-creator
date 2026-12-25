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

use crate::cli_args::Args;
use crate::mse_dialog::{Line, report_lines};

pub const IMPORT_USAGE: &str = "import-mse <file.mse-set> <set-dir> [--conflict skip|rename|overwrite] [--no-art]";
pub const EXPORT_USAGE: &str = "export-mse <set-dir> <file.mse-set> [--stylesheet NAME] [--no-art]";

/// Runs `import-mse` with the arguments after it, and exits on failure.
pub fn run_import(args: &[String]) {
    crate::cli_args::exit_on_error("import-mse", try_import(args));
}

/// Runs `export-mse` with the arguments after it, and exits on failure.
pub fn run_export(args: &[String]) {
    crate::cli_args::exit_on_error("export-mse", try_export(args));
}

fn try_import(args: &[String]) -> anyhow::Result<()> {
    let mut args = Args::new(args);
    let conflict = match args.value("--conflict")? {
        Some(text) => Conflict::parse(&text).ok_or_else(|| anyhow!("--conflict is skip, rename or overwrite"))?,
        None => Conflict::Skip,
    };
    let art = !args.switch("--no-art");
    let words = args.positional()?;
    let [file, root] = words.as_slice() else { bail!("usage: mtg-ai-set-creator {IMPORT_USAGE}") };
    let root = crate::cli_args::set_dir(root);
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
    let mut args = Args::new(args);
    let stylesheet = args.value("--stylesheet")?;
    let art = !args.switch("--no-art");
    let words = args.positional()?;
    let [root, out] = words.as_slice() else { bail!("usage: mtg-ai-set-creator {EXPORT_USAGE}") };
    let root = crate::cli_args::set_dir(root);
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

#[cfg(test)]
mod tests {
    use super::{try_export, try_import};

    fn err(run: fn(&[String]) -> anyhow::Result<()>, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        format!("{:#}", run(&args).unwrap_err())
    }

    #[test]
    fn bad_arguments_say_what_is_wrong() {
        assert_eq!(err(try_import, &["a.mse-set", "set", "--conflict"]), "--conflict takes a value");
        assert_eq!(err(try_import, &["--conflict", "maybe", "a", "b"]), "--conflict is skip, rename or overwrite");
        assert!(err(try_import, &["a.mse-set"]).starts_with("usage: mtg-ai-set-creator import-mse"));
        assert_eq!(err(try_import, &["a.mse-set", "set", "--bogus"]), "unknown flag --bogus");
        assert_eq!(err(try_export, &["set", "out.mse-set", "--stylesheet"]), "--stylesheet takes a value");
        assert!(err(try_export, &["set"]).starts_with("usage: mtg-ai-set-creator export-mse"));
    }
}
