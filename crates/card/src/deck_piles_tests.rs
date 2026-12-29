//! Where piles go, drawn as text: rows by `/`, columns by `|`, `8 Island` a
//! pile, `.` an empty column.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Slot(&'static str);

impl Stack for Slot {
    fn basic(&self) -> Option<usize> {
        BASICS.iter().position(|name| *name == self.0)
    }
}

fn kind(slot: &Slot) -> Kind {
    match slot.0 {
        name if name.starts_with("Dual") => Kind::Land,
        _ if slot.basic().is_some() => Kind::Basic(slot.basic()),
        _ => Kind::Spell,
    }
}

const NAMES: [&str; 12] =
    ["Plains", "Island", "Swamp", "Mountain", "Forest", "shock", "owl", "rat", "troll", "Dual A", "Dual B", "Dual C"];

fn slot(name: &str) -> Slot {
    Slot(NAMES.into_iter().find(|known| *known == name).unwrap())
}

#[derive(Clone)]
struct Area {
    columns: Vec<Vec<Slot>>,
    rows: Option<Vec<usize>>,
}

fn area(text: &str) -> Area {
    let (mut columns, mut rows) = (Vec::new(), Vec::new());
    for row in text.split(" / ") {
        let of_row: Vec<Vec<Slot>> = row.split(" | ").map(column).collect();
        rows.push(of_row.len());
        columns.extend(of_row);
    }
    Area { columns, rows: Some(rows) }
}

fn column(text: &str) -> Vec<Slot> {
    let pile = |pile: &str| {
        let (n, name) = pile.split_once(' ').unwrap();
        vec![slot(name); n.parse().unwrap()]
    };
    if text == "." { Vec::new() } else { text.split(", ").flat_map(pile).collect() }
}

fn told(columns: &[Vec<Slot>], rows: Option<&Vec<usize>>) -> String {
    let column = |column: &Vec<Slot>| {
        let piles = column.chunk_by(|a, b| a == b).map(|pile| format!("{} {}", pile.len(), pile[0].0));
        if column.is_empty() { ".".to_owned() } else { piles.collect::<Vec<_>>().join(", ") }
    };
    let all = vec![columns.len()];
    let rows = rows.unwrap_or(&all);
    let row =
        |(start, n): (usize, &usize)| columns[start..start + n].iter().map(column).collect::<Vec<_>>().join(" | ");
    starts(rows).zip(rows).map(row).collect::<Vec<_>>().join(" / ")
}

fn wide(columns: usize) -> Option<Drawn> {
    Some(Drawn { columns, points: 1000, card: None })
}

/// `before` with `adds`, shown `across` columns wide.
fn added(before: &str, adds: &str, across: usize) -> String {
    let mut area = area(before);
    let adds: Vec<(Slot, usize)> = column(adds).chunk_by(|a, b| a == b).map(|run| (run[0], run.len())).collect();
    add(&mut area.columns, &mut area.rows, &adds, wide(across), kind, |_| false);
    told(&area.columns, area.rows.as_ref())
}

#[test]
fn many_of_a_card_fill_piles_of_eight_to_the_right_of_the_cards() {
    assert_eq!(added("4 shock | 2 owl", "20 Island", 6), "4 shock | 2 owl | 8 Island | 8 Island | 4 Island");
    assert_eq!(added("4 shock", "3 Island", 6), "4 shock | 3 Island");
    // Any card one has many of; each its own.
    assert_eq!(added("4 shock", "9 rat, 8 Plains", 6), "4 shock | 8 rat | 1 rat | 8 Plains");
}

#[test]
fn without_room_to_the_right_they_go_to_the_left_and_else_on_the_next_row() {
    let to_the_left = "8 Island | 8 Island | 4 Island | 4 shock | 2 owl";
    assert_eq!(added(". | . | . | 4 shock | 2 owl", "20 Island", 5), to_the_left);
    // Next to the cards, not at the edge.
    assert_eq!(added(". | . | . | 4 shock", "9 Island", 4), ". | 8 Island | 1 Island | 4 shock");
    // The right first, when both have room.
    assert_eq!(added(". | . | 4 shock", "9 Island", 8), ". | . | 4 shock | 8 Island | 1 Island");
    // Together, not one to the right and two below.
    assert_eq!(added("4 shock | 2 owl", "20 Island", 4), "4 shock | 2 owl / 8 Island | 8 Island | 4 Island");
}

