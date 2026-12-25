//! The print runs and booster files in an agent request: the set's pool
//! by rarity, then each run and booster file with what it makes and its
//! status (not generated, out of date, a run changed, short, shortfall,
//! leftovers), so the model can size, regenerate and fix them.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use card::Card;
use card::print_run::boosters::Class;
use card::print_run::{self, Folder, Run, SetCard, Warning};

use super::Desk;

/// How many runs and booster files the digest lists; the rest are counted.
const FILES: usize = 24;
/// A warning in the digest is cut to this many characters.
const WARNING_CHARS: usize = 140;

/// AI prompt: agent-print. The request's section on print runs and
/// booster files, from the set at `root`.
pub fn prompt_section(root: &Path) -> String {
    let desk = Desk::new(root);
    section(&desk)
}

/// [`prompt_section`] with the set's cards as a request's context read
/// them (`cards`, with their paths), so they aren't read again: each of
/// the set's card files now is the context's card, or read when the
/// context hasn't it (made since, or one that doesn't read); its art
/// versions only when the set has print runs or booster files to check.
pub fn prompt_section_in(root: &Path, cards: &[(PathBuf, Card)]) -> String {
    let read: HashMap<&Path, &Card> = cards.iter().map(|(path, card)| (path.as_path(), card)).collect();
    let files = [Folder::Runs, Folder::Boosters].iter().any(|&folder| !print_run::stems(root, folder).is_empty());
    let art = files.then(|| card::art_match::ArtFolders::new(root));
    // As `print_run::generate::set_cards` reads them (no card types).
    let set_cards: Vec<SetCard> = card::card_ids::ids(root)
        .into_iter()
        .filter_map(|id| {
            let card = match read.get(id.path.as_path()) {
                Some(card) => Card { types: Default::default(), ..(*card).clone() },
                None => Card::from_toml(&std::fs::read_to_string(&id.path).ok()?).ok()?,
            };
            let arts = art.as_ref().map(|art| print_run::generate::printed_numbers_in(art, &card)).unwrap_or_default();
            Some(SetCard { name: id.id, card, arts })
        })
        .collect();
    let desk = Desk::with_cards(root, set_cards);
    section(&desk)
}

/// The section from `desk`: the set's cards and print files.
fn section(desk: &Desk) -> String {
    let mut out = String::from("\n# Print runs and boosters\n");
    let mut pool: Vec<(Class, u32)> = Vec::new();
    for card in &desk.cards {
        let class = Class::of(&card.card);
        match pool.iter_mut().find(|(c, _)| *c == class) {
            Some((_, n)) => *n += 1,
            None => pool.push((class, 1)),
        }
    }
    pool.sort_by_key(|(class, _)| *class as u8);
    let pool: Vec<String> = pool.iter().map(|(class, n)| format!("{n} {}", class.plural())).collect();
    let _ = writeln!(out, "Cards that print: {}", if pool.is_empty() { "none".into() } else { pool.join(", ") });
    for folder in [Folder::Runs, Folder::Boosters] {
        let stems = desk.stems(folder);
        let _ = writeln!(out, "{}/ ({}):", folder.name(), stems.len());
        if stems.is_empty() {
            out.push_str("- none\n");
        }
        for stem in stems.iter().take(FILES) {
            let text = desk.text(folder, stem).unwrap_or_default();
            let _ = writeln!(out, "- {}", file_line(desk, stem, &text));
        }
        if stems.len() > FILES {
            let _ = writeln!(out, "- … and {} more", stems.len() - FILES);
        }
    }
    out
}

/// The section's shape, for the AI Prompts page.
pub fn fixed_text() -> String {
    "\n# Print runs and boosters\nCards that print: <copies per rarity>\nprint runs/ (<n>):\n\
     - <file> | <name> | template <template> | <per sheet × sheets> | <n> cards printed | used by <booster files> | <status>\n\
     boosters/ (<n>):\n- <file> | <name> | <count and type> | <slot ← runs>, … | <status>\n"
        .to_string()
}

/// `draft-night | Draft night | 24 Play Boosters (seed 1) | rare ← rare-sheet … | ✓ ready`.
fn file_line(desk: &Desk, stem: &str, text: &str) -> String {
    let Ok((run, _)) = Run::parse(text) else { return format!("{stem} | doesn't parse") };
    let mut parts = vec![stem.to_string(), run.title(stem)];
    if run.recipe.kind.boosters() {
        parts.push(print::describe(&run));
        let sources: Vec<String> =
            run.recipe.sources.iter().map(|(slot, runs)| format!("{slot} ← {}", runs.join(" + "))).collect();
        parts.push(if sources.is_empty() { "no sources".into() } else { sources.join(", ") });
        let extras = &run.recipe.extras;
        if extras.basic_lands > 0 || extras.proxies > 0 {
            parts.push(format!("extras: {} land, {} proxy", extras.basic_lands, extras.proxies));
        }
    } else {
        parts.push(format!("template {}", run.recipe.template.key()));
        parts.push(print::describe(&run));
        let copies = run.generated.as_ref().map_or(0, |g| g.copies());
        parts.push(format!("{copies} cards printed"));
        let users = desk.used_by(stem);
        parts.push(if users.is_empty() {
            "used by no booster file".into()
        } else {
            format!("used by {}", users.join(", "))
        });
    }
    parts.push(status(desk.warnings(text).unwrap_or_default()));
    parts.join(" | ")
}

fn status(warnings: Vec<Warning>) -> String {
    if warnings.is_empty() {
        return "✓ ready".into();
    }
    let shown: Vec<String> = warnings
        .iter()
        .map(|warning| {
            let text = warning.to_string();
            let text = match text.char_indices().nth(WARNING_CHARS) {
                Some((at, _)) => format!("{}…", &text[..at]),
                None => text,
            };
            format!("{} {text}", if warning.blocks() { "✗" } else { "•" })
        })
        .collect();
    shown.join("; ")
}
