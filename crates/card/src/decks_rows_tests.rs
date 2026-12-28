//! A deck's sections in rows of columns: what lands where it is dropped,
//! what the file keeps, and files from before rows, from an older version
//! since, and written wrong.
use super::*;
use crate::deck_rows::{Cell, MAX_PER_ROW, MAX_ROWS};

const NAMES: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

/// `a` to `f`, of mana value 1 to 6.
fn cards() -> BTreeMap<String, Card> {
    let card = |(i, name): (usize, &&str)| {
        let text = format!("name = \"{name}\"\nmana_cost = \"{{{}}}\"\ntype_line = \"Artifact\"", i + 1);
        (format!("SET:{name}"), Card::from_toml(&text).unwrap())
    };
    NAMES.iter().enumerate().map(card).collect()
}

fn slot(name: &str) -> Slot {
    Slot::Card(format!("SET:{name}"))
}

fn deck(layout: &str) -> DeckFile {
    let main = NAMES.map(|name| format!("\"1 SET:{name}\"")).join(", ");
    DeckFile::parse(&format!("name = \"Rows\"\nmain = [{main}]\n{layout}")).unwrap()
}

/// Each row's columns, a column its cards' names.
fn rows(deck: &DeckFile, part: Part) -> Vec<Vec<String>> {
    let shown = deck.shown_layout(&cards());
    let area = shown.area(part);
    let column = |slots: &Vec<Slot>| {
        slots.iter().map(|slot| if let Slot::Card(key) = slot { &key[4..] } else { "~" }).collect::<String>()
    };
    let rows = area.rows.clone().expect("in rows");
    assert_eq!(rows.iter().sum::<usize>(), area.columns.len(), "every column is in a row");
    let mut columns = area.columns.iter().map(column);
    rows.iter().map(|&n| columns.by_ref().take(n).collect()).collect()
}

fn drop_on(deck: &mut DeckFile, name: &str, row: usize, column: usize) {
    let at = To::Cell(Cell { row, column, index: 0, per_row: 4 });
    let copy = CopyAt { part: Part::Main, slot: slot(name), nth: 0 };
    deck.move_copies(&[copy], Part::Main, at, &cards()).unwrap();
}

#[test]
fn a_card_stays_in_the_place_it_was_dropped() {
    // Sorted, drawn four to a row: a second row of two.
    let mut deck = deck("");
    drop_on(&mut deck, "a", 2, 1);
    let want = vec![vec!["", "b", "c", "d"], vec!["e", "f"], vec!["", "a"]];
    assert_eq!(rows(&deck, Part::Main), want, "all else keeps its place");
    // The seventh column of a row of four: the empty ones between stay.
    drop_on(&mut deck, "b", 0, 6);
    assert_eq!(rows(&deck, Part::Main)[0], ["", "", "c", "d", "", "", "b"]);
    // Saved and read again.
    let text = deck.to_toml();
    assert!(text.split_whitespace().collect::<String>().contains("rows=[7,2,2,]"), "{text}");
    let again = DeckFile::parse(&text).unwrap();
    assert_eq!(rows(&again, Part::Main), rows(&deck, Part::Main));
    assert_eq!(again.to_toml(), text);
    // Back up, and what is empty after each row's last card is gone.
    drop_on(&mut deck, "a", 1, 2);
    drop_on(&mut deck, "b", 1, 3);
    assert_eq!(rows(&deck, Part::Main), [vec!["", "", "c", "d"], vec!["e", "f", "a", "b"]]);
    // Taking a card out leaves the others.
    deck.remove_copy(Part::Main, &slot("e"), 0, &cards());
    assert_eq!(rows(&deck, Part::Main), [vec!["", "", "c", "d"], vec!["", "f", "a", "b"]]);
    // Sorted, it keeps no rows; arranged again, those it was drawn in.
    deck.sort_area(Part::Main, Sort::Cost, &cards());
    assert!(!deck.to_toml().contains("rows"));
    deck.arrange(Part::Main, Some(Sort::Custom), None, Some(Drawn { columns: 3, ..Drawn::default() }), &cards());
    assert_eq!(rows(&deck, Part::Main), [vec!["a", "b", "c"], vec!["d", "f"]]);
}

#[test]
fn a_group_lands_in_an_empty_place_and_undo_brings_the_rows_back() {
    let mut deck = deck("");
    drop_on(&mut deck, "f", 1, 3);
    let before = deck.cards();
    let was = rows(&deck, Part::Main);
    let group = ["a", "c", "f"].map(|name| CopyAt { part: Part::Main, slot: slot(name), nth: 0 });
    let at = To::Cell(Cell { row: 2, column: 2, index: 0, per_row: 4 });
    let now = deck.move_copies(&group, Part::Main, at, &cards()).unwrap();
    assert_eq!(now, group);
    assert_eq!(rows(&deck, Part::Main), [vec!["", "b", "", "d"], vec!["e"], vec!["", "", "acf"]]);
    // To another section, its third column.
    let at = To::Cell(Cell { row: 0, column: 2, index: 0, per_row: 4 });
    deck.move_copies(&group, Part::Sideboard, at, &cards()).unwrap();
    assert_eq!(rows(&deck, Part::Sideboard), [["", "", "acf"]]);
    deck.set_cards(before);
    assert_eq!(rows(&deck, Part::Main), was);
}

