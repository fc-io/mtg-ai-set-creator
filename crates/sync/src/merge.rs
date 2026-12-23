//! A TOML-aware 3-way merge, field by field: a card file changed on both
//! sides merges by itself when each field changed on one side only (or the
//! same way on both); a field each side changed differently is a
//! conflict, to keep mine, keep theirs or let the AI merge.
//!
//! Fields are compared by value (`toml::Value`), so layout and comments
//! don't count as changes. Tables are merged key by key, and arrays of
//! tables (`[[faces]]`) element by element when all three have the same
//! number; any other array (`printed_art = [1, 2]`, keywords) is one value.
//! The merged file is mine with theirs' fields put in (their items as they
//! were written, multi-line strings and all), so its layout stays mine.

use std::fmt;

use toml::Value;
use toml_edit::{DocumentMut, Item};

/// One step of a field's path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Seg {
    Key(String),
    Index(usize),
}

/// Where a field is: `rules_text`, `faces[1].name`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct FieldPath(pub Vec<Seg>);

impl FieldPath {
    fn push(&self, seg: Seg) -> Self {
        let mut path = self.clone();
        path.0.push(seg);
        path
    }

    /// A person's name for it: "rules text", "the back face's flavour
    /// text", "face 3's name"; the keys' words in British English, as the
    /// rest of the app ([`british`]).
    pub fn label(&self) -> String {
        let mut face = None;
        let mut words = Vec::new();
        let mut segs = self.0.iter().peekable();
        while let Some(seg) = segs.next() {
            match seg {
                Seg::Key(key) if key == "faces" && matches!(segs.peek(), Some(Seg::Index(_))) => {
                    if let Some(Seg::Index(ix)) = segs.next() {
                        face = Some(*ix);
                    }
                }
                Seg::Key(key) => words.push(british(&key.replace('_', " "))),
                Seg::Index(ix) => words.push(format!("#{}", ix + 1)),
            }
        }
        let field = words.join(" ▸ ");
        match face {
            None => field,
            Some(0) => format!("the front face's {field}"),
            Some(1) => format!("the back face's {field}"),
            Some(ix) => format!("face {}'s {field}", ix + 1),
        }
    }
}

/// A key's words as the app shows them: `flavor_text` is "flavour text",
/// `color` "colour" (the keys themselves stay as they are).
fn british(words: &str) -> String {
    words
        .split(' ')
        .map(|word| match word {
            "flavor" => "flavour",
            "color" => "colour",
            "colors" => "colours",
            "colorless" => "colourless",
            "multicolor" => "multicolour",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (ix, seg) in self.0.iter().enumerate() {
            match seg {
                Seg::Key(key) if ix == 0 => write!(f, "{key}")?,
                Seg::Key(key) => write!(f, ".{key}")?,
                Seg::Index(i) => write!(f, "[{i}]")?,
            }
        }
        Ok(())
    }
}

/// Which side a field's value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Mine,
    Theirs,
}

/// A field that changed since the base.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldChange {
    pub path: FieldPath,
    pub base: Option<Value>,
    pub mine: Option<Value>,
    pub theirs: Option<Value>,
}

impl FieldChange {
    pub fn mine_changed(&self) -> bool {
        self.mine != self.base
    }

    pub fn theirs_changed(&self) -> bool {
        self.theirs != self.base
    }

    /// Both changed it, differently.
    pub fn is_conflict(&self) -> bool {
        self.mine_changed() && self.theirs_changed() && self.mine != self.theirs
    }

    /// The side the merge takes without asking: theirs when only they
    /// changed it; `None` for a conflict.
    pub fn automatic(&self) -> Option<Side> {
        if self.is_conflict() {
            None
        } else if self.mine_changed() {
            Some(Side::Mine)
        } else {
            Some(Side::Theirs)
        }
    }
}

/// The three versions of a TOML file, compared field by field.
#[derive(Clone, Debug)]
pub struct FieldMerge {
    pub changes: Vec<FieldChange>,
}

impl FieldMerge {
    /// Compares `base` (none: added on both sides), `mine` and `theirs`;
    /// an error if one isn't valid TOML.
    pub fn new(base: Option<&str>, mine: &str, theirs: &str) -> anyhow::Result<Self> {
        let parse = |text: &str, which: &str| -> anyhow::Result<Value> {
            Ok(Value::Table(toml::from_str(text).map_err(|err| anyhow::anyhow!("{which} isn't valid TOML: {err}"))?))
        };
        let base = base.map(|base| parse(base, "the base")).transpose()?;
        let mine = parse(mine, "mine")?;
        let theirs = parse(theirs, "theirs")?;
        let mut changes = Vec::new();
        walk(&FieldPath::default(), base.as_ref(), Some(&mine), Some(&theirs), &mut changes);
        Ok(Self { changes })
    }

    /// The fields both sides changed differently.
    pub fn conflicts(&self) -> impl Iterator<Item = &FieldChange> {
        self.changes.iter().filter(|change| change.is_conflict())
    }

    pub fn has_conflicts(&self) -> bool {
        self.conflicts().next().is_some()
    }

    /// The fields `side` changed.
    pub fn changed_by(&self, side: Side) -> impl Iterator<Item = &FieldChange> {
        self.changes.iter().filter(move |change| match side {
            Side::Mine => change.mine_changed(),
            Side::Theirs => change.theirs_changed(),
        })
    }
}

/// Whether `value` is a table, or an array whose every element is one.
fn tables(value: Option<&Value>) -> Option<Option<usize>> {
    match value? {
        Value::Table(_) => Some(None),
        Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_table) => Some(Some(items.len())),
        _ => None,
    }
}

