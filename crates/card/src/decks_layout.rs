//! Where the deck builder shows each card: a deck file's `[layout]`
//! ([`DeckLayout`]), each area's sort and, when arranged by hand, its
//! columns; repaired against the deck's lists, which stay the truth for
//! what the deck holds and follow the layout's order.

use super::*;

/// How a deck area's columns are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// By mana value, 0 to 6+, then lands.
    #[default]
    Cost,
    /// White, blue, black, red, green, multicolor, colorless, then lands.
    Color,
    /// Arranged by hand in columns: the file keeps the columns.
    Custom,
    /// Arranged anywhere, no columns: the file keeps each stack's place.
    Free,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Cost => "By mana cost",
            Sort::Color => "By color",
            Sort::Custom => "Columns",
            Sort::Free => "Free",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Sort::Cost => "cost",
            Sort::Color => "color",
            Sort::Custom => "custom",
            Sort::Free => "free",
        }
    }

    fn from_key(key: &str) -> Option<Sort> {
        [Sort::Cost, Sort::Color, Sort::Custom, Sort::Free].into_iter().find(|sort| sort.key() == key)
    }
}

/// The most columns an area keeps; a longer layout's extra columns are
/// merged into its last.
pub const MAX_COLUMNS: usize = 16;

/// A stack in a column: all of one card's copies in that area, by its
/// pool key ([`Line::key`]), or the added basics of one kind (an index
/// into [`BASICS`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Card(String),
    Basic(usize),
}

impl Slot {
    /// `"SWE:shock"`, or `{ basic = "Mountain" }`.
    fn to_value(&self) -> toml::Value {
        match self {
            Slot::Card(key) => toml::Value::String(key.clone()),
            Slot::Basic(index) => {
                let name = toml::Value::String(basic_name(*index).to_owned());
                toml::Value::Table(toml::Table::from_iter([("basic".to_owned(), name)]))
            }
        }
    }

    /// A slot as written; anything else (a number, a line with a count,
    /// an unknown land, a kind of a newer version) is `None`: it is kept
    /// where it was and never drawn ([`Area`]).
    fn from_value(value: &toml::Value) -> Option<Slot> {
        match value {
            toml::Value::String(key) => {
                let line = Line::parse(&format!("1 {key}")).ok()?;
                (line.key() == *key).then(|| Slot::Card(key.clone()))
            }
            toml::Value::Table(table) => {
                let name = table.get("basic")?.as_str()?.trim();
                BASICS.iter().position(|basic| basic.eq_ignore_ascii_case(name)).map(Slot::Basic)
            }
            _ => None,
        }
    }
}

/// One area's columns, left to right, each top to bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    pub sort: Sort,
    /// What a custom area keeps; a sorted area's are laid out from its
    /// sort ([`DeckFile::shown_layout`]) and never written.
    pub columns: Vec<Vec<Slot>>,
    /// Fields this version doesn't know are kept as they were.
    extra: toml::Table,
    /// A sort this version doesn't know (a newer one's), as written: the
    /// area shows as [`Sort::Custom`] with its columns, and the sort is
    /// written back until the area is sorted or arranged here.
    unknown_sort: Option<toml::Value>,
    /// Entries of the columns that aren't slots this version knows, each
    /// with its column and its place in it as written: never drawn, and
    /// written back in place until the area is sorted.
    unknown_slots: Vec<(usize, usize, toml::Value)>,
    /// Where each stack of a free area sits ([`Sort::Free`]), in points
    /// from the area's top left at 100% zoom; repaired as columns are.
    pub places: Vec<(Slot, f32, f32)>,
}

/// How far apart a free area puts stacks it places itself: a card's
/// width and a little, a card's height and a little.
pub const FREE_STEP: (f32, f32) = (130., 190.);
/// The farthest a stack may be put, either way.
const FREE_MAX: f32 = 20_000.;

impl Area {
    fn is_default(&self) -> bool {
        self.sort == Sort::Cost && self.extra.is_empty() && self.unknown_sort.is_none()
    }

    /// Sorts the area by `sort` or (`Sort::Custom`) marks it arranged by
    /// hand here: a sort of a newer version is forgotten, and a sorted
    /// area keeps no columns of its own, so neither entries it didn't know.
    fn set_sort(&mut self, sort: Sort) {
        self.sort = sort;
        self.unknown_sort = None;
        if sort != Sort::Custom {
            self.unknown_slots.clear();
        }
    }

