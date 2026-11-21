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
}
