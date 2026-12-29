//! An answer's list of changes, which the agent panel shows under it and
//! writes at once, a batch at a time. [`split`] groups an answer's actions
//! by card (an update and an art request on the same card are one item,
//! and so are a new card and its art) and works out each item's field
//! diff; [`decide`] marks a batch's items written and hands their actions
//! to the workspace, which writes them as an answer's actions always are.
//! "Open" actions are carried out at once, outside the list.
//!
//! Items are stored with the chat ([`super::threads`]), paths relative to
//! the set.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::AgentAction;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewStatus {
    #[default]
    Pending,
    Accepted,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewKind {
    /// A new card.
    Create,
    /// Changes to an existing card (and maybe art for it).
    Update,
    /// Only new art for an existing card.
    Art,
    /// A lore page made or rewritten ([`super::lore`]).
    Lore,
    /// Print runs and booster files made, changed, sized, generated or
    /// archived by one print action ([`super::print`]).
    Print,
    /// A card file (with its art) or lore page renamed ([`super::rename`]).
    Rename,
    /// A deleted file brought back from the archive ([`super::archived`]).
    Restore,
    /// A deck or collection of the Play library ([`super::play`]).
    Deck,
}

impl ReviewKind {
    /// What the item is, in the list and when copied.
    pub fn label(self) -> &'static str {
        match self {
            ReviewKind::Create => "New card",
            ReviewKind::Update => "Update",
            ReviewKind::Art => "Art",
            ReviewKind::Lore => "Lore",
            ReviewKind::Print => "Print",
            ReviewKind::Rename => "Rename",
            ReviewKind::Restore => "Restore",
            ReviewKind::Deck => "Deck",
        }
    }
}

/// A print file's new text (`None`: archived), the file relative to the set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintWrite {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// One field's change: `before` is `None` for a field that is added (and
/// every field of a new card), `after` `None` for one that is removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    /// "power", or "Insectile Aberration: flavor_text" on a later face.
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// What an accepted item does, with paths relative to the set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReviewAction {
    /// A new card; `folder` is its subfolder of `card/` ("" for `card/`).
    Create {
        toml: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        folder: String,
        /// Another set's card copied, with what comes along
        /// ([`super::other_sets::copy`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Box<super::other_sets::copy::CopiedFrom>>,
    },
    Update {
        file: String,
        text: String,
    },
    /// `n` images for the card at `file`; `file` is "" after a `Create`
    /// (in a new card's item, or stored for Continue): they are for the
    /// card it writes.
    Art {
        file: String,
        n: u32,
    },
    /// A lore page's whole new text.
    Lore {
        file: String,
        text: String,
    },
    CardType {
        file: String,
        before: String,
        text: String,
    },
    /// A print action's files ([`super::print::PrintChange`]).
    Print {
        title: String,
        summary: Vec<String>,
        writes: Vec<PrintWrite>,
    },
    /// A file renamed: `card/singe.toml` → `card/sveda.toml`.
    Rename {
        from: String,
        to: String,
    },
    /// Archive entry `id` restored; `original` is where it was.
    Restore {
        id: String,
        original: String,
    },
    /// A step on the set ([`super::set_step`]).
    Step {
        step: super::set_step::SetStep,
    },
    /// A deck or collection changed ([`super::play::PlayEdit`]), and what the
    /// answer asked of it that isn't.
    Play {
        change: card::play::PlayChange,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        refused: Vec<String>,
    },
    /// Your deck in the event at `event` (its file's whole path: the set is
    /// anywhere) changed ([`super::limited::steps`]).
    Limited {
        event: PathBuf,
        steps: Vec<super::limited::steps::DeckStep>,
    },
}

/// A card's changes in the review list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewItem {
    pub kind: ReviewKind,
    /// The card's name.
    pub title: String,
    /// The card's file, relative to the set (for a new card, none yet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<FieldChange>,
    /// Art images asked for.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub art: u32,
    pub actions: Vec<ReviewAction>,
    #[serde(default)]
    pub status: ReviewStatus,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl ReviewItem {
    pub fn is_pending(&self) -> bool {
        self.status == ReviewStatus::Pending
    }

    /// The item's actions for the workspace, paths under `root`; a new
    /// card's art goes with its [`AgentAction::CreateCard`].
    pub fn agent_actions(&self, root: &Path) -> Vec<AgentAction> {
        stored_actions(&self.actions, root)
    }

    /// What the item is: "New card", "New deck".
    pub fn what(&self) -> &'static str {
        let deck = self.actions.iter().find_map(|action| match action {
            ReviewAction::Play { change, .. } => Some(super::play::label(change)),
            ReviewAction::Step { step } => Some(step.label()),
            _ => None,
        });
        deck.unwrap_or_else(|| self.kind.label())
    }

    /// Whether it is a step on the set ([`super::set_step`]), called by name.
    pub fn is_step(&self) -> bool {
        self.actions.iter().any(|action| matches!(action, ReviewAction::Step { .. }))
    }

    /// The file it puts back as an earlier version had it, if it does.
    pub fn restores(&self) -> Option<&str> {
        self.actions.iter().find_map(|action| match action {
            ReviewAction::Step { step: super::set_step::SetStep::Write { file, restored: true, .. } } => {
                Some(file.as_str())
            }
            _ => None,
        })
    }

    /// The rename the item makes, `(from, to)` relative to the set.
    pub fn rename(&self) -> Option<(&str, &str)> {
        self.actions.iter().find_map(|action| match action {
            ReviewAction::Rename { from, to } => Some((from.as_str(), to.as_str())),
            _ => None,
        })
    }
}

