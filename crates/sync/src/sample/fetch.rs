//! Downloading the sample set: the newest `sample-set-v<N>` release of
//! the source repository (the `sample.repo` setting), its manifest and
//! its zip in parallel, checked against the manifest's SHA-256 and kept in a cache
//! folder so a reset works offline after the first download. Through
//! `curl`, as [`crate::github`]; the token (when signed in) goes on
//! stdin, and only to the API: the asset's redirect to GitHub's storage
//! doesn't carry it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::release::{self, Asset, Release};
use super::{Manifest, pack};
use crate::github::quote;

/// Where releases are listed and downloaded from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// `https://api.github.com`, or a test's stub.
    pub api: String,
    /// `owner/name`.
    pub repo: String,
}

impl Source {
    pub fn github(repo: &str) -> Self {
        let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches(".git").trim_matches('/');
        Self { api: "https://api.github.com".into(), repo: repo.to_string() }
    }
}

/// Why a download failed, in the words the app shows.
#[derive(Debug)]
pub enum FetchError {
    /// GitHub couldn't be reached.
    Offline(String),
    /// Not signed in, and GitHub hides the repository (private): signing
    /// in as someone who can see it would help.
    NeedsSignIn,
    /// Anything else.
    Other(anyhow::Error),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Offline(detail) => write!(f, "Couldn't reach GitHub to download the sample set ({detail})"),
            FetchError::NeedsSignIn => f.write_str("Sign in with GitHub to download the sample set"),
            FetchError::Other(err) => write!(f, "{err:#}"),
        }
    }
}

impl std::error::Error for FetchError {}

impl From<anyhow::Error> for FetchError {
    fn from(err: anyhow::Error) -> Self {
        FetchError::Other(err)
    }
}

impl From<std::io::Error> for FetchError {
    fn from(err: std::io::Error) -> Self {
        FetchError::Other(err.into())
    }
}

/// curl's exit codes that mean the network, not the server.
fn offline_code(code: i32) -> bool {
    matches!(code, 5 | 6 | 7 | 28 | 35 | 52 | 55 | 56)
}

/// Runs curl on `url`; the body goes to `output` (or is returned). Calls
/// `progress` with the bytes written so far while it runs.
fn curl(
    url: &str,
    token: Option<&str>,
    accept: &str,
    output: Option<&Path>,
    progress: &dyn Fn(u64),
) -> Result<(u16, Vec<u8>), FetchError> {
    use std::io::Write as _;
    let mut config = format!("url = {}\nsilent\nshow-error\nlocation\nconnect-timeout = 15\n", quote(url));
    // A stalled download gives up; a slow one doesn't.
    config.push_str("speed-limit = 1\nspeed-time = 60\n");
    config.push_str(&format!("header = {}\n", quote(&format!("Accept: {accept}"))));
    config.push_str("header = \"X-GitHub-Api-Version: 2022-11-28\"\nheader = \"User-Agent: mtg-ai-set-creator\"\n");
    if let Some(token) = token {
        config.push_str(&format!("header = {}\n", quote(&format!("Authorization: Bearer {token}"))));
    }
    if let Some(output) = output {
        config.push_str(&format!("output = {}\n", quote(&output.to_string_lossy())));
    }
    config.push_str("write-out = \"\\n%{http_code}\"\n");
    if output.is_none() {
        // A release list includes all builds and their notes, often over 1 MB.
        config.push_str("compressed\n");
    }
    let mut child = card::platform::command("curl")
        .args(["-K", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|err| FetchError::Other(anyhow::anyhow!("couldn't run curl: {err}")))?;
    child.stdin.take().expect("piped stdin").write_all(config.as_bytes())?;
    // Wait for completion rather than rounding each request up to the
    // next progress tick. Drain both pipes even on a large response.
    let result = if let Some(path) = output {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(result) => break result?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    progress(std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0));
                }
                Err(_) => return Err(FetchError::Other(anyhow::anyhow!("the download stopped unexpectedly"))),
            }
        }
    } else {
        child.wait_with_output()?
    };
    if !result.status.success() {
        let detail = String::from_utf8_lossy(&result.stderr).trim().trim_start_matches("curl: ").to_string();
        let code = result.status.code().unwrap_or(-1);
        return Err(if offline_code(code) {
            FetchError::Offline(detail)
        } else {
            FetchError::Other(anyhow::anyhow!("the download failed: {detail}"))
        });
    }
    let stdout = result.stdout;
    let split = stdout.iter().rposition(|&byte| byte == b'\n').unwrap_or(0);
    let code = String::from_utf8_lossy(&stdout[split..]).trim().parse().unwrap_or(0);
    let body = stdout[..split].to_vec();
    Ok((code, body))
}

/// What a refusal means, signed in or not.
fn refused(code: u16, source: &Source, token: Option<&str>) -> FetchError {
    match (code, token) {
        (401 | 403 | 404, None) => FetchError::NeedsSignIn,
        (401, Some(_)) => FetchError::Other(anyhow::anyhow!("GitHub didn't accept the sign-in: sign in again")),
        (404, Some(_)) => FetchError::Other(anyhow::anyhow!(
            "There's no repository {} that this GitHub account can see (Settings ▸ Sample Set)",
            source.repo
        )),
        _ => FetchError::Other(anyhow::anyhow!("GitHub said {code} when asked for the sample set")),
    }
}