    /// The area as `columns`, keeping what this version didn't know.
    fn with_columns(&self, columns: Vec<Vec<Slot>>) -> Area {
        Area { columns, ..self.clone() }
    }

    /// The column and position of `slot`.
    pub fn place_of(&self, slot: &Slot) -> Option<(f32, f32)> {
        self.places.iter().find(|(s, ..)| s == slot).map(|(_, x, y)| (*x, *y))
    }

    /// Puts `slot` at `x`, `y` of a free area (clamped to the area).
    fn put(&mut self, slot: &Slot, x: f32, y: f32) {
        let (x, y) = (x.clamp(0., FREE_MAX), y.clamp(0., FREE_MAX));
        self.places.retain(|(s, ..)| s != slot);
        self.places.push((slot.clone(), x, y));
    }

    pub fn find(&self, slot: &Slot) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(c, col)| col.iter().position(|s| s == slot).map(|i| (c, i)))
    }

    /// Puts `slot` in column `column` (past the last: a new column) before
    /// position `index` (past the end: at the bottom).
    fn insert_at(&mut self, slot: Slot, column: usize, index: usize) {
        let column = column.min(self.columns.len()).min(MAX_COLUMNS - 1);
        if column == self.columns.len() {
            self.columns.push(Vec::new());
        }
        let col = &mut self.columns[column];
        col.insert(index.min(col.len()), slot);
    }

    /// Moves `slot`, which the area shows, before `index` of `column`.
    fn move_to(&mut self, slot: &Slot, column: usize, index: usize) -> Result<()> {
        let (from_column, from_index) = self.find(slot).context("That card isn't in this part of the deck.")?;
        let index = if from_column == column && from_index < index { index - 1 } else { index };
        self.columns[from_column].remove(from_index);
        self.insert_at(slot.clone(), column, index);
        Ok(())
    }

    fn to_value(&self) -> toml::Value {
        let mut table = self.extra.clone();
        let sort = self.unknown_sort.clone().unwrap_or_else(|| self.sort.key().into());
        table.insert("sort".into(), sort);
        if self.sort == Sort::Custom {
            let mut columns: Vec<Vec<toml::Value>> =
                self.columns.iter().map(|col| col.iter().map(Slot::to_value).collect()).collect();
            // Entries this version didn't know go back where they were (a
            // column since merged away: the last).
            for (column, index, value) in &self.unknown_slots {
                if columns.is_empty() {
                    columns.push(Vec::new());
                }
                let col = &mut columns[(*column).min(self.columns.len().max(1) - 1)];
                col.insert((*index).min(col.len()), value.clone());
            }
            let columns = columns.into_iter().map(toml::Value::Array).collect();
            table.insert("columns".into(), toml::Value::Array(columns));
        }
        if self.sort == Sort::Free {
            let places = self.places.iter().map(|(slot, x, y)| {
                let mut place = match slot.to_value() {
                    toml::Value::Table(table) => table,
                    card => toml::Table::from_iter([("card".to_owned(), card)]),
                };
                place.insert("x".into(), toml::Value::Integer(x.round() as i64));
                place.insert("y".into(), toml::Value::Integer(y.round() as i64));
                toml::Value::Table(place)
            });
            table.insert("places".into(), toml::Value::Array(places.collect()));
        }
        toml::Value::Table(table)
    }

    /// Never fails: what doesn't read is left out, and a sort this
    /// version doesn't know shows as arranged by hand, it and the entries
    /// of the columns it doesn't know kept as they were.
    fn from_value(value: toml::Value) -> Area {
        let toml::Value::Table(mut table) = value else { return Area::default() };
        let (sort, unknown_sort) = match table.remove("sort") {
            None => (Sort::Cost, None),
            Some(value) => match value.as_str().and_then(Sort::from_key) {
                Some(sort) => (sort, None),
                None => (Sort::Custom, Some(value)),
            },
        };
        let (mut columns, mut unknown_slots) = (Vec::new(), Vec::new());
        if let (Some(toml::Value::Array(raw)), Sort::Custom) = (table.remove("columns"), sort) {
            for entries in raw.iter().filter_map(toml::Value::as_array) {
                let mut column = Vec::new();
                for (index, value) in entries.iter().enumerate() {
                    match Slot::from_value(value) {
                        Some(slot) => column.push(slot),
                        None => unknown_slots.push((columns.len(), index, value.clone())),
                    }
                }
                columns.push(column);
            }
        }
        let mut places = Vec::new();
        if let (Some(toml::Value::Array(raw)), Sort::Free) = (table.remove("places"), sort) {
            for place in raw.iter().filter_map(toml::Value::as_table) {
                let number = |key: &str| match place.get(key) {
                    Some(toml::Value::Integer(n)) => Some(*n as f32),
                    Some(toml::Value::Float(n)) if n.is_finite() => Some(*n as f32),
                    _ => None,
                };
                let slot = match place.get("card") {
                    Some(card) => Slot::from_value(card),
                    None => Slot::from_value(&toml::Value::Table(place.clone())),
                };
                if let (Some(slot), Some(x), Some(y)) = (slot, number("x"), number("y")) {
                    places.push((slot, x.clamp(0., FREE_MAX), y.clamp(0., FREE_MAX)));
                }
            }
        }
        Area { sort, columns, extra: table, unknown_sort, unknown_slots, places }
    }
}

