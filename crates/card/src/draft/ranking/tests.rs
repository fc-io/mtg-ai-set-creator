use super::*;
use crate::Face;
use crate::draft::Pick;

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
    // B won the second pick, which counts a little less than the first.
    let second = pick_weight(1);
    assert_eq!(rows[0].score, second / (second + 0.5));
    assert_eq!(rows[1].score, 1.0 / (1.0 + second));
    assert_eq!(rows[2].score, 0.0);
    assert_eq!((rows[0].first, rows[1].first), (0, 1));
    assert_eq!((rows[0].offered, rows[0].picked, rows[0].passed, rows[0].average), (2, 1, 1, 2.0));
    assert_eq!(rows[2].average, 0.0);
    assert!(rows.iter().all(|r| r.provisional));
}

#[test]
fn a_pick_counts_less_the_more_cards_its_drafter_already_held() {
    assert_eq!(pick_weight(0), 1.0);
    let (eighth, pack_two, pack_three) = (pick_weight(7), pick_weight(15), pick_weight(30));
    assert!(eighth > pack_two && pack_two > pack_three && pick_weight(10_000) >= WEIGHT_FLOOR);
    assert!((0.44..0.47).contains(&pack_two) && (0.30..0.32).contains(&pack_three), "{pack_two} {pack_three}");

    // A over B as the first pick of the draft, B over A opening the second
    // 15-card pack: the same two choices, but A's was made with a free hand.
    let mut d = log("d", &[("AB", Source::Human), ("BA", Source::Human)]);
    d.deal.packs = vec![(0..15).collect()];
    let later = d.picks.iter_mut().filter(|p| p.offered.len() > 1).nth(1).unwrap();
    (later.round, later.number) = (1, 0);
    let rows = rank(std::slice::from_ref(&d), Filter::Human);
    assert_eq!(rows.iter().map(|r| r.stem.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    assert_eq!(rows[0].score, 1.0 / (1.0 + pack_two));
    assert_eq!(rows[1].score, pack_two / (pack_two + 1.0));
    // Raw counts stay counts, and only the draft's very first pick is a first pick.
    assert_eq!((rows[0].offered, rows[0].picked, rows[0].first), (2, 1, 1));
    assert_eq!((rows[1].picked, rows[1].first, rows[1].average), (1, 0, 1.0));
    // Arena has no packs: its offers count by how many came before.
    d.deal.packs.clear();
    let later = d.picks.iter_mut().filter(|p| p.offered.len() > 1).nth(1).unwrap();
    (later.round, later.number) = (0, 15);
    assert_eq!(rank(&[d], Filter::Human)[0].score, 1.0 / (1.0 + pack_two));
}

#[test]
fn llm_picks_only_break_ties_between_people_and_local_never_leaks_into_both() {
    // People take A over B and C over D, once each, and never see E or F.
    // LLMs take B over A, C over D and F over E forty times each.
    let mut choices = vec![("AB", Source::Human), ("CD", Source::Human), ("AB", Source::Local)];
    for names in ["BA", "CD", "FE"] {
        choices.extend(vec![(names, Source::Llm("v1".into())); 40]);
    }
    choices.push(("GH", Source::Llm("v2".into())));
    let drafts = [log("d", &choices)];
    let rows = rank(&drafts, Filter::Both);
    let order: Vec<_> = rows.iter().map(|r| r.stem.as_str()).collect();
    // A and C are level on people's picks, as are B and D: the LLMs order
    // each pair (C and B are the ones they take), but never lift B over A.
    // Cards no person was offered sit in the middle, in the LLMs' order.
    assert_eq!(order, ["C", "A", "F", "G", "E", "H", "B", "D"]);
    let row = |stem: &str| rows.iter().find(|r| r.stem == stem).unwrap();
    assert_eq!((row("A").score, row("B").score), (1.0, 0.0), "forty LLM picks change nothing");
    assert_eq!((row("C").tiebreak, row("A").tiebreak), (1.0, 0.0));
    assert_eq!((row("F").score, row("F").tiebreak, row("F").human), (NEUTRAL, 1.0, 0));
    assert_eq!((row("E").score, row("E").tiebreak), (NEUTRAL, 0.0));
    assert!(row("F").provisional && row("A").provisional, "one pick by a person is still a small sample");
    assert_eq!((row("A").human, row("A").llm, row("A").local), (1, 40, 0));
    assert_eq!(rank(&drafts, Filter::Local)[0].local, 1);
    assert_eq!(rank(&drafts, Filter::Human)[0].stem, "A");
    // On their own the LLMs are ranked by their own picks, with no tie-break.
    let llm = rank_for_model(&drafts, Filter::Llm, Some("v1"));
    assert_eq!((llm[0].score, llm[0].tiebreak), (1.0, NEUTRAL));
    assert_eq!(rank_for_model(&drafts, Filter::Llm, Some("v1"))[0].stem, "B");
    assert_eq!(rank_for_model(&drafts, Filter::Llm, Some("v2"))[0].stem, "G");
    // Arena offers are weighted, not ordered: the combined history is people's alone.
    let stems =
        |filter| arena_scores(&drafts, filter).into_iter().map(|s| (s.stem, s.score, s.samples)).collect::<Vec<_>>();
    assert_eq!(stems(Filter::Both), stems(Filter::Human));
    assert_eq!(stems(Filter::Both).len(), 4);
}

#[test]
fn scores_a_rounding_error_apart_are_level_and_the_tie_break_decides() {
    let row = |name: &str, score: f64, tiebreak: f64| Row { name: name.into(), score, tiebreak, ..Row::default() };
    let mut rows = [row("A", 0.6, 0.2), row("B", 0.6 + 1e-13, 0.1), row("C", 0.6 - 1e-13, 0.9), row("D", 0.61, 0.0)];
    rows.sort_by(order);
    assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["D", "C", "A", "B"]);
    // Level on both: by name, so the order never depends on the input's.
    let mut rows = [row("B", 0.5, 0.5 + 1e-13), row("A", 0.5, 0.5)];
    rows.sort_by(order);
    assert_eq!(rows[0].name, "A");
    // A real difference still counts.
    let mut rows = [row("A", 0.6, 1.0), row("B", 0.6 + 1e-6, 0.0)];
    rows.sort_by(order);
    assert_eq!(rows[0].name, "B");
}

fn unfinished(id: &str, choices: &[(&str, Source)]) -> Draft {
    let mut d = log(id, choices);
    assert_eq!(d.picks.pop().unwrap().offered.len(), 1);
    assert!(!d.complete());
    d
}

#[test]
fn each_tier_only_orders_cards_left_level_by_every_higher_tier() {
    use Source::Human;
    let bot = || Source::Llm("v1".into());
    // At each level a new pair is decided, opposing all earlier choices.
    // The final pair is decided only by an unfinished LLM draft.
    let history = [
        log("finished", &[("BA", Human), ("AB", bot()), ("CD", bot()), ("FE", bot())]),
        unfinished("open", &[("AB", Human), ("DC", Human), ("EF", bot()), ("HG", bot())]),
    ];
    let rows = rank(&history, Filter::Both);
    let stems = rows.iter().map(|r| r.stem.as_str()).collect::<Vec<_>>();
    assert_eq!(stems, ["B", "D", "F", "H", "G", "E", "C", "A"]);
    assert_eq!(rows[1].unfinished_human, Some(1.0));
    assert_eq!(rows[1].tiebreak, 0.0);
    assert_eq!(rows[2].unfinished_llm, Some(0.0));
    assert_eq!(rows[3].unfinished_llm, Some(1.0));
    assert_eq!(rows[3].score, NEUTRAL);
    assert_eq!(rows[3].offered, 1);
    assert_eq!(rank_for_model(&history, Filter::Both, Some("v2")).len(), 4);
    assert_eq!(rank(&history, Filter::Human).len(), 4);
    assert_eq!(rank(&history, Filter::Llm).len(), 8);
}

#[test]
fn finishing_a_guided_draft_moves_its_picks_instead_of_adding_votes() {
    let mut d = unfinished("d", &[("AB", Source::Human), ("BA", Source::Llm("v1".into()))]);
    d.guide = vec!["B".into()];
    let first = &rank(std::slice::from_ref(&d), Filter::Both)[0];
    assert_eq!((&*first.stem, first.score, first.offered), ("A", NEUTRAL, 2));
    assert_eq!((first.unfinished_human, first.unfinished_llm), (Some(1.0), Some(0.0)));
    d.picks.push(Pick { chosen: 3, offered: vec![3], ..Pick::default() });
    assert!(d.complete());
    let first = &rank(&[d], Filter::Both)[0];
    assert_eq!((first.score, first.tiebreak, first.offered), (1.0, 0.0, 2));
    assert_eq!((first.unfinished_human, first.unfinished_llm), (None, None));
}

#[test]
fn count_each_active_log_once_but_keep_arena_sampling_separate() {
    let d = log("a", &[("AB", Source::Human)]);
    let partial = unfinished("partial", &[("BA", Source::Human)]);
    let closed = Draft { id: "closed".into(), closed: true, ..partial.clone() };
    let excluded = Draft { id: "excluded".into(), excluded: true, ..d.clone() };
    let guided = Draft { id: "guided".into(), guide: vec!["A".into()], ..d.clone() };
    let history = [partial, closed, excluded, guided, d.clone(), d];
    let rows = rank(&history, Filter::Both);
    assert_eq!((rows[0].offered, rows[0].picked, rows[0].passed), (3, 2, 1));
    assert_eq!((rows[0].score, rows[0].unfinished_human), (1.0, Some(0.0)));
    assert_eq!(arena_scores(&history, Filter::Both)[0].samples, 1);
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

// Every seat gets the same six one-card packs, with distinct physical copies.
fn sealed() -> Draft {
    let mut d = Draft { id: "sealed".into(), ..Draft::default() };
    d.deal.format = Format::Sealed;
    for name in ["A", "A", "A", "B", "C", "D"] {
        d.deal.cards.insert(name.into(), Card::named(name));
        for _ in 0..SEATS {
            d.deal.packs.push(vec![d.deal.copies.len()]);
            d.deal.copies.push(name.into());
        }
    }
    d
}

fn build(seat: usize, source: Source, packs: &[usize]) -> Build {
    Build {
        seat,
        source,
        main: packs.iter().map(|&i| i * SEATS + seat).collect(),
        basics: [40 - packs.len(), 0, 0, 0, 0],
        side_basics: [0; 5],
        assessment: "Deck".into(),
        strategy_review: "Review".into(),
    }
}

#[test]
fn sealed_counts_one_sample_per_stem_in_the_latest_saved_build_and_no_picks() {
    let mut d = sealed();
    d.working = build(0, Source::Human, &[5]);
    d.builds = vec![build(0, Source::Human, &[4]), build(0, Source::Human, &[2, 3])];
    let drafts = [d];
    assert!(rank(&drafts, Filter::Both).is_empty());
    let scores = arena_scores(&drafts, Filter::Both);
    assert_eq!(scores.len(), 4);
    assert!(scores.iter().all(|s| s.samples == 1));
    let score = |stem: &str| scores.iter().find(|s| s.stem == stem).unwrap().score;
    assert_eq!(score("A"), 0.5, "one of three copies matches the pool rate of two of six");
    assert_eq!((score("B"), score("C"), score("D")), (1.0, 0.0, 0.0));
}

#[test]
fn arena_combines_evidence_within_each_source_and_takes_only_peoples_when_combined() {
    let mut d = sealed();
    d.builds = vec![
        build(0, Source::Human, &[0, 2]),
        build(1, Source::Llm("v1".into()), &[0, 1, 2]),
        build(2, Source::Local, &[3]),
    ];
    let drafts = [log("picks", &[("BA", Source::Human)]), d];
    let a = |filter| arena_scores(&drafts, filter).into_iter().find(|s| s.stem == "A").unwrap();
    // Two of three A's played at a pool rate of 1/3: 4/9 win, 1/9 loss, plus one full pick loss.
    let human = a(Filter::Human);
    assert_eq!(human.samples, 2);
    assert!((human.score - 2.0 / 7.0).abs() < 1e-12);
    assert_eq!(a(Filter::Llm).score, 1.0);
    assert_eq!(a(Filter::Local).score, 0.0);
    let both = a(Filter::Both);
    assert_eq!((both.samples, both.score), (human.samples, human.score));
    assert_eq!(rank(&drafts, Filter::Both), rank(&drafts[..1], Filter::Both));
}

#[test]
fn sealed_uses_the_latest_build_source_even_after_switching_to_local_bots() {
    let mut d = sealed();
    d.local = true;
    d.builds.push(build(1, Source::Llm("v1".into()), &[3]));
    assert_eq!(arena_scores(std::slice::from_ref(&d), Filter::Llm).len(), 4);
    d.builds.push(build(1, Source::Local, &[4]));
    assert!(arena_scores(std::slice::from_ref(&d), Filter::Llm).is_empty());
    assert!(arena_scores(&[d], Filter::Both).is_empty());
}

#[test]
fn sealed_skips_unusable_builds_and_sessions_and_separates_revisions() {
    let mut d = sealed();
    d.builds.push(build(0, Source::Human, &[0]));
    let mut partial = Draft { id: "partial".into(), ..d.clone() };
    partial.deal.packs.pop();
    let excluded = Draft { id: "excluded".into(), excluded: true, ..d.clone() };
    let guided = Draft { id: "guided".into(), guide: vec!["A".into()], ..d.clone() };
    let mut unusable = Draft { id: "unusable".into(), ..sealed() };
    unusable.working = build(0, Source::Human, &[3]);
    unusable.builds = vec![
        build(0, Source::Human, &[0, 0]), // Reused a physical copy.
        build(1, Source::Llm("v1".into()), &[]),
        build(2, Source::Llm("v1".into()), &[0, 1, 2, 3, 4, 5]),
    ];
    let mut picks = log("picks", &[("BA", Source::Human)]);
    picks.deal.cards.get_mut("A").unwrap().mana_cost = Some("{R}".into());
    let scores = arena_scores(&[partial, excluded, guided, unusable, d.clone(), d, picks], Filter::Both);
    let a: Vec<_> = scores.iter().filter(|s| s.stem == "A").collect();
    assert_eq!(a.len(), 2);
    assert_ne!(a[0].revision, a[1].revision);
    assert!(a.iter().all(|s| s.samples == 1));
    assert_eq!(scores.iter().find(|s| s.stem == "B").unwrap().samples, 2);
}
