//! The pick order's plan (`pickorder.toml`), until the Pick Order tab and
//! the `pickorder` CLI go: its cards in pick order, print sheets or packs,
//! as copies of a [`Plan`].

use std::path::Path;

use card::Card;
use card::pickorder::{self, PrintOrder, PrintSettings, Warning};
use card::project;

use crate::{Plan, PlanCard, PlanCopy, find_back, layout, places};

/// What printing the set's pick order will do, with its `[print]`
/// settings or `settings` instead.
pub fn plan_pick_order(root: &Path, settings: Option<PrintSettings>) -> anyhow::Result<Plan> {
    let effective = pickorder::load(root)?;
    let set = project::load_set(root)?;
    let settings = settings.unwrap_or(effective.order.print.clone());
    let mut skipped = Vec::new();
    let mut warnings = Vec::new();
    for warning in &effective.warnings {
        match warning {
            Warning::Missing(card) => {
                skipped.push(format!("{card}: no file {}/{card}.toml", card::folders::cards_dir_name(root)))
            }
            other => warnings.push(other.to_string()),
        }
    }
    let mut cards = Vec::new();
    let mut counts = Vec::new();
    for entry in &effective.order.entries {
        if entry.count == 0 && settings.order != PrintOrder::Packs {
            continue;
        }
        let path = card::folders::cards_dir(root).join(format!("{}.toml", entry.card));
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match Card::from_toml(&text) {
            Ok(card) => {
                cards.push(PlanCard::read(root, &entry.card, card));
                counts.push(entry.count);
            }
            Err(err) => skipped.push(format!("{}: invalid TOML ({})", entry.card, err.message().trim())),
        }
    }
    let items: Vec<(u32, Option<&Card>)> = cards.iter().zip(&counts).map(|(c, n)| (*n, Some(&c.card))).collect();
    let packs = settings.order == PrintOrder::Packs;
    let copies: Vec<PlanCopy> = places::legacy_places(&items, &settings, false)
        .into_iter()
        .filter(|p| p.side == 0)
        .map(|p| PlanCopy {
            card: p.item,
            arts: (0..cards[p.item].card.sides()).map(|side| cards[p.item].art(side, None, p.copy)).collect(),
            group: p.group.unwrap_or(0),
            foil: p.foil,
            extra: None,
            line: (p.group.unwrap_or(0), p.item, p.copy),
        })
        .collect();
    let groups = if packs { (1..=settings.packs).map(|n| format!("Pack {n}")).collect() } else { vec![String::new()] };
    let sheet = settings.sheet();
    let back = if sheet.backs {
        let back = find_back(root);
        if back.is_none() {
            warnings.push("backs asked for, but there is no back.png (assets/, template/ or the set folder)".into());
        }
        back
    } else {
        None
    };
    if let Err(err) = layout::Sheet::new(&sheet) {
        anyhow::bail!(err);
    }
    Ok(Plan {
        root: root.to_path_buf(),
        set,
        settings: sheet,
        title: String::new(),
        stem: String::new(),
        cards,
        copies,
        groups,
        boosters: packs,
        what: String::new(),
        skipped,
        warnings,
        back,
    })
}
