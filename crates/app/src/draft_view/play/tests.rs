// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use super::super::{DraftEvent, DraftView, Page};
use super::builder::Drag;
use super::menu::{CardAction, Target};
use crate::deck_sections::Under;
use card::draft::layout::{Slot, Sort, Spot};
use card::draft::{self, Deal, Draft, Id, store};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A set of three cards (one double-faced) and a print run of 24 of each,
/// dealt as 24 packs of three.
fn cube() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["card", "print runs"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    fs::write(root.join("set.toml"), "name='Test'").unwrap();
    fs::write(root.join("card/a.toml"), BOLT).unwrap();
    fs::write(
        root.join("card/b.toml"),
        "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'\npower='2'\ntoughness='2'\narchetype=['beasts']",
    )
    .unwrap();
    fs::write(
        root.join("card/c.toml"),
        "name='Day'\nlayout='transform'\nmana_cost='{W}'\ntype_line='Enchantment'\nrules_text='Draw a card.'\n\
         [[faces]]\nname='Night'\ntype_line='Enchantment'\nrules_text='Discard a card.'",
    )
    .unwrap();
    let run = "kind='print-run'\n[sheet]\norder='list'\ncards=['24 a','24 b','24 c']";
    fs::write(card::print_run::run_path(root, "cube"), run).unwrap();
    dir
}
const BOLT: &str = "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Deal 3 damage.'";

fn start(cx: &mut TestAppContext, root: &Path, deal: Deal) -> Entity<DraftView> {
    let view = cx.new(|cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root.to_owned(), None, cx));
    view.update(cx, |v, cx| {
        v.preview = Some(deal);
        v.local = true;
        v.start(cx).unwrap();
    });
    cx.run_until_parked();
    view
}

/// The sample set's Sealed pool, in a set folder of its own.
fn sealed(cx: &mut TestAppContext, root: &Path) -> Entity<DraftView> {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::sealed(&sample, "draft-night", true, Some(91), 15).unwrap();
    start(cx, root, deal)
}

fn opened(cx: &mut TestAppContext, view: &Entity<DraftView>) -> Rc<RefCell<Vec<PathBuf>>> {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = opened.clone();
    cx.update(|cx| {
        cx.subscribe(view, move |_, event: &DraftEvent, _| {
            if let DraftEvent::Open(path) = event {
                seen.borrow_mut().push(path.clone());
            }
        })
        .detach()
    });
    opened
}

fn on_disk(v: &DraftView) -> Draft {
    let d = v.current.as_ref().unwrap();
    let disk = store::read(&v.root, &d.id).unwrap();
    assert_eq!(&disk, d);
    disk
}

#[gpui_kit::test]
fn hovering_a_card_previews_it_and_a_click_only_selects_it(cx: &mut TestAppContext) {
    let set = cube();
    let deal = draft::supply::deal(set.path(), "cube", false, None, 3).unwrap();
    let view = start(cx, set.path(), deal);
    let opened = opened(cx, &view);
    view.update(cx, |v, cx| {
        let d = v.current.clone().unwrap();
        let offered = d.turn(0).unwrap().offered;
        assert_eq!(v.previewed(&d), None, "nothing to preview before a hover");
        let under = Under { part: None, slot: Slot::Card(offered[0]), nth: 0, width: 100. };
        crate::deck_sections::Sections::pointed_at(v, &under);
        assert_eq!(v.previewed(&d), Some(offered[0]), "the preview keeps the last card");
        v.click_offer(offered[1], 1, cx);
        assert_eq!((v.focus, v.previewed(&d)), (Some(offered[1]), Some(offered[1])));
        let d = on_disk(v);
        assert!(d.turn(0).is_some() && d.working.main.is_empty(), "a click picks nothing");
        v.click_offer(offered[1], 2, cx);
        assert_eq!(on_disk(v).working.main, [offered[1]], "a double-click picks to the main deck");
    });
    assert!(opened.borrow().is_empty(), "nothing opened in the editor");
}

