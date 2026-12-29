//! The Pick order and Set analytics pages, in panes: the order is the
//! drafts' own, sorting and filtering keep the ranks, the Balance test runs
//! and clears, and a draft that can't be read is named.
use super::super::pane::Part;
use super::super::pane::tests::{Shown, init, sample};
use super::super::tests::sample_copy;
use super::*;
// Not `gpui_kit::test`, which `super::*` brings.
use core::prelude::v1::test;
use gpui_kit::TestAppContext;
use std::sync::{Arc, Mutex};

/// A saved Booster draft of the sample set at `root` with `picks` a seat:
/// you at the first seat, an LLM at the others, all built once it is whole.
fn drafted(root: &Path, seed: u64, picks: usize) -> Draft {
    let deal = draft::supply::deal(&sample(), "draft-night", true, Some(seed), 15).unwrap();
    let mut d = Draft { id: store::new_id(), deal, model: "Test model".into(), ..Default::default() };
    let source = |seat: usize| if seat == 0 { Source::Human } else { Source::Llm("Test model".into()) };
    for _ in 0..picks {
        for seat in 0..SEATS {
            let turn = d.turn(seat).unwrap();
            // You don't draft as the bots do, so the two orders differ.
            let id = if seat == 0 {
                turn.offered[(turn.number * 5 + turn.round) % turn.offered.len()]
            } else {
                deck::local_pick(&d, seat, &turn.offered).0
            };
            d.lock(seat, turn, id, source(seat), "Fits".into(), "Curve".into()).unwrap();
        }
    }
    if d.complete() {
        for seat in 0..SEATS {
            let build = Build { source: source(seat), ..deck::local_build(&d, seat) };
            d.builds.push(build);
        }
    }
    store::save(root, &d).unwrap();
    d
}

/// A copy of the sample set with two whole drafts and one barely begun.
fn with_history() -> tempfile::TempDir {
    let dir = sample_copy(&["draft-night"]);
    drafted(dir.path(), 5, 45);
    drafted(dir.path(), 6, 45);
    drafted(dir.path(), 7, 4);
    dir
}

fn open(part: Part, root: &Path, cx: &mut TestAppContext) -> Shown {
    let view = cx.update(|cx| DraftView::open_part(part, root, None, cx)).unwrap();
    Shown::new(view, 1200., cx)
}

fn places(shown: &mut Shown) -> Vec<usize> {
    shown.view.update(&mut shown.cx, |v, cx| v.order_shown(cx).to_vec())
}

fn rows(shown: &Shown) -> Vec<Row> {
    shown.view.read_with(&shown.cx, |v, _| v.ranked(v.filter).to_vec())
}

fn by(shown: &mut Shown, heading: &str) {
    shown.click(SharedString::from(format!("order-by-{heading}")));
}

/// The files the page asks an editor to open.
fn opened(shown: &mut Shown) -> Arc<Mutex<Vec<PathBuf>>> {
    let files = Arc::new(Mutex::new(vec![]));
    let heard = files.clone();
    let view = shown.view.clone();
    shown.cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &DraftEvent, _| {
            if let DraftEvent::Open(path) = event {
                heard.lock().unwrap().push(path.clone());
            }
        })
        .detach();
    });
    files
}

#[gpui_kit::test]
fn the_order_is_the_drafts_ranking_for_every_source(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let history = store::load(dir.path()).unwrap();
    let mut shown = open(Part::PickOrder, dir.path(), cx);
    let mut orders = vec![];
    for (i, (filter, _)) in super::super::review::SOURCES.into_iter().enumerate() {
        shown.click(("filter", i));
        let ranked = ranking::rank(&history, filter);
        assert!(ranked.len() > 20, "{filter:?}");
        assert_eq!(rows(&shown), ranked, "{filter:?}");
        assert_eq!(places(&mut shown), (0..ranked.len()).collect::<Vec<_>>());
        assert!(
            shown.bounds(("order-row", 0usize)).unwrap().top() < shown.bounds(("order-row", 1usize)).unwrap().top()
        );
        // What Copy takes: the line it always was.
        shown.click("copy-rank");
        let text = shown.cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())).unwrap();
        let r = &ranked[0];
        let first = format!("1\t{}\t{}\t{}", r.name, rank_score(r, filter, 1), r.revision);
        assert_eq!((text.lines().next(), text.lines().count()), (Some(&*first), ranked.len()));
        orders.push(ranked.iter().map(|r| r.stem.clone()).collect::<Vec<_>>());
    }
    assert!(orders[0] != orders[1], "the sources differ");
}

