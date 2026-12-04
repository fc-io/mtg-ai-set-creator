//! Edits to one face of a card file: face 0 is the top-level table, face
//! `n` the `n`th `[[faces]]` table ([`crate::faces`]). Only the lines
//! changed are touched (`toml_edit` keeps the rest as written).

use toml_edit::{DocumentMut, Item, Table};

/// The table holding face `face`'s fields in `doc`.
pub fn table_mut(doc: &mut DocumentMut, face: usize) -> anyhow::Result<&mut Table> {
    if face == 0 {
        return Ok(doc.as_table_mut());
    }
    doc.get_mut("faces")
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|faces| faces.get_mut(face - 1))
        .ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))
}

/// Sets `key` in `table` to `value`, in place when it is there (keeping a
/// comment after it), else at the end of the table.
pub fn set_value(table: &mut Table, key: &str, value: impl Into<toml_edit::Value>) {
    let mut value = value.into();
    match table.get_mut(key) {
        Some(Item::Value(old)) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        _ => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Sets the dotted `path` (`lang.sv.name`) in `table` (a face's,
/// [`table_mut`]) to `value`: a plain key as [`set_value`]; the tables on
/// the way are made as needed, as one `[lang.sv]` header (`[faces.lang.sv]`
/// in a `[[faces]]` entry) placed before the card's `[[faces]]`, and an
/// existing value keeps its place and comment.
pub fn set_path(table: &mut Table, path: &str, value: impl Into<toml_edit::Value>) -> anyhow::Result<()> {
    let keys: Vec<&str> = path.split('.').map(str::trim).collect();
    anyhow::ensure!(keys.iter().all(|key| !key.is_empty()), "“{path}” isn't a field");
    let (last, tables) = keys.split_last().expect("split gives one");
    let mut table = table;
    for key in tables {
        if !table.contains_key(key) {
            let mut new = Table::new();
            new.set_implicit(true);
            insert_before_faces(table, key, Item::Table(new));
        }
        table = match table.get_mut(key) {
            Some(Item::Table(inner)) => inner,
            _ => anyhow::bail!("“{key}” in “{path}” isn't a table"),
        };
    }
    table.set_implicit(false);
    set_value(table, last, value);
    Ok(())
}

/// Takes the dotted `path` out of `table`, and the tables on the way
/// that it leaves empty; whether it was there.
pub fn remove_path(table: &mut Table, path: &str) -> bool {
    let keys: Vec<&str> = path.split('.').map(str::trim).collect();
    match keys.split_first() {
        Some((key, [])) => table.remove(key).is_some(),
        Some((key, rest)) => {
            let Some(Item::Table(inner)) = table.get_mut(key) else { return false };
            let removed = remove_path(inner, &rest.join("."));
            if removed && inner.is_empty() {
                table.remove(key);
            }
            removed
        }
        None => false,
    }
}

/// Inserts `item` as `key` in `table`, before its `faces` (and whatever
/// follows them), so a new `[lang.sv]` is written above the `[[faces]]`.
fn insert_before_faces(table: &mut Table, key: &str, item: Item) {
    let keys: Vec<String> = table.iter().map(|(key, _)| key.to_string()).collect();
    table.insert(key, item);
    let Some(at) = keys.iter().position(|key| key == "faces") else { return };
    for key in &keys[at..] {
        if let Some((key, item)) = table.remove_entry(key) {
            table.insert_formatted(&key, item);
        }
    }
}

/// Which face `target` names on `card`: a number from 1 (`"2"` the second
/// face), a face's name, case-insensitively, or `front` / `back` (the
/// second face). `None` when it names none.
pub fn resolve(card: &crate::Card, target: &str) -> Option<usize> {
    let target = target.trim();
    match target.to_ascii_lowercase().as_str() {
        "front" => return Some(0),
        "back" => return (card.face_count() > 1).then_some(1),
        _ => {}
    }
    if let Ok(number) = target.parse::<usize>() {
        return (1..=card.face_count()).contains(&number).then(|| number - 1);
    }
    card.face_names().iter().position(|name| name.trim().eq_ignore_ascii_case(target))
}

/// Face `ix`'s label for the UI: its name, or "Face 2" when unnamed.
pub fn label(card: &crate::Card, ix: usize) -> String {
    match card.face_names().get(ix).map(|name| name.trim()) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => format!("Face {}", ix + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELVER: &str =
        "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\n";

    #[test]
    fn tables_and_names() {
        let card = crate::Card::from_toml(DELVER).unwrap();
        assert_eq!(resolve(&card, "2"), Some(1));
        assert_eq!(resolve(&card, "1"), Some(0));
        assert_eq!(resolve(&card, "3"), None);
        assert_eq!(resolve(&card, "insectile aberration"), Some(1));
        assert_eq!(resolve(&card, "Nope"), None);
        assert_eq!((resolve(&card, "Back"), resolve(&card, "front")), (Some(1), Some(0)));
        assert_eq!(resolve(&crate::Card::named("Bolt"), "back"), None);
        assert_eq!(label(&card, 1), "Insectile Aberration");
        let mut doc: DocumentMut = DELVER.parse().unwrap();
        table_mut(&mut doc, 1).unwrap().insert("flavor_text", toml_edit::value("Bzz."));
        assert!(table_mut(&mut doc, 2).is_err());
        assert_eq!(doc.to_string(), format!("{DELVER}flavor_text = \"Bzz.\"\n"));
    }

    #[test]
    fn sets_dotted_paths_as_tables_before_the_faces() {
        let mut doc: DocumentMut = format!("# Delver\n{DELVER}").parse().unwrap();
        set_path(table_mut(&mut doc, 0).unwrap(), "lang.sv.name", "Hemlighetsdykare").unwrap();
        set_path(table_mut(&mut doc, 1).unwrap(), "lang.sv.name", "Insektsavart").unwrap();
        set_path(table_mut(&mut doc, 0).unwrap(), "lang.sv.rules_text", "Flygande").unwrap();
        let text = doc.to_string();
        assert_eq!(
            text,
            "# Delver\nname = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[lang.sv]\nname = \"Hemlighetsdykare\"\n\
             rules_text = \"Flygande\"\n\n[[faces]]\nname = \"Insectile Aberration\"\n\n[faces.lang.sv]\nname = \"Insektsavart\"\n"
        );
        let card = crate::Card::from_toml(&text).unwrap();
        assert_eq!(card.lang["sv"].name.as_deref(), Some("Hemlighetsdykare"));
        assert_eq!(card.faces[0].lang["sv"].name.as_deref(), Some("Insektsavart"));
        // In place, keeping a comment; removing the last field takes the table out.
        let mut doc: DocumentMut = text.replace("\"Flygande\"", "\"Flygande\" # ok").parse().unwrap();
        set_path(table_mut(&mut doc, 0).unwrap(), "lang.sv.rules_text", "Vaksamhet").unwrap();
        assert!(doc.to_string().contains("rules_text = \"Vaksamhet\" # ok\n"), "{doc}");
        let front = table_mut(&mut doc, 0).unwrap();
        assert!(remove_path(front, "lang.sv.rules_text") && remove_path(front, "lang.sv.name"));
        assert!(!remove_path(front, "lang.sv.name"));
        assert!(!doc.to_string().contains("[lang.sv]"), "{doc}");
        assert!(doc.to_string().contains("[faces.lang.sv]"));
        assert!(set_path(table_mut(&mut doc, 0).unwrap(), "name.sv", "x").is_err());
    }
}