#[test]
fn files_from_before_rows_stay_as_they_are() {
    let layout = "[layout.main]\nsort = \"custom\"\ncolumns = [[\"SET:a\", \"SET:b\"], [], [\"SET:c\"], [\"SET:d\"], \
                  [\"SET:e\"], [\"SET:f\"], []]\n";
    let mut old = deck(layout);
    let shown = old.shown_layout(&cards());
    assert_eq!((shown.main.columns.len(), &shown.main.rows), (7, &None), "wrapped, its last empty column too");
    let text = old.to_toml();
    old.repair_layout(&cards());
    assert_eq!(old.to_toml(), text);
    assert!(!text.contains("rows"));
    // One more copy doesn't put it in rows; a drop does, as it was drawn.
    old.add_copy(Part::Main, &slot("a"), 0, &cards());
    assert!(!old.to_toml().contains("rows"));
    drop_on(&mut old, "f", 0, 1);
    assert_eq!(rows(&old, Part::Main), [["aab", "f", "c", "d"].to_vec(), vec!["e"]]);
}

#[test]
fn an_older_versions_edit_and_nonsense_lose_no_card() {
    let columns = "columns = [[\"SET:a\"], [\"SET:b\"], [\"SET:c\"], [\"SET:d\"], [\"SET:e\"], [\"SET:f\"]]\n";
    let read = |rows: &str| deck(&format!("[layout.main]\nsort = \"custom\"\n{columns}rows = {rows}\n"));
    // An older version keeps `rows` and knows nothing of it: it added a
    // column, or took one.
    assert_eq!(rows(&read("[2, 3]"), Part::Main), [vec!["a", "b"], vec!["c", "d", "e", "f"]]);
    assert_eq!(rows(&read("[4, 4]"), Part::Main), [vec!["a", "b", "c", "d"], vec!["e", "f"]]);
    for nonsense in ["[]", "[0, 0, 0]", "[9223372036854775807, 9223372036854775807]", "[1, 0, 1]"] {
        let all: String = rows(&read(nonsense), Part::Main).concat().concat();
        assert_eq!(all, "abcdef", "{nonsense}");
    }
    // What isn't rows at all is left as it was, and the area wraps.
    for nonsense in ["\"two\"", "[2, -1]", "[2.5]", "{ a = 1 }"] {
        let mut deck = read(nonsense);
        assert_eq!(deck.shown_layout(&cards()).main.rows, None, "{nonsense}");
        assert!(deck.to_toml().contains("rows = ") || deck.to_toml().contains("[layout.main.rows]"), "{nonsense}");
        drop_on(&mut deck, "a", 1, 3);
        assert_eq!(rows(&deck, Part::Main)[1], ["e", "f", "", "a"]);
    }
    // Far more columns than an area keeps.
    let many = vec!["[]"; MAX_PER_ROW * MAX_ROWS + 50].join(", ");
    let text = format!("[layout.main]\nsort = \"custom\"\ncolumns = [{many}, [\"SET:a\"]]\nrows = [64, 64]\n");
    let deck = deck(&text);
    let shown = deck.shown_layout(&cards());
    assert!(shown.main.columns.len() <= MAX_PER_ROW * MAX_ROWS);
    assert_eq!(shown.main.columns.iter().flatten().count(), 6);
}

#[test]
fn what_a_newer_version_wrote_goes_with_its_column() {
    let columns = "columns = [[\"SET:a\"], [\"SET:b\", { foil = \"SET:x\" }], [\"SET:c\"], [{ foil = \"SET:y\" }]]\n";
    let mut deck = deck(&format!("[layout.main]\nsort = \"custom\"\n{columns}rows = [2, 2]\n"));
    drop_on(&mut deck, "a", 0, 5);
    let value: toml::Table = toml::from_str(&deck.to_toml()).unwrap();
    let main = value["layout"]["main"].as_table().unwrap();
    let columns = main["columns"].as_array().unwrap();
    let foil = |c: usize| columns[c].as_array().unwrap().iter().any(toml::Value::is_table);
    assert_eq!(main["rows"].to_string(), "[6, 2]");
    assert_eq!((0..8).filter(|&c| foil(c)).collect::<Vec<_>>(), [1, 7]);
}

#[test]
fn a_section_goes_free_from_the_rows_it_shows() {
    let mut deck = deck("");
    deck.arrange(
        Part::Main,
        Some(Sort::Custom),
        Some(Spread::Free),
        Some(Drawn { columns: 4, ..Drawn::default() }),
        &cards(),
    );
    let shown = deck.shown_layout(&cards());
    let at = |name: &str| shown.main.place_of(&slot(name)).unwrap();
    assert_eq!((at("a"), at("d")), ((0., 24.), (3. * 173., 24.)));
    assert_eq!((at("e"), at("f")), ((0., 305.), (173., 305.)), "the second row under it");
}