#[gpui_kit::test]
fn headings_sort_and_the_third_click_restores_the_pick_order(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let mut shown = open(Part::PickOrder, dir.path(), cx);
    shown.click(("filter", 0usize));
    let rows = rows(&shown);
    let ranks: Vec<usize> = (0..rows.len()).collect();
    by(&mut shown, "Picks/offers");
    let most = places(&mut shown);
    assert!(most != ranks && most.windows(2).all(|p| rows[p[0]].picked >= rows[p[1]].picked));
    // Ties stay in the pick order.
    assert!(most.windows(2).all(|p| rows[p[0]].picked > rows[p[1]].picked || p[0] < p[1]));
    by(&mut shown, "Picks/offers");
    assert!(places(&mut shown).windows(2).all(|p| rows[p[0]].picked <= rows[p[1]].picked));
    by(&mut shown, "Picks/offers");
    assert_eq!(places(&mut shown), ranks);
    // Never picked is last whichever way the average goes.
    let never = rows.iter().filter(|r| r.picked == 0).count();
    assert!(never > 0);
    for _ in 0..2 {
        by(&mut shown, "Avg. pick");
        let order = places(&mut shown);
        assert!(order[order.len() - never..].iter().all(|&p| rows[p].picked == 0));
    }
    by(&mut shown, "Rank");
    assert_eq!(places(&mut shown), ranks.iter().rev().copied().collect::<Vec<_>>());
    by(&mut shown, "Rank");
    assert_eq!(places(&mut shown), ranks);
    by(&mut shown, "Card");
    let names: Vec<_> = places(&mut shown).into_iter().map(|p| rows[p].name.to_lowercase()).collect();
    assert!(names.is_sorted());
}

#[gpui_kit::test]
fn filters_and_the_search_keep_the_sets_ranks(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let mut shown = open(Part::PickOrder, dir.path(), cx);
    let rows = rows(&shown);
    let card = |shown: &Shown, place: usize| shown.view.read_with(&shown.cx, |v, _| v.row_card(&rows[place]).clone());
    let filters = shown.view.read_with(&shown.cx, |v, _| v.order.filters.clone().unwrap());
    let set = |shown: &mut Shown, change: fn(&mut card::filter::CardFilter)| {
        filters.update(&mut shown.cx, |state, cx| state.change(change, cx));
        shown.draw();
    };
    set(&mut shown, |f| f.rarities = vec!["common".into()]);
    let commons = places(&mut shown);
    assert!(!commons.is_empty() && commons.len() < rows.len() && commons.is_sorted());
    assert!(commons.iter().all(|&p| card(&shown, p).rarity().name() == "common"));
    // A row is named by its rank in the set, not its place on the page.
    let hidden = (0..rows.len()).find(|p| !commons.contains(p)).unwrap();
    assert!(shown.bounds(("order-row", commons[0])).is_some() && shown.bounds(("order-row", hidden)).is_none());
    set(&mut shown, |f| f.types = vec!["creature".into()]);
    let creatures = places(&mut shown);
    assert!(!creatures.is_empty() && creatures.len() < commons.len());
    assert!(creatures.iter().all(|&p| card(&shown, p).type_line.as_deref().unwrap_or_default().contains("Creature")));
    set(&mut shown, card::filter::CardFilter::clear);
    set(&mut shown, |f| f.colors = "R".into());
    assert!((1..rows.len()).contains(&places(&mut shown).len()));
    set(&mut shown, card::filter::CardFilter::clear);
    // Typed in the search box.
    let input = shown.view.read_with(&shown.cx, |v, _| v.order.search.clone().unwrap());
    shown.cx.update(|window, cx| input.focus_handle(cx).focus(window, cx));
    let name = rows[3].name.clone();
    shown.cx.simulate_input(&name);
    shown.draw();
    let found = places(&mut shown);
    assert!(found.contains(&3) && found.len() < rows.len(), "{name}: {found:?}");
    // The editor's filter, kept in the set, isn't this one.
    assert!(!dir.path().join(".mtg/session.toml").exists());
}

#[gpui_kit::test]
fn cards_show_as_a_grid_and_a_double_click_opens_one(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let mut shown = open(Part::PickOrder, dir.path(), cx);
    let files = opened(&mut shown);
    let rows = rows(&shown);
    let file = |place: usize| card::card_ids::card_path(shown_root(&dir).as_path(), &rows[place].stem).unwrap();
    shown.click(("order-row", 1usize));
    assert!(files.lock().unwrap().is_empty(), "one click opens nothing");
    shown.double_click(("order-row", 1usize));
    shown.click("order-cards");
    let (a, b) = (shown.bounds(("order-card", 0usize)).unwrap(), shown.bounds(("order-card", 1usize)).unwrap());
    assert!(a.top() == b.top() && a.right() <= b.left() && b.right() <= px(1200.), "{a:?} {b:?}");
    assert!(shown.bounds(("order-row", 0usize)).is_none());
    shown.double_click(("order-card", 0usize));
    assert_eq!(*files.lock().unwrap(), [file(1), file(0)]);
}

fn shown_root(dir: &tempfile::TempDir) -> PathBuf {
    card::platform::canonical_or_same(dir.path())
}

