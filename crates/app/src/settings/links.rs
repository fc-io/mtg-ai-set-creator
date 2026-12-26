//! The links out of a set the person allowed on this computer
//! ([`card::links`]): `[[allowed_link]]` tables in the settings file, each
//! the set's real folder, the link's path in it and its real target. Kept
//! here, never in the set, whose author controls every file in it. Tests
//! and screenshot runs point `MTG_SETTINGS_FILE` at a file of their own,
//! so they start with nothing allowed.

use anyhow::Context as _;
use card::links::Allowed;

/// The settings file's table of allowed links.
const TABLE: &str = "allowed_link";

/// The allowed links in a settings file's `text` (none when it has none;
/// an entry that isn't one is passed over).
pub fn parse(text: &str) -> Vec<Allowed> {
    read(text).unwrap_or_default()
}

/// [`parse`], but `None` for a file that doesn't read at all.
fn read(text: &str) -> Option<Vec<Allowed>> {
    let table = text.parse::<toml::Table>().ok()?;
    let Some(toml::Value::Array(items)) = table.get(TABLE) else { return Some(Vec::new()) };
    Some(items.iter().filter_map(|item| item.clone().try_into().ok()).collect())
}

/// Puts the settings file's allowed links in effect: at start, and when
/// the file changes. Without a settings file (a unit test), what was
/// allowed stays as it is ([`apply_text`]).
pub fn apply() {
    let Some(path) = super::settings_file() else { return };
    match std::fs::read_to_string(path) {
        Ok(text) => apply_text(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => card::links::set_allowed(Vec::new()),
        Err(_) => {}
    }
}

/// Puts the allowed links of a settings file's `text` in effect, unless
/// it doesn't read at all (a mistake being typed in the Settings tab):
/// then what was allowed stays, rather than every save through an allowed
/// link failing until it's fixed.
pub fn apply_text(text: &str) {
    if let Some(list) = read(text) {
        card::links::set_allowed(list);
    }
}

/// Where an allowance was kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// In the settings file: on this computer from now on.
    Settings,
    /// Only until the app quits: a path in it isn't text the settings file
    /// can hold (a name that isn't UTF-8), and kept changed it would never
    /// match again.
    Session,
}

/// Allows `link` on this computer: in effect at once, and kept in the
/// settings file when it can be ([`Kept`]).
pub fn allow(link: &Allowed) -> anyhow::Result<Kept> {
    let Some(path) = super::settings_file() else {
        card::links::allow(link.clone());
        return Ok(Kept::Settings);
    };
    if link.set.to_str().is_none() || link.target.to_str().is_none() {
        card::links::allow(link.clone());
        return Ok(Kept::Session);
    }
    // One writer of the settings file at a time, the Settings tab's too.
    let _one = super::WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.into()),
    };
    let kept = parse(&text);
    let stale = |kept: &Allowed| kept.same_paths(link) || cant_match(kept);
    if !kept.contains(link) || kept.iter().any(|kept| kept != link && stale(kept)) {
        let mut doc: toml_edit::DocumentMut = text.parse().context("settings.toml has an error, fix it first")?;
        let mut entry = toml_edit::Table::new();
        entry["set"] = toml_edit::value(link.set.to_string_lossy().as_ref());
        entry["link"] = toml_edit::value(link.link.as_str());
        entry["target"] = toml_edit::value(link.target.to_string_lossy().as_ref());
        for (key, id) in [("set_id", &link.set_id), ("target_id", &link.target_id), ("holder_id", &link.holder_id)] {
            if let Some(id) = id {
                entry[key] = toml_edit::value(id.as_str());
            }
        }
        match doc.get_mut(TABLE) {
            Some(item) => {
                let list =
                    item.as_array_of_tables_mut().context("settings.toml's allowed_link isn't a list of tables")?;
                // In place of what was allowed for the same set, link and
                // target before (when the disk had another device number),
                // and of what can never match again.
                list.retain(|table| !toml::from_str::<Allowed>(&table.to_string()).is_ok_and(|kept| stale(&kept)));
                list.push(entry);
            }
            None => {
                let mut list = toml_edit::ArrayOfTables::new();
                list.push(entry);
                doc.insert(TABLE, toml_edit::Item::ArrayOfTables(list));
            }
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        card::project::atomic_write(&path, &doc.to_string())?;
    }
    card::links::allow(link.clone());
    Ok(Kept::Settings)
}

