//! What becomes of the drafts on the desk ([`super`]): one change a deck or
//! collection, and what differs, for the answer's list of changes.

use std::collections::BTreeMap;

use card::decks::{DeckFile, Part, Slot, base_of, basic_name, in_dir};
use card::play::{Library, PlayChange, Pool, apply_ops, auto_name, deck_key, deck_rel, folder_for};

use super::{DeckDraft, Desk};
use crate::agent::play::{LANDS, PlayEdit};
use crate::agent::review::{FieldChange, WARNING};

impl Desk<'_> {
    pub(super) fn edits(mut self) -> Vec<PlayEdit> {
        let mut out = Vec::new();
        // The folder each collection has once written.
        let mut folders = BTreeMap::new();
        for draft in self.collections.iter().filter(|draft| draft.changed) {
            let mut changes = Vec::new();
            let old = draft.before.clone().unwrap_or_default();
            let mut field = |field: &str, before: String, after: String| {
                if before != after {
                    changes.push(change(field, Some(before).filter(|text| !text.is_empty()), Some(after)));
                }
            };
            // A name it gives is a change of its own.
            if !draft.renamed {
                field("name", old.name.clone(), draft.collection.name.clone());
            }
            field("sets", old.format.sets.join(", "), draft.collection.format.sets.join(", "));
            if draft.before.is_some() && old.format.sets == draft.collection.format.sets {
                continue;
            }
            let folder = match old.name == draft.collection.name || draft.before.is_none() {
                true => draft.folder.clone(),
                false => {
                    let taken =
                        self.collections.iter().map(|other| other.folder.clone()).filter(|f| *f != draft.folder);
                    folder_for(&draft.collection.name, &taken.collect::<Vec<_>>())
                }
            };
            folders.insert(draft.folder.clone(), folder.clone());
            let (named, sets) = (draft.collection.name.clone(), draft.collection.format.sets.clone());
            let what = match draft.before {
                Some(_) => PlayChange::FormatSets { folder: draft.folder.clone(), sets },
                None => PlayChange::NewCollection {
                    folder: draft.folder.clone(),
                    name: Some(named.clone()).filter(|name| *name != auto_name(&sets)),
                    sets,
                },
            };
            let file = match draft.before {
                Some(_) => Library::format_rel(&folder),
                None => Library::collection_rel(&folder),
            };
            out.push(PlayEdit { change: what, title: named, file, changes, refused: Vec::new() });
        }
        for draft in self.collections.iter().filter(|draft| draft.renamed) {
            let (old, name) = (draft.before.clone().unwrap_or_default().name, draft.collection.name.clone());
            let taken = self.collections.iter().map(|other| other.folder.clone()).filter(|f| *f != draft.folder);
            let folder = folder_for(&name, &taken.collect::<Vec<_>>());
            folders.insert(draft.folder.clone(), folder.clone());
            out.push(PlayEdit {
                change: PlayChange::RenameCollection { folder: draft.folder.clone(), name: name.clone() },
                file: Library::collection_rel(&folder),
                changes: vec![change("name", Some(old), Some(name.clone()))],
                title: name,
                refused: Vec::new(),
            });
        }
        for at in 0..self.decks.len() {
            let draft = &self.decks[at];
            // Made and archived by the same answer: nothing.
            if !draft.touched || (draft.archived && draft.before.is_none()) {
                continue;
            }
            let (folder, deck) = (draft.folder.clone(), draft.deck.clone());
            let pool = self.pool(&folder, &deck);
            let draft = &mut self.decks[at];
            draft.laying.settle(&mut draft.deck, &pool.cards);
            out.push(finished(&self.library, &self.decks[at], &pool, folders.get(&folder).unwrap_or(&folder)));
        }
        out.append(&mut self.steps);
        out
    }
}

pub(in crate::agent::play) fn change(
    field: impl Into<String>,
    before: Option<String>,
    after: Option<String>,
) -> FieldChange {
    FieldChange { field: field.into(), before, after }
}