/// Stored actions as actions for the workspace, paths under `root`: art
/// without a file after a `Create` goes with that new card's
/// [`AgentAction::CreateCard`].
pub fn stored_actions(actions: &[ReviewAction], root: &Path) -> Vec<AgentAction> {
    let mut out: Vec<AgentAction> = Vec::new();
    // The last action is a new card the next art without a file is for.
    let mut new_card = false;
    for action in actions {
        if let ReviewAction::Art { file, n } = action
            && file.is_empty()
        {
            if new_card && let Some(AgentAction::CreateCard { art, .. }) = out.last_mut() {
                art.push(*n);
            }
            continue;
        }
        let action = agent_action(action, root);
        new_card = matches!(action, Some(AgentAction::CreateCard { .. }));
        out.extend(action);
    }
    out
}

fn agent_action(action: &ReviewAction, root: &Path) -> Option<AgentAction> {
    match action {
        ReviewAction::Create { toml, folder, from } => {
            card::Card::from_toml(toml).ok().map(|card| AgentAction::CreateCard {
                card: Box::new(card),
                art: Vec::new(),
                folder: folder.clone(),
                from: from.clone(),
            })
        }
        ReviewAction::Update { file, text } => {
            Some(AgentAction::UpdateCard { path: root.join(file), text: text.clone() })
        }
        ReviewAction::Art { file, n } => Some(AgentAction::GenerateArt { path: root.join(file), n: *n }),
        ReviewAction::Lore { file, text } => Some(AgentAction::WriteLore { path: root.join(file), text: text.clone() }),
        ReviewAction::CardType { file, before, text } => {
            Some(AgentAction::UpdateCardType { path: root.join(file), before: before.clone(), text: text.clone() })
        }
        ReviewAction::Print { title, summary, writes } => Some(AgentAction::PrintFiles(super::print::PrintChange {
            title: title.clone(),
            summary: summary.clone(),
            writes: writes.iter().map(|w| (root.join(&w.file), w.text.clone())).collect(),
        })),
        ReviewAction::Rename { from, to } => Some(AgentAction::Rename { from: root.join(from), to: root.join(to) }),
        ReviewAction::Restore { id, original } => {
            Some(AgentAction::RestoreArchived { id: id.clone(), original: original.clone() })
        }
        ReviewAction::Step { step } => Some(AgentAction::Step(Box::new(super::set_step::SetEdit {
            step: step.clone(),
            title: String::new(),
            changes: Vec::new(),
        }))),
        ReviewAction::Limited { event, steps } => {
            Some(AgentAction::Limited(Box::new(super::limited::steps::DeckEdit {
                file: event.clone(),
                title: String::new(),
                steps: steps.clone(),
                changes: Vec::new(),
            })))
        }
        // Its list was shown already.
        ReviewAction::Play { change, refused } => Some(AgentAction::Play(Box::new(super::play::PlayEdit {
            change: change.clone(),
            title: String::new(),
            file: String::new(),
            changes: Vec::new(),
            refused: refused.clone(),
        }))),
    }
}