#[gpui_kit::test]
fn each_right_click_item_does_what_it_says(cx: &mut TestAppContext) {
    let set = cube();
    let root = set.path().to_owned();
    let deal = draft::supply::deal(&root, "cube", false, None, 3).unwrap();
    let view = start(cx, &root, deal);
    let opened = opened(cx, &view);
    let labels = |v: &DraftView, target| {
        let d = v.current.as_ref().unwrap();
        v.menu_items(d, target).into_iter().flatten().map(|(label, _)| label).collect::<Vec<_>>()
    };
    let first = view.update(cx, |v, cx| {
        let offered = v.current.as_ref().unwrap().turn(0).unwrap().offered;
        let id = offered[0];
        let target = Target::Card(id);
        assert_eq!(labels(v, target), ["Pick to Main Deck", "Pick to Sideboard", "Watch This Copy", "Edit Card"]);
        v.act(target, CardAction::Watch, cx).unwrap();
        assert_eq!(on_disk(v).watched, [id]);
        assert!(labels(v, target).contains(&"Stop Watching"));
        v.act(target, CardAction::StopWatching, cx).unwrap();
        assert!(on_disk(v).watched.is_empty());
        let before = on_disk(v);
        v.act(target, CardAction::Edit, cx).unwrap();
        assert_eq!(on_disk(v), before, "editing a card never changes the draft");
        v.act(target, CardAction::PickSide, cx).unwrap();
        let d = on_disk(v);
        assert!(d.pool(0).contains(&id) && d.working.main.is_empty());
        id
    });
    let stem = view.read_with(cx, |v, _| v.current.as_ref().unwrap().deal.copies[first].clone());
    assert_eq!(*opened.borrow(), [root.join(format!("card/{stem}.toml"))]);
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let id = v.current.as_ref().unwrap().turn(0).unwrap().offered[0];
        v.act(Target::Card(id), CardAction::PickMain, cx).unwrap();
        assert_eq!(on_disk(v).working.main, [id]);
        assert_eq!(labels(v, Target::Card(id)), ["Edit Card", "Move to Sideboard"]);
        v.act(Target::Card(id), CardAction::ToSideboard, cx).unwrap();
        assert!(on_disk(v).working.main.is_empty());
        assert_eq!(labels(v, Target::Card(first)), ["Edit Card", "Move to Main Deck"]);
        v.act(Target::Card(first), CardAction::ToMain, cx).unwrap();
        assert_eq!(on_disk(v).working.main, [first]);
        assert_eq!(
            labels(v, Target::Basic(true, 2, 0)),
            ["Edit Card", "Add Copy", "Add up to 4 copies", "Remove This Copy", "Remove All Copies"]
        );
        v.act(Target::Basic(true, 2, 0), CardAction::AddBasic, cx).unwrap();
        v.act(Target::Basic(true, 2, 0), CardAction::AddBasic, cx).unwrap();
        v.act(Target::Basic(true, 2, 0), CardAction::RemoveBasic, cx).unwrap();
        let d = on_disk(v);
        assert_eq!(d.working.basics, [0, 0, 1, 0, 0]);
        assert!(d.layout.find(Slot::Basic(2)).is_some_and(|(main, ..)| main));
        v.act(Target::Basic(false, 2, 0), CardAction::AddBasic, cx).unwrap();
        v.act(Target::Basic(true, 2, 0), CardAction::AddToFour, cx).unwrap();
        v.act(Target::Basic(true, 2, 0), CardAction::AddToFour, cx).unwrap();
        let d = on_disk(v);
        assert_eq!((d.working.basics[2], d.working.side_basics[2]), (4, 1));
        v.page = Page::Replay;
        assert_eq!(labels(v, Target::Card(first)), ["Follow This Copy", "Edit Card"]);
        v.act(Target::Card(first), CardAction::Follow, cx).unwrap();
        assert_eq!((v.seat, v.pos), (0, 0));
        assert!(v.notice.contains("Main deck") || v.notice.contains("No saved build"), "{}", v.notice);
    });
}

