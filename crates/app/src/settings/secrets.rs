//! API keys (`OPENAI_API_KEY`, `FAL_KEY`): from the environment, else the
//! macOS Keychain (the `keyring` crate: the Windows credential store and
//! the Linux keyring elsewhere), else the old keys file
//! (`~/.config/mtg-ai-set-creator/keys.env`, `NAME=value` lines), which
//! [`migrate`] moves into the Keychain. The Settings tab stores and clears
//! keys here; values are never logged or shown.
//!
//! When `MTG_SETTINGS_FILE` or `MTG_KEYS_FILE` is set (tests, screenshots),
//! keys are kept in a file instead (`MTG_KEYS_FILE`, else `keys.env` beside
//! the settings file, mode 0600), so a test never touches the Keychain;
//! unit tests never read it either way. Nor does a run driven by
//! `MTG_SCREENSHOT_STEPS` (`crate::screenshot`) that sets neither: its keys
//! file is in the temp folder ([`screenshot_keys_file`]), as a freshly
//! built binary asking for the Keychain is a password dialog each time.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The keys the app knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Secret {
    OpenAi,
    Fal,
    /// The GitHub sign-in (an OAuth token or a pasted personal access
    /// token; `crate::sync`). Not in [`Secret::ALL`]: the Settings tab's
    /// GitHub section has it.
    GitHub,
}

impl Secret {
    /// The API keys the Art section lists (and the old keys file held).
    pub const ALL: [Secret; 2] = [Secret::OpenAi, Secret::Fal];

    /// The environment variable, and the name it is stored under.
    pub fn env(self) -> &'static str {
        match self {
            Secret::OpenAi => "OPENAI_API_KEY",
            Secret::Fal => "FAL_KEY",
            Secret::GitHub => "MTG_GITHUB_TOKEN",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Secret::OpenAi => "OpenAI API key",
            Secret::Fal => "fal.ai key",
            Secret::GitHub => "GitHub token",
        }
    }

    pub fn from_env(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|secret| secret.env() == name)
    }
}

/// Where a key was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    Env,
    /// The Keychain, or the test keys file.
    Store,
    /// The old `keys.env`, not yet moved.
    KeysFile,
}

const SERVICE: &str = "mtg-ai-set-creator";

/// Where stored keys go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Store {
    Keychain,
    File(PathBuf),
}

fn store() -> Store {
    let settings_dir = || super::settings_file().and_then(|path| path.parent().map(Path::to_path_buf));
    store_for(
        std::env::var_os("MTG_KEYS_FILE").map(PathBuf::from),
        std::env::var_os("MTG_SETTINGS_FILE").and_then(|_| settings_dir()),
        std::env::var_os("MTG_SCREENSHOT_STEPS").is_some(),
    )
}

/// The store for `MTG_KEYS_FILE`, the folder of `MTG_SETTINGS_FILE` and
/// whether `MTG_SCREENSHOT_STEPS` drives the run, in that order: the
/// Keychain only with none of them.
pub(super) fn store_for(keys_file: Option<PathBuf>, settings_dir: Option<PathBuf>, screenshot: bool) -> Store {
    if let Some(path) = keys_file {
        return Store::File(path);
    }
    if let Some(dir) = settings_dir {
        return Store::File(dir.join("keys.env"));
    }
    if screenshot {
        return Store::File(screenshot_keys_file());
    }
    Store::Keychain
}

/// The keys file of a screenshot run that names none.
pub(super) fn screenshot_keys_file() -> PathBuf {
    std::env::temp_dir().join("mtg-ai-set-creator-screenshots").join("keys.env")
}

/// The old keys file, while the Keychain is the store.
fn legacy_file() -> Option<PathBuf> {
    legacy_file_for(&store())
}

/// The old keys file `store` reads and migrates: none for a file store.
pub(super) fn legacy_file_for(store: &Store) -> Option<PathBuf> {
    match store {
        Store::File(_) => None,
        Store::Keychain => dirs::home_dir().map(|home| home.join(".config/mtg-ai-set-creator/keys.env")),
    }
}

/// A key's Keychain read, once made (`Some(None)`: not there).
type Slot = Mutex<Option<Option<String>>>;

/// Keychain reads, kept so the Keychain is asked once per key: each read
/// can be a password dialog. A key's lock is held while it is read, so
/// threads wanting it at once (the account lookup and a sync at launch)
/// wait for one read instead of each asking.
fn slot(secret: Secret) -> &'static Slot {
    static OPENAI: Slot = Mutex::new(None);
    static FAL: Slot = Mutex::new(None);
    static GITHUB: Slot = Mutex::new(None);
    match secret {
        Secret::OpenAi => &OPENAI,
        Secret::Fal => &FAL,
        Secret::GitHub => &GITHUB,
    }
}

