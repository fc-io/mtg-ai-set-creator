//! The app's settings: `settings.toml` in the user's config folder
//! (`~/Library/Application Support/mtg-ai-set-creator/settings.toml` on
//! macOS; `MTG_SETTINGS_FILE` points elsewhere, for tests and screenshots).
//! Every value is a [`Key`]: its `MTG_*` environment variable wins, then
//! the file, then the built-in default ([`resolve`]). The file holds only
//! what was changed from the default, written with `toml_edit` so comments
//! and order survive the Settings tab's edits.
//!
//! The settings are the user's, not the set's: which CLI to ask, which
//! models, API keys, debug options. A set's own look (its art style, its
//! goals) lives in its `set.toml`, so there are no per-set overrides.
//!
//! [`current`] is read wherever a value is needed (backends ask at
//! [`crate::agent::choose_backend`] time); the window follows changes
//! through the [`SettingsChanged`] global ([`watch`]). API keys are kept
//! apart, in the Keychain ([`secrets`]). `docs/settings.md` has the list.

pub mod detect;
pub mod links;
pub mod secrets;
mod values;
pub mod watch;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};

pub(crate) use values::IMAGE_MODELS;
pub use values::{Key, Kind, Section};

/// Where the settings live.
pub fn settings_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_SETTINGS_FILE") {
        return Some(PathBuf::from(path));
    }
    // Unit tests never read the user's settings.
    if cfg!(test) {
        return None;
    }
    Some(dirs::config_dir()?.join("mtg-ai-set-creator").join("settings.toml"))
}

/// `MTG_UPDATE_FEED`: a test feed for updates (a folder `vpk pack`
/// wrote into, a URL, or a GitHub repository's address), which turns
/// them on in any build (`crate::updates`, `docs/cli.md`).
pub fn update_feed() -> Option<String> {
    std::env::var("MTG_UPDATE_FEED").ok().filter(|feed| !feed.trim().is_empty())
}

/// `MTG_UPDATE_TOKEN`: a GitHub token for reading a private repository's
/// releases (testing updates before the releases are public).
pub fn update_token() -> Option<String> {
    std::env::var("MTG_UPDATE_TOKEN").ok().filter(|token| !token.trim().is_empty())
}

/// The settings file as read: each changed value as its TOML text, by key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    values: Vec<(Key, String)>,
    /// Why the file couldn't be read, if it couldn't (then nothing in it
    /// counts, and the Settings tab won't write over it).
    pub error: Option<String>,
}

impl Settings {
    /// Reads `text` (a `settings.toml`).
    pub fn parse(text: &str) -> Self {
        let table: toml::Table = match text.parse() {
            Ok(table) => table,
            Err(err) => return Self { values: Vec::new(), error: Some(err.to_string()) },
        };
        let values = Key::ALL
            .iter()
            .filter_map(|key| {
                let (section, name) = key.path();
                let value = table.get(section)?.as_table()?.get(name)?;
                let text = match value {
                    toml::Value::String(text) => text.clone(),
                    toml::Value::Boolean(on) => on.to_string(),
                    toml::Value::Integer(n) => n.to_string(),
                    _ => return None,
                };
                Some((*key, text))
            })
            .collect();
        Self { values, error: None }
    }

    pub fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => Self { values: Vec::new(), error: Some(err.to_string()) },
        }
    }

    /// The value the file sets for `key`, if it sets one.
    pub fn get(&self, key: Key) -> Option<&str> {
        self.values.iter().find(|(k, _)| *k == key).map(|(_, value)| value.as_str())
    }

    /// The file's text with `key` set to `value` (`None` removes it, back
    /// to the default), keeping everything else as it was.
    pub fn edit(text: &str, key: Key, value: Option<&str>) -> anyhow::Result<String> {
        let mut doc: toml_edit::DocumentMut = text.parse()?;
        let (section, name) = key.path();
        match value {
            Some(value) => {
                if !doc.contains_table(section) {
                    doc[section] = toml_edit::table();
                }
                doc[section][name] = toml_edit::value(key.toml_value(value)?);
            }
            None => {
                if let Some(table) = doc.get_mut(section).and_then(|item| item.as_table_like_mut()) {
                    table.remove(name);
                    if table.is_empty() {
                        doc.remove(section);
                    }
                }
            }
        }
        Ok(doc.to_string())
    }
}

/// Where a value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The key's environment variable (shown as overridden).
    Env,
    /// `settings.toml`.
    File,
    Default,
}

/// A value as the app uses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub value: String,
    pub source: Source,
}

