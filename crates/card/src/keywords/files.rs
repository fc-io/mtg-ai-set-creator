//! Keyword files: one TOML file per keyword in the set's `keywords/`
//! folder ([`crate::folders::KEYWORDS_DIR`]), in subfolders too, the
//! file's path there without `.toml` its id (`pack`, `mechanics/pack`).
//! [`crate::project::load_set`] reads them into the set's keywords; sets
//! from before kept them in `set.toml` as `[[keywords]]`, which is still
//! read (a file of the same name wins) and moved into files by
//! [`migrate`] when the app opens the set. `docs/keywords.md` has the
//! format.

use std::path::{Path, PathBuf};

use super::Keyword;
use crate::folders::{KEYWORDS_DIR, keywords_dir};

/// The folder's README, written with the first keyword file.
pub const README: &str = "README.md";

const README_TEXT: &str = "# Keywords\n\n\
One TOML file per keyword of the set: how it's written on cards and its\n\
reminder text (drawn after the keyword on cards). Subfolders are fine.\n\
The format is in the app's docs/keywords.md.\n\n\
```toml\n\
name = \"Pack\"\n\
pattern = \"Pack {N}\"\n\
reminder = \"When you cast this creature, you may search your library for {N:words} card{N:s} named CARDNAME.\"\n\
```\n";

/// One keyword file.
#[derive(Clone, Debug, PartialEq)]
pub struct KeywordEntry {
    /// Its path in `keywords/` without `.toml`: `pack`, `mechanics/pack`.
    pub id: String,
    pub path: PathBuf,
    pub keyword: Keyword,
    /// Why it doesn't load (it then has no keyword).
    pub error: Option<String>,
}

impl KeywordEntry {
    /// The name, else the id.
    pub fn label(&self) -> &str {
        if self.keyword.name.trim().is_empty() { &self.id } else { self.keyword.name.trim() }
    }
}

/// Fields older files have that the app no longer reads or writes:
/// `example_card` (the Preview shows every card using the keyword).
pub const DROPPED: &[&str] = &["example_card"];

impl Keyword {
    pub fn from_toml(text: &str) -> Result<Keyword, toml::de::Error> {
        let mut keyword: Keyword = toml::from_str(text)?;
        for key in DROPPED {
            keyword.extra.remove(*key);
        }
        Ok(keyword)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("a keyword always serializes")
    }
}

/// Whether `path` is a keyword file: a `.toml` in a set's `keywords/` (or
/// a subfolder of it) whose name doesn't start with a dot.
pub fn is_keyword_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
        && path.file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| !stem.starts_with('.'))
        && crate::folders::content_ancestor(path, |dir| dir == KEYWORDS_DIR).is_some()
}

/// The id of the keyword file at `path`.
pub fn id_of(path: &Path) -> String {
    crate::folders::content_ancestor(path, |dir| dir == KEYWORDS_DIR)
        .and_then(|dir| crate::folders::rel_id(dir, path))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

/// The keyword file at `path` with `text` in it (the editor's text, before
/// it is written); the error if it doesn't parse.
pub fn entry_from_text(path: &Path, text: &str) -> Result<KeywordEntry, toml::de::Error> {
    let keyword = Keyword::from_toml(text)?;
    Ok(KeywordEntry { id: id_of(path), path: path.to_path_buf(), keyword, error: None })
}

/// Every keyword file of the set at `root`, by id; one that doesn't parse
/// has its error.
pub fn list(root: &Path) -> Vec<KeywordEntry> {
    let dir = keywords_dir(root);
    let mut entries: Vec<KeywordEntry> = crate::folders::files_under(&dir)
        .into_iter()
        .filter(|path| is_keyword_file(path))
        .map(|path| {
            let text = crate::platform::read_text(&path).unwrap_or_default();
            entry_from_text(&path, &text).unwrap_or_else(|err| KeywordEntry {
                id: id_of(&path),
                path,
                keyword: Keyword::default(),
                error: Some(err.message().to_string()),
            })
        })
        .collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    entries
}

/// The set's keywords: its files' (those that load and have a name), then
/// `set.toml`'s legacy `[[keywords]]` that no file has the name of.
pub fn merged(root: &Path, legacy: Vec<Keyword>) -> Vec<Keyword> {
    merged_taking(root, legacy, &|_| true)
}

/// [`merged`] of only the files `take` takes: see
/// [`crate::project::load_set_taking`].
pub fn merged_taking(root: &Path, legacy: Vec<Keyword>, take: &dyn Fn(&Path) -> bool) -> Vec<Keyword> {
    let mut keywords: Vec<Keyword> = list(root)
        .into_iter()
        .filter(|entry| take(&entry.path) && entry.error.is_none() && !entry.keyword.name.trim().is_empty())
        .map(|entry| entry.keyword)
        .collect();
    for keyword in legacy {
        if !keywords.iter().any(|k| k.name.trim().eq_ignore_ascii_case(keyword.name.trim())) {
            keywords.push(keyword);
        }
    }
    keywords
}

/// An id from a name: lowercase letters, digits and dashes
/// (`Letter of Marque` → `letter-of-marque`), accented letters as their
/// plain ones ([`crate::fold`]: `Sköld` → `skold`).
pub fn slug(name: &str) -> String {
    crate::fold::slug(name, '-', "keyword")
}

/// A free path in `dir` (`keywords/` or a subfolder) for a keyword named
/// `name`: its [`slug`], with `-2`, `-3`… when a file has it.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let base = slug(name);
    let path = |stem: &str| dir.join(format!("{stem}.toml"));
    if !path(&base).exists() {
        return path(&base);
    }
    (2..).map(|n| path(&format!("{base}-{n}"))).find(|p| !p.exists()).expect("some number is free")
}

