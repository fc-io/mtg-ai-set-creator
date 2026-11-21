//! `mtg-ai-set-creator pickorder <set-dir> --limited|--default|--packs n [--dry-run]`:
//! rewrites the set's `pickorder.toml` as the Pick Order tab's Defaults
//! menu does, keeping comments and the other tables: `--limited` writes
//! the limited default and sets `[print] order = "sheets"` with a new
//! seed, `--default` the 4×-by-name list with `order = "pick"`, `--packs`
//! `order = "packs"` with `n` packs and a new seed (the list stays). With
//! none of them it prints what the file holds.

use std::path::{Path, PathBuf};

use card::pickorder::{self, PickOrder, PrintOrder, PrintSettings, limited};

pub const USAGE: &str = "pickorder <set-dir> [--limited | --default | --packs n] [--dry-run]";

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
    Packs(u32),
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let usage = || anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}");
    let (mut root, mut mode, mut dry_run) = (None, Mode::Show, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--limited" if mode == Mode::Show => mode = Mode::Limited,
            "--default" if mode == Mode::Show => mode = Mode::Default,
            "--packs" if mode == Mode::Show => {
                let packs =
                    args.next().and_then(|n| n.parse().ok()).filter(|n| (1..=pickorder::packs::MAX_PACKS).contains(n));
                mode =
                    Mode::Packs(packs.ok_or_else(|| anyhow::anyhow!("--packs takes a number of packs from 1 to 999"))?);
            }
            "--limited" | "--default" | "--packs" => {
                anyhow::bail!("--limited, --default and --packs don't go together")
            }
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
            println!("{}: {}", path.display(), line(&root, &summary, &print));
            match print.order {
                PrintOrder::Pick => println!("printed in the pick order"),
                PrintOrder::Sheets => println!("printed in print sheets, seed {}", print.seed),
                PrintOrder::Packs => {
                    println!("printed as {} Play Booster packs, seed {} (counts ignored)", print.packs, print.seed)
                }
            }
            for warning in warnings {
                println!("warning: {warning}");
            }
            return Ok(());
        }
        Mode::Limited => {
            let summary = limited::plan(&text, &limited::read_cards(&root)).map_err(|err| anyhow::anyhow!(err))?;
            let seed = pickorder::sheets::fresh_seed();
            let print = PrintSettings { order: PrintOrder::Sheets, seed, ..current_print(&text) };
            let line = format!(
                "limited default ({}): {}; print sheets, seed {seed}",
                summary.counts.label(),
                line(&root, &summary, &print)
            );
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
            let print = PrintSettings { order: PrintOrder::Pick, ..current_print(&text) };
            (new, format!("default (4× by name): {}", line(&root, &summary, &print)))
        }
        Mode::Packs(packs) => {
            let (order, _) = PickOrder::parse(&text).map_err(|err| anyhow::anyhow!(err))?;
            let seed = pickorder::sheets::fresh_seed();
            let summary = limited::LimitedSummary::new(order.limited, order.entries);
            let print = PrintSettings { order: PrintOrder::Packs, seed, packs, ..current_print(&text) };
            let line = format!("Play Booster packs: {}; seed {seed}", line(&root, &summary, &print));
            let new = pickorder::set_print_run(&text, PrintOrder::Packs, Some(seed), Some(packs))
                .map_err(|err| anyhow::anyhow!(err))?;
            (new, line)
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

/// The file's `[print]` settings, or the defaults when it doesn't parse.
fn current_print(text: &str) -> PrintSettings {
    PickOrder::parse(text).map(|(order, _)| order.print).unwrap_or_default()
}

/// `10 cards (9 printed) · 23 copies · 3 pages`: the list, and what the
/// PDF prints from it with `print`, backs and all
/// ([`print::places::totals`], as the Pick Order tab counts).
fn line(root: &Path, summary: &limited::LimitedSummary, print: &PrintSettings) -> String {
    let totals = print::places::totals(root, &summary.entries, print);
    if print.order == PrintOrder::Packs {
        let s = if summary.cards == 1 { "" } else { "s" };
        return format!("{} card{s} in the pool (counts ignored) · {}", summary.cards, totals.line());
    }
    format!(
        "{} card{} ({} printed) · {}",
        summary.cards,
        if summary.cards == 1 { "" } else { "s" },
        summary.printed,
        totals.line()
    )
}