#[test]
fn a_gap_between_cards_is_never_filled() {
    let gap = "4 shock | . | . | . | 2 owl";
    assert_eq!(added(gap, "20 Island", 8), format!("{gap} | 8 Island | 8 Island | 4 Island"));
    assert_eq!(added(gap, "20 Island", 6), format!("{gap} / 8 Island | 8 Island | 4 Island"));
    assert_eq!(added(gap, "8 Island", 5), format!("{gap} / 8 Island"));
    // An empty row between others is one too.
    let row = "4 shock | 2 owl / . / 4 troll | 1 owl";
    assert_eq!(added(row, "4 Island", 2), format!("{row} / 4 Island"));
}

#[test]
fn a_row_there_is_with_room_comes_before_a_new_one() {
    let two = "4 shock | 2 owl | 4 troll / 8 Mountain";
    assert_eq!(added(two, "16 Island", 3), format!("{two} | 8 Island | 8 Island"));
    assert_eq!(added(two, "17 Island", 3), format!("{two} / 8 Island | 8 Island | 1 Island"));
}

#[test]
fn piles_with_room_fill_up_first_and_taller_ones_stay() {
    assert_eq!(added("4 shock | 3 Island", "3 Island", 6), "4 shock | 6 Island");
    assert_eq!(added("5 Island | 7 Island", "2 Island", 6), "6 Island | 8 Island", "the fullest first");
    assert_eq!(added("20 Island | 4 shock", "4 Island", 6), "20 Island | 4 shock | 4 Island");
    assert_eq!(added("8 Island", "1 Island", 6), "8 Island | 1 Island");
    // Among other cards: under the last of its own.
    assert_eq!(added("6 Island, 1 owl | 4 shock", "4 Island", 6), "8 Island, 1 owl | 4 shock | 2 Island");
}

#[test]
fn four_or_fewer_of_a_card_stay_together() {
    assert_eq!(added("2 shock, 2 owl | 8 Island", "2 shock", 6), "4 shock, 2 owl | 8 Island");
    assert_eq!(added("4 shock, 4 troll | 8 Island", "4 owl", 6), "4 shock, 4 troll, 4 owl | 8 Island");
    // Not under lands.
    assert_eq!(added("8 Island", "4 owl, 2 shock", 6), "8 Island | 4 owl, 2 shock");
    // Other lands share, each one's copies together.
    let duals = "3 Dual A, 4 Dual B, 2 Dual C";
    assert_eq!(added("4 owl", duals, 6), "4 owl | 3 Dual A, 4 Dual B | 2 Dual C");
    assert_eq!(added("4 owl | 3 Dual A", "4 Dual B, 1 Island", 6), "4 owl | 3 Dual A, 4 Dual B | 1 Island");
}

#[test]
fn a_hundred_lands_fill_rows_of_their_own_at_any_width() {
    let six = added("4 shock", "100 Island", 6);
    let rows: Vec<usize> = six.split(" / ").map(|row| row.split(" | ").count()).collect();
    assert_eq!(rows, [1, 6, 6, 1]);
    assert!(six.ends_with(" / 4 Island"), "{six}");
    assert_eq!(added("4 shock", "20 Island", 1), "4 shock / 8 Island / 8 Island / 4 Island");
    // More than there are rows for: all there, in the last.
    for (n, across) in [(250, 1), (2000, 3)] {
        let mut area = area("4 shock");
        add(&mut area.columns, &mut area.rows, &[(slot("Island"), n)], wide(across), kind, |_| false);
        assert_eq!(area.columns.iter().flatten().count(), n + 4);
        assert_eq!(area.rows.unwrap().iter().sum::<usize>(), area.columns.len());
    }
}

