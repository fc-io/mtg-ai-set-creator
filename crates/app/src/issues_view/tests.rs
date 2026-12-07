use std::path::PathBuf;

use card::Card;
use card::lint::{Lint, Severity};

use card::lang::Locale;

use super::{Flagged, badge, flagged, groups, row_name};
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
fn flagged_cards_are_listed_in_order_with_their_threads() {
    let card =
        |name: &str, flag: Option<&str>| Card { name: name.into(), flag: flag.map(str::to_string), ..Card::default() };
    let cards = [
        (
            PathBuf::from("/set/card/a.toml"),
            Card { mana_cost: Some("{2}{R}".into()), ..card("Ash Drake", Some("")) },
        ),
        (PathBuf::from("/set/card/b.toml"), card("Bog Imp", None)),
        (
            PathBuf::from("/set/card/c.toml"),
            Card::from_toml(
                "name = \"Cinder Wisp\"\nflag = true\n[[faces]]\nname = \"Cinder\"\nmana_cost = \"{R}\"\n[[faces]]\nname = \"Wisp\"\nmana_cost = \"{1}{U}\"\n",
            )
            .unwrap(),
        ),
    ];
    let ash =
        card::reviews::Comment { login: Some("anna".into()), text: "Make it {3}{R}".into(), ..Default::default() };
    let long = card::reviews::Comment { name: Some("Bo".into()), text: "word ".repeat(40), ..Default::default() };
    let threads: [Vec<card::reviews::Comment>; 3] = [vec![ash.clone(), ash, long], vec![], vec![]];
    let with_threads = || cards.iter().zip(&threads).map(|((path, card), thread)| (path, card, thread.as_slice()));
    let listed = flagged(with_threads(), &Locale::english());
    assert_eq!(listed.len(), 2);
    assert_eq!((listed[0].name.as_str(), listed[0].cost.as_str()), ("Ash Drake", "{2}{R}"));
    // The last two comments, cut to 140 characters in all.
    assert_eq!(listed[0].count, 3);
    let shown: Vec<(&str, &str)> = listed[0].comments.iter().map(|l| (l.author.as_str(), l.text.as_str())).collect();
    assert_eq!(shown[0], ("@anna", "Make it {3}{R}"));
    assert_eq!(shown[1].0, "Bo");
    assert!(shown[1].1.ends_with('…'));
    assert!(shown.iter().map(|(_, text)| text.chars().count()).sum::<usize>() <= card::reviews::PREVIEW_CHARS);
    // `flag = true` without comments; a split card's costs joined.
    assert_eq!(
        listed[1],
        Flagged {
            path: PathBuf::from("/set/card/c.toml"),
            name: "Cinder Wisp".into(),
            cost: "{R} // {1}{U}".into(),
            comments: vec![],
            count: 0,
        }
    );
    // Unflagging takes a card off.
    assert!(flagged(with_threads().skip(1).take(1), &Locale::english()).is_empty());
}

#[test]
fn a_swedish_set_names_its_issues_and_flagged_cards_in_swedish() {
    let giant = Card::from_toml(
        "name = \"Giant of Hesterslid\"\nflag = true\n\n[lang.sv]\nname = \"Jätten från Hesterslid\"\n",
    )
    .unwrap();
    let (sv, en) = (Locale::built_in("sv"), Locale::english());
    let on_card = issue("giant_of_hesterslid.toml", "no-art", Severity::Warn);
    assert_eq!(row_name(&on_card, Some(&giant), &sv), "Jätten från Hesterslid");
    assert_eq!(row_name(&on_card, Some(&giant), &en), "Giant of Hesterslid");
    // An image matching no card keeps its path.
    let image = Issue { name: "card art/stray.png".into(), ..issue("stray.png", "art-unmatched", Severity::Info) };
    assert_eq!(row_name(&image, None, &sv), "card art/stray.png");

    let path = PathBuf::from("/set/card/giant_of_hesterslid.toml");
    let listed = flagged([(&path, &giant, &[][..])], &sv);
    assert_eq!(listed[0].name, "Jätten från Hesterslid");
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