fn walk(
    path: &FieldPath,
    base: Option<&Value>,
    mine: Option<&Value>,
    theirs: Option<&Value>,
    out: &mut Vec<FieldChange>,
) {
    if mine == theirs && mine == base {
        return;
    }
    // Recurse into tables (and arrays of tables of one length) both sides
    // still have, so their fields merge one by one.
    let (shape_m, shape_t) = (tables(mine), tables(theirs));
    let same_shape = shape_m.is_some() && shape_m == shape_t && (base.is_none() || tables(base) == shape_m);
    if same_shape && mine != theirs {
        match (mine, theirs) {
            (Some(Value::Table(m)), Some(Value::Table(t))) => {
                let b = base.and_then(Value::as_table);
                let mut keys: Vec<&String> = m.keys().collect();
                for key in t.keys().chain(b.into_iter().flat_map(|b| b.keys())) {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
                for key in keys {
                    walk(&path.push(Seg::Key(key.clone())), b.and_then(|b| b.get(key)), m.get(key), t.get(key), out);
                }
                return;
            }
            (Some(Value::Array(m)), Some(Value::Array(t))) => {
                let b = base.and_then(Value::as_array);
                for ix in 0..m.len() {
                    walk(&path.push(Seg::Index(ix)), b.and_then(|b| b.get(ix)), m.get(ix), t.get(ix), out);
                }
                return;
            }
            _ => {}
        }
    }
    out.push(FieldChange { path: path.clone(), base: base.cloned(), mine: mine.cloned(), theirs: theirs.cloned() });
}

/// The merged file: `mine` with theirs' value of every field only they
/// changed, and of every conflict `choose` gives to [`Side::Theirs`]
/// (conflicts it leaves out keep mine).
pub fn apply(
    merge: &FieldMerge,
    mine: &str,
    theirs: &str,
    choose: impl Fn(&FieldChange) -> Option<Side>,
) -> anyhow::Result<String> {
    let mut doc: DocumentMut = mine.parse()?;
    let their_doc: DocumentMut = theirs.parse()?;
    for change in &merge.changes {
        let side = match change.automatic() {
            Some(side) => side,
            None => choose(change).unwrap_or(Side::Mine),
        };
        if side == Side::Mine || change.mine == change.theirs {
            continue;
        }
        let item = item_at(their_doc.as_item(), &change.path.0);
        set_item(doc.as_item_mut(), &change.path.0, item)?;
    }
    Ok(doc.to_string())
}

/// The merge taking every one-sided change, and `side` for conflicts.
pub fn merge_all(base: Option<&str>, mine: &str, theirs: &str, side: Side) -> anyhow::Result<String> {
    let merge = FieldMerge::new(base, mine, theirs)?;
    apply(&merge, mine, theirs, |change| change.is_conflict().then_some(side))
}

/// The item at `path` in `item`, cloned (an inline table's entries are
/// values, so this can't lend them).
fn item_at(item: &Item, path: &[Seg]) -> Option<Item> {
    let Some((first, rest)) = path.split_first() else { return Some(item.clone()) };
    match first {
        Seg::Key(key) => item_at(item.as_table_like()?.get(key)?, rest),
        Seg::Index(ix) => match item {
            Item::ArrayOfTables(array) => item_at(&Item::Table(array.get(*ix)?.clone()), rest),
            Item::Value(toml_edit::Value::Array(array)) => item_at(&Item::Value(array.get(*ix)?.clone()), rest),
            _ => None,
        },
    }
}

/// Puts `item` at `path` in `root` (`None`: takes the field out).
fn set_item(root: &mut Item, path: &[Seg], item: Option<Item>) -> anyhow::Result<()> {
    let Some((last, parents)) = path.split_last() else {
        if let Some(item) = item {
            *root = item;
        }
        return Ok(());
    };
    let Seg::Key(key) = last else { anyhow::bail!("can't merge an array element on its own") };
    let parent = parent_mut(root, parents).ok_or_else(|| anyhow::anyhow!("no place for {key} in the merge"))?;
    match item {
        Some(item) if item.is_none() => {
            parent.remove(key);
        }
        Some(item) => {
            parent.insert(key, item);
        }
        None => {
            parent.remove(key);
        }
    }
    Ok(())
}

fn parent_mut<'a>(item: &'a mut Item, path: &[Seg]) -> Option<&'a mut dyn toml_edit::TableLike> {
    let Some((first, rest)) = path.split_first() else { return item.as_table_like_mut() };
    match first {
        Seg::Key(key) => parent_mut(item.as_table_like_mut()?.get_mut(key)?, rest),
        Seg::Index(ix) => match item {
            Item::ArrayOfTables(array) => {
                let table = array.get_mut(*ix)?;
                match rest.split_first() {
                    None => Some(table),
                    Some((Seg::Key(key), rest)) => parent_mut(table.get_mut(key)?, rest),
                    Some(_) => None,
                }
            }
            Item::Value(toml_edit::Value::Array(array)) => value_parent(array.get_mut(*ix)?, rest),
            _ => None,
        },
    }
}

fn value_parent<'a>(value: &'a mut toml_edit::Value, path: &[Seg]) -> Option<&'a mut dyn toml_edit::TableLike> {
    match path.split_first() {
        None => value.as_inline_table_mut().map(|table| table as &mut dyn toml_edit::TableLike),
        Some((Seg::Key(key), rest)) => {
            parent_mut(toml_edit::TableLike::get_mut(value.as_inline_table_mut()?, key)?, rest)
        }
        Some((Seg::Index(ix), rest)) => value_parent(value.as_array_mut()?.get_mut(*ix)?, rest),
    }
}

/// A value as a short line for the field view: a string's text, anything
/// else as TOML; `(none)` for a missing field.
pub fn show(value: Option<&Value>) -> String {
    match value {
        None => "(none)".into(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    }
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
