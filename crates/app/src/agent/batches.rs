//! How much of an answer is made, and how much of it at once: one reply's
//! limits ([`limit`]) and the batches the panel writes a big one in
//! ([`batches`]).

use super::actions::{BATCH_WRITES, MAX_ACTIONS, MAX_ART_IMAGES};
use super::{AgentAction, AgentReply};

/// Keeps what `reply` asks for within one reply's limits, in order: at
/// most [`MAX_ACTIONS`] card, lore and print changes,
/// [`super::rename::MAX_RENAMES`] renames and [`MAX_ART_IMAGES`] images (a
/// new card over the image limit is made without its art). What is over
/// says so in its errors.
pub fn limit(reply: &mut AgentReply) {
    let (mut changes, mut images, mut renames) = (0, 0, 0);
    let (mut dropped, mut dropped_images, mut dropped_renames) = (0, 0, 0);
    let mut kept = Vec::new();
    for mut action in std::mem::take(&mut reply.actions) {
        match &mut action {
            AgentAction::Rename { .. } => {
                match renames < super::rename::MAX_RENAMES {
                    true => {
                        renames += 1;
                        kept.push(action);
                    }
                    false => dropped_renames += 1,
                }
                continue;
            }
            AgentAction::GenerateArt { n, .. } => {
                if images + *n > MAX_ART_IMAGES {
                    dropped_images += *n;
                    continue;
                }
                images += *n;
            }
            AgentAction::CreateCard { art, .. } if changes < MAX_ACTIONS => {
                art.retain(|&n| match images + n > MAX_ART_IMAGES {
                    true => {
                        dropped_images += n;
                        false
                    }
                    false => {
                        images += n;
                        true
                    }
                });
            }
            _ => {}
        }
        if !matches!(action, AgentAction::Open(_) | AgentAction::GenerateArt { .. }) {
            if changes >= MAX_ACTIONS {
                dropped += 1;
                continue;
            }
            changes += 1;
        }
        kept.push(action);
    }
    reply.actions = kept;
    if dropped > 0 {
        reply.cut_off = Some(changes + dropped);
        reply.errors.push(format!(
            "The agent asked for more than {MAX_ACTIONS} changes in one reply; the other {dropped} weren't made"
        ));
    }
    if dropped_images > 0 {
        reply.errors.push(format!(
            "The agent asked for more than {MAX_ART_IMAGES} images in one reply; the other {dropped_images} weren't made"
        ));
    }
    if dropped_renames > 0 {
        let max = super::rename::MAX_RENAMES;
        reply.errors.push(format!(
            "The agent asked for more than {max} renames in one reply; the other {dropped_renames} weren't made"
        ));
    }
}

/// One batch's caps, as [`cost`] counts against them.
const CAPS: [usize; 4] = [BATCH_WRITES, MAX_ART_IMAGES as usize, super::lore::BATCH_LORE, super::print::BATCH_PRINT];

/// What `action` counts against each of [`CAPS`]: a new card is a card
/// write and its art's images.
fn cost(action: &AgentAction) -> [usize; 4] {
    match action {
        AgentAction::CreateCard { art, .. } => [1, art.iter().sum::<u32>() as usize, 0, 0],
        AgentAction::UpdateCard { .. } => [1, 0, 0, 0],
        AgentAction::GenerateArt { n, .. } => [0, *n as usize, 0, 0],
        AgentAction::WriteLore { .. } => [0, 0, 1, 0],
        AgentAction::UpdateCardType { .. } | AgentAction::PrintFiles(_) | AgentAction::RestoreArchived { .. } => {
            [0, 0, 0, 1]
        }
        // Archiving reads every print run, but is quick beside a card's write.
        AgentAction::Step(_) => [1, 0, 0, 0],
        // Renames always fit ([`batches`] puts them in the last batch), and
        // so do decks: an answer's are small files, written as one step.
        AgentAction::Open(_) | AgentAction::Rename { .. } | AgentAction::Play(_) | AgentAction::Limited(_) => [0; 4],
    }
}

/// The first batch of `actions` the panel writes at once, in their order,
/// and the rest: at most [`BATCH_WRITES`] card writes, [`MAX_ART_IMAGES`]
/// images (a new card's art too), [`super::lore::BATCH_LORE`] lore pages
/// and [`super::print::BATCH_PRINT`] print actions (opening a card and
/// renames always fit). A new card and its art are one action, so they always come in
/// the same batch. Once an action waits, the later actions of its kinds
/// wait too, so each kind keeps its order; each action fits in a batch of
/// its own, so every batch makes progress.
pub fn batch(actions: Vec<AgentAction>) -> (Vec<AgentAction>, Vec<AgentAction>) {
    let (mut used, mut closed) = ([0; 4], [false; 4]);
    let (mut now, mut later) = (Vec::new(), Vec::new());
    for action in actions {
        let cost = cost(&action);
        let first = now.is_empty();
        let fits = first || (0..CAPS.len()).all(|k| cost[k] == 0 || (!closed[k] && used[k] + cost[k] <= CAPS[k]));
        for k in (0..CAPS.len()).filter(|&k| cost[k] > 0) {
            match fits {
                true => used[k] += cost[k],
                false => closed[k] = true,
            }
        }
        match fits {
            true => now.push(action),
            false => later.push(action),
        }
    }
    (now, later)
}

/// `actions` in batches ([`batch`]), first to last. The renames all go
/// in the last batch, made together after every other change of the
/// answer ([`super::rename::order`]); the batches before name the files
/// as they are until then.
pub fn batches(actions: Vec<AgentAction>) -> Vec<Vec<AgentAction>> {
    let (renames, mut actions): (Vec<_>, Vec<_>) =
        actions.into_iter().partition(|action| matches!(action, AgentAction::Rename { .. }));
    let mut out = Vec::new();
    while !actions.is_empty() {
        let (now, later) = batch(actions);
        out.push(now);
        actions = later;
    }
    if renames.is_empty() {
        return out;
    }
    let back = super::rename::back_map(&renames);
    let last = out.len().saturating_sub(1);
    for action in out[..last].iter_mut().flatten() {
        super::rename::repath(action, &|path| back.get(path).cloned());
    }
    match out.last_mut() {
        Some(batch) => batch.extend(renames),
        None => out.push(renames),
    }
    out
}