#[gpui_kit::test]
fn dragging_cards_rearranges_the_deck_area_and_the_deck_follows_its_columns(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let view = sealed(cx, folder.path());
    view.update(cx, |v, cx| {
        let d = v.current.clone().unwrap();
        let main: Vec<Id> = d.pool(0)[..20].to_vec();
        v.edit_deck(cx, |b| b.main = main.clone()).unwrap();
        let owner = d.id.clone();
        // As it is dragged: from where it lies.
        let drag = |v: &DraftView, slot| {
            let from = v.current.as_ref().unwrap().layout.find(slot).map(|(main, ..)| main);
            Drag { owner: owner.clone(), from, slot, nth: 0, with: Default::default(), grab: Default::default() }
        };
        let d = on_disk(v);
        assert_eq!(d.layout.main.sort, Sort::Cost);
        let columns = d.layout.main.columns.clone();
        let big = (0..columns.len()).max_by_key(|&c| columns[c].len()).unwrap();
        assert!(columns[big].len() > 1);
        // Within a column: the bottom card to the top.
        let bottom = *columns[big].last().unwrap();
        v.drop_card(&drag(v, bottom), true, Spot::Flat(big, 0), cx).unwrap();
        let d = on_disk(v);
        assert_eq!(d.layout.main.columns[big][0], bottom);
        assert_eq!(d.layout.main.sort, Sort::Custom);
        assert_eq!(d.working.main, d.layout.main_cards());
        // Across columns, to the top of the first.
        let other = if big == 0 { 1 } else { 0 };
        v.drop_card(&drag(v, bottom), true, Spot::Flat(other, 0), cx).unwrap();
        let d = on_disk(v);
        assert_eq!(d.layout.main.columns[other][0], bottom);
        assert_eq!(d.working.main[..], d.layout.main_cards()[..]);
        // To the empty column after the last.
        let n = d.layout.main.columns.len();
        v.drop_card(&drag(v, bottom), true, Spot::Flat(n, 0), cx).unwrap();
        let d = on_disk(v);
        assert_eq!(d.layout.main.columns[n], [bottom]);
        assert_eq!(
            *d.working.main.last().unwrap(),
            match bottom {
                Slot::Card(id) => id,
                Slot::Basic(_) => unreachable!(),
            }
        );
        // To the sideboard, and back by double-click's move.
        v.drop_card(&drag(v, bottom), false, Spot::Flat(0, 0), cx).unwrap();
        let d = on_disk(v);
        let Slot::Card(id) = bottom else { unreachable!() };
        assert!(!d.working.main.contains(&id));
        assert_eq!((d.layout.side.columns[0][0], d.layout.side.sort), (bottom, Sort::Custom));
        assert_eq!(d.layout.main.columns[n], [], "an emptied column stays a drop target");
        v.move_card(id, true, cx).unwrap();
        assert!(on_disk(v).working.main.contains(&id));
        // A drag from another draft does nothing.
        let stray = Drag {
            owner: "other".into(),
            from: None,
            slot: bottom,
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_card(&stray, false, Spot::Flat(0, 0), cx).unwrap();
        assert!(on_disk(v).working.main.contains(&id));
    });
}

#[gpui_kit::test]
fn sorting_then_dragging_makes_an_area_custom_and_the_layout_survives_reopening(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().to_owned();
    let view = sealed(cx, &root);
    view.update(cx, |v, cx| {
        let pool = v.current.as_ref().unwrap().pool(0);
        v.edit_deck(cx, |b| b.main = pool[..23].to_vec()).unwrap();
        v.sort_area(false, Sort::Color, cx).unwrap();
        v.sort_area(true, Sort::Color, cx).unwrap();
        let d = on_disk(v);
        assert_eq!((d.layout.main.sort, d.layout.side.sort), (Sort::Color, Sort::Color));
        let card = d.layout.side.columns[1][0];
        v.drop_card(
            &Drag {
                owner: d.id.clone(),
                from: Some(false),
                slot: card,
                nth: 0,
                with: Default::default(),
                grab: Default::default(),
            },
            false,
            Spot::Flat(0, 0),
            cx,
        )
        .unwrap();
        let d = on_disk(v);
        assert_eq!((d.layout.main.sort, d.layout.side.sort), (Sort::Color, Sort::Custom));
        v.navigate(Page::Lobby);
        v.activate(store::read(&root, &d.id).unwrap(), true);
        assert_eq!(v.current.as_ref().unwrap().layout, d.layout, "the same columns after reopening");
        v.sort_area(false, Sort::Cost, cx).unwrap();
        assert_eq!(on_disk(v).layout.side.sort, Sort::Cost);
    });
}

#[gpui_kit::test]
fn a_corrupted_layout_in_the_file_is_repaired_when_the_draft_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().to_owned();
    let view = sealed(cx, &root);
    let (id, pool) = view.update(cx, |v, cx| {
        let pool = v.current.as_ref().unwrap().pool(0);
        v.edit_deck(cx, |b| b.main = pool[..10].to_vec()).unwrap();
        (v.current.as_ref().unwrap().id.clone(), pool)
    });
    let file = root.join(format!("drafts/{id}.json"));
    let mut json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    json["draft"]["layout"] = serde_json::json!({
        "main": {"sort": "custom", "columns": [[pool[0], pool[0], 123_456, "Wastes", pool[40]], [null]]},
        "sideboard": {"columns": [[pool[1]]]}
    });
    fs::write(&file, serde_json::to_string(&json).unwrap()).unwrap();
    view.update(cx, |v, cx| {
        v.navigate(Page::Lobby);
        let d = store::read(&root, &id).unwrap();
        v.activate(d.clone(), true);
        let shown = d.layout.repaired(&d);
        assert_eq!(shown.main_cards().len(), 10);
        assert!(shown.main.columns.iter().flatten().all(|s| matches!(s, Slot::Card(id) if pool[..10].contains(id))));
        assert_eq!(shown.side.columns.iter().flatten().count(), 80);
        // The next change writes the repaired layout.
        v.edit_deck(cx, |b| b.basics[0] = 1).unwrap();
        let d = on_disk(v);
        assert_eq!(d.layout.main_cards(), d.working.main);
        assert_eq!(d.working.main.len(), 10);
    });
}

