use std::path::PathBuf;

use card::Card;
use card::lint::{Lint, Severity};

use super::{Flagged, badge, flagged, groups};
use crate::set_cards::Issue;

fn issue(file: &str, id: &'static str, severity: Severity) -> Issue {
    Issue {
        path: PathBuf::from("/set/card").join(file),
        name: file.trim_end_matches(".toml").into(),
        lint: Lint { id, severity, message: format!("{id} on {file}"), fix: None },
    }
}

#[test]
fn lints_group_by_kind_worst_and_biggest_first() {
    let all = vec![
        issue("a.toml", "pt-missing", Severity::Error),
        issue("a.toml", "no-art", Severity::Warn),
        issue("b.toml", "no-art", Severity::Warn),
        issue("c.toml", "etb-wording", Severity::Warn),
        issue("b.toml", "keyword-order", Severity::Info),
        issue("c.toml", "no-art", Severity::Warn),
    ];
    let every = [Severity::Error, Severity::Warn, Severity::Info];
    let shown = groups(&all, &every);
    let summary: Vec<(&str, usize)> = shown.iter().map(|g| (g.id, g.issues.len())).collect();
    assert_eq!(summary, [("pt-missing", 1), ("no-art", 3), ("etb-wording", 1), ("keyword-order", 1)]);
    // Each group in the order given (collector numbers).
    let names: Vec<&str> = shown[1].issues.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert!(shown.iter().all(|g| g.fixable()));
    // The filter: warnings only.
    let warnings = groups(&all, &[Severity::Warn]);
    assert_eq!(warnings.iter().map(|g| g.id).collect::<Vec<_>>(), ["no-art", "etb-wording"]);
    assert!(groups(&all, &[]).is_empty());
}

#[test]
fn an_image_matching_no_card_cant_be_fixed_by_the_agent() {
    let image = Issue {
        path: PathBuf::from("/set/card art/stray.png"),
        name: "card art/stray.png".into(),
        lint: Lint { id: "art-unmatched", severity: Severity::Info, message: String::new(), fix: None },
    };
    assert!(!groups(&[image], &[Severity::Info])[0].fixable());
}

#[test]
fn the_tree_counts_errors_else_warnings() {
    assert_eq!(badge([2, 137, 4]), Some((2, Severity::Error)));
    assert_eq!(badge([0, 137, 4]), Some((137, Severity::Warn)));
    assert_eq!(badge([0, 0, 4]), None);
}

#[test]
fn a_group_counts_each_severity_it_has() {
    let all = vec![
        issue("a.toml", "self-name", Severity::Warn),
        issue("b.toml", "self-name", Severity::Info),
        issue("c.toml", "self-name", Severity::Info),
    ];
    let shown = groups(&all, &[Severity::Warn, Severity::Info]);
    assert_eq!(shown[0].severity, Severity::Warn);
    assert_eq!(super::render::group_counts(&shown[0]), "1 warning · 2 suggestions");
}

#[test]
fn flagged_cards_are_listed_in_order_with_their_notes() {
    let card =
        |name: &str, flag: Option<&str>| Card { name: name.into(), flag: flag.map(str::to_string), ..Card::default() };
    let cards = [
        (PathBuf::from("/set/card/a.toml"), card("Ash Drake", Some("Too strong at 3 mana?"))),
        (PathBuf::from("/set/card/b.toml"), card("Bog Imp", None)),
        (PathBuf::from("/set/card/c.toml"), card("Cinder Wisp", Some("  "))),
    ];
    let listed = flagged(cards.iter().map(|(path, card)| (path, card)));
    assert_eq!(
        listed,
        [
            Flagged {
                path: PathBuf::from("/set/card/a.toml"),
                name: "Ash Drake".into(),
                note: Some("Too strong at 3 mana?".into()),
            },
            // `flag = true`: flagged, without a note.
            Flagged { path: PathBuf::from("/set/card/c.toml"), name: "Cinder Wisp".into(), note: None },
        ]
    );
    // Unflagging takes a card off.
    assert!(flagged(cards[1..2].iter().map(|(path, card)| (path, card))).is_empty());
}

#[test]
fn flags_are_not_lints_so_no_count_has_them_twice() {
    // The flagged group stands apart from the lint groups and the tree's
    // count, which come from lints only (the set page's summary adds
    // "n flagged" after them).
    let all = vec![issue("a.toml", "no-art", Severity::Warn)];
    let shown = groups(&all, &[Severity::Error, Severity::Warn, Severity::Info]);
    assert!(shown.iter().all(|g| g.id != super::FLAGGED));
    assert_eq!(badge([0, 1, 0]), Some((1, Severity::Warn)));
}