/// Whether the allowance `kept` can never match again: its set's folder is
/// there, but is another folder (a set unpacked or copied there since). A
/// set not there (its disk not mounted) may come back.
fn cant_match(kept: &Allowed) -> bool {
    kept.set_id
        .as_deref()
        .is_some_and(|id| card::links::identity(&kept.set).is_some_and(|now| !card::links::same_thing(id, &now)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn link(n: u8) -> Allowed {
        Allowed {
            set: PathBuf::from(format!("/Users/ann/Sets/Set {n}")),
            link: "card art".into(),
            target: PathBuf::from("/Volumes/Art/Library"),
            set_id: None,
            target_id: None,
            holder_id: None,
        }
    }

    /// A settings file that doesn't read (a mistake being typed in the
    /// Settings tab) leaves what was allowed in effect.
    #[test]
    fn a_settings_file_that_doesnt_read_keeps_what_was_allowed() {
        let kept = Allowed { link: "kept by a broken file".into(), ..link(9) };
        card::links::allow(kept.clone());
        apply_text("[agent\nbackend = ");
        assert!(card::links::is_allowed(&kept));
    }

    /// A path that isn't UTF-8 is allowed for the session, never written
    /// into the settings changed (where it would never match again).
    #[cfg(unix)]
    #[test]
    fn a_path_that_isnt_text_is_allowed_for_the_session_only() {
        use std::os::unix::ffi::OsStrExt as _;
        let odd = Allowed { set: PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/odd-\xff-set")), ..link(8) };
        // With no settings file (a test run without `MTG_SETTINGS_FILE`, as
        // the platform checks are) every allowance is the session's.
        let file = super::super::settings_file();
        let before = file.as_ref().map(|file| std::fs::read_to_string(file).unwrap_or_default());
        let kept = allow(&odd).unwrap();
        if let Some(file) = &file {
            assert_eq!(kept, Kept::Session);
            assert_eq!(Some(std::fs::read_to_string(file).unwrap_or_default()), before, "nothing written");
        }
        assert!(card::links::is_allowed(&odd));
    }

    /// Allowing a link again (its disk mounted again, the bar asking
    /// again) replaces what the settings kept for the same set, link and
    /// target, rather than adding one more each time, and drops what can
    /// never match again: an allowance whose set folder is there but is
    /// another folder now.
    #[cfg(unix)]
    #[test]
    fn allowing_again_replaces_the_kept_allowance_and_drops_what_cant_match() {
        let Some(file) = super::super::settings_file() else { return };
        let dir = tempfile::tempdir().unwrap();
        let (set, replaced_set) = (dir.path().join("set"), dir.path().join("replaced"));
        for folder in [&set, &replaced_set] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let now = Allowed {
            set: set.clone(),
            link: "card art".into(),
            target: PathBuf::from("/Volumes/Art/Library"),
            set_id: card::links::identity(&set),
            target_id: Some("1:7".into()),
            holder_id: Some("1:6".into()),
        };
        let mounted_before = Allowed { set_id: Some("1:2".into()), ..now.clone() };
        let replaced = Allowed { set: replaced_set, set_id: Some("1:2".into()), ..now.clone() };
        {
            #[derive(serde::Serialize)]
            struct Kept<'a> {
                allowed_link: [&'a Allowed; 2],
            }
            let _one = super::super::WRITING.lock().unwrap_or_else(|e| e.into_inner());
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let kept = toml::to_string(&Kept { allowed_link: [&mounted_before, &replaced] }).unwrap();
            card::project::atomic_write(&file, &format!("{text}\n{kept}")).unwrap();
        }
        let ours = || -> Vec<Allowed> {
            let text = std::fs::read_to_string(&file).unwrap();
            parse(&text).into_iter().filter(|kept| kept.set.starts_with(dir.path())).collect()
        };
        assert_eq!(ours().len(), 2);
        assert_eq!(allow(&now).unwrap(), Kept::Settings);
        assert_eq!(ours(), std::slice::from_ref(&now));
        allow(&now).unwrap();
        assert_eq!(ours(), [now]);
    }

    #[test]
    fn allowed_links_read_back_as_written_and_keep_the_rest_of_the_file() {
        let text = "# Mine\n[agent]\nbackend = \"codex\"\n";
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        let mut list = toml_edit::ArrayOfTables::new();
        for n in [1, 2] {
            let mut entry = toml_edit::Table::new();
            entry["set"] = toml_edit::value(link(n).set.to_string_lossy().as_ref());
            entry["link"] = toml_edit::value("card art");
            entry["target"] = toml_edit::value("/Volumes/Art/Library");
            list.push(entry);
        }
        doc.insert(TABLE, toml_edit::Item::ArrayOfTables(list));
        let written = doc.to_string();
        assert!(written.starts_with("# Mine\n[agent]"), "{written}");
        assert_eq!(parse(&written), [link(1), link(2)]);
        assert_eq!(parse("allowed_link = 3"), []);
        assert_eq!(parse("[[allowed_link]]\nset = \"/x\"\n"), [], "an entry without its link isn't one");
        assert_eq!(parse("not toml ["), []);
        let with_ids = "[[allowed_link]]\nset = \"/s\"\nlink = \"card art\"\ntarget = \"/t\"\nset_id = \"16777234:42\"\ntarget_id = \"16777234:7\"\n";
        let read = parse(with_ids);
        assert_eq!(
            (read[0].set_id.as_deref(), read[0].target_id.as_deref()),
            (Some("16777234:42"), Some("16777234:7"))
        );
    }
}
