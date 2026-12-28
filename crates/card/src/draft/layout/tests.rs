use super::*;
use crate::draft::{deck, store, supply};
use std::path::Path;

/// A Sealed pool of 90 from the sample set, with nothing in the deck yet.
pub(super) fn draft() -> Draft {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    // Eight seats' pools, as Sealed was dealt before it was solo: some
    // copies are another seat's.
    let deal = supply::sealed_table(&root, "draft-night", true, Some(91), 15).unwrap();
    Draft { id: store::new_id(), deal, local: true, ..Draft::default() }
}

/// Every card of the pool is drawn once, in the right area, each area has
/// every one of its added basics, and the deck is the main area in column
/// order.
pub(super) fn check(d: &Draft) {
    let l = &d.layout.shown(d);
    assert_eq!(d.layout, d.layout.repaired(d));
    let all: Vec<Slot> = [true, false]
        .into_iter()
        .flat_map(|main| l.area(main).slots().filter(|s| matches!(s, Slot::Card(_))))
        .collect();
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "a card drawn twice");
    assert_eq!(l.main_cards(), d.working.main);
    let mut side: Vec<Id> =
        l.side.slots().filter_map(|s| if let Slot::Card(id) = s { Some(id) } else { None }).collect();
    side.sort();
    let mut rest: Vec<Id> = d.pool(0).into_iter().filter(|id| !d.working.main.contains(id)).collect();
    rest.sort();
    assert_eq!(side, rest);
    for main in [true, false] {
        let basics: [usize; 5] = std::array::from_fn(|i| l.area(main).slots().filter(|s| *s == Slot::Basic(i)).count());
        assert_eq!(basics, d.working.basics_in(main));
    }
    assert!([&l.main, &l.side].iter().all(|area| area.columns.len() <= most(area.rows.as_ref())));
}

fn card(d: &Draft, slot: Slot) -> &Card {
    let Slot::Card(id) = slot else { panic!("{slot:?}") };
    d.deal.card(id)
}

#[test]
fn a_new_layout_sorts_the_deck_by_mana_cost_with_lands_last_and_the_rest_into_the_sideboard() {
    let mut d = draft();
    d.working.main = d.pool(0)[..30].to_vec();
    d.repair_layout();
    check(&d);
    assert_eq!(d.layout.main.sort, Sort::Cost);
    let groups: Vec<usize> = d.layout.main.columns.iter().map(|col| group(card(&d, col[0]), Sort::Cost)).collect();
    assert!(groups.windows(2).all(|w| w[0] < w[1]), "{groups:?}");
    for col in &d.layout.main.columns {
        let first = group(card(&d, col[0]), Sort::Cost);
        assert!(col.iter().all(|&s| group(card(&d, s), Sort::Cost) == first));
    }
    assert_eq!(d.layout.side.slots().count(), 60);
    // Repairing again changes nothing.
    let before = d.clone();
    d.repair_layout();
    assert_eq!(d, before);
}

#[test]
fn sorting_by_color_goes_white_to_green_then_multicolor_colorless_and_lands() {
    let mut d = draft();
    d.sort_area(false, Sort::Color);
    check(&d);
    assert_eq!(d.layout.side.sort, Sort::Color);
    let groups: Vec<usize> = d.layout.side.columns.iter().map(|col| group(card(&d, col[0]), Sort::Color)).collect();
    assert!(groups.windows(2).all(|w| w[0] < w[1]), "{groups:?}");
    let white = &d.layout.side.columns[0];
    assert_eq!(crate::mana::colors(&card(&d, white[0]).colour_costs()), [crate::mana::ManaColor::White]);
    let values: Vec<u32> = white.iter().map(|&s| card(&d, s).mana_value()).collect();
    assert!(values.windows(2).all(|w| w[0] <= w[1]), "by mana value within a color: {values:?}");
}

