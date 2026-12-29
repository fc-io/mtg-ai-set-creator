//! Manual dictionary changes: use recent local snapshots as evidence
//! without rewriting a hand-edited dictionary or fetching missing blobs.
use super::{Dictionary, Index, Locale, tables, words};
use crate::history::History;
use std::path::Path;

fn include(current: &mut Dictionary, old: &Dictionary) {
    for (table, entries) in tables(old) {
        for (key, was) in entries {
            let Some(now) = words(current, table).and_then(|terms| terms.get(key)) else { continue };
            if was.trim().is_empty() || was.to_lowercase() == now.to_lowercase() {
                continue;
            }
            let list = current.previous.entry(format!("{table}.{key}")).or_default();
            if !list.iter().any(|entry| entry.eq_ignore_ascii_case(was)) {
                list.push(was.clone());
            }
        }
    }
}

fn recent(root: &Path, locale: &mut Locale) -> anyhow::Result<()> {
    let path = crate::lang::edit::path(root, &crate::lang::edit::checked_code(&locale.code)?);
    if !path.is_file() {
        return Ok(());
    }
    let history = History::open_existing(root)?;
    if history.is_partial() {
        return Ok(());
    }
    let file = crate::paths::rel(root, &path);
    let versions: Vec<_> = history.file_log(&file, 0, 24)?.into_iter().map(|e| (e.id, file.clone())).collect();
    if versions.is_empty() {
        return Ok(());
    }
    for bytes in history.files_at(&versions).into_iter().filter_map(|v| v.ok().flatten()) {
        // Only words the set actually wrote, not every built-in default.
        if let Ok(text) = std::str::from_utf8(&bytes)
            && let Ok(old) = toml::from_str::<Dictionary>(text)
        {
            include(&mut locale.dict, &old);
        }
    }
    Ok(())
}

/// For the background Issues pass only. Keep the rendering fingerprint
/// intact: neither previous words nor their sources change a card image.
pub fn for_issues(root: &Path, locale: &Locale, last: Option<&Locale>) -> Locale {
    let last = last.filter(|last| last.code == locale.code);
    let mut result = locale.clone();
    if let Some(last) = last
        && last.fingerprint == locale.fingerprint
    {
        result.dict.terms = last.dict.terms.clone();
        result.dict.previous = last.dict.previous.clone();
        return result;
    }
    if !locale.is_english() {
        let _ = recent(root, &mut result);
        if let Some(last) = last {
            include(&mut result.dict, &last.dict);
        }
        result.dict.terms = Index::new(&result.dict);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_changes_use_local_history_without_editing_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name='Test'\ncode='TST'\n").unwrap();
        let file = crate::lang::edit::path(root, "xx");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[glossary]\nadventure='old'").unwrap();
        let history = History::open(root).unwrap();
        history.commit("First dictionary").unwrap();
        let new = "[glossary]\nadventure='new'";
        std::fs::write(&file, new).unwrap();
        let current = Locale::load(root, "xx");
        let recovered = for_issues(root, &current, None);
        assert_eq!(recovered.dict.previous["glossary.adventure"], ["old"]);
        assert_eq!(std::fs::read_to_string(file).unwrap(), new);
        assert_eq!(current.fingerprint, recovered.fingerprint);
    }
}