/// Writes `keyword` as a new file in `dir` (the set's `keywords/` when
/// `None`), the folder's README with the first. Returns its path.
pub fn write_new(root: &Path, dir: Option<&Path>, keyword: &Keyword) -> std::io::Result<PathBuf> {
    let dir = dir.map(Path::to_path_buf).unwrap_or_else(|| keywords_dir(root));
    write_readme(root)?;
    let path = free_path(&dir, &keyword.name);
    crate::project::atomic_write(&path, &keyword.to_toml())?;
    Ok(path)
}

/// Writes `keywords/README.md` if the folder has none.
pub fn write_readme(root: &Path) -> std::io::Result<()> {
    let path = keywords_dir(root).join(README);
    if path.exists() {
        return Ok(());
    }
    crate::project::atomic_write(&path, README_TEXT)
}

/// The keyword file named `name` (any case), if the set has one.
pub fn find_by_name(root: &Path, name: &str) -> Option<KeywordEntry> {
    list(root).into_iter().find(|entry| entry.keyword.name.trim().eq_ignore_ascii_case(name.trim()))
}

/// Checks a path a keyword file is written at (the agent's
/// `create_keyword`): `keywords/<id>.toml`, the id lowercase letters,
/// digits and dashes, in subfolders like it. Returns the id.
pub fn validate_path(rel: &str) -> anyhow::Result<String> {
    let rel = rel.trim().replace('\\', "/");
    let file = rel
        .strip_prefix(&format!("{KEYWORDS_DIR}/"))
        .ok_or_else(|| anyhow::anyhow!("a keyword goes in {KEYWORDS_DIR}/, not {rel}"))?;
    let id = file.strip_suffix(".toml").ok_or_else(|| anyhow::anyhow!("a keyword is a .toml file: {rel}"))?;
    let valid = |part: &str| {
        !part.is_empty()
            && part.len() <= 64
            && !part.starts_with(['-', '.'])
            && part.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    };
    anyhow::ensure!(
        id.split('/').all(valid),
        "{id} isn't a keyword id (lowercase letters, digits and dashes, folders separated by /)"
    );
    Ok(id.to_string())
}

/// Whether `set.toml` still has `[[keywords]]` for [`migrate`] to move.
pub fn needs_migration(root: &Path) -> bool {
    let text = crate::platform::read_text(&root.join(crate::project::SET_FILE)).unwrap_or_default();
    text.parse::<toml_edit::DocumentMut>().is_ok_and(|doc| doc.contains_key("keywords"))
}

/// What [`migrate`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Migrated {
    /// The keyword files written.
    pub written: Vec<PathBuf>,
    /// The keywords that had a file of their name already, left out.
    pub skipped: Vec<String>,
}

