//! Scryfall itself, through `curl` as the app's other requests: a
//! User-Agent and an Accept header on each, no more of them than it allows
//! (<https://scryfall.com/docs/api/rate-limits>), its answers kept for a
//! day. When it says it is asked too much, nothing is asked for as long as
//! it says.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, bail};
use card::magic_set::scryfall::{API, IMAGES};

use super::download::Source;

/// How long a cached answer is used without asking again.
const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// At most 2 requests a second to `/cards/…`, 10 to the rest.
const CARDS_GAP: Duration = Duration::from_millis(500);
const GAP: Duration = Duration::from_millis(100);
/// How long it answers nothing after too many requests.
const REST: Duration = Duration::from_secs(30);

/// When the next request may go out.
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

/// How long after a request to `url` the next one waits.
fn gap(url: &str) -> Duration {
    if url.strip_prefix(API).is_some_and(|path| path.starts_with("cards/")) { CARDS_GAP } else { GAP }
}

/// Waits for this request's turn. One at a time: the lock is held.
fn wait_turn(url: &str) {
    let mut next = NEXT.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some(at) = *next {
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    }
    *next = Some(Instant::now() + gap(url));
}

pub(super) fn agent() -> String {
    format!("MTGAISetCreator/{} (desktop app)", env!("CARGO_PKG_VERSION"))
}

fn curl(url: &str, seconds: u32, accept: &str) -> Result<(u32, Vec<u8>)> {
    let agent = agent();
    let output = card::platform::command("curl")
        .args(["-sS", "--proto", "=https", "--max-filesize", "33554432", "--max-time", &seconds.to_string()])
        .args(["-w", "\n%{http_code}", "-H", &format!("User-Agent: {agent}"), "-H", &format!("Accept: {accept}")])
        .args(["--", url])
        .output()
        .context("couldn't run curl")?;
    if !output.status.success() {
        bail!("Scryfall can't be reached: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let mut body = output.stdout;
    let line = body.iter().rposition(|&b| b == b'\n').context("no answer from Scryfall")?;
    let status = String::from_utf8_lossy(&body[line + 1..]).trim().parse().unwrap_or(0);
    body.truncate(line);
    Ok((status, body))
}

/// The text at `url`, asked for in its turn.
pub fn get(url: &str) -> Result<String> {
    if !url.starts_with(API) {
        bail!("{url} isn't Scryfall's");
    }
    for again in [true, false] {
        wait_turn(url);
        let (status, body) = curl(url, 30, "application/json")?;
        if status == 429 {
            // Nothing from anywhere in the app until it has rested.
            *NEXT.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(Instant::now() + REST);
            if again {
                continue;
            }
            bail!("Scryfall was asked too much: try again in a minute");
        }
        if status >= 500 {
            bail!("Scryfall has a problem of its own ({status}): try again later");
        }
        // Its other errors are JSON that says what is wrong.
        return Ok(String::from_utf8_lossy(&body).into_owned());
    }
    bail!("Scryfall didn't answer")
}

/// The cache folder for Scryfall's answers.
pub fn cache_dir() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("mtg-ai-set-creator").join("scryfall"))
}

pub fn cache_path(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{}.json", &blake3::hash(url.as_bytes()).to_hex()[..32]))
}

/// Whether `text` is an answer to keep, not an error.
fn is_list(text: &str) -> bool {
    let value: Option<serde_json::Value> = serde_json::from_str(text).ok();
    value.is_some_and(|value| value["object"] == "list")
}

/// Scryfall, for a download.
pub struct Live;

impl Source for Live {
    fn bulk_file(
        &self,
        feed: &card::magic_set::bulk::Feed,
        file: &Path,
        report: &dyn Fn(String) -> Result<()>,
    ) -> Result<()> {
        super::catalog::fetch(feed, file, report)
    }

    fn catalog_dir(&self) -> Option<PathBuf> {
        if cfg!(any(test, feature = "screenshot")) {
            return Some(crate::project::sets_dir().join(".scryfall"));
        }
        Some(dirs::data_local_dir()?.join("mtg-ai-set-creator").join("scryfall"))
    }

    fn text(&self, url: &str) -> Result<String> {
        let file = cache_dir().map(|dir| cache_path(&dir, url));
        let fresh = file.as_ref().and_then(|file| {
            let age = std::fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()?;
            (age < CACHE_FOR).then(|| std::fs::read_to_string(file).ok()).flatten()
        });
        if let Some(text) = fresh {
            return Ok(text);
        }
        self.fresh(url)
    }

    fn kept(&self, url: &str) -> Option<(String, SystemTime)> {
        let file = cache_path(&cache_dir()?, url);
        let at = std::fs::metadata(&file).ok()?.modified().ok()?;
        Some((std::fs::read_to_string(file).ok()?, at))
    }

    fn fresh(&self, url: &str) -> Result<String> {
        let text = get(url)?;
        // An error isn't kept: the next try asks again.
        if let Some(file) = cache_dir().map(|dir| cache_path(&dir, url)).filter(|_| is_list(&text)) {
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new("."))).ok();
            card::project::atomic_write(&file, &text).ok();
        }
        Ok(text)
    }

    /// The images' own server has no rate limit; they come one at a time.
    fn image(&self, url: &str) -> Result<Vec<u8>> {
        if super::symbol::icon_url(url) {
            return match curl(url, 15, "image/svg+xml")? {
                (200, body) => Ok(body),
                (status, _) => bail!("Scryfall has no set symbol there ({status})"),
            };
        }
        if !url.starts_with(IMAGES) {
            bail!("{url} isn't Scryfall's");
        }
        match curl(url, 60, "image/*")? {
            (200, body) => Ok(body),
            (status, _) => bail!("Scryfall has no image there ({status})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_keep_to_scryfalls_limits() {
        assert_eq!(gap("https://api.scryfall.com/cards/search?q=e%3Adsk"), Duration::from_millis(500));
        assert_eq!(gap("https://api.scryfall.com/sets"), Duration::from_millis(100));
        assert!(get("https://example.com/cards").is_err() && Live.image("https://example.com/a.jpg").is_err());
    }
}
