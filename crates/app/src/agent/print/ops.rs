//! Each print action on the desk, through `card::print_run`: new files
//! from the same templates as New Print Run… and New Boosters…, recipe
//! edits as the configuration page writes them, sizing as Size runs,
//! generation as Generate, and the warnings strip's checks.

use std::collections::BTreeSet;

use anyhow::{anyhow, bail};
use card::print_run::{self, Folder, Kind, Run, edit, sizing, templates};
use serde_json::{Map, Value};

use super::summary::{self, plural};
use super::{Desk, Outcome, PrintChange, file_field, recipe, required_file, resolve, shown, stem_of};

fn seed(fields: &Map<String, Value>) -> u64 {
    fields.get("seed").and_then(Value::as_u64).unwrap_or_else(print_run::sheets::fresh_seed)
}

/// `create_print_run`: a run from a template (two for commons-split), its
/// recipe fields set, generated, as New Print Run… makes it.
pub fn create_run(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let template_name = fields.get("template").and_then(Value::as_str).unwrap_or("custom");
    let made = recipe::templates(template_name)?;
    let split = made.len() > 1;
    let given = fields.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
    if split && file_field(fields).is_some() {
        bail!("commons-split makes two runs, so it takes a name, not a file");
    }
    let mut rest = fields.clone();
    rest.remove("template");
    rest.remove("name");
    let mut change = PrintChange { title: String::new(), summary: Vec::new(), writes: Vec::new() };
    let mut names = Vec::new();
    let mut taken = BTreeSet::new();
    for (ix, template) in made.iter().enumerate() {
        let name = match (given, split) {
            (Some(name), true) => format!("{name} {}", ["A", "B"][ix.min(1)]),
            (Some(name), false) => name.to_string(),
            (None, _) => template.name().to_string(),
        };
        let stem = match file_field(fields) {
            Some(file) => {
                let stem = stem_of(file, Folder::Runs)?;
                if desk.exists(Folder::Runs, &stem) {
                    bail!("print runs/{stem}.toml already exists: change it with update_print_run");
                }
                stem
            }
            None => {
                let mut stem = desk.free_stem(Folder::Runs, &name);
                while taken.contains(&stem) {
                    stem = format!("{stem}-2");
                }
                stem
            }
        };
        taken.insert(stem.clone());
        let text = templates::run_text(&name, *template, seed(fields).wrapping_add(ix as u64), 1, &Default::default());
        let text = recipe::checked(recipe::run_fields(text, &rest, false)?, &format!("print runs/{stem}.toml"))?;
        let (text, notes) = desk.generate(&text).map_err(anyhow::Error::msg)?;
        let path = desk.path(Folder::Runs, &stem);
        let (run, _) = Run::parse(&text).map_err(anyhow::Error::msg)?;
        change.summary.push(format!("{}: {}", shown(&desk.root, &path), print::describe(&run)));
        change.summary.push(summary::generated_line("Generate", &desk.root, &path, &text));
        change.summary.extend(notes.into_iter().take(3).map(|note| format!("Note: {note}")));
        names.push(name);
        change.writes.push((path, Some(text)));
    }
    change.title = match names.as_slice() {
        [one] => format!("New print run: {one}"),
        many => format!("New print runs: {}", many.join(" + ")),
    };
    Ok(Outcome::Change(change))
}

/// `update_print_run` / `update_boosters`: the recipe fields changed; the
/// print isn't generated again (as on the configuration page).
pub fn update(desk: &Desk, fields: &Map<String, Value>, folder: Folder) -> anyhow::Result<Outcome> {
    let kind = if folder == Folder::Runs { "update_print_run" } else { "update_boosters" };
    let stem = stem_of(&required_file(fields, kind)?, folder)?;
    let old = desk.text(folder, &stem).ok_or_else(|| anyhow!("There is no {}/{stem}.toml", folder.name()))?;
    let what = format!("{}/{stem}.toml", folder.name());
    let new = match folder {
        Folder::Runs => recipe::run_fields(old.clone(), fields, true)?,
        Folder::Boosters => recipe::booster_fields(old.clone(), fields, desk)?,
    };
    let new = recipe::checked(new, &what)?;
    if new == old {
        return Ok(Outcome::Note(format!("{what}: nothing to change.")));
    }
    let (run, _) = Run::parse(&new).map_err(anyhow::Error::msg)?;
    let mut lines = summary::recipe_diff(&old, &new);
    if folder == Folder::Boosters {
        lines.insert(0, summary::boosters_line(&run));
        lines.extend(summary::sources_lines(&run));
    } else {
        lines.insert(0, print::describe(&run));
    }
    if run.out_of_date() {
        lines.push("Its print is now out of date until it is generated".into());
    }
    let title =
        format!("Change {}: {}", if folder == Folder::Runs { "print run" } else { "boosters" }, run.title(&stem));
    Ok(Outcome::Change(PrintChange { title, summary: lines, writes: vec![(desk.path(folder, &stem), Some(new))] }))
}