#[test]
fn an_area_without_rows_keeps_none_until_it_has_to() {
    let adds = [(slot("Island"), 20)];
    let columns = || vec![column("4 shock"), column("2 owl"), column("4 troll")];
    // Not drawn: after the last, wherever that wraps to.
    let (mut now, mut rows) = (columns(), None);
    add(&mut now, &mut rows, &adds, None, kind, |_| false);
    assert_eq!((told(&now, None).as_str(), rows), ("4 shock | 2 owl | 4 troll | 8 Island | 8 Island | 4 Island", None));
    // Drawn four wide: a row of its own.
    let (mut now, mut rows) = (columns(), None);
    add(&mut now, &mut rows, &adds, wide(4), kind, |_| false);
    assert_eq!(told(&now, rows.as_ref()), "4 shock | 2 owl | 4 troll / 8 Island | 8 Island | 4 Island");
    // An empty one.
    let (mut now, mut rows) = (Vec::new(), None);
    add(&mut now, &mut rows, &adds, wide(2), kind, |_| false);
    assert_eq!((told(&now, None).as_str(), rows), ("8 Island | 8 Island | 4 Island", None));
}

/// Whatever there is and is added: nothing moves, no copy is lost, no gap is
/// filled, no new pile is taller than eight, and which copy is which follows.
#[test]
fn nothing_there_moves_whatever_is_added() {
    let mut seed = 7u64;
    let mut random = move |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };
    for _ in 0..3000 {
        let rows: Vec<usize> = (0..random(4)).map(|_| random(7)).collect();
        let columns: Vec<Vec<Slot>> = (0..rows.iter().sum())
            .map(|_| match random(3) {
                0 => Vec::new(),
                _ => (0..1 + random(3)).flat_map(|_| vec![Slot(NAMES[random(12)]); 1 + random(9)]).collect(),
            })
            .collect();
        let (mut columns, mut rows) = (columns, rows);
        deck_rows::trim(&mut columns, &mut rows, |_| false);
        let adds: Vec<(Slot, usize)> = (0..1 + random(4)).map(|_| (Slot(NAMES[random(12)]), 1 + random(25))).collect();
        let across = 1 + random(9);
        let (mut now, mut now_rows) = (columns.clone(), Some(rows.clone()));
        let added = add(&mut now, &mut now_rows, &adds, wide(across), kind, |_| false);
        let text = format!("{} + {adds:?} in {across}: {}", told(&columns, Some(&rows)), told(&now, now_rows.as_ref()));
        let now_rows = now_rows.unwrap_or_else(|| vec![now.len()]);
        assert_eq!(now_rows.iter().sum::<usize>(), now.len(), "{text}");
        let new: usize = adds.iter().map(|(_, n)| n).sum();
        assert_eq!(now.iter().flatten().count(), columns.iter().flatten().count() + new, "{text}");
        for (r, (start, n)) in starts(&rows).zip(&rows).enumerate() {
            let there = starts(&now_rows).nth(r).unwrap();
            let taken: Vec<usize> = (0..*n).filter(|c| !columns[start + c].is_empty()).collect();
            for c in 0..*n {
                let (old, is) = (&columns[start + c], &now[there + c]);
                let mut rest = is.iter();
                assert!(old.iter().all(|slot| rest.any(|now| now == slot)), "in its order: {text}");
                let between = taken.first() < Some(&c) && Some(&c) < taken.last();
                assert!(!(old.is_empty() && between) || is.is_empty(), "a gap was filled: {text}");
            }
        }
        for (c, column) in now.iter().enumerate().filter(|(c, _)| !added.columns.contains(c)) {
            assert!(column.len() <= PILE, "{c}: {text}");
        }
        // Every copy followed is one of its card, each once.
        let mut nth: HashMap<Slot, usize> = HashMap::new();
        let staying: Vec<(Slot, usize)> = columns
            .iter()
            .flatten()
            .map(|slot| {
                let n = nth.entry(*slot).or_default();
                *n += 1;
                (*slot, *n - 1)
            })
            .collect();
        let mut all = added.follow(&staying);
        assert!(all.iter().zip(&staying).all(|(is, was)| is.0 == was.0));
        all.sort_by_key(|(slot, n)| (slot.0, *n));
        all.dedup();
        assert_eq!(all.len(), now.iter().flatten().count(), "{text}");
    }
}

