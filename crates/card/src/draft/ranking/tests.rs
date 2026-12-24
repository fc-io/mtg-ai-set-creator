use super::*;
use crate::Face;
use crate::draft::{Build, Pick};

// A compact, already-completed log for scoring tests. Each row lists the
// winner first. No table simulation or random collation is needed here.
fn log(id: &str, choices: &[(&str, Source)]) -> Draft {
    let mut d = Draft { id: id.into(), ..Draft::default() };
    for (number, (names, source)) in choices.iter().enumerate() {
        let chosen = d.deal.copies.len();
        for name in names.chars().map(|c| c.to_string()) {
            d.deal.cards.entry(name.clone()).or_insert_with(|| Card::named(&name));
            d.deal.copies.push(name);
        }
        let offered = (chosen..d.deal.copies.len()).collect();
        d.picks.push(Pick { number, chosen, offered, source: source.clone(), ..Pick::default() });
        for id in chosen + 1..d.deal.copies.len() {
            d.picks.push(Pick { chosen: id, offered: vec![id], source: source.clone(), ..Pick::default() });
        }
    }
    d
}

#[test]
fn splits_one_vote_across_distinct_alternatives_and_skips_forced_picks() {
    let d = log("d", &[("AABBC", Source::Human), ("BA", Source::Human), ("DD", Source::Human)]);
    let rows = rank(&[d], Filter::Human);
    assert_eq!(rows.iter().map(|r| r.stem.as_str()).collect::<Vec<_>>(), ["B", "A", "C"]);
    assert_eq!(rows[0].score, 1.0 / 1.5);
    assert_eq!(rows[1].score, 0.5);
    assert_eq!(rows[2].score, 0.0);
    assert_eq!((rows[0].offered, rows[0].picked, rows[0].passed, rows[0].average), (2, 1, 1, 2.0));
    assert_eq!(rows[2].average, 0.0);
    assert!(rows.iter().all(|r| r.provisional));
}

#[test]
fn groups_have_equal_weight_and_local_never_leaks_into_both() {
    let mut choices = vec![("AB", Source::Human), ("AB", Source::Local)];
    choices.extend(vec![("BA", Source::Llm("v1".into())); 7]);
    choices.push(("CD", Source::Llm("v2".into())));
    let drafts = [log("d", &choices)];
    let rows = rank(&drafts, Filter::Both);
    assert_eq!(rows.iter().map(|r| r.stem.as_str()).collect::<Vec<_>>(), ["C", "A", "B", "D"]);
    assert_eq!(rows[0].score, 1.0, "only the model saw C");
    assert_eq!(rows[1].score, 0.5);
    assert_eq!((rows[1].human, rows[1].llm, rows[1].local), (1, 7, 0));
    assert_eq!(rank(&drafts, Filter::Local)[0].local, 1);
    assert_eq!(rank(&drafts, Filter::Human)[0].stem, "A");
    assert_eq!(rank_for_model(&drafts, Filter::Llm, Some("v1"))[0].stem, "B");
    assert_eq!(rank_for_model(&drafts, Filter::Llm, Some("v2"))[0].stem, "C");
}

#[test]
fn only_blind_completed_logs_once_per_id() {
    let d = log("a", &[("AB", Source::Human)]);
    let mut partial = d.clone();
    partial.id = "partial".into();
    partial.picks.pop();
    let excluded = Draft { id: "excluded".into(), excluded: true, ..d.clone() };
    let guided = Draft { id: "guided".into(), guide: vec!["A".into()], ..d.clone() };
    let rows = rank(&[partial, excluded, guided, d.clone(), d], Filter::Both);
    assert_eq!(rows[0].offered, 1);
}

#[test]
fn only_the_selected_finished_build_counts_and_includes_forced_copies() {
    let mut d = log("d", &[("ABA", Source::Human)]);
    let first = Build { main: vec![0, 2], basics: [38, 0, 0, 0, 0], ..Build::default() };
    let last = Build { main: vec![2], basics: [39, 0, 0, 0, 0], ..Build::default() };
    d.builds = vec![first, last];
    let rows = rank(std::slice::from_ref(&d), Filter::Human);
    assert_eq!((rows[0].picked, rows[0].played, rows[0].built), (1, 1, 2));
    assert_eq!((rows[1].played, rows[1].built), (0, 1));
    d.builds = vec![Build::default()];
    assert!(rank(&[d], Filter::Both).iter().all(|r| r.built == 0));
}

#[test]
fn file_identity_and_gameplay_on_either_face_not_printing_details() {
    let mut d = log("first", &[("AB", Source::Human)]);
    d.deal.keywords.insert("Dash".into(), "Pay the cost".into());
    let a = d.deal.cards.get_mut("A").unwrap();
    a.faces.push(Face { name: "Back".into(), rules_text: Some("Dash {R}".into()), ..Face::default() });
    let mut art = Draft { id: "art".into(), ..d.clone() };
    let a = art.deal.cards.get_mut("A").unwrap();
    a.art = Some("new.png".into());
    a.collector_number = Some("400".into());
    a.faces[0].flavor_text = Some("A change of scenery.".into());
    art.deal.keywords.insert("Ash".into(), "Not in Dash".into());
    let mut keyword = Draft { id: "keyword".into(), ..d.clone() };
    keyword.deal.keywords.insert("Dash".into(), "Pay twice".into());
    let mut cost = Draft { id: "cost".into(), ..d.clone() };
    cost.deal.cards.get_mut("A").unwrap().mana_cost = Some("{R}".into());
    let mut back = Draft { id: "back".into(), ..d.clone() };
    back.deal.cards.get_mut("A").unwrap().faces[0].rules_text = Some("Dash {U}".into());
    let rows = rank(&[d, art, keyword, cost, back], Filter::Human);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows.iter().filter(|r| r.stem == "A").map(|r| &r.revision).collect::<HashSet<_>>().len(), 4);
    assert!(rows.iter().any(|r| r.stem == "A" && r.offered == 2));
    assert!(rows.iter().any(|r| r.stem == "B" && r.offered == 5));
}