fn stored(secret: Secret) -> Option<String> {
    match store() {
        Store::File(path) => parse(&std::fs::read_to_string(path).ok()?, secret.env()),
        // A read can be a password dialog.
        Store::Keychain if cfg!(test) => None,
        Store::Keychain => {
            let mut cached = slot(secret).lock().ok()?;
            if let Some(value) = &*cached {
                return value.clone();
            }
            let value = keyring::Entry::new(SERVICE, secret.env())
                .and_then(|entry| entry.get_password())
                .ok()
                .filter(|value| !value.trim().is_empty());
            *cached = Some(value.clone());
            value
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Keys looked up on this thread, for the test that the window's
    /// thread reads none while it opens (a Keychain read can hang).
    pub(crate) static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The key and where it came from.
pub fn lookup(secret: Secret) -> Option<(String, KeySource)> {
    #[cfg(test)]
    LOOKUPS.with(|n| n.set(n.get() + 1));
    if let Some(value) = std::env::var(secret.env()).ok().filter(|value| !value.trim().is_empty()) {
        return Some((value.trim().to_string(), KeySource::Env));
    }
    if let Some(value) = stored(secret) {
        return Some((value, KeySource::Store));
    }
    let text = std::fs::read_to_string(legacy_file()?).ok()?;
    parse(&text, secret.env()).map(|value| (value, KeySource::KeysFile))
}

/// The value of the key named `name` (`OPENAI_API_KEY`), if set.
pub fn get(name: &str) -> Option<String> {
    lookup(Secret::from_env(name)?).map(|(value, _)| value)
}

/// Where a key is, for the Settings tab: `None` when it isn't set.
pub fn status(secret: Secret) -> Option<KeySource> {
    lookup(secret).map(|(_, source)| source)
}

/// Stores `value` as the key (`None` or empty: clears it), and takes it
/// out of the old keys file.
pub fn set(secret: Secret, value: Option<&str>) -> anyhow::Result<()> {
    let value = value.map(str::trim).filter(|value| !value.is_empty());
    match store() {
        Store::File(path) => {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            write_private(&path, &set_line(&text, secret.env(), value))?;
        }
        Store::Keychain => {
            let mut cached = slot(secret).lock().ok();
            let entry = keyring::Entry::new(SERVICE, secret.env())?;
            match value {
                Some(value) => entry.set_password(value)?,
                None => match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => {}
                    Err(err) => return Err(err.into()),
                },
            }
            if let Some(cached) = cached.as_mut() {
                **cached = Some(value.map(String::from));
            }
            if let Some(legacy) = legacy_file().filter(|path| path.is_file()) {
                let text = std::fs::read_to_string(&legacy)?;
                if parse(&text, secret.env()).is_some() {
                    write_private(&legacy, &set_line(&text, secret.env(), None))?;
                }
            }
        }
    }
    Ok(())
}

/// Moves keys from the old keys file into the Keychain (each checked by
/// reading it back before its line is removed). The names of the keys
/// moved.
pub fn migrate() -> Vec<&'static str> {
    let Some(legacy) = legacy_file() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(&legacy) else { return Vec::new() };
    let (rest, moved) = migrate_text(&text, stored, |secret, value| {
        let entry = keyring::Entry::new(SERVICE, secret.env()).and_then(|entry| entry.set_password(value));
        if let Err(err) = entry {
            eprintln!("mtg-ai-set-creator: can't move {} into the Keychain: {err}", secret.env());
        }
        if let Ok(mut cached) = slot(secret).lock() {
            *cached = None;
        }
    });
    if !moved.is_empty()
        && let Err(err) = write_private(&legacy, &rest)
    {
        eprintln!("mtg-ai-set-creator: can't write {}: {err}", legacy.display());
    }
    moved
}

/// Moves each key in a keys file's `text` into the store (`put`) unless
/// `stored` already has one, keeping its line unless `stored` then reads
/// it back. The text left and the names of the keys moved.
pub(super) fn migrate_text(
    text: &str,
    stored: impl Fn(Secret) -> Option<String>,
    mut put: impl FnMut(Secret, &str),
) -> (String, Vec<&'static str>) {
    let mut rest = text.to_string();
    let mut moved = Vec::new();
    for secret in Secret::ALL {
        let Some(value) = parse(text, secret.env()) else { continue };
        if stored(secret).is_none() {
            put(secret, &value);
            if stored(secret).as_deref() != Some(value.as_str()) {
                continue;
            }
        }
        rest = set_line(&rest, secret.env(), None);
        moved.push(secret.env());
    }
    (rest, moved)
}

/// Writes a file only its owner can read.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    card::project::atomic_write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// The value of `name` in a keys file's text: `NAME=value` lines,
/// `export` and quotes allowed, `#` comments; the last line wins.
pub(super) fn parse(text: &str, name: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let (key, value) = key_line(line)?;
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        (key == name && !value.is_empty()).then(|| value.to_string())
    })
}

fn key_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let line = line.strip_prefix("export ").unwrap_or(line);
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value))
}

/// `text` with `name`'s lines removed and, for `Some(value)`, one
/// `name=value` line added at the end.
pub(super) fn set_line(text: &str, name: &str, value: Option<&str>) -> String {
    let mut out: String = text
        .lines()
        .filter(|line| key_line(line).is_none_or(|(key, _)| key != name))
        .map(|line| format!("{line}\n"))
        .collect();
    if let Some(value) = value {
        out.push_str(&format!("{name}={value}\n"));
    }
    out
}