/// The newest sample set published in the source repository.
pub fn latest(source: &Source, token: Option<&str>) -> Result<Release, FetchError> {
    let url = format!("{}/repos/{}/releases?per_page=100", source.api, source.repo);
    let (code, body) = curl(&url, token, "application/vnd.github+json", None, &|_| {})?;
    if code != 200 {
        return Err(refused(code, source, token));
    }
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    release::newest(&value)
        .ok_or_else(|| FetchError::Other(anyhow::anyhow!("No sample set has been published in {} yet", source.repo)))
}

/// Downloads an asset into the temporary staging directory.
fn download(
    source: &Source,
    token: Option<&str>,
    asset: &Asset,
    to: &Path,
    progress: &dyn Fn(u64),
) -> Result<(), FetchError> {
    let url = format!("{}/repos/{}/releases/assets/{}", source.api, source.repo, asset.id);
    let (code, _) = curl(&url, token, "application/octet-stream", Some(to), progress)?;
    if code != 200 {
        return Err(refused(code, source, token));
    }
    Ok(())
}

/// The downloaded zips, one per version, with their manifests.
#[derive(Clone, Debug)]
pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The cached zip and manifest of `version`, if both are there.
    pub fn get(&self, version: u32) -> Option<(Manifest, PathBuf)> {
        let zip = self.dir.join(super::zip_name(version));
        let manifest = Manifest::read(&self.dir.join(super::manifest_name(version))).ok()?;
        zip.is_file().then_some((manifest, zip))
    }

    /// The newest cached version.
    pub fn newest(&self) -> Option<(Manifest, PathBuf)> {
        let mut versions: Vec<u32> = std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(|entry| {
                let name = entry.ok()?.file_name().into_string().ok()?;
                name.strip_prefix("mtg-sample-set-")?.strip_suffix(".json")?.parse().ok()
            })
            .collect();
        versions.sort_unstable_by(|a, b| b.cmp(a));
        versions.into_iter().find_map(|version| self.get(version))
    }

    /// Downloads `release` into the cache, unless it is there already, and
    /// checks it. `progress` gets (bytes so far, bytes in all).
    pub fn download(
        &self,
        source: &Source,
        token: Option<&str>,
        release: &Release,
        progress: &dyn Fn(u64, u64),
    ) -> Result<(Manifest, PathBuf), FetchError> {
        if let Some(cached) = self.get(release.version)
            && pack::verify(&cached.1, &cached.0).is_ok()
        {
            return Ok(cached);
        }
        std::fs::create_dir_all(&self.dir)?;
        // Both asset ids and the download size are in the release listing.
        // Leave the cache untouched until both transfers and the checksum
        // succeed. Staging beside the cache also keeps renames local.
        let staging = tempfile::tempdir_in(&self.dir)?;
        let manifest_path = staging.path().join(&release.manifest.name);
        let archive = staging.path().join(&release.zip.name);
        std::thread::scope(|scope| {
            let metadata = scope.spawn(|| download(source, token, &release.manifest, &manifest_path, &|_| {}));
            let transfer = download(source, token, &release.zip, &archive, &|done| progress(done, release.zip.size));
            metadata.join().map_err(|_| FetchError::Other(anyhow::anyhow!("the manifest download stopped")))??;
            transfer
        })?;
        let manifest = Manifest::read(&manifest_path)?;
        if manifest.version != release.version {
            return Err(FetchError::Other(anyhow::anyhow!("the sample set manifest has the wrong version")));
        }
        pack::verify(&archive, &manifest)?;
        let zip = self.dir.join(&release.zip.name);
        std::fs::rename(archive, &zip)?;
        std::fs::rename(manifest_path, self.dir.join(&release.manifest.name))?;
        let total = manifest.size;
        progress(total, total);
        Ok((manifest, zip))
    }
}

/// How [`fetch`] got the zip.
#[derive(Debug)]
pub struct Fetched {
    pub manifest: Manifest,
    pub zip: PathBuf,
    /// Why the cached copy was used rather than asking GitHub, if it was.
    pub offline: Option<FetchError>,
}

/// The newest sample set's zip: from GitHub (cached for next time), or,
/// when GitHub can't be asked, the newest cached one.
pub fn fetch(
    source: &Source,
    token: Option<&str>,
    cache: &Cache,
    progress: &dyn Fn(u64, u64),
) -> Result<Fetched, FetchError> {
    let downloaded = latest(source, token).and_then(|release| cache.download(source, token, &release, progress));
    match downloaded {
        Ok((manifest, zip)) => Ok(Fetched { manifest, zip, offline: None }),
        Err(err) => match cache.newest() {
            Some((manifest, zip)) if pack::verify(&zip, &manifest).is_ok() => {
                Ok(Fetched { manifest, zip, offline: Some(err) })
            }
            _ => Err(err),
        },
    }
}

/// Unpacks a fetched zip into `dest` (which must not exist), checked
/// first, and marks it as the app's copy when `mark` is set (not for
/// "New Set from Sample…").
pub fn install(fetched: &Fetched, dest: &Path, mark: bool) -> anyhow::Result<usize> {
    pack::verify(&fetched.zip, &fetched.manifest)?;
    let files = pack::unpack(&fetched.zip, dest)?;
    if mark {
        super::mark(dest, &fetched.manifest)?;
    }
    Ok(files)
}