/// `actions` as a review item stores them, paths relative to `root`
/// ([`stored_actions`] brings them back): a new card's art follows its
/// `Create`, without a file; opening a card isn't stored. Only the tests
/// go this way.
#[cfg(test)]
pub fn store(actions: &[AgentAction], root: &Path) -> Vec<ReviewAction> {
    // With `/` on every OS, as the set's other relative paths are.
    let relative = |path: &Path| card::paths::rel(root, path);
    let mut out = Vec::new();
    for action in actions {
        let stored = match action {
            AgentAction::Open(_) => continue,
            AgentAction::CreateCard { card, art, folder, from } => {
                out.push(ReviewAction::Create { toml: card.to_toml(), folder: folder.clone(), from: from.clone() });
                out.extend(art.iter().map(|&n| ReviewAction::Art { file: String::new(), n }));
                continue;
            }
            AgentAction::UpdateCard { path, text } => ReviewAction::Update { file: relative(path), text: text.clone() },
            AgentAction::GenerateArt { path, n } => ReviewAction::Art { file: relative(path), n: *n },
            AgentAction::WriteLore { path, text } => ReviewAction::Lore { file: relative(path), text: text.clone() },
            AgentAction::UpdateCardType { path, before, text } => {
                ReviewAction::CardType { file: relative(path), before: before.clone(), text: text.clone() }
            }
            AgentAction::PrintFiles(change) => ReviewAction::Print {
                title: change.title.clone(),
                summary: change.summary.clone(),
                writes: change
                    .writes
                    .iter()
                    .map(|(path, text)| PrintWrite { file: relative(path), text: text.clone() })
                    .collect(),
            },
            AgentAction::Rename { from, to } => ReviewAction::Rename { from: relative(from), to: relative(to) },
            AgentAction::RestoreArchived { id, original } => {
                ReviewAction::Restore { id: id.clone(), original: original.clone() }
            }
            AgentAction::Step(edit) => ReviewAction::Step { step: edit.step.clone() },
            AgentAction::Play(edit) => {
                ReviewAction::Play { change: edit.change.clone(), refused: edit.refused.clone() }
            }
            AgentAction::Limited(edit) => ReviewAction::Limited { event: edit.file.clone(), steps: edit.steps.clone() },
        };
        out.push(stored);
    }
    out
}

/// Splits an answer's `actions` into those carried out at once (opening a
/// card) and the review list, one item per card, in the answer's order;
/// a rename is an item of its own. `current` gives a card file's text now
/// (its tab's, else the file's), to diff updates against; an action on a
/// card the answer renames names its new path ([`super::rename`]), so its
/// text is read from the old one.
pub fn split(
    actions: Vec<AgentAction>,
    root: &Path,
    current: impl Fn(&Path) -> String,
) -> (Vec<AgentAction>, Vec<ReviewItem>) {
    let mut now = Vec::new();
    let mut items: Vec<ReviewItem> = Vec::new();
    // With `/` on every OS, as the set's other relative paths are.
    let relative = |path: &Path| card::paths::rel(root, path);
    // New path → the file as it is now, while the renames wait.
    let back: std::collections::HashMap<PathBuf, PathBuf> = actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::Rename { from, to } => Some((to.clone(), from.clone())),
            _ => None,
        })
        .collect();
    let now_at = |path: &Path| back.get(path).cloned().unwrap_or_else(|| path.to_path_buf());
    let current = |path: &Path| current(&now_at(path));
    let item_for = |items: &mut Vec<ReviewItem>, path: &PathBuf, kind: ReviewKind| -> usize {
        let file = relative(path);
        let own = |item: &ReviewItem| {
            let step = item.actions.iter().any(|action| matches!(action, ReviewAction::Step { .. }));
            !step && !matches!(item.kind, ReviewKind::Create | ReviewKind::Rename)
        };
        if let Some(ix) = items.iter().position(|item| own(item) && item.file == file) {
            return ix;
        }
        let text = current(path);
        let title = card::Card::from_toml(&text)
            .map(|card| card.full_name())
            .unwrap_or_else(|_| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default());
        items.push(ReviewItem {
            kind,
            title,
            file,
            changes: Vec::new(),
            art: 0,
            actions: Vec::new(),
            status: ReviewStatus::Pending,
        });
        items.len() - 1
    };
    for action in actions {
        match action {
            // Opened at once: before the renames are accepted.
            AgentAction::Open(path) => now.push(AgentAction::Open(now_at(&path))),
            AgentAction::Rename { from, to } => {
                items.push(rename_item(relative(&from), relative(&to), &current(&from)))
            }
            // Its art, after it, is for the file it will be written to.
            AgentAction::CreateCard { card, art, folder, from } => items.push(ReviewItem {
                kind: ReviewKind::Create,
                title: card.full_name(),
                file: String::new(),
                changes: with_warnings(card_fields(&card), Some(&card)),
                art: art.iter().sum(),
                actions: std::iter::once(ReviewAction::Create { toml: card.to_toml(), folder, from })
                    .chain(art.into_iter().map(|n| ReviewAction::Art { file: String::new(), n }))
                    .collect(),
                status: ReviewStatus::Pending,
            }),
            AgentAction::UpdateCard { path, text } => {
                let ix = item_for(&mut items, &path, ReviewKind::Update);
                let item = &mut items[ix];
                item.kind = ReviewKind::Update;
                item.changes =
                    with_warnings(field_diff(&current(&path), &text), card::Card::from_toml(&text).ok().as_ref());
                item.actions.retain(|action| !matches!(action, ReviewAction::Update { .. }));
                item.actions.insert(0, ReviewAction::Update { file: item.file.clone(), text });
            }
            AgentAction::WriteLore { path, text } => {
                let old = path.exists().then(|| current(&path));
                items.push(super::lore::review_item(relative(&path), old.as_deref(), text));
            }
            AgentAction::UpdateCardType { path, before, text } => {
                let file = relative(&path);
                items.push(ReviewItem {
                    kind: ReviewKind::Update,
                    title: format!("Card type: {file}"),
                    file: file.clone(),
                    changes: super::card_type::changes(&before, &text),
                    art: 0,
                    actions: vec![ReviewAction::CardType { file, before, text }],
                    status: ReviewStatus::Pending,
                });
            }
            AgentAction::PrintFiles(change) => items.push(print_item(change, root)),
            AgentAction::RestoreArchived { id, original } => items.push(ReviewItem {
                kind: ReviewKind::Restore,
                title: Path::new(&original)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                file: original.clone(),
                changes: vec![FieldChange {
                    field: "•".into(),
                    before: None,
                    after: Some(format!("Restore {original} from the archive")),
                }],
                art: 0,
                actions: vec![ReviewAction::Restore { id, original }],
                status: ReviewStatus::Pending,
            }),
            AgentAction::Step(edit) => items.push(ReviewItem {
                kind: ReviewKind::Update,
                title: edit.title,
                file: edit.step.file().to_owned(),
                changes: edit.changes,
                art: 0,
                actions: vec![ReviewAction::Step { step: edit.step }],
                status: ReviewStatus::Pending,
            }),
            AgentAction::Play(edit) => {
                let super::play::PlayEdit { change, title, file, changes, refused } = *edit;
                items.push(ReviewItem {
                    kind: ReviewKind::Deck,
                    title,
                    file,
                    changes,
                    art: 0,
                    actions: vec![ReviewAction::Play { change, refused }],
                    status: ReviewStatus::Pending,
                })
            }
            AgentAction::Limited(edit) => {
                let super::limited::steps::DeckEdit { file, title, steps, changes } = *edit;
                items.push(ReviewItem {
                    kind: ReviewKind::Deck,
                    title,
                    // slash-ok: a real path, which the row's name opens.
                    file: file.display().to_string(),
                    changes,
                    art: 0,
                    actions: vec![ReviewAction::Limited { event: file, steps }],
                    status: ReviewStatus::Pending,
                })
            }
            AgentAction::GenerateArt { path, n } => {
                let ix = item_for(&mut items, &path, ReviewKind::Art);
                let item = &mut items[ix];
                item.art += n;
                item.actions.push(ReviewAction::Art { file: item.file.clone(), n });
            }
        }
    }
    (now, items)
}