#[gpui_kit::test]
fn an_added_basic_dragged_to_the_sideboard_moves_there_alone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let view = sealed(cx, folder.path());
    view.update(cx, |v, cx| {
        let pool = v.current.as_ref().unwrap().pool(0);
        v.edit_deck(cx, |b| b.main = pool[..23].to_vec()).unwrap();
        v.edit_deck(cx, |b| b.basics = [9, 0, 0, 8, 0]).unwrap();
        let d = on_disk(v);
        assert_eq!(*d.layout.main.columns.last().unwrap(), [Slot::Basic(3)], "a pile of its own");
        assert_eq!(v.count(&d, true, Slot::Basic(0)), 9);
        let drag = Drag {
            owner: d.id.clone(),
            from: Some(true),
            slot: Slot::Basic(3),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_card(&drag, true, Spot::Flat(0, 0), cx).unwrap();
        assert_eq!(on_disk(v).layout.main.columns[0][0], Slot::Basic(3));
        assert_eq!(on_disk(v).working.basics, [9, 0, 0, 8, 0]);
        v.drop_card(&drag, false, Spot::Flat(0, 0), cx).unwrap();
        let d = on_disk(v);
        assert_eq!((d.working.basics, d.working.side_basics), ([9, 0, 0, 7, 0], [0, 0, 0, 1, 0]));
        assert_eq!((v.count(&d, true, Slot::Basic(3)), v.count(&d, false, Slot::Basic(3))), (7, 1));
        // Its own menu there takes it out again.
        v.act(Target::Basic(false, 3, 0), CardAction::RemoveBasic, cx).unwrap();
        assert_eq!(on_disk(v).working.side_basics, [0; 5]);
        v.edit_deck(cx, |b| b.basics[3] = 0).unwrap();
        assert!(on_disk(v).layout.find(Slot::Basic(3)).is_none());
    });
}