/// Where the deck preview shows each card: `[layout.main]`,
/// `[layout.sideboard]` and `[layout.interest]`, each with its sort and, when arranged by hand,
/// its columns of card keys (`"SWE:shock"`) and added basics
/// (`{ basic = "Mountain" }`). Only where each stack sits: a layout that
/// names cards the deck doesn't hold, or leaves some out, is repaired
/// ([`DeckFile::shown_layout`]), never an error, and one that doesn't
/// read at all is laid out again by mana cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckLayout {
    pub main: Area,
    pub sideboard: Area,
    pub interest: Area,
    /// Fields this version doesn't know are kept as they were.
    extra: toml::Table,
}

impl DeckLayout {
    /// Both areas by mana cost, nothing else: the file leaves it out.
    pub fn is_empty(&self) -> bool {
        self.main.is_default() && self.sideboard.is_default() && self.interest.is_default() && self.extra.is_empty()
    }

    pub fn area(&self, part: Part) -> &Area {
        match part {
            Part::Main => &self.main,
            Part::Sideboard => &self.sideboard,
            Part::Interest => &self.interest,
        }
    }

    fn area_mut(&mut self, part: Part) -> &mut Area {
        match part {
            Part::Main => &mut self.main,
            Part::Sideboard => &mut self.sideboard,
            Part::Interest => &mut self.interest,
        }
    }

    /// What the file keeps: a sorted area's columns left out.
    fn stored(mut self) -> DeckLayout {
        for part in Part::ALL {
            let area = self.area_mut(part);
            if area.sort != Sort::Custom {
                area.columns.clear();
            }
            if area.sort != Sort::Free {
                area.places.clear();
            }
        }
        self
    }

    fn to_value(&self) -> toml::Value {
        let mut table = self.extra.clone();
        for (name, area) in [("main", &self.main), ("sideboard", &self.sideboard), ("interest", &self.interest)] {
            if !area.is_default() {
                table.insert(name.into(), area.to_value());
            }
        }
        toml::Value::Table(table)
    }

    fn from_value(value: toml::Value) -> DeckLayout {
        let toml::Value::Table(mut table) = value else { return DeckLayout::default() };
        let mut area = |name: &str| table.remove(name).map(Area::from_value).unwrap_or_default();
        let (main, sideboard, interest) = (area("main"), area("sideboard"), area("interest"));
        DeckLayout { main, sideboard, interest, extra: table }
    }
}

impl Serialize for DeckLayout {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

impl<'de> Deserialize<'de> for DeckLayout {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(DeckLayout::from_value(toml::Value::deserialize(d)?))
    }
}