/// `delete_print_run`: the file goes to the archive (restorable).
pub fn delete(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let (folder, stem) = resolve(desk, &required_file(fields, "delete_print_run")?)?;
    let text = desk.text(folder, &stem).unwrap_or_default();
    let title = Run::parse(&text).map(|(run, _)| run.title(&stem)).unwrap_or_else(|_| stem.clone());
    let path = desk.path(folder, &stem);
    let mut lines = vec![format!("{} goes to the archive (File ▸ Archive… restores it)", shown(&desk.root, &path))];
    if folder == Folder::Runs {
        let users = desk.used_by(&stem);
        if !users.is_empty() {
            let users: Vec<String> = users.iter().map(|file| format!("boosters/{file}.toml")).collect();
            lines.push(format!("Used by {}: they then say the run is missing", users.join(", ")));
        }
    }
    let what = if folder == Folder::Runs { "print run" } else { "boosters" };
    Ok(Outcome::Change(PrintChange {
        title: format!("Delete {what}: {title}"),
        summary: lines,
        writes: vec![(path, None)],
    }))
}

/// `create_boosters`: a booster file as New Boosters… writes it (fed by
/// the set's runs whose templates match the slots, unless `sources` says),
/// with its recipe fields; not collated yet (size_runs or generate do).
pub fn create_boosters(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let type_name = fields.get("booster_type").or_else(|| fields.get("kind")).and_then(Value::as_str).unwrap_or("play");
    let kind = recipe::booster_type(type_name)?.map_or(Kind::PlayBooster, |(kind, _)| kind);
    let name = match fields.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_string(),
        None => format!("{}s", kind.label()),
    };
    let stem = match file_field(fields) {
        Some(file) => {
            let stem = stem_of(file, Folder::Boosters)?;
            if desk.exists(Folder::Boosters, &stem) {
                bail!("boosters/{stem}.toml already exists: change it with update_boosters");
            }
            stem
        }
        None => desk.free_stem(Folder::Boosters, &name),
    };
    let sources = templates::matching_sources(desk.stems(Folder::Runs).into_iter().filter_map(|stem| {
        let (run, _) = Run::parse(&desk.text(Folder::Runs, &stem)?).ok()?;
        Some((stem, run.recipe.template))
    }));
    let sources = if fields.contains_key("sources") { Vec::new() } else { sources };
    let count = match fields.get("count") {
        Some(Value::String(fill)) if fill.trim() == "fill" => None,
        _ => Some(print_run::DEFAULT_BOOSTERS),
    };
    let text = templates::booster_text(&name, kind, seed(fields), count, &sources, &Default::default());
    let mut rest = fields.clone();
    rest.remove("name");
    if !rest.contains_key("booster_type") && !rest.contains_key("kind") {
        rest.insert("booster_type".into(), Value::from(kind.key()));
    }
    let path = desk.path(Folder::Boosters, &stem);
    let text = recipe::checked(recipe::booster_fields(text, &rest, desk)?, &shown(&desk.root, &path))?;
    let (run, _) = Run::parse(&text).map_err(anyhow::Error::msg)?;
    let mut lines = vec![summary::boosters_line(&run)];
    lines.extend(summary::sources_lines(&run));
    lines.push(format!("{}: not generated yet", shown(&desk.root, &path)));
    Ok(Outcome::Change(PrintChange {
        title: format!("New boosters: {name}"),
        summary: lines,
        writes: vec![(path, Some(text))],
    }))
}

/// `size_runs`: Size runs for N, as the booster tab does it: the runs made
/// or changed and generated, the boosters collated from them.
pub fn size_runs(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let stem = stem_of(&required_file(fields, "size_runs")?, Folder::Boosters)?;
    let old = desk.text(Folder::Boosters, &stem).ok_or_else(|| anyhow!("There is no boosters/{stem}.toml"))?;
    let (file, _) = Run::parse(&old).map_err(anyhow::Error::msg)?;
    let n = match fields.get("n").or_else(|| fields.get("boosters")).and_then(Value::as_u64) {
        Some(n) => n as u32,
        None => file
            .recipe
            .booster_count()
            .ok_or_else(|| anyhow!("size_runs boosters/{stem}.toml: say n, the boosters to size for"))?,
    };
    if !(1..=print_run::MAX_BOOSTERS).contains(&n) {
        bail!("size_runs: n is 1 to {}", print_run::MAX_BOOSTERS);
    }
    let sized = sizing::size_with(&desk.root, &old, n, &desk.cards, desk.run_texts()).map_err(anyhow::Error::msg)?;
    let runs: Vec<String> = sized
        .sizing
        .runs
        .iter()
        .map(|r| format!("{} {}{}", r.stem, r.need, if r.new.is_some() { " (new)" } else { "" }))
        .collect();
    let path = desk.path(Folder::Boosters, &stem);
    let mut lines = vec![format!("Size runs for {n}: {}", runs.join(", "))];
    for r in &sized.sizing.runs {
        let cut = if r.total > 0 { format!(", stopping at {}", r.total) } else { String::new() };
        lines.push(format!("{}: {} sheet{} of {}{cut}", r.stem, r.sheets, plural(r.sheets), r.per_sheet));
    }
    lines.push(summary::generated_line("Collate", &desk.root, &path, &sized.boosters));
    let discards = summary::hand_edits(&old, &sized.boosters);
    if discards > 0 {
        lines.push(format!("⚠ will discard {discards} hand edit{}", plural(discards as u32)));
    }
    // Only runs whose text changes make other booster files stale.
    let changed: Vec<&str> = sized
        .runs
        .iter()
        .filter(|(path, text)| std::fs::read_to_string(path).ok().as_ref() != Some(text))
        .filter_map(|(path, _)| path.file_stem()?.to_str())
        .collect();
    let others: BTreeSet<String> =
        changed.iter().flat_map(|run| desk.used_by(run)).filter(|file| *file != stem).collect();
    if !others.is_empty() {
        let others: Vec<String> = others.iter().map(|file| format!("boosters/{file}.toml")).collect();
        lines.push(format!(
            "{} use{} these runs too: they'll say a run changed",
            others.join(", "),
            if others.len() == 1 { "s" } else { "" }
        ));
    }
    lines.extend(sized.notes.iter().take(3).map(|note| format!("Note: {note}")));
    let mut writes: Vec<_> = sized.runs.into_iter().map(|(path, text)| (path, Some(text))).collect();
    writes.push((path, Some(sized.boosters)));
    Ok(Outcome::Change(PrintChange {
        title: format!("Size runs for {n}: {}", file.title(&stem)),
        summary: lines,
        writes,
    }))
}