/// `key`'s value: its environment variable when that is set and not
/// empty, else the settings file's, else the default.
pub fn resolve_in(key: Key, settings: &Settings, env: impl Fn(&str) -> Option<String>) -> Value {
    if let Some(value) = env(key.env()).map(|value| value.trim().to_string()).filter(|value| !value.is_empty()) {
        return Value { value, source: Source::Env };
    }
    if let Some(value) = settings.get(key) {
        // Also before the file is migrated, or when it can't be written.
        if key == Key::OpenAiImageModel
            && let Some(new) = values::image_model_after(value)
        {
            return Value { value: new.to_string(), source: Source::File };
        }
        return Value { value: value.to_string(), source: Source::File };
    }
    Value { value: key.default().to_string(), source: Source::Default }
}

pub fn resolve(key: Key) -> Value {
    resolve_in(key, &current(), |name| std::env::var(name).ok())
}

/// `key`'s value as text.
pub fn get(key: Key) -> String {
    resolve(key).value
}

/// `key`'s value, or `None` when it is empty (a model left to the CLI).
pub fn get_opt(key: Key) -> Option<String> {
    Some(get(key)).filter(|value| !value.is_empty())
}

/// A switch's value: `0`, `false`, `no` and `off` are off.
pub fn get_bool(key: Key) -> bool {
    parse_bool(&get(key))
}

pub fn parse_bool(value: &str) -> bool {
    !matches!(value.trim().to_lowercase().as_str(), "" | "0" | "false" | "no" | "off")
}

/// A number's value, or its default when it isn't one.
pub fn get_u32(key: Key) -> u32 {
    get(key).trim().parse().unwrap_or_else(|_| key.default().parse().unwrap_or(0))
}

static CURRENT: LazyLock<RwLock<Arc<Settings>>> = LazyLock::new(|| RwLock::new(Arc::new(read_file())));

fn read_file() -> Settings {
    settings_file().map(|path| Settings::load_from(&path)).unwrap_or_default()
}

/// The settings as last read.
pub fn current() -> Arc<Settings> {
    CURRENT.read().map(|settings| settings.clone()).unwrap_or_default()
}

/// Reads the file again; whether anything changed.
pub fn reload() -> bool {
    let fresh = read_file();
    let Ok(mut settings) = CURRENT.write() else { return false };
    if **settings == fresh {
        return false;
    }
    *settings = Arc::new(fresh);
    true
}

/// One writer of the settings file at a time: [`set`] and
/// [`links::allow`], each reading the file and writing it back changed.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sets `key` in the file (`None`: back to the default) and reads it again.
pub fn set(key: Key, value: Option<&str>) -> anyhow::Result<()> {
    let path = settings_file().ok_or_else(|| anyhow::anyhow!("no config folder"))?;
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.into()),
    };
    if let Some(err) = Settings::parse(&text).error {
        anyhow::bail!("settings.toml has an error, fix it first: {err}");
    }
    let text = Settings::edit(&text, key, value)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    card::project::atomic_write(&path, &text)?;
    reload();
    Ok(())
}

/// At launch: a settings file naming an OpenAI image model that is shut
/// down names its replacement from now on. What to tell the person, once
/// (the next launch finds nothing to change). `MTG_OPENAI_IMAGE_MODEL` is
/// left as it is, for anyone who still has access to an old model.
pub fn migrate_image_model() -> Option<String> {
    let path = settings_file()?;
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let (text, note) = migrated_image_model(&std::fs::read_to_string(&path).ok()?)?;
    if let Err(err) = card::project::atomic_write(&path, &text) {
        // The new model is used all the same (`resolve_in`).
        eprintln!("mtg-ai-set-creator: couldn't update the OpenAI model in settings.toml: {err}");
        return None;
    }
    reload();
    Some(note)
}

/// [`migrate_image_model`] on a settings file's `text`: its new text and
/// the note, if there is anything to change.
fn migrated_image_model(text: &str) -> Option<(String, String)> {
    let key = Key::OpenAiImageModel;
    let settings = Settings::parse(text);
    let old = settings.get(key)?;
    let new = values::image_model_after(old)?;
    let text = Settings::edit(text, key, Some(new)).ok()?;
    let old = old.trim();
    Some((text, format!("OpenAI has shut down {old}: its art now uses {new} (Settings ▸ Art)")))
}

/// Makes the settings file if there is none (with a comment pointing at
/// the docs), so "Open settings.toml" has something to open.
pub fn ensure_file() -> anyhow::Result<PathBuf> {
    let path = settings_file().ok_or_else(|| anyhow::anyhow!("no config folder"))?;
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        card::project::atomic_write(&path, values::NEW_FILE)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests;