/// What a review item shows after `changes` as "⚠" lines.
pub const WARNING: &str = "⚠";

/// `changes` with a [`WARNING`] line after them when a proposed art prompt
/// isn't in English ([`card::lint::art_prompt`]), and one when it has style
/// words ([`card::lint::art_prompt_style`]), `card` being the card as it
/// would be.
fn with_warnings(mut changes: Vec<FieldChange>, card: Option<&card::Card>) -> Vec<FieldChange> {
    let names: Vec<String> = card
        .map(|card| {
            let faces = card.face_cards();
            let translated: Vec<String> =
                faces.iter().flat_map(|face| face.lang.values().filter_map(|t| t.name.clone())).collect();
            faces.into_iter().map(|face| face.name).chain(translated).collect()
        })
        .unwrap_or_default();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let prompts: Vec<String> = changes
        .iter()
        .filter(|change| change.field == "art_prompt" || change.field.ends_with(": art_prompt"))
        .filter_map(|change| change.after.clone())
        .collect();
    if prompts.iter().any(|text| card::lint::art_prompt::not_english(text, &names)) {
        changes.push(FieldChange {
            field: WARNING.into(),
            before: None,
            after: Some("Art prompt isn't in English: the image model follows English best".into()),
        });
    }
    let mut style: Vec<&str> = Vec::new();
    for word in prompts.iter().flat_map(|text| card::lint::art_prompt_style::style_words(text, &names)) {
        if !style.contains(&word) {
            style.push(word);
        }
    }
    if !style.is_empty() {
        let quoted: Vec<String> = style.iter().map(|word| format!("\"{word}\"")).collect();
        changes.push(FieldChange {
            field: WARNING.into(),
            before: None,
            after: Some(format!(
                "Art prompt has style words ({}): the look comes from the card's art style",
                quoted.join(", ")
            )),
        });
    }
    changes
}