/// Moves `set.toml`'s `[[keywords]]` into files in `keywords/` (each
/// keyword's fields, its `[keywords.mse]` too, as they were) and takes
/// them out of `set.toml`, the rest of it, comments included, as it was.
/// A keyword with a file of its name already is dropped from `set.toml`
/// (the file wins, as it does when both are read). `None` if there was
/// nothing to move.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    let set_path = root.join(crate::project::SET_FILE);
    // Its keywords go into files of their own: never from behind a link
    // nobody allowed.
    crate::links::check_take(&set_path)?;
    let text = crate::platform::read_text(&set_path)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if !doc.contains_key("keywords") {
        return Ok(None);
    }
    let set = crate::SetMeta::from_toml(&text)?;
    let mut migrated = Migrated::default();
    for keyword in &set.keywords {
        if keyword.name.trim().is_empty() {
            continue;
        }
        if find_by_name(root, &keyword.name).is_some() {
            migrated.skipped.push(keyword.name.clone());
            continue;
        }
        migrated.written.push(write_new(root, None, keyword)?);
    }
    doc.remove("keywords");
    crate::project::atomic_write(&set_path, &doc.to_string())?;
    Ok(Some(migrated))
}

/// `text` (a keyword file) with the fields the Keywords page edits set to
/// `keyword`'s (an empty one, or `auto_reminder` on, left out), the rest
/// (comments, order, other fields) as it was. Text that doesn't parse is
/// written afresh.
pub fn with_fields(text: &str, keyword: &Keyword) -> String {
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return keyword.to_toml() };
    let fields = [
        ("name", &keyword.name),
        ("pattern", &keyword.pattern),
        ("reminder", &keyword.reminder),
        ("rules", &keyword.rules),
        ("example", &keyword.example),
    ];
    for (key, value) in fields {
        let value = value.trim();
        let same = doc.get(key).and_then(|item| item.as_str()) == Some(value);
        if value.is_empty() && key != "name" {
            doc.remove(key);
        } else if !same {
            let decor = doc.get(key).and_then(|item| item.as_value()).map(|value| value.decor().clone());
            let mut new = toml_edit::Value::from(value);
            if let Some(decor) = decor {
                *new.decor_mut() = decor;
            }
            doc[key] = toml_edit::Item::Value(new);
        }
    }
    // Each language's name, pattern and reminder (`[lang.sv]`), in place.
    for (code, own) in &keyword.lang {
        for (key, value) in [("name", &own.name), ("pattern", &own.pattern), ("reminder", &own.reminder)] {
            let path = format!("lang.{code}.{key}");
            let current = doc.get("lang").and_then(|l| l.get(code)).and_then(|t| t.get(key)).and_then(|v| v.as_str());
            if value.trim().is_empty() {
                crate::face_edit::remove_path(doc.as_table_mut(), &path);
            } else if current != Some(value.trim()) {
                let _ = crate::face_edit::set_path(doc.as_table_mut(), &path, value.trim());
            }
        }
    }
    for key in DROPPED {
        doc.remove(key);
    }
    if keyword.auto_reminder {
        doc.remove("auto_reminder");
    } else if doc.get("auto_reminder").and_then(|item| item.as_bool()) != Some(false) {
        doc["auto_reminder"] = toml_edit::value(false);
    }
    doc.to_string()
}

/// For the agent: one line per keyword, how it's written and its reminder
/// text, with its file.
pub fn summary(root: &Path) -> String {
    summary_taking(root, &|_| true)
}

/// [`summary`] of only the files `take` takes.
pub fn summary_taking(root: &Path, take: &dyn Fn(&Path) -> bool) -> String {
    list(root)
        .iter()
        .filter(|entry| entry.error.is_none() && take(&entry.path))
        .map(|entry| {
            let keyword = &entry.keyword;
            let mut line =
                format!("- {} ({KEYWORDS_DIR}/{}.toml): written \"{}\"", entry.label(), entry.id, keyword.written());
            if !keyword.reminder.trim().is_empty() {
                line.push_str(&format!("; reminder \"{}\"", keyword.reminder.trim()));
            }
            if !keyword.auto_reminder {
                line.push_str(" (auto_reminder = false)");
            }
            if !keyword.rules.trim().is_empty() {
                line.push_str(&format!("; rules: {}", keyword.rules.split_whitespace().collect::<Vec<_>>().join(" ")));
            }
            for (code, own) in &keyword.lang {
                if let Some(local) = keyword.localized(code) {
                    line.push_str(&format!("; in {code}: written \"{}\"", local.written()));
                    if !own.reminder.trim().is_empty() {
                        line.push_str(&format!(", reminder \"{}\"", own.reminder.trim()));
                    }
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
