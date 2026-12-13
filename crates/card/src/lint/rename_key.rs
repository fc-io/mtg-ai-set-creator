//! A [`KeyRename`] applied to a card file's text: the key changed and
//! nothing else, its value, comments and place kept.

use toml_edit::{Item, TableLike};

use super::KeyRename;

/// `text` with `rename`'s key in face `face` (0 the top level, `n` the
/// `n`th `[[faces]]`; [`crate::face_edit`]) renamed. Fails when the new
/// key is there already.
pub(super) fn apply(text: &str, face: usize, rename: &KeyRename) -> anyhow::Result<String> {
    let doc = toml_edit::Document::parse(text)?;
    let table = table_of(doc.as_table(), face, rename)?;
    anyhow::ensure!(!table.contains_key(&rename.to), "the card has `{}` already", rename.to);
    let Some((key, item)) = table.get_key_value(&rename.from) else {
        anyhow::bail!("the card has no `{}`", rename.from);
    };
    // A value's key is written once: change just its text.
    if let (Item::Value(_), Some(span)) = (item, key.span()) {
        let mut out = String::with_capacity(text.len());
        out.push_str(&text[..span.start]);
        out.push_str(&toml_edit::Key::new(rename.to.as_str()).display_repr());
        out.push_str(&text[span.end..]);
        return Ok(out);
    }
    // A table may head several sections (`[[facs]]` twice, `[lnag.sv]`
    // and `[lnag.de]`): move it whole, each section keeping its place.
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = table_of_mut(doc.as_table_mut(), face, rename)?;
    let decor = table.key(&rename.from).map(|key| key.leaf_decor().clone()).unwrap_or_default();
    let item = table.remove(&rename.from).expect("found above");
    let key = toml_edit::Key::new(rename.to.as_str()).with_leaf_decor(decor);
    if let toml_edit::Entry::Vacant(entry) = table.entry_format(&key) {
        entry.insert(item);
    }
    Ok(doc.to_string())
}

fn table_of<'a>(top: &'a toml_edit::Table, face: usize, rename: &KeyRename) -> anyhow::Result<&'a dyn TableLike> {
    let mut table: &dyn TableLike = top;
    if face > 0 {
        table = top
            .get("faces")
            .and_then(Item::as_array_of_tables)
            .and_then(|faces| faces.get(face - 1))
            .map(|face| face as &dyn TableLike)
            .ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))?;
    }
    if let Some(code) = &rename.lang {
        table = table
            .get("lang")
            .and_then(Item::as_table_like)
            .and_then(|lang| lang.get(code))
            .and_then(Item::as_table_like)
            .ok_or_else(|| anyhow::anyhow!("the card has no [lang.{code}]"))?;
    }
    Ok(table)
}

fn table_of_mut<'a>(
    top: &'a mut toml_edit::Table,
    face: usize,
    rename: &KeyRename,
) -> anyhow::Result<&'a mut dyn TableLike> {
    let mut table: &mut dyn TableLike = top;
    if face > 0 {
        table = table
            .get_mut("faces")
            .and_then(Item::as_array_of_tables_mut)
            .and_then(|faces| faces.get_mut(face - 1))
            .map(|face| face as &mut dyn TableLike)
            .ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))?;
    }
    if let Some(code) = &rename.lang {
        table = table
            .get_mut("lang")
            .and_then(Item::as_table_like_mut)
            .and_then(|lang| lang.get_mut(code))
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| anyhow::anyhow!("the card has no [lang.{code}]"))?;
    }
    Ok(table)
}