/// A free area's places for `wanted` (its stacks): those it has, once
/// each, and a new stack on the row below the lowest, left to right.
fn free_places(have: &[(Slot, f32, f32)], wanted: &[Slot]) -> Vec<(Slot, f32, f32)> {
    let mut places: Vec<(Slot, f32, f32)> = Vec::new();
    for (slot, x, y) in have {
        if wanted.contains(slot) && !places.iter().any(|(s, ..)| s == slot) {
            places.push((slot.clone(), *x, *y));
        }
    }
    let below = places.iter().map(|(_, _, y)| *y + FREE_STEP.1).fold(0., f32::max);
    let mut next = 0.;
    for slot in wanted {
        if !places.iter().any(|(s, ..)| s == slot) {
            places.push((slot.clone(), next, below));
            next += FREE_STEP.0;
        }
    }
    places
}

/// Which column of a sort a stack goes in: 0–6+ or by color, lands 7,
/// a card the pool doesn't have 8.
fn group(card: Option<&Card>, sort: Sort) -> usize {
    let Some(card) = card else { return 8 };
    if stats::is_land(card) {
        return 7;
    }
    match sort {
        Sort::Color => match crate::mana::colors(&card.colour_costs())[..] {
            [] => 6,
            [color] => color as usize,
            _ => 5,
        },
        _ => card.mana_value().min(6) as usize,
    }
}

fn slot_group(slot: &Slot, sort: Sort, cards: &BTreeMap<String, Card>) -> usize {
    match slot {
        Slot::Card(key) => group(cards.get(key), sort),
        Slot::Basic(_) => 7,
    }
}

/// A sorted column's heading, from its first stack: "2", "6+", "White",
/// "Multicolor", "Lands", "Not in the pool". A custom column has none.
pub fn heading(sort: Sort, first: &Slot, cards: &BTreeMap<String, Card>) -> Option<String> {
    Some(match (sort, slot_group(first, sort, cards)) {
        (Sort::Custom | Sort::Free, _) => return None,
        (_, 8) => "Not in the pool".into(),
        (_, 7) => "Lands".into(),
        (Sort::Cost, 6) => "6+".into(),
        (Sort::Cost, n) => n.to_string(),
        (Sort::Color, n) => {
            ["White", "Blue", "Black", "Red", "Green", "Multicolor", "Colorless"].get(n).copied()?.into()
        }
    })
}

/// `slots` in the sort's columns, empty ones left out. Within a column,
/// by color then name (by cost) or mana value then name (by color); the
/// added basics after the other lands.
fn sorted(mut slots: Vec<Slot>, sort: Sort, cards: &BTreeMap<String, Card>) -> Vec<Vec<Slot>> {
    let key = |slot: &Slot| -> (usize, bool, usize, String, String) {
        match slot {
            Slot::Card(key) => {
                let card = cards.get(key);
                let other = match card {
                    Some(card) if sort == Sort::Color => card.mana_value().min(6) as usize,
                    card => group(card, Sort::Color),
                };
                let name = card.map(|card| card.name.to_lowercase()).unwrap_or_default();
                (group(card, sort), false, other, name, key.clone())
            }
            Slot::Basic(index) => (7, true, *index, String::new(), String::new()),
        }
    };
    slots.sort_by_cached_key(key);
    let mut columns: Vec<Vec<Slot>> = Vec::new();
    let mut last = None;
    for slot in slots {
        let group = slot_group(&slot, sort, cards);
        if last != Some(group) {
            columns.push(Vec::new());
            last = Some(group);
        }
        columns.last_mut().expect("a column was pushed").push(slot);
    }
    columns
}

/// Puts a stack a custom area doesn't show yet where it fits: a land
/// with the lands (a new column at the end if none has only lands), any
/// other card in the last column with a spell.
fn place_new(columns: &mut Vec<Vec<Slot>>, slot: Slot, cards: &BTreeMap<String, Card>) {
    let land = |slot: &Slot| match slot {
        Slot::Card(key) => cards.get(key).is_some_and(stats::is_land),
        Slot::Basic(_) => true,
    };
    let column = if land(&slot) {
        let lands = columns
            .iter()
            .position(|col| col.iter().any(|s| matches!(s, Slot::Basic(_))))
            .or_else(|| columns.iter().position(|col| !col.is_empty() && col.iter().all(land)));
        if lands.is_none() && columns.iter().any(|col| !col.is_empty()) && columns.len() < MAX_COLUMNS {
            columns.push(Vec::new());
            Some(columns.len() - 1)
        } else {
            lands
        }
    } else {
        columns.iter().rposition(|col| col.iter().any(|s| !land(s)))
    }
    .or_else(|| columns.iter().rposition(|col| !col.is_empty()));
    match column {
        Some(c) => columns[c].push(slot),
        None if columns.is_empty() => columns.push(vec![slot]),
        None => columns[0].push(slot),
    }
}