#[gpui_kit::test]
fn a_new_pick_ranks_and_a_broken_draft_is_named_until_it_reads(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let root = shown_root(&dir);
    let mut pages = [open(Part::PickOrder, &root, cx), open(Part::Analytics, &root, cx)];
    let more = drafted(&root, 8, 45);
    let file = root.join(format!("drafts/{}.json", more.id));
    let whole = std::fs::read(&file).unwrap();
    let changed = |pages: &mut [Shown; 2]| {
        for page in pages {
            page.view.update(&mut page.cx, |v, cx| v.files_changed(&[file.clone()].into(), None, false, cx));
            page.draw();
        }
    };
    changed(&mut pages);
    let ranked = ranking::rank(&store::load(&root).unwrap(), Filter::Both);
    assert_eq!(rows(&pages[0]), ranked);
    std::fs::write(&file, b"<<<<<<< ours").unwrap();
    changed(&mut pages);
    for page in &mut pages {
        assert!(page.bounds(("unread-draft", 0usize)).is_some());
        assert!(page.bounds(("order-row", 0usize)).is_none() && page.bounds(("rank", 0usize)).is_none());
        assert!(page.bounds(("filter", 0usize)).is_none());
        page.view.read_with(&page.cx, |v, _| {
            let said = v.unread.as_ref().unwrap().said();
            assert!(said.len() == 1 && said[0].contains(&more.id) && said[0].contains("expected value"), "{said:?}");
        });
    }
    // The Balance test needs no drafts.
    assert!(pages[1].bounds(("batch", 5usize)).is_some());
    std::fs::write(&file, whole).unwrap();
    changed(&mut pages);
    assert!(pages[0].bounds(("order-row", 0usize)).is_some() && pages[1].bounds(("rank", 0usize)).is_some());
    assert!(pages.iter().all(|page| page.view.read_with(&page.cx, |v, _| v.unread.is_none())));
}

#[gpui_kit::test]
fn the_balance_test_runs_reports_and_clears(cx: &mut TestAppContext) {
    init(cx);
    let dir = sample_copy(&["draft-night", "second"]);
    let mut shown = open(Part::Analytics, dir.path(), cx);
    let files = opened(&mut shown);
    let report = |shown: &Shown| {
        shown.view.read_with(&shown.cx, |v, _| v.batch_report().map(|r| (r.tables, r.decks.values().sum::<usize>())))
    };
    shown.click(("batch", 5usize));
    assert_eq!((report(&shown), shown.bounds("cancel-batch").is_some()), (Some((5, 40)), false));
    // Nothing is saved, so nothing is ranked.
    assert!(!dir.path().join("drafts").exists());
    shown.click(("batch-card", 0usize));
    assert_eq!(files.lock().unwrap().len(), 1);
    // Another source, or other packs: the report was of the last ones.
    shown.click(("batch-source", 1usize));
    assert_eq!(report(&shown), None);
    shown.click(("batch", 5usize));
    assert!(report(&shown).is_some());
    shown.click("batch-shuffle");
    assert_eq!(report(&shown), None);
    // Left while it runs, it stops; back again, it is as new.
    shown.view.update(&mut shown.cx, |v, cx| {
        v.balance_run(25, cx).unwrap();
        assert!(v.batch_running());
        v.navigate(Page::Rank);
        assert!(!v.batch_running());
        v.navigate(Page::Analytics);
    });
    shown.draw();
    assert_eq!(report(&shown), None);
    // Print runs gone meanwhile: why, and no report.
    std::fs::remove_dir_all(dir.path().join("print runs")).unwrap();
    shown.click(("batch", 5usize));
    let problems = shown.view.read_with(&shown.cx, |v, _| v.batch_problems().to_vec());
    assert!(!problems.is_empty() && report(&shown).is_none(), "{problems:?}");
}

#[gpui_kit::test]
fn every_card_named_in_set_analytics_opens(cx: &mut TestAppContext) {
    init(cx);
    let dir = with_history();
    let mut shown = open(Part::Analytics, dir.path(), cx);
    let files = opened(&mut shown);
    shown.click(("gap-card", 0usize));
    shown.click(("rank", 0usize));
    assert_eq!(files.lock().unwrap().len(), 2);
}

#[test]
fn a_dash_sorts_last_and_level_scores_keep_their_order() {
    let row = |name: &str, score: f64, human: usize, built: usize| Row {
        name: name.into(),
        score,
        human,
        built,
        ..Default::default()
    };
    let rows = [row("a", 0.8, 9, 0), row("b", 0.5 + 1e-12, 9, 4), row("c", 0.5, 9, 2), row("d", 0.5, 0, 0)];
    let by = |sort, filter| {
        let mut places = vec![0, 1, 2, 3];
        sorted(&mut places, &rows, filter, sort, |r| r.name.clone());
        places
    };
    assert_eq!(by((Column::Score, false), Filter::Both), [1, 2, 0, 3]);
    assert_eq!(by((Column::Score, true), Filter::Both), [0, 1, 2, 3]);
    // One group's own order has a score for every card.
    assert_eq!(by((Column::Score, false), Filter::Human), [1, 2, 3, 0]);
    assert_eq!(by((Column::Main, true), Filter::Both), [1, 2, 0, 3]);
}