#[test]
fn dragging_within_and_across_columns_to_an_empty_column_and_between_areas_keeps_the_deck_in_column_order() {
    let mut d = draft();
    d.working.main = d.pool(0)[..20].to_vec();
    d.repair_layout();
    let first = d.layout.main.columns[0][0];
    d.place(first, true, 0, 0).unwrap();
    assert_eq!(d.layout.main.sort, Sort::Custom, "a drag makes a sorted area custom");
    let cards: Vec<Slot> = d.working.main.iter().map(|&id| Slot::Card(id)).collect();
    let columns = vec![cards[..5].to_vec(), cards[5..12].to_vec(), cards[12..].to_vec()];
    d.layout.main.columns = columns.clone();
    d.repair_layout();
    assert_eq!(d.layout.main.columns, columns, "a custom area keeps its order");
    let columns = columns.len();
    // Within a column: the bottom card to the top.
    let col = d.layout.main.columns[0].clone();
    d.place(*col.last().unwrap(), true, 0, 0).unwrap();
    check(&d);
    assert_eq!(d.layout.main.columns[0][0], *col.last().unwrap());
    assert_eq!(d.layout.main.columns[0][1..], col[..col.len() - 1]);
    // Down within the same column: before position 2 of the original order.
    let top = d.layout.main.columns[0][0];
    d.place(top, true, 0, 2).unwrap();
    assert_eq!(d.layout.main.columns[0][1], top);
    // Across columns, into the middle.
    let moved = d.layout.main.columns[1][0];
    d.place(moved, true, 0, 1).unwrap();
    check(&d);
    assert_eq!(d.layout.main.columns[0][1], moved);
    // To the empty column after the last, then empty it again: it stays.
    d.place(moved, true, columns, 0).unwrap();
    check(&d);
    assert_eq!(d.layout.main.columns[columns], [moved]);
    d.place(moved, true, 0, 99).unwrap();
    assert_eq!(d.layout.main.columns.len(), columns + 1);
    assert!(d.layout.main.columns[columns].is_empty());
    assert_eq!(*d.layout.main.columns[0].last().unwrap(), moved);
    // Between areas: the deck loses the card, the sideboard gets it where dropped.
    d.place(moved, false, 0, 0).unwrap();
    check(&d);
    let Slot::Card(id) = moved else { unreachable!() };
    assert!(!d.working.main.contains(&id));
    assert_eq!(d.layout.side.columns[0][0], moved);
    assert_eq!(d.layout.side.sort, Sort::Custom);
    // Sorting again drops the emptied columns.
    d.sort_area(true, Sort::Cost);
    check(&d);
    assert!(d.layout.main.columns.iter().all(|col| !col.is_empty()));
    assert_eq!(d.layout.main.sort, Sort::Cost);
}

#[test]
fn new_cards_go_where_the_sort_puts_them_or_to_the_last_spell_column_of_a_custom_area() {
    let mut d = draft();
    let pool = d.pool(0);
    let spells: Vec<Id> = pool.iter().copied().filter(|&id| !crate::stats::is_land(d.deal.card(id))).collect();
    d.working.main = spells[..10].to_vec();
    d.repair_layout();
    // Sorted: a new card joins its cost column.
    d.working.main.push(spells[10]);
    d.repair_layout();
    check(&d);
    let (_, column, _) = d.layout.find(Slot::Card(spells[10])).unwrap();
    let cost = |id: Id| d.deal.card(id).mana_value().min(6);
    let col = &d.layout.main.columns[column];
    assert!(col.iter().all(|&s| card(&d, s).mana_value().min(6) == cost(spells[10])));
    // Custom: into the last column with a spell, at the bottom.
    let first = d.layout.main.columns[0][0];
    d.place(first, true, d.layout.main.columns.len(), 0).unwrap();
    d.working.main.push(spells[11]);
    d.repair_layout();
    check(&d);
    assert_eq!(*d.layout.main.columns.last().unwrap(), [first, Slot::Card(spells[11])]);
    // Without a column of lands, the first land gets one of its own.
    d.working.basics[2] = 3;
    d.repair_layout();
    check(&d);
    assert_eq!(*d.layout.main.columns.last().unwrap(), [Slot::Basic(2)]);
}

#[test]
fn added_basics_are_stacks_in_the_main_deck() {
    let mut d = draft();
    d.working.main = d.pool(0)[..23].to_vec();
    d.working.basics = [8, 0, 0, 9, 0];
    d.repair_layout();
    check(&d);
    // A pile of each kind, eight at the most.
    let shown = d.layout.shown(&d).main.columns;
    let added = shown.iter().filter(|column| matches!(column[0], Slot::Basic(_)));
    let lands: Vec<_> = added.map(|pile| (pile[0], pile.len())).collect();
    assert_eq!(lands, [(Slot::Basic(0), 8), (Slot::Basic(3), 8), (Slot::Basic(3), 1)]);
    // Basics move between columns.
    d.place(Slot::Basic(3), true, 0, 0).unwrap();
    assert_eq!(d.layout.main.columns[0][0], Slot::Basic(3));
    check(&d);
    // A custom area puts a new basic in a pile of its own; none left, none drawn.
    d.working.basics[1] = 2;
    d.repair_layout();
    assert_eq!(d.layout.shown(&d).main.columns.last(), Some(&vec![Slot::Basic(1); 2]));
    d.working.basics = [0; 5];
    d.repair_layout();
    check(&d);
    assert!(d.place(Slot::Basic(1), true, 0, 0).is_err(), "no stack left to move");
}