#[gpui_kit::test]
fn the_edited_mark_names_the_changed_fields_and_goes_when_the_card_is_back(cx: &mut TestAppContext) {
    let set = cube();
    let root = set.path().to_owned();
    let deal = draft::supply::deal(&root, "cube", false, None, 3).unwrap();
    let view = start(cx, &root, deal);
    let bolt = root.join("card/a.toml");
    view.update(cx, |v, cx| {
        assert!(v.edited.is_empty(), "nothing edited yet, and dropped fields such as archetypes don't count");
        fs::write(&bolt, "name='Bolt'\nmana_cost='{1}{R}'\ntype_line='Instant'\nrules_text='Deal 4 damage.'").unwrap();
        v.files_changed(&[bolt.clone()].into(), None, true, cx);
        assert_eq!(v.edited.len(), 1);
        let edit = &v.edited["a"];
        assert_eq!(edit.line(), "Edited since this draft: mana cost, rules text");
        let d = v.current.clone().unwrap();
        let id = d.deal.copies.iter().position(|s| s == "a").unwrap();
        assert!(v.edit(&d, id).is_some());
        let bear = d.deal.copies.iter().position(|s| s == "b").unwrap();
        assert!(v.edit(&d, bear).is_none());
        fs::write(&bolt, BOLT).unwrap();
        v.files_changed(&[bolt.clone()].into(), None, true, cx);
        assert!(v.edited.is_empty());
        fs::remove_file(root.join("card/c.toml")).unwrap();
        v.files_changed(&[root.join("card/c.toml")].into(), None, true, cx);
        assert_eq!(v.edited["c"].line(), "Archived or renamed since this draft");
    });
}

#[test]
fn the_pick_order_shows_first_picks_ranks_by_people_and_never_offers_non_llm_bots() {
    use super::super::review::{SOURCES, rank_figures, shown_filter};
    use card::draft::ranking::{Filter, NEUTRAL, Row};
    let row = Row {
        score: 0.75,
        tiebreak: NEUTRAL,
        picked: 4,
        offered: 9,
        average: 1.5,
        first: 3,
        human: 9,
        revision: "abcdef12".into(),
        ..Default::default()
    };
    assert_eq!(
        rank_figures(&row, Filter::Human),
        "75%   ·   4 picks / 9 offers   ·   Avg 1.5   ·   First picks 3   ·   Main 0/0   ·   rev abcdef"
    );
    let never = Row { first: 0, picked: 0, revision: "abc".into(), ..row.clone() };
    assert!(rank_figures(&never, Filter::Human).contains("Avg —   ·   First picks —"));
    // Combined: people's score, the LLMs' as a tiebreak; unrated by people, a dash.
    let both = Row { llm: 6, tiebreak: 0.6, ..row.clone() };
    assert!(rank_figures(&both, Filter::Both).starts_with("75%"));
    assert!(rank_figures(&both, Filter::Both).ends_with("LLM 60%"));
    let mixed = Row { unfinished_human: Some(0.7), unfinished_llm: Some(0.2), ..both.clone() };
    assert!(
        rank_figures(&mixed, Filter::Both).ends_with("Unfinished human 70%   ·   LLM 60%   ·   Unfinished LLM 20%")
    );
    let llm_only = Row { human: 0, llm: 6, score: NEUTRAL, ..row };
    let text = rank_figures(&llm_only, Filter::Both);
    assert!(text.starts_with("—   ·") && text.ends_with("not yet offered to a person · LLM order"), "{text}");
    assert!(rank_figures(&llm_only, Filter::Llm).starts_with("50%"));
    assert_eq!(SOURCES.map(|(filter, _)| filter), [Filter::Human, Filter::Llm, Filter::Both]);
    assert_eq!(SOURCES[2].1, "Human · LLM breaks ties");
    assert_eq!(shown_filter(Filter::Local), Filter::Human, "an old view state shows people's picks");
    assert_eq!(shown_filter(Filter::Both), Filter::Both);
}