/// The change that makes `draft`'s deck, in the collection whose folder is
/// `folder` once written.
fn finished(library: &Library, draft: &DeckDraft, pool: &Pool, folder: &str) -> PlayEdit {
    let title = draft.name().to_owned();
    if draft.archived {
        let key = draft.key.clone();
        return PlayEdit {
            file: deck_rel(&key),
            change: PlayChange::ArchiveDeck { key },
            title: draft.before.as_ref().map(|deck| deck.name.clone()).filter(|name| !name.is_empty()).unwrap_or(title),
            changes: vec![change("•", None, Some("Moved to the archive, where it can be restored".into()))],
            refused: draft.refused.clone(),
        };
    }
    let mut deck = draft.deck.clone();
    let old = draft.before.clone().unwrap_or_default();
    let mut changes = deck_changes(&old, &deck, pool);
    changes.extend(draft.placed.iter().flat_map(|section| section.changes(pool)));
    // Which the check takes for the size asked for.
    let lands = draft.lands.filter(|_| old.basics != deck.basics);
    changes.extend(lands.map(|total| change(LANDS, None, Some(crate::ui::count(total, "card", "cards")))));
    changes.extend(match &draft.earlier {
        Some(when) => Some(change(super::pasted::EARLIER, None, Some(when.clone()))),
        None => draft.listed.map(super::pasted::line),
    });
    changes.extend(draft.refused.iter().map(|why| change(WARNING, None, Some(format!("Not made: {why}")))));
    let stem =
        |but: Option<&str>| card::play::deck_stem_for(&library.collection_dir(&draft.folder), &draft.dir, &title, but);
    match draft.before {
        Some(_) => {
            let renamed = old.name != deck.name;
            let own = card::play::split_key(&draft.key).map_or(draft.key.as_str(), |(_, stem)| stem);
            let stem = match renamed {
                true => stem(Some(own)),
                false => in_dir(&draft.dir, base_of(own)),
            };
            PlayEdit {
                file: deck_rel(&deck_key(folder, &stem)),
                change: PlayChange::EditDeck {
                    key: draft.key.clone(),
                    rename: renamed.then(|| deck.name.clone()),
                    ops: draft.ops.clone(),
                },
                title,
                changes,
                refused: draft.refused.clone(),
            }
        }
        None => {
            // Its lists in the order they show.
            apply_ops(&mut deck, &[], &pool.cards).ok();
            PlayEdit {
                file: deck_rel(&deck_key(folder, &stem(None))),
                change: PlayChange::NewDeck {
                    folder: draft.folder.clone(),
                    dir: draft.dir.clone(),
                    name: title.clone(),
                    text: deck.to_toml(),
                },
                title,
                changes,
                refused: draft.refused.clone(),
            }
        }
    }
}

/// What differs between two versions of a deck: its name and notes, each
/// section's sort and size, and each card's copies ("Main Deck: Shock",
/// 2 → 4).
pub fn deck_changes(old: &DeckFile, new: &DeckFile, pool: &Pool) -> Vec<FieldChange> {
    let mut out = Vec::new();
    let some = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    for (field, before, after) in [("name", &old.name, &new.name), ("notes", &old.notes, &new.notes)] {
        if before != after {
            out.push(change(field, some(before), some(after)));
        }
    }
    if old.flag != new.flag {
        let flag = |deck: &DeckFile| {
            deck.flag.as_deref().map(|note| if note.is_empty() { "for review".into() } else { note.to_owned() })
        };
        out.push(change("flag", flag(old), flag(new).or_else(|| Some("cleared".into()))));
    }
    for part in Part::ALL {
        let [was, now] = [old, new].map(|deck| deck.layout.area(part));
        let label = |label: &str| Some(label.to_owned());
        if was.sort != now.sort {
            out.push(change(format!("{} sort", part.title()), label(was.sort.label()), label(now.sort.label())));
        }
        if was.spread != now.spread {
            let field = format!("{} layout", part.title());
            out.push(change(field, label(was.spread.label()), label(now.spread.label())));
        }
        let cards = |n: usize| (n > 0).then(|| crate::ui::count(n, "card", "cards"));
        let (before, after) = (old.part_count(part), new.part_count(part));
        if before != after {
            out.push(change(part.title(), cards(before), cards(after).or_else(|| Some("no cards".into()))));
        }
        let mut stacks: Vec<Slot> = Vec::new();
        for deck in [old, new] {
            let lines = deck.lines(part).0.into_iter().map(|line| Slot::Card(line.key()));
            for slot in lines.chain((0..5).map(Slot::Basic)) {
                if !stacks.contains(&slot) {
                    stacks.push(slot);
                }
            }
        }
        for slot in stacks {
            let (before, after) = (old.stack_count(part, &slot), new.stack_count(part, &slot));
            if before == after {
                continue;
            }
            let name = name_in(pool, &slot);
            let count = |n: u32| (n > 0).then(|| n.to_string());
            out.push(change(format!("{}: {name}", part.title()), count(before), count(after).or(Some("0".into()))));
        }
    }
    out
}

/// What `slot`'s card is called.
pub(in crate::agent::play) fn name_in(pool: &Pool, slot: &Slot) -> String {
    match slot {
        Slot::Basic(index) => basic_name(*index).to_owned(),
        Slot::Card(key) => match (pool.get(key), card::decks::name_of(key)) {
            (Some(card), _) => card.full_name(),
            (None, Some(name)) => name.to_owned(),
            (None, None) => key.clone(),
        },
    }
}