#[test]
fn a_basic_is_added_where_it_is_dropped_and_one_moves_between_the_deck_and_the_sideboard() {
    let mut d = draft();
    d.working.main = d.pool(0)[..23].to_vec();
    // From an icon: one more each time, where the area's sort puts it.
    d.drop_basic(1, None, true, None, None).unwrap();
    d.drop_basic(1, None, true, None, None).unwrap();
    d.drop_basic(1, None, false, None, None).unwrap();
    check(&d);
    assert_eq!((d.working.basics, d.working.side_basics), ([0, 2, 0, 0, 0], [0, 1, 0, 0, 0]));
    assert_eq!((d.layout.main.sort, d.layout.side.sort), (Sort::Cost, Sort::Cost));
    // At a column of either area, which is then arranged by hand.
    d.drop_basic(3, None, false, Some((0, 0).into()), None).unwrap();
    d.drop_basic(1, None, true, Some((0, 1).into()), None).unwrap();
    check(&d);
    assert_eq!(d.layout.side.columns[0][0], Slot::Basic(3));
    assert_eq!(d.layout.main.columns[0][1], Slot::Basic(1), "the stack lands there, one land more");
    assert_eq!((d.layout.main.sort, d.layout.side.sort), (Sort::Custom, Sort::Custom));
    assert_eq!((d.working.basics, d.working.side_basics), ([0, 3, 0, 0, 0], [0, 1, 0, 1, 0]));
    // Between the areas one moves; within one, the stack does.
    d.drop_basic(1, Some((true, 0)), false, Some((0, 0).into()), None).unwrap();
    assert_eq!((d.working.basics[1], d.working.side_basics[1]), (2, 2));
    d.drop_basic(1, Some((false, 0)), false, Some((0, 2).into()), None).unwrap();
    assert_eq!(d.layout.side.columns[0][..2], [Slot::Basic(3), Slot::Basic(1)]);
    assert_eq!((d.working.basics[1], d.working.side_basics[1]), (2, 2));
    check(&d);
    d.drop_basic(3, Some((false, 0)), true, None, None).unwrap();
    assert_eq!((d.working.basics[3], d.working.side_basics[3]), (1, 0));
    assert!(d.drop_basic(3, Some((false, 0)), true, None, None).is_err(), "none left there");
    check(&d);
    // Never more than a draft file may hold.
    d.working.add_basics(true, 0, 500);
    assert_eq!(d.working.basics[0], deck::MAX_BASICS);
    d.working.add_basics(true, 0, -500);
    assert_eq!(d.working.basics[0], 0);
}

#[test]
fn sideboard_basics_are_saved_and_a_draft_without_them_is_written_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut d = draft();
    d.working.basics = [4, 0, 0, 0, 0];
    d.repair_layout();
    let value = serde_json::to_value(&d).unwrap();
    assert!(value["working"].get("side_basics").is_none(), "nothing new in a draft without them");
    let old: Draft = serde_json::from_value(value).unwrap();
    assert_eq!(old, d, "a draft from before reads unchanged");
    d.drop_basic(2, None, false, Some((0, 0).into()), None).unwrap();
    store::save(root, &d).unwrap();
    assert_eq!(store::read(root, &d.id).unwrap(), d);
    let mut bad = d.clone();
    bad.working.side_basics[2] = usize::MAX;
    assert!(store::save(root, &bad).is_err(), "an absurd count isn't taken");
}

#[test]
fn the_layout_survives_saving_and_reopening_and_old_files_without_one_still_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut d = draft();
    store::save(root, &d).unwrap();
    let file = root.join(format!("drafts/{}.json", d.id));
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(json["draft"].get("layout").is_none(), "an empty layout isn't written");
    d.working.main = d.pool(0)[..25].to_vec();
    d.working.basics = [0, 7, 0, 0, 8];
    d.repair_layout();
    let last = d.layout.main.columns.len();
    d.place(Slot::Basic(4), true, last, 0).unwrap();
    d.sort_area(false, Sort::Color);
    store::save(root, &d).unwrap();
    let read = store::read(root, &d.id).unwrap();
    assert_eq!(read, d);
    let text = std::fs::read_to_string(root.join(format!("drafts/{}.json", d.id))).unwrap();
    assert!(text.contains("\"sort\": \"custom\"") && text.contains("\"Forest\""), "{text}");
    assert!(text.contains("\"sideboard\""));
}