#[test]
fn a_sorted_areas_lands_are_piles_and_a_few_of_a_card_are_not_split() {
    let land = |name: &str, line: &str| Card { type_line: Some(line.into()), ..Card::named(name) };
    let cards: HashMap<&str, Card> = NAMES
        .into_iter()
        .map(|name| (name, land(name, if name.starts_with("Dual") { "Land" } else { "Creature — Rat" })))
        .collect();
    let of = |text: &str| {
        let columns = text.split(" | ").map(column).collect();
        told(&piled(columns, Sort::Cost, |slot: &Slot| cards.get(slot.0).filter(|_| slot.basic().is_none())), None)
    };
    assert_eq!(of("4 shock, 4 owl, 4 troll | 20 Island"), "4 shock, 4 owl, 4 troll | 8 Island | 8 Island | 4 Island");
    assert_eq!(
        of("4 owl | 4 Dual A, 3 Dual B, 2 Dual C, 9 Island, 2 Forest"),
        "4 owl | 4 Dual A, 3 Dual B | 2 Dual C | 8 Island | 1 Island | 2 Forest"
    );
    assert_eq!(of("4 owl, 20 rat, 1 shock"), "4 owl, 1 shock | 8 rat | 8 rat | 4 rat");
}

fn free(places: &[(&str, f32, f32)], adds: &[(&str, usize)], points: u32) -> Vec<(&'static str, f32, f32, usize)> {
    let mut places: Vec<(Slot, f32, f32)> = places.iter().map(|(name, x, y)| (slot(name), *x, *y)).collect();
    let before = places.clone();
    let adds: Vec<(Slot, usize)> = adds.iter().map(|(name, n)| (slot(name), *n)).collect();
    add_free(&mut places, &adds, Some(Drawn { columns: 5, points, card: None }), kind);
    assert_eq!(places[..before.len()], before, "nothing there moves");
    let mut piles = Vec::new();
    for (name, _) in &adds {
        for pile in free_piles(&places, name) {
            piles.push((name.0, places[pile[0]].1, places[pile[0]].2, pile.len()));
        }
    }
    piles
}

#[test]
fn in_a_free_area_piles_lie_beside_the_cards_or_below_never_on_them() {
    let step = CARD.0 + GAP;
    let shock = [("shock", 0., 10.)];
    let islands =
        |x: f32, y: f32| vec![("Island", x, y, 8), ("Island", x + step, y, 8), ("Island", x + 2. * step, y, 4)];
    assert_eq!(free(&shock, &[("Island", 20)], 1000), islands(step, 10.));
    // No room to the right: to the left, else below.
    assert_eq!(free(&[("shock", 700., 10.)], &[("Island", 20)], 900), islands(700. - 3. * step, 10.));
    assert_eq!(free(&[("shock", 400., 10.)], &[("Island", 20)], 700), islands(0., 10. + CARD.1 + GAP));
    // A gap between two cards isn't filled.
    let two = [("shock", 0., 0.), ("owl", 800., 0.)];
    assert_eq!(free(&two, &[("Island", 8)], 1000), [("Island", 0., CARD.1 + GAP, 8)]);
    // A pile with room fills, but not over a card below it.
    let pile = [("Island", 0., 0.), ("Island", 0., LINE)];
    assert_eq!(free(&pile, &[("Island", 6)], 1000), [("Island", 0., 0., 8)]);
    let over = [pile[0], pile[1], ("owl", 0., LINE + CARD.1 + 30.)];
    assert_eq!(free(&over, &[("Island", 3)], 1000), [("Island", 0., 0., 3), ("Island", step, 0., 2)]);
    assert_eq!(free(&[], &[("Island", 9)], 100), [("Island", 0., 0., 8), ("Island", 0., 7. * LINE + CARD.1 + GAP, 1)]);
}