/// `generate`: Generate (or Regenerate) a run or booster file; with
/// `reshuffle`, a new seed first.
pub fn generate(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let (folder, stem) = resolve(desk, &required_file(fields, "generate")?)?;
    let old = desk.text(folder, &stem).unwrap_or_default();
    let mut text = old.clone();
    if fields.get("reshuffle").and_then(Value::as_bool) == Some(true) {
        let seed = print_run::sheets::fresh_seed();
        text = edit::set_value(&text, &["seed"], edit::int(seed as i64)).map_err(anyhow::Error::msg)?;
    }
    let (text, notes) = desk.generate(&text).map_err(anyhow::Error::msg)?;
    let path = desk.path(folder, &stem);
    if text == old {
        let made = desk.disk_text(folder, &stem).as_ref() != Some(&old);
        let state = if made { "generated by the changes above" } else { "already generated and up to date" };
        return Ok(Outcome::Note(format!("{} is {state}.", shown(&desk.root, &path))));
    }
    let (run, _) = Run::parse(&text).map_err(anyhow::Error::msg)?;
    let mut lines = vec![summary::generated_line("Generate", &desk.root, &path, &text)];
    let discards = summary::hand_edits(&old, &text);
    if discards > 0 {
        lines.push(format!("⚠ will discard {discards} hand edit{}", plural(discards as u32)));
    }
    if folder == Folder::Runs {
        let users = desk.used_by(&stem);
        if !users.is_empty() && Run::parse(&old).is_ok_and(|(r, _)| r.generated.is_some()) {
            let users: Vec<String> = users.iter().map(|file| format!("boosters/{file}.toml")).collect();
            lines.push(format!(
                "{} then say{} the run changed",
                users.join(", "),
                if users.len() == 1 { "s" } else { "" }
            ));
        }
    }
    lines.extend(notes.into_iter().take(3).map(|note| format!("Note: {note}")));
    let verb = if Run::parse(&old).is_ok_and(|(r, _)| r.generated.is_some()) { "Regenerate" } else { "Generate" };
    Ok(Outcome::Change(PrintChange {
        title: format!("{verb}: {}", run.title(&stem)),
        summary: lines,
        writes: vec![(path, Some(text))],
    }))
}

/// `check`: the file's warnings, as the warnings strip and `check` show
/// them, for the answer's text.
pub fn check(desk: &Desk, fields: &Map<String, Value>) -> anyhow::Result<Outcome> {
    let (folder, stem) = resolve(desk, &required_file(fields, "check")?)?;
    let text = desk.text(folder, &stem).unwrap_or_default();
    let changed = desk.text(folder, &stem) != desk.disk_text(folder, &stem) || desk_changed_runs(desk, &text);
    let warnings = desk.warnings(&text).map_err(anyhow::Error::msg)?;
    let file = format!("{}/{stem}.toml", folder.name());
    let when = if changed { " (once the changes above are accepted)" } else { "" };
    if warnings.is_empty() {
        return Ok(Outcome::Note(format!("Check {file}{when}: ✓ no warnings.")));
    }
    let mut out = format!("Check {file}{when}:");
    for warning in &warnings {
        out.push_str(&format!("\n- {} {warning}", if warning.blocks() { "✗" } else { "•" }));
    }
    Ok(Outcome::Note(out))
}

/// Whether a run the booster file `text` uses differs from the disk's.
fn desk_changed_runs(desk: &Desk, text: &str) -> bool {
    let Ok((run, _)) = Run::parse(text) else { return false };
    run.recipe.runs_used().iter().any(|stem| desk.text(Folder::Runs, stem) != desk.disk_text(Folder::Runs, stem))
}