/// A rename's item: the card's name (a lore page's title, else the file's
/// name) as its title, `text` being the file's text now.
fn rename_item(from: String, to: String, text: &str) -> ReviewItem {
    let stem = || Path::new(&from).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let title = match from.ends_with(".md") {
        true => text.lines().find_map(|line| line.strip_prefix("# ")).map(|title| title.trim().to_string()),
        false => card::Card::from_toml(text).ok().map(|card| card.full_name()),
    };
    ReviewItem {
        kind: ReviewKind::Rename,
        title: title.filter(|title| !title.is_empty()).unwrap_or_else(stem),
        file: from.clone(),
        changes: Vec::new(),
        art: 0,
        actions: vec![ReviewAction::Rename { from, to }],
        status: ReviewStatus::Pending,
    }
}

/// A print action's item: its title, its summary as the lines, its files.
fn print_item(change: super::print::PrintChange, root: &Path) -> ReviewItem {
    let writes: Vec<PrintWrite> = change
        .writes
        .into_iter()
        .map(|(path, text)| PrintWrite { file: card::paths::rel(root, &path), text })
        .collect();
    ReviewItem {
        kind: ReviewKind::Print,
        title: change.title.clone(),
        file: writes.last().map(|w| w.file.clone()).unwrap_or_default(),
        changes: change
            .summary
            .iter()
            .map(|line| FieldChange { field: "•".into(), before: None, after: Some(line.clone()) })
            .collect(),
        art: 0,
        actions: vec![ReviewAction::Print { title: change.title, summary: change.summary, writes }],
        status: ReviewStatus::Pending,
    }
}

/// Marks the pending items `chosen` picks as accepted, the others it
/// rejects as rejected (when `reject_rest`), and returns the accepted
/// items' actions, paths under `root`, in the list's order. A change to a
/// card whose rename isn't accepted (yet) goes to the card's old name;
/// renames accepted with it are carried out first (as a batch's are).
pub fn decide(
    items: &mut [ReviewItem],
    root: &Path,
    chosen: impl Fn(usize) -> bool,
    reject_rest: bool,
) -> Vec<AgentAction> {
    let mut accepted = Vec::new();
    for (ix, item) in items.iter_mut().enumerate().filter(|(_, item)| item.is_pending()) {
        if chosen(ix) {
            item.status = ReviewStatus::Accepted;
            accepted.push(ix);
        } else if reject_rest {
            item.status = ReviewStatus::Rejected;
        }
    }
    let waiting: std::collections::HashMap<PathBuf, PathBuf> = items
        .iter()
        .filter(|item| item.status != ReviewStatus::Accepted)
        .filter_map(|item| item.rename())
        .map(|(from, to)| (root.join(to), root.join(from)))
        .collect();
    let mut actions = Vec::new();
    for ix in accepted {
        for mut action in items[ix].agent_actions(root) {
            super::rename::repath(&mut action, &|path| waiting.get(path).cloned());
            actions.push(action);
        }
    }
    actions
}

/// A new card's fields, in the card format's order, faces after.
fn card_fields(card: &card::Card) -> Vec<FieldChange> {
    let text = card.to_toml();
    let table = text.parse::<toml::Table>().unwrap_or_default();
    let mut out = ordered(&toml::Table::new(), &table, "");
    for face in table.get("faces").and_then(toml::Value::as_array).into_iter().flatten() {
        if let Some(face) = face.as_table() {
            let name = face.get("name").and_then(toml::Value::as_str).unwrap_or("Face").to_string();
            out.extend(ordered(&toml::Table::new(), face, &format!("{name}: ")));
        }
    }
    out
}

/// The fields that differ between two card texts, whole values (a later
/// face's fields prefixed with its name).
pub fn field_diff(old: &str, new: &str) -> Vec<FieldChange> {
    let parse = |text: &str| text.parse::<toml::Table>().unwrap_or_default();
    let (old, new) = (parse(old), parse(new));
    let mut out = ordered(&old, &new, "");
    let faces = |table: &toml::Table| -> Vec<toml::Table> {
        let faces = table.get("faces").and_then(toml::Value::as_array);
        faces.into_iter().flatten().filter_map(|face| face.as_table().cloned()).collect()
    };
    let (old_faces, new_faces) = (faces(&old), faces(&new));
    for ix in 0..old_faces.len().max(new_faces.len()) {
        let (old_face, new_face) = (old_faces.get(ix).cloned(), new_faces.get(ix).cloned());
        let name = [&new_face, &old_face]
            .into_iter()
            .flatten()
            .find_map(|face| face.get("name").and_then(toml::Value::as_str).map(str::to_string))
            .unwrap_or_else(|| format!("Face {}", ix + 2));
        out.extend(ordered(&old_face.unwrap_or_default(), &new_face.unwrap_or_default(), &format!("{name}: ")));
    }
    out
}

/// The order fields are listed in; the rest follow alphabetically.
const ORDER: &[&str] = &[
    "name",
    "mana_cost",
    "color",
    "type_line",
    "rarity",
    "power",
    "toughness",
    "loyalty",
    "defense",
    "rules_text",
    "flavor_text",
    "art_prompt",
];

