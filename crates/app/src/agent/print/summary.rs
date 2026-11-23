//! The review list's lines for a print action: what a booster file
//! makes and from which runs, what sizing gives each run, what
//! generation prints, and the hand edits it would discard.

use std::path::Path;

use card::print_run::boosters::{self, Slot};
use card::print_run::{self, Run, collate};

/// `24 Draft Boosters of 15 (1 R/M, 3 U, 10 C, 1 land)`, sealed's grouping.
pub fn boosters_line(run: &Run) -> String {
    let recipe = &run.recipe;
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let parts: Vec<String> =
        boosters::slot_counts(&slots).into_iter().map(|(slot, n)| format!("{n} {}", short(slot))).collect();
    let count = match recipe.booster_count() {
        Some(n) => n.to_string(),
        None => "As many as the runs fill:".into(),
    };
    let mut line = format!("{count} {}s of {} ({})", recipe.kind.label(), slots.len(), parts.join(", "));
    if !recipe.booster.slots.is_empty() {
        line.push_str(", custom slots");
    }
    if recipe.booster.special_slot && recipe.booster.slots.is_empty() {
        line.push_str(", Time Spiral's special slot");
    }
    if let Some(sealed) = recipe.sealed {
        line.push_str(&format!(" · sealed: {} players × {}", sealed.players, sealed.boosters));
    }
    line
}

fn short(slot: Slot) -> &'static str {
    match slot {
        Slot::RareOrMythic => "R/M",
        Slot::Mythic => "M",
        Slot::Uncommon => "U",
        Slot::Common => "C",
        Slot::CommonOrGuest => "guest",
        Slot::Special => "special",
        Slot::Land => "land",
        Slot::Wildcard => "wildcard",
        Slot::FoilWildcard => "foil",
    }
}

/// `rare ← rare-sheet · common ← common-sheet-a + common-sheet-b`, and the
/// fixed slots with no runs yet.
pub fn sources_lines(run: &Run) -> Vec<String> {
    let recipe = &run.recipe;
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let mut fed = Vec::new();
    let mut unfed = Vec::new();
    for (slot, _) in boosters::slot_counts(&slots) {
        if slot.varies() {
            continue;
        }
        match collate::sources_for(recipe, slot) {
            runs if runs.is_empty() => unfed.push(slot.key()),
            runs => fed.push(format!("{} ← {}", slot.key(), runs.join(" + "))),
        }
    }
    let mut lines = Vec::new();
    if !fed.is_empty() {
        lines.push(fed.join(" · "));
    }
    if !unfed.is_empty() {
        lines.push(format!("No runs yet for {}: Size runs makes them", unfed.join(", ")));
    }
    let extras = &recipe.extras;
    if extras.basic_lands > 0 {
        let from = extras.lands_run.clone().unwrap_or_else(|| "the set's basics".into());
        lines.push(format!("Extras: {} basic land{} ← {from}", extras.basic_lands, plural(extras.basic_lands)));
    }
    if extras.proxies > 0 {
        let from = extras.proxy_run.clone().unwrap_or_else(|| "proxy_cards".into());
        lines.push(format!(
            "Extras: {} prox{} ← {from}",
            extras.proxies,
            if extras.proxies == 1 { "y" } else { "ies" }
        ));
    }
    lines
}

/// `Generate: 24 boosters, 360 cards, 40 pages` / `Generate: 72 cards, 8 pages`.
pub fn generated_line(verb: &str, root: &Path, path: &Path, text: &str) -> String {
    let Ok((run, _)) = Run::parse(text) else { return verb.to_string() };
    let copies = run.generated.as_ref().map_or(0, |g| g.copies());
    let pages = print::plan_text(root, path, text, None).map(|plan| plan.pages()).unwrap_or(0);
    let groups = match (run.recipe.kind.boosters(), &run.generated) {
        (true, Some(g)) => format!("{} booster{}, ", g.groups.len(), plural(g.groups.len() as u32)),
        _ => String::new(),
    };
    format!("{verb}: {groups}{copies} card{}, {pages} page{}", plural(copies), plural(pages as u32))
}

/// The hand edits regenerating `old` as `new` discards: none unless `old`
/// was edited by hand, else the copies that differ between the two
/// prints (regenerating from the same recipe and runs gives what was
/// there before the edits).
pub fn hand_edits(old: &str, new: &str) -> usize {
    let generated = |text: &str| Run::parse(text).ok().and_then(|(run, _)| run.generated);
    let Some(before) = generated(old).filter(|g| g.edited) else { return 0 };
    let after = generated(new).unwrap_or_default();
    let lines = |g: &print_run::Generated| -> String {
        let mut out = String::new();
        for group in &g.groups {
            out.push_str(&format!("# {}\n", group.label));
            for line in &group.cards {
                for _ in 0..line.count.max(1) {
                    out.push_str(&format!("{}\n", line.single()));
                }
            }
        }
        out
    };
    let diff = card::diff::lines(&lines(&before), &lines(&after));
    let (added, removed) = card::diff::counts(&diff);
    added.max(removed).max(1)
}

/// The recipe lines that change (the text before `[generated]`), `+ line`
/// / `− line`, the first eight.
pub fn recipe_diff(old: &str, new: &str) -> Vec<String> {
    let recipe = |text: &str| text.split("\n[generated]").next().unwrap_or_default().to_string();
    let mut lines: Vec<String> = card::diff::lines(&recipe(old), &recipe(new))
        .into_iter()
        .filter_map(|line| {
            let sign = match line.kind {
                card::diff::LineKind::Added => "+",
                card::diff::LineKind::Removed => "−",
                _ => return None,
            };
            let text = line.text.trim();
            (!text.is_empty()).then(|| format!("{sign} {text}"))
        })
        .collect();
    if lines.len() > 8 {
        let more = lines.len() - 8;
        lines.truncate(8);
        lines.push(format!("… {more} more changed line{}", plural(more as u32)));
    }
    lines
}

pub fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
}
