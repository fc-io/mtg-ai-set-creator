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
    /// Arranged by hand: the file keeps the columns.
    Custom,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Cost => "By mana cost",
            Sort::Color => "By color",
            Sort::Custom => "Custom",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Sort::Cost => "cost",
            Sort::Color => "color",
            Sort::Custom => "custom",
        }
    }

    fn from_key(key: &str) -> Option<Sort> {
        [Sort::Cost, Sort::Color, Sort::Custom].into_iter().find(|sort| sort.key() == key)
    }
}

/// The most columns an area keeps; a longer layout's extra columns are
/// merged into its last.
pub const MAX_COLUMNS: usize = 16;

/// A stack in a column: all of one card's copies in that area, by its
/// pool key ([`Line::key`]), or the added basics of one kind (an index
/// into [`BASICS`]), which stay in the main deck.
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
    /// an unknown land) is `None`, and left out.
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
}

impl Area {
    fn is_default(&self) -> bool {
        self.sort == Sort::Cost && self.extra.is_empty()
    }

    /// The column and position of `slot`.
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
        table.insert("sort".into(), self.sort.key().into());
        if self.sort == Sort::Custom {
            let column = |col: &Vec<Slot>| toml::Value::Array(col.iter().map(Slot::to_value).collect());
            table.insert("columns".into(), toml::Value::Array(self.columns.iter().map(column).collect()));
        }
        toml::Value::Table(table)
    }

    /// Never fails: what doesn't read is left out, and an unknown sort is
    /// by mana cost.
    fn from_value(value: toml::Value) -> Area {
        let toml::Value::Table(mut table) = value else { return Area::default() };
        let sort = table.remove("sort").and_then(|sort| sort.as_str().and_then(Sort::from_key)).unwrap_or_default();
        let columns = match table.remove("columns") {
            Some(toml::Value::Array(columns)) if sort == Sort::Custom => columns
                .iter()
                .filter_map(|col| Some(col.as_array()?.iter().filter_map(Slot::from_value).collect()))
                .collect(),
            _ => Vec::new(),
        };
        Area { sort, columns, extra: table }
    }
}

/// Where the deck builder shows each card: `[layout.main]` and
/// `[layout.sideboard]`, each with its sort and, when arranged by hand,
/// its columns of card keys (`"SWE:shock"`) and added basics
/// (`{ basic = "Mountain" }`). Only where each stack sits: a layout that
/// names cards the deck doesn't hold, or leaves some out, is repaired
/// ([`DeckFile::shown_layout`]), never an error, and one that doesn't
/// read at all is laid out again by mana cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckLayout {
    pub main: Area,
    pub sideboard: Area,
    /// Fields this version doesn't know are kept as they were.
    extra: toml::Table,
}

impl DeckLayout {
    /// Both areas by mana cost, nothing else: the file leaves it out.
    pub fn is_empty(&self) -> bool {
        self.main.is_default() && self.sideboard.is_default() && self.extra.is_empty()
    }

    pub fn area(&self, part: Part) -> &Area {
        match part {
            Part::Main => &self.main,
            Part::Sideboard => &self.sideboard,
        }
    }

    fn area_mut(&mut self, part: Part) -> &mut Area {
        match part {
            Part::Main => &mut self.main,
            Part::Sideboard => &mut self.sideboard,
        }
    }

    /// What the file keeps: a sorted area's columns left out.
    fn stored(mut self) -> DeckLayout {
        for part in [Part::Main, Part::Sideboard] {
            let area = self.area_mut(part);
            if area.sort != Sort::Custom {
                area.columns.clear();
            }
        }
        self
    }

    fn to_value(&self) -> toml::Value {
        let mut table = self.extra.clone();
        for (name, area) in [("main", &self.main), ("sideboard", &self.sideboard)] {
            if !area.is_default() {
                table.insert(name.into(), area.to_value());
            }
        }
        toml::Value::Table(table)
    }

    fn from_value(value: toml::Value) -> DeckLayout {
        let toml::Value::Table(mut table) = value else { return DeckLayout::default() };
        let mut area = |name: &str| table.remove(name).map(Area::from_value).unwrap_or_default();
        let (main, sideboard) = (area("main"), area("sideboard"));
        DeckLayout { main, sideboard, extra: table }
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
        (Sort::Custom, _) => return None,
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
        if part == Part::Main {
            let counts = self.basics.counts();
            slots.extend((0..BASICS.len()).filter(|&i| counts[i] > 0).map(Slot::Basic));
        }
        slots
    }

    /// How many cards a stack in `part` stands for.
    pub fn stack_count(&self, part: Part, slot: &Slot) -> u32 {
        match slot {
            Slot::Card(key) => self.count_of(part, key),
            Slot::Basic(index) if part == Part::Main => self.basics.counts()[index % BASICS.len()],
            Slot::Basic(_) => 0,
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
        for part in [Part::Main, Part::Sideboard] {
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
            } else {
                sorted(wanted, from.sort, cards)
            };
            *out.area_mut(part) = Area { sort: from.sort, columns, extra: from.extra.clone() };
        }
        out
    }

    /// Keeps `shown` (a layout from [`Self::shown_layout`]) and puts the
    /// lists in its column order. Lines of the same card stay as they
    /// were written, side by side; lines that don't read go last.
    fn keep_layout(&mut self, shown: DeckLayout) {
        for part in [Part::Main, Part::Sideboard] {
            let order: Vec<&str> = shown
                .area(part)
                .columns
                .iter()
                .flatten()
                .filter_map(|slot| match slot {
                    Slot::Card(key) => Some(key.as_str()),
                    Slot::Basic(_) => None,
                })
                .collect();
            let rank = |text: &String| match Line::parse(text) {
                Ok(line) => order.iter().position(|key| *key == line.key()).unwrap_or(order.len()),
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
        area.sort = sort;
        if sort != Sort::Custom {
            area.columns = sorted(area.columns.drain(..).flatten().collect(), sort, cards);
        }
        self.keep_layout(shown);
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
        area.sort = Sort::Custom;
        self.keep_layout(shown);
        Ok(())
    }

    /// One copy of `slot` more (`delta` 1) or fewer (-1) in `part`. Added
    /// basics are the main deck's.
    pub fn add_slot(&mut self, part: Part, slot: &Slot, delta: i32) {
        match slot {
            Slot::Card(key) => self.add(part, key, delta),
            Slot::Basic(index) if part == Part::Main => {
                let mut counts = self.basics.counts();
                let count = &mut counts[index % BASICS.len()];
                *count = count.saturating_add_signed(delta).min(MAX_COUNT);
                self.basics = Basics::from_counts(counts);
            }
            Slot::Basic(_) => {}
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
        ensure!(to == Part::Main || !matches!(slot, Slot::Basic(_)), "Added basic lands stay in the main deck.");
        if let Some((column, index)) = at {
            // The area as it shows, so the stack lands in the column under
            // the pointer even when adding it would sort the columns anew.
            let mut shown = self.shown_layout(cards);
            let area = shown.area_mut(to);
            area.sort = Sort::Custom;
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