impl DeckFile {
    /// The stacks an area holds, in list order: each card once, and in
    /// the main deck the kinds of added basics.
    fn stacks(&self, part: Part) -> Vec<Slot> {
        let mut slots: Vec<Slot> = self.lines(part).0.into_iter().map(|line| Slot::Card(line.key())).collect();
        let counts = self.basics_of(part).counts();
        slots.extend((0..BASICS.len()).filter(|&i| counts[i] > 0).map(Slot::Basic));
        slots
    }

    /// How many cards a stack in `part` stands for.
    pub fn stack_count(&self, part: Part, slot: &Slot) -> u32 {
        match slot {
            Slot::Card(key) => self.count_of(part, key),
            Slot::Basic(index) => self.basics_of(part).counts()[index % BASICS.len()],
        }
    }

    /// The layout as the deck builder shows it, `cards` being the pool
    /// ([`pool`]): every stack of each area in exactly one place. A sorted
    /// area is laid out by its sort; a custom one as arranged, with the
    /// stacks it no longer holds (or names twice) left out, new ones put
    /// where they fit, its empty columns kept and at most
    /// [`MAX_COLUMNS`] columns. Never fails.
    pub fn shown_layout(&self, cards: &BTreeMap<String, Card>) -> DeckLayout {
        let mut out = DeckLayout { extra: self.layout.extra.clone(), ..DeckLayout::default() };
        for part in Part::ALL {
            let from = self.layout.area(part);
            let wanted = self.stacks(part);
            let columns = if from.sort == Sort::Custom {
                let held: HashSet<&Slot> = wanted.iter().collect();
                let mut seen: HashSet<Slot> = HashSet::new();
                let mut columns: Vec<Vec<Slot>> = from
                    .columns
                    .iter()
                    .map(|col| {
                        col.iter().filter(|slot| held.contains(slot) && seen.insert((*slot).clone())).cloned().collect()
                    })
                    .collect();
                if columns.len() > MAX_COLUMNS {
                    let extra: Vec<Slot> = columns.drain(MAX_COLUMNS..).flatten().collect();
                    columns[MAX_COLUMNS - 1].extend(extra);
                }
                for slot in wanted {
                    if !seen.contains(&slot) {
                        seen.insert(slot.clone());
                        place_new(&mut columns, slot, cards);
                    }
                }
                columns
            } else if from.sort == Sort::Free {
                // Columns by cost for whatever needs columns; the places
                // are what shows.
                sorted(wanted.clone(), Sort::Cost, cards)
            } else {
                sorted(wanted, from.sort, cards)
            };
            let mut area = from.with_columns(columns);
            if from.sort == Sort::Free {
                area.places = free_places(&from.places, &self.stacks(part));
            }
            *out.area_mut(part) = area;
        }
        out
    }

    /// Keeps `shown` (a layout from [`Self::shown_layout`]) and puts the
    /// lists in its column order. Lines of the same card stay as they
    /// were written, side by side; lines that don't read go last.
    fn keep_layout(&mut self, shown: DeckLayout) {
        for part in Part::ALL {
            let mut order: HashMap<&str, usize> = HashMap::new();
            let cards = shown.area(part).columns.iter().flatten().filter_map(|slot| match slot {
                Slot::Card(key) => Some(key.as_str()),
                Slot::Basic(_) => None,
            });
            for key in cards {
                let next = order.len();
                order.entry(key).or_insert(next);
            }
            let rank = |text: &String| match Line::parse(text) {
                Ok(line) => order.get(line.key().as_str()).copied().unwrap_or(order.len()),
                Err(_) => usize::MAX,
            };
            let mut list = self.list(part).clone();
            list.sort_by_cached_key(rank);
            *self.list_mut(part) = list;
        }
        self.layout = shown.stored();
    }

    /// Makes the layout show exactly the deck ([`Self::shown_layout`]) and
    /// the lists follow it: after every edit.
    pub fn repair_layout(&mut self, cards: &BTreeMap<String, Card>) {
        let shown = self.shown_layout(cards);
        self.keep_layout(shown);
    }

