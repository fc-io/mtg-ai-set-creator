//! Collector numbers for an answer's new cards: a new card keeps the
//! number the model gave it while no other card has it, else it gets the
//! next after the highest taken. Taken are the set's cards' numbers and
//! those of new cards in an answer's list not written yet (any chat, any
//! round), so two cards on their way never share a number. The set
//! renumbers itself once they are written (`workspace/numbering.rs`).

use std::collections::BTreeSet;
use std::path::Path;

use card::Card;

use super::AgentAction;
use super::review::{ReviewAction, ReviewItem, ReviewKind};

/// A collector number's leading digits ("036a" is 36).
pub fn number_of(collector_number: &str) -> Option<u32> {
    let digits: String = collector_number.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The numbers of the set's card files.
pub fn written(root: &Path) -> BTreeSet<u32> {
    card::project::card_files(root)
        .iter()
        .filter_map(|path| Card::from_toml(&std::fs::read_to_string(path).ok()?).ok())
        .filter_map(|card| number_of(card.collector_number.as_deref()?))
        .collect()
}

/// The numbers of the new cards still waiting in `items`.
pub fn pending<'a>(items: impl IntoIterator<Item = &'a ReviewItem>) -> impl Iterator<Item = u32> {
    items
        .into_iter()
        .filter(|item| item.kind == ReviewKind::Create && item.is_pending())
        .flat_map(|item| &item.actions)
        .filter_map(|action| match action {
            ReviewAction::Create { toml, .. } => {
                Card::from_toml(toml).ok()?.collector_number.as_deref().and_then(number_of)
            }
            _ => None,
        })
}

/// The numbers of the new cards waiting in the set's saved chats, but for
/// those in `open` (the panel has them in memory, newer than their files).
pub fn saved_pending(root: &Path, open: &[&str]) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(super::threads::dir(root)) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| entry.path().file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .filter(|id| !open.contains(&id.as_str()))
        .filter_map(|id| super::threads::load(root, &id).ok())
        .flat_map(|chat| pending(chat.messages.iter().flat_map(|message| &message.review)).collect::<Vec<_>>())
        .collect()
}

/// Numbers `actions`' new cards so none shares a number with `taken` or
/// with another of them; their numbers are added to `taken`.
pub fn number_new_cards(actions: &mut [AgentAction], taken: &mut BTreeSet<u32>) {
    for action in actions {
        let AgentAction::CreateCard { card, .. } = action else { continue };
        match card.collector_number.as_deref().and_then(number_of) {
            Some(n) if !taken.contains(&n) => {
                taken.insert(n);
            }
            _ => {
                let next = taken.last().map_or(1, |highest| highest + 1);
                card.collector_number = Some(format!("{next:03}"));
                taken.insert(next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::review::ReviewStatus;

    fn create(name: &str, number: Option<&str>) -> AgentAction {
        let mut card = Card::from_toml(&format!("name = \"{name}\"\ntype_line = \"Creature\"\n")).unwrap();
        card.collector_number = number.map(str::to_string);
        AgentAction::CreateCard { card: Box::new(card), art: Vec::new(), folder: String::new(), from: None }
    }

    fn numbers(actions: &[AgentAction]) -> Vec<String> {
        actions
            .iter()
            .filter_map(|action| match action {
                AgentAction::CreateCard { card, .. } => card.collector_number.clone(),
                _ => None,
            })
            .collect()
    }

    fn waiting(name: &str, number: &str, status: ReviewStatus) -> ReviewItem {
        let AgentAction::CreateCard { card, .. } = create(name, Some(number)) else { unreachable!() };
        ReviewItem {
            kind: ReviewKind::Create,
            title: name.into(),
            file: String::new(),
            changes: Vec::new(),
            art: 0,
            actions: vec![ReviewAction::Create { toml: card.to_toml(), folder: String::new(), from: None }],
            status,
        }
    }

    #[test]
    fn a_free_number_is_kept_and_a_taken_one_moves_past_the_highest() {
        let mut taken: BTreeSet<u32> = [1, 2, 35].into();
        let mut actions = vec![create("A", Some("010")), create("B", Some("035")), create("C", None)];
        number_new_cards(&mut actions, &mut taken);
        assert_eq!(numbers(&actions), ["010", "036", "037"]);
        assert!(taken.contains(&37));
    }

    #[test]
    fn cards_in_one_answer_dont_share_a_number() {
        let mut taken = BTreeSet::new();
        let mut actions = vec![create("A", Some("001")), create("B", Some("001"))];
        number_new_cards(&mut actions, &mut taken);
        assert_eq!(numbers(&actions), ["001", "002"]);
    }

    #[test]
    fn cards_waiting_for_review_count_and_decided_ones_dont() {
        let items =
            [waiting("Pending", "036", ReviewStatus::Pending), waiting("Rejected", "040", ReviewStatus::Rejected)];
        let mut taken: BTreeSet<u32> = [35].into_iter().chain(pending(&items)).collect();
        assert_eq!(taken, [35, 36].into());
        // A later round numbers its card after the set's highest again.
        let mut actions = vec![create("Next", Some("036"))];
        number_new_cards(&mut actions, &mut taken);
        assert_eq!(numbers(&actions), ["037"]);
    }

    #[test]
    fn written_numbers_come_from_card_files_in_subfolders_too() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("card/red")).unwrap();
        std::fs::write(dir.path().join("card/a.toml"), "name = \"A\"\ncollector_number = \"003\"\n").unwrap();
        std::fs::write(dir.path().join("card/red/b.toml"), "name = \"B\"\ncollector_number = \"12a\"\n").unwrap();
        assert_eq!(written(dir.path()), [3, 12].into());
        assert_eq!(number_of(" 036 "), Some(36));
        assert_eq!(number_of("x"), None);
    }
}