#[test]
fn a_corrupted_layout_is_repaired_and_one_that_does_not_parse_is_laid_out_again() {
    let mut d = draft();
    d.working.main = d.pool(0)[..10].to_vec();
    d.working.basics = [0, 0, 5, 0, 0];
    let pool = d.pool(0);
    let foreign = (0..d.deal.copies.len()).find(|id| !pool.contains(id)).unwrap();
    let mut value = serde_json::to_value(&d).unwrap();
    let many: Vec<serde_json::Value> = (0..40).map(|_| serde_json::json!([])).collect();
    value["layout"] = serde_json::json!({
        "main": {
            "sort": "sideways",
            "columns": [[pool[0], pool[0], 999_999, -1, "Wastes", {"x": 1}, "Swamp", "Swamp", pool[20], foreign]]
        },
        "sideboard": {"sort": "custom", "columns": [[pool[50], "Island", pool[1]]], "extra": true},
    });
    value["layout"]["sideboard"]["columns"].as_array_mut().unwrap().extend(many);
    let mut read: Draft = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(read.layout.main.sort, Sort::Cost, "an unknown sort is the default");
    assert_eq!(read.layout.side.columns.len(), 41);
    read.repair_layout();
    check(&read);
    assert_eq!(read.working.main.iter().collect::<HashSet<_>>(), d.working.main.iter().collect());
    assert!(!read.working.main.contains(&pool[20]), "the layout never adds a card to the deck");
    assert_eq!(read.layout.side.find(Slot::Card(pool[50])), Some((0, 0)));
    assert_eq!(read.layout.find(Slot::Card(pool[1])).map(|(main, ..)| main), Some(true));
    for bad in [serde_json::json!(5), serde_json::json!({"main": {"columns": "x"}}), serde_json::json!([1, 2])] {
        value["layout"] = bad;
        let mut read: Draft = serde_json::from_value(value.clone()).unwrap();
        assert!(read.layout.is_empty());
        read.repair_layout();
        check(&read);
    }
}

/// Checks `text` against the pinned file `name` beside these tests, or
/// writes it with `UPDATE_PINS=1`: what a layout saves and shows, kept as
/// it was before the deck builders shared their columns.
fn pinned(name: &str, text: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/draft/layout").join(name);
    if std::env::var_os("UPDATE_PINS").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert!(want == text, "{name} changed; got:\n{text}");
}

/// Each area's columns as names, with each column's heading.
fn shown(d: &Draft) -> String {
    let mut out = String::new();
    for main in [true, false] {
        let area = d.layout.area(main);
        out.push_str(&format!("{} ({:?})\n", if main { "main" } else { "sideboard" }, area.sort));
        for col in &area.columns {
            let names: Vec<String> = col
                .iter()
                .map(|&s| match s {
                    Slot::Card(id) => format!("{} #{id}", d.deal.card(id).name),
                    Slot::Basic(i) => format!("{} (basic)", BASICS[i]),
                })
                .collect();
            let head = col.first().and_then(|&s| heading(d, area.sort, s)).unwrap_or_else(|| "-".into());
            out.push_str(&format!("  [{head}] {}\n", names.join(" | ")));
        }
    }
    out
}

#[test]
fn sorts_drags_basics_and_the_saved_layout_are_as_pinned() {
    let mut d = draft();
    let pool = d.pool(0);
    d.working.main = pool[..30].to_vec();
    d.working.basics = [0, 3, 0, 4, 0];
    d.repair_layout();
    let mut out = format!("# by cost\n{}", shown(&d));
    d.sort_area(true, Sort::Color);
    d.sort_area(false, Sort::Color);
    out.push_str(&format!("# by color\n{}", shown(&d)));
    d.place(Slot::Basic(1), true, 0, 0).unwrap();
    d.place(Slot::Card(pool[40]), true, 2, 1).unwrap();
    d.place(Slot::Card(pool[3]), false, 1, 0).unwrap();
    let n = d.layout.main.columns.len();
    d.place(Slot::Card(pool[5]), true, n, 0).unwrap();
    out.push_str(&format!("# dragged\n{}", shown(&d)));
    d.working.main.push(pool[60]);
    d.working.basics[4] = 2;
    d.repair_layout();
    out.push_str(&format!("# added\n{}", shown(&d)));
    out.push_str(&format!("# saved\n{}\n", serde_json::to_string(&d.layout).unwrap()));
    pinned("pinned.txt", &out);
    // What was saved reads back the same.
    let read: Layout = serde_json::from_str(out.rsplit("# saved\n").next().unwrap().trim()).unwrap();
    assert_eq!(read, d.layout);
    // A sort this version of Limited doesn't offer reads as the default.
    let free: Layout = serde_json::from_str(r#"{"main": {"sort": "free", "columns": [[1]]}}"#).unwrap();
    assert_eq!(free.main.sort, Sort::Cost);
}