    /// Lays an area out by `sort`; [`Sort::Custom`] keeps it as it shows
    /// now, to arrange by hand.
    pub fn sort_area(&mut self, part: Part, sort: Sort, cards: &BTreeMap<String, Card>) {
        let mut shown = self.shown_layout(cards);
        let area = shown.area_mut(part);
        let was = area.sort;
        area.set_sort(sort);
        if sort == Sort::Free && was != Sort::Free {
            // Each stack where it showed in its column, overlapping as there.
            area.places = area
                .columns
                .iter()
                .enumerate()
                .flat_map(|(c, col)| {
                    col.iter().enumerate().map(move |(i, slot)| (slot.clone(), c as f32 * FREE_STEP.0, i as f32 * 36.))
                })
                .collect();
        } else if sort != Sort::Custom && sort != Sort::Free {
            area.columns = sorted(area.columns.drain(..).flatten().collect(), sort, cards);
        }
        self.keep_layout(shown);
    }

    /// Puts a stack of `part` at `x`, `y` of the area, which becomes free
    /// ([`Sort::Free`]); one the part doesn't hold yet gets a copy (from
    /// `from`, another part, one moves; from the overview, `None`, one is
    /// added).
    pub fn place_free(
        &mut self,
        from: Option<Part>,
        slot: &Slot,
        to: Part,
        (x, y): (f32, f32),
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        if from != Some(to) {
            if let Some(from) = from {
                self.add_slot(from, slot, -1);
            }
            self.add_slot(to, slot, 1);
        }
        ensure!(self.stack_count(to, slot) > 0, "That card isn't in this part of the deck.");
        if self.layout.area(to).sort != Sort::Free {
            self.sort_area(to, Sort::Free, cards);
        }
        let mut shown = self.shown_layout(cards);
        shown.area_mut(to).put(slot, x, y);
        self.keep_layout(shown);
        Ok(())
    }

    /// Moves a stack of `part` to column `column` (one past the last: a
    /// new column) before position `index` (past the end: at the
    /// bottom). The area becomes custom.
    pub fn place(
        &mut self,
        part: Part,
        slot: &Slot,
        column: usize,
        index: usize,
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        let mut shown = self.shown_layout(cards);
        let area = shown.area_mut(part);
        area.move_to(slot, column, index)?;
        area.set_sort(Sort::Custom);
        self.keep_layout(shown);
        Ok(())
    }

    /// One copy of `slot` more (`delta` 1) or fewer (-1) in `part`. Added
    /// basics are the main deck's.
    pub fn add_slot(&mut self, part: Part, slot: &Slot, delta: i32) {
        match slot {
            Slot::Card(key) => self.add(part, key, delta),
            Slot::Basic(index) => {
                let mut counts = self.basics_of(part).counts();
                let count = &mut counts[index % BASICS.len()];
                *count = count.saturating_add_signed(delta).min(MAX_COUNT);
                *self.basics_mut(part) = Basics::from_counts(counts);
            }
        }
    }

    /// A copy of `slot` dropped on `to`: from the pool (`from` is `None`)
    /// it is one copy more; from the other part, one copy moves; within
    /// `to`, the stack moves. Dropped at `at` (a column and a position, as
    /// [`Self::place`] takes them), the stack lands there and the area
    /// becomes custom; else it goes where the area's sort puts it.
    pub fn drop_copy(
        &mut self,
        from: Option<Part>,
        slot: &Slot,
        to: Part,
        at: Option<(usize, usize)>,
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        if from == Some(to) {
            return match at {
                Some((column, index)) => self.place(to, slot, column, index, cards),
                None => Ok(()),
            };
        }
        if let Some((column, index)) = at {
            // The area as it shows, so the stack lands in the column under
            // the pointer even when adding it would sort the columns anew.
            let mut shown = self.shown_layout(cards);
            let area = shown.area_mut(to);
            area.set_sort(Sort::Custom);
            match area.find(slot) {
                Some(_) => area.move_to(slot, column, index)?,
                None => area.insert_at(slot.clone(), column, index),
            }
            self.layout = shown.stored();
        }
        if let Some(from) = from {
            self.add_slot(from, slot, -1);
        }
        self.add_slot(to, slot, 1);
        self.repair_layout(cards);
        Ok(())
    }
}