pub(super) fn ordered(old: &toml::Table, new: &toml::Table, prefix: &str) -> Vec<FieldChange> {
    let show = |value: Option<&toml::Value>| -> Option<String> {
        match value? {
            toml::Value::String(text) => Some(text.clone()),
            other => Some(other.to_string()),
        }
    };
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).filter(|key| *key != "faces").collect();
    keys.sort_by_key(|key| (ORDER.iter().position(|k| k == key).unwrap_or(ORDER.len()), key.to_string()));
    keys.dedup();
    keys.into_iter()
        .filter(|key| old.get(*key) != new.get(*key))
        .map(|key| FieldChange {
            field: format!("{prefix}{key}"),
            before: show(old.get(key)),
            after: show(new.get(key)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANGEL: &str = "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\nrules_text = \"Flying, vigilance\"\npower = \"4\"\ntoughness = \"4\"\n";
    const DRAKE: &str = "name = \"Wind Drake\"\nmana_cost = \"{2}{U}\"\ntype_line = \"Creature — Drake\"\npower = \"2\"\ntoughness = \"2\"\n";

    /// Writes actions as the workspace does, without a window.
    fn apply(root: &Path, actions: Vec<AgentAction>) -> Vec<String> {
        let mut done = Vec::new();
        for action in actions {
            match action {
                AgentAction::UpdateCard { path, text } => {
                    std::fs::write(&path, text).unwrap();
                    done.push(format!("updated {}", path.file_name().unwrap().to_string_lossy()));
                }
                // Its art starts on the file written.
                AgentAction::CreateCard { card, art, .. } => {
                    let path = card::project::create_card(root, &card).unwrap();
                    done.push(format!("created {}", card.name));
                    let file = path.file_name().unwrap().to_string_lossy();
                    done.extend(art.iter().map(|n| format!("art {n} for {file}")));
                }
                AgentAction::GenerateArt { path, n } => {
                    done.push(format!("art {n} for {}", path.file_name().unwrap().to_string_lossy()))
                }
                AgentAction::Open(_) => done.push("open".into()),
                AgentAction::WriteLore { path, .. } => done.push(format!("lore {}", path.display())),
                AgentAction::UpdateCardType { path, .. } => done.push(format!("card type {}", path.display())),
                AgentAction::PrintFiles(change) => done.push(change.title),
                AgentAction::Rename { to, .. } => {
                    done.push(format!("renamed to {}", to.file_name().unwrap().to_string_lossy()))
                }
                AgentAction::RestoreArchived { original, .. } => done.push(format!("restored {original}")),
                AgentAction::Step(edit) => done.push(edit.title),
                AgentAction::Play(edit) => done.push(edit.title),
                AgentAction::Limited(edit) => done.push(edit.title),
            }
        }
        done
    }

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("card/serra_angel.toml"), ANGEL).unwrap();
        std::fs::write(dir.path().join("card/wind_drake.toml"), DRAKE).unwrap();
        dir
    }

    #[test]
    fn groups_by_card_and_diffs_fields() {
        let dir = set();
        let root = dir.path();
        let angel = root.join("card/serra_angel.toml");
        let new_card =
            card::Card::from_toml("name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\npower = \"2\"\ntoughness = \"1\"\n")
                .unwrap();
        let actions = vec![
            AgentAction::UpdateCard { path: angel.clone(), text: ANGEL.replace("power = \"4\"", "power = \"5\"") },
            AgentAction::GenerateArt { path: angel.clone(), n: 2 },
            AgentAction::Open(angel.clone()),
            AgentAction::CreateCard { card: Box::new(new_card), art: Vec::new(), folder: String::new(), from: None },
        ];
        let (now, items) = split(actions, root, |path| std::fs::read_to_string(path).unwrap_or_default());
        assert_eq!(now, vec![AgentAction::Open(angel)]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, ReviewKind::Update);
        assert_eq!(items[0].title, "Serra Angel");
        assert_eq!(items[0].file, "card/serra_angel.toml");
        assert_eq!(items[0].art, 2);
        assert_eq!(
            items[0].changes,
            vec![FieldChange { field: "power".into(), before: Some("4".into()), after: Some("5".into()) }]
        );
        assert_eq!(items[1].kind, ReviewKind::Create);
        let fields: Vec<_> = items[1].changes.iter().map(|change| change.field.as_str()).collect();
        assert_eq!(fields, ["name", "mana_cost", "power", "toughness"]);
        assert!(items[1].changes.iter().all(|change| change.before.is_none()));
    }

    #[test]
    fn an_art_prompt_not_in_english_gets_a_warning() {
        let dir = set();
        let root = dir.path();
        let swedish = "En ängel med vita vingar som sänker sig genom gyllene moln över en stad i gryningen";
        let english = "Serra Angel descending through golden clouds over a city at dawn, wings spread wide";
        let update = |prompt: &str| AgentAction::UpdateCard {
            path: root.join("card/serra_angel.toml"),
            text: format!("{ANGEL}art_prompt = \"{prompt}\"\n"),
        };
        let new_card = card::Card::from_toml(&format!("{DRAKE}art_prompt = \"{swedish}\"\n")).unwrap();
        let actions = vec![
            update(swedish),
            AgentAction::CreateCard { card: Box::new(new_card), art: Vec::new(), folder: String::new(), from: None },
        ];
        let (_, items) = split(actions, root, |path| std::fs::read_to_string(path).unwrap_or_default());
        for item in &items {
            let last = item.changes.last().unwrap();
            assert_eq!(last.field, WARNING, "{:?}", item.changes);
            assert!(last.after.as_deref().unwrap().starts_with("Art prompt isn't in English"));
        }
        let (_, items) = split(vec![update(english)], root, |path| std::fs::read_to_string(path).unwrap_or_default());
        assert!(items[0].changes.iter().all(|change| change.field != WARNING), "{:?}", items[0].changes);
        // Style words in a proposed art prompt get a warning of their own.
        let styled = "Serra Angel descending over a city at dawn, in sepia ink and gouache";
        let (_, items) = split(vec![update(styled)], root, |path| std::fs::read_to_string(path).unwrap_or_default());
        let last = items[0].changes.last().unwrap();
        assert_eq!(last.field, WARNING, "{:?}", items[0].changes);
        assert_eq!(
            last.after.as_deref(),
            Some("Art prompt has style words (\"sepia ink\", \"gouache\"): the look comes from the card's art style")
        );
    }

    #[test]
    fn only_accepted_cards_are_written() {
        let dir = set();
        let root = dir.path();
        let actions = vec![
            AgentAction::UpdateCard {
                path: root.join("card/serra_angel.toml"),
                text: ANGEL.replace("{3}{W}{W}", "{2}{W}{W}"),
            },
            AgentAction::UpdateCard {
                path: root.join("card/wind_drake.toml"),
                text: DRAKE.replace("\"2\"\n", "\"3\"\n"),
            },
        ];
        let (_, mut items) = split(actions, root, |path| std::fs::read_to_string(path).unwrap_or_default());
        assert_eq!(items.len(), 2);
        items[1].status = ReviewStatus::Rejected;
        let accepted = decide(&mut items, root, |ix| ix == 0, false);
        assert_eq!(apply(root, accepted), ["updated serra_angel.toml"]);
        assert_eq!(items[0].status, ReviewStatus::Accepted);
        assert_eq!(items[1].status, ReviewStatus::Rejected);
        assert!(std::fs::read_to_string(root.join("card/serra_angel.toml")).unwrap().contains("{2}{W}{W}"));
        assert_eq!(std::fs::read_to_string(root.join("card/wind_drake.toml")).unwrap(), DRAKE);
        // Decided items stay decided: "Accept all" now does nothing.
        assert!(decide(&mut items, root, |_| true, true).is_empty());
    }

    #[test]
    fn accept_all_and_reject_all() {
        let dir = set();
        let root = dir.path();
        let actions = || {
            vec![
                AgentAction::GenerateArt { path: root.join("card/serra_angel.toml"), n: 1 },
                AgentAction::GenerateArt { path: root.join("card/wind_drake.toml"), n: 1 },
            ]
        };
        let (_, mut items) = split(actions(), root, |path| std::fs::read_to_string(path).unwrap_or_default());
        assert_eq!(items[0].kind, ReviewKind::Art);
        assert_eq!(decide(&mut items, root, |_| true, true).len(), 2);
        let (_, mut items) = split(actions(), root, |path| std::fs::read_to_string(path).unwrap_or_default());
        assert!(decide(&mut items, root, |_| false, true).is_empty());
        assert!(items.iter().all(|item| item.status == ReviewStatus::Rejected));
    }

    /// A new Serra Angel (the set has one: it gets `serra_angel_2.toml`)
    /// with art asked for it twice, and art for Wind Drake.
    fn new_card_with_art(root: &Path) -> Vec<ReviewItem> {
        let actions = vec![
            AgentAction::CreateCard {
                card: Box::new(card::Card::from_toml(ANGEL).unwrap()),
                art: vec![2, 1],
                folder: String::new(),
                from: None,
            },
            AgentAction::GenerateArt { path: root.join("card/wind_drake.toml"), n: 1 },
        ];
        split(actions, root, |path| std::fs::read_to_string(path).unwrap_or_default()).1
    }

    #[test]
    fn a_new_cards_art_is_on_its_item() {
        let dir = set();
        let items = new_card_with_art(dir.path());
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].kind, items[0].art, items[0].file.as_str()), (ReviewKind::Create, 3, ""));
        assert_eq!(
            items[0].actions[1..],
            [ReviewAction::Art { file: String::new(), n: 2 }, ReviewAction::Art { file: String::new(), n: 1 }]
        );
        assert!(matches!(items[0].actions[0], ReviewAction::Create { .. }));
        assert_eq!((items[1].kind, items[1].art), (ReviewKind::Art, 1));
        let json = serde_json::to_string(&items).unwrap();
        assert_eq!(serde_json::from_str::<Vec<ReviewItem>>(&json).unwrap(), items);
    }

    #[test]
    fn accepting_a_new_card_starts_its_art_on_the_file_written() {
        let dir = set();
        let root = dir.path();
        let mut items = new_card_with_art(root);
        let accepted = decide(&mut items, root, |ix| ix == 0, false);
        let [AgentAction::CreateCard { art, .. }] = accepted.as_slice() else { panic!("{accepted:?}") };
        assert_eq!(art, &[2, 1]);
        assert_eq!(
            apply(root, accepted),
            ["created Serra Angel", "art 2 for serra_angel_2.toml", "art 1 for serra_angel_2.toml"]
        );
        assert!(root.join("card/serra_angel_2.toml").exists());
        assert_eq!(items[1].status, ReviewStatus::Pending);
    }

    #[test]
    fn rejecting_a_new_card_drops_its_art() {
        let dir = set();
        let root = dir.path();
        let mut items = new_card_with_art(root);
        items[0].status = ReviewStatus::Rejected;
        assert_eq!(apply(root, decide(&mut items, root, |_| true, true)), ["art 1 for wind_drake.toml"]);
        // Reject all (and Undo, which rejects what is pending) too.
        let mut items = new_card_with_art(root);
        assert!(decide(&mut items, root, |_| false, true).is_empty());
        assert!(items.iter().all(|item| item.status == ReviewStatus::Rejected));
        assert!(!root.join("card/serra_angel_2.toml").exists());
    }

    #[test]
    fn items_round_trip_through_json() {
        let dir = set();
        let root = dir.path();
        let (_, items) = split(
            vec![AgentAction::UpdateCard {
                path: root.join("card/wind_drake.toml"),
                text: DRAKE.replace("Drake\"", "Drake Spirit\""),
            }],
            root,
            |path| std::fs::read_to_string(path).unwrap_or_default(),
        );
        let json = serde_json::to_string(&items).unwrap();
        assert_eq!(serde_json::from_str::<Vec<ReviewItem>>(&json).unwrap(), items);
        assert_eq!(
            items[0].agent_actions(root),
            vec![AgentAction::UpdateCard {
                path: root.join("card/wind_drake.toml"),
                text: DRAKE.replace("Drake\"", "Drake Spirit\"")
            }]
        );
    }

    #[test]
    fn actions_are_stored_relative_to_the_set_and_come_back() {
        let root = Path::new("/sets/demo");
        let actions = vec![
            AgentAction::CreateCard {
                card: Box::new(card::Card::from_toml(DRAKE).unwrap()),
                art: vec![2, 1],
                folder: String::new(),
                from: None,
            },
            AgentAction::UpdateCard { path: root.join("card/serra_angel.toml"), text: ANGEL.into() },
            AgentAction::GenerateArt { path: root.join("card/serra_angel.toml"), n: 2 },
            AgentAction::WriteLore { path: root.join("lore/world.md"), text: "# World\n".into() },
            AgentAction::PrintFiles(super::super::print::PrintChange {
                title: "Run".into(),
                summary: vec!["New run".into()],
                writes: vec![(root.join("print runs/run.toml"), Some("name = \"Run\"\n".into()))],
            }),
        ];
        let stored = store(&actions, root);
        // The new card's art follows it, for the file it will be written to.
        assert_eq!(
            stored[1..3],
            [ReviewAction::Art { file: String::new(), n: 2 }, ReviewAction::Art { file: String::new(), n: 1 }]
        );
        assert_eq!(stored[3], ReviewAction::Update { file: "card/serra_angel.toml".into(), text: ANGEL.into() });
        let json = serde_json::to_string(&stored).unwrap();
        let back: Vec<ReviewAction> = serde_json::from_str(&json).unwrap();
        assert_eq!(stored_actions(&back, root), actions);
        assert!(store(&[AgentAction::Open(root.join("card/x.toml"))], root).is_empty());
        // Art without a file after a card that doesn't load isn't another card's.
        let broken = [
            stored[0].clone(),
            ReviewAction::Create { toml: "name = ".into(), folder: String::new(), from: None },
            stored[1].clone(),
        ];
        let back = stored_actions(&broken, root);
        let [AgentAction::CreateCard { art, .. }] = back.as_slice() else { panic!("{back:?}") };
        assert!(art.is_empty());
    }
}
