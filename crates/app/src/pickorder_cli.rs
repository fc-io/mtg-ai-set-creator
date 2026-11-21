//! `mtg-ai-set-creator pickorder <set-dir> --limited|--default [--dry-run]`:
//! rewrites the set's `pickorder.toml` list as the Pick Order tab's
//! "Limited default" or "Reset to default" buttons do, keeping comments
//! and the other tables; `--limited` also sets `[print] order = "sheets"`
//! with a new seed, `--default` sets `order = "pick"`. Without `--limited`/`--default` it prints what
//! the file holds.

use std::path::PathBuf;

use card::pickorder::{self, PickOrder, PrintOrder, limited};

pub const USAGE: &str = "pickorder <set-dir> [--limited | --default] [--dry-run]";

/// Runs the subcommand with the arguments after `pickorder`, and exits on
/// failure.
pub fn run(args: &[String]) {
    if let Err(err) = try_run(args) {
        eprintln!("pickorder: {err:#}");
        std::process::exit(1);
    }
}

#[derive(PartialEq)]
enum Mode {
    Show,
    Limited,
    Default,
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let usage = || anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}");
    let (mut root, mut mode, mut dry_run) = (None, Mode::Show, false);
    for arg in args {
        match arg.as_str() {
            "--limited" if mode == Mode::Show => mode = Mode::Limited,
            "--default" if mode == Mode::Show => mode = Mode::Default,
            "--limited" | "--default" => anyhow::bail!("--limited and --default don't go together"),
            "--dry-run" => dry_run = true,
            flag if flag.starts_with("--") => return Err(usage().context(format!("unknown flag {flag}"))),
            path if root.is_none() => root = Some(PathBuf::from(path)),
            _ => return Err(usage()),
        }
    }
    let root = root.ok_or_else(usage)?;
    let path = pickorder::path(&root);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            PickOrder::default_for(&pickorder::card_names(&root)).to_toml()
        }
        Err(err) => return Err(err.into()),
    };
    let (new, line) = match mode {
        Mode::Show => {
            let (order, warnings) = PickOrder::parse(&text).map_err(|err| anyhow::anyhow!(err))?;
            let print = order.print.clone();
            let summary = limited::LimitedSummary::new(order.limited, order.entries);
            println!("{}: {}", path.display(), summary.line());
            match print.order {
                PrintOrder::Pick => println!("printed in the pick order"),
                PrintOrder::Sheets => println!("printed in print sheets, seed {}", print.seed),
            }
            for warning in warnings {
                println!("warning: {warning}");
            }
            return Ok(());
        }
        Mode::Limited => {
            let summary = limited::plan(&text, &limited::read_cards(&root)).map_err(|err| anyhow::anyhow!(err))?;
            let seed = pickorder::sheets::fresh_seed();
            let line =
                format!("limited default ({}): {}; print sheets, seed {seed}", summary.counts.label(), summary.line());
            let new = limited::apply(&text, &summary)
                .and_then(|text| pickorder::set_print_order(&text, PrintOrder::Sheets, Some(seed)))
                .map_err(|err| anyhow::anyhow!(err))?;
            (new, line)
        }
        Mode::Default => {
            let entries = PickOrder::default_for(&pickorder::card_names(&root)).entries;
            let summary = limited::LimitedSummary::new(Default::default(), entries.clone());
            let new = pickorder::edit(&text, |list| *list = entries)
                .and_then(|text| pickorder::set_print_order(&text, PrintOrder::Pick, None))
                .map_err(|err| anyhow::anyhow!(err))?;
            (new, format!("default (4× by name): {}", summary.line()))
        }
    };
    println!("{line}");
    if dry_run {
        print!("{new}");
    } else {
        card::project::atomic_write(&path, &new)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
