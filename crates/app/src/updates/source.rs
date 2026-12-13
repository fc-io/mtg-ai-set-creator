//! The feeds and packages, fetched through [`super::https`] (the system's
//! certificates) instead of Velopack's own requests: Velopack's GitHub and
//! web sources, done again on the app's agent. Velopack then checks each
//! package's SHA and size and installs it as before.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::Sender;

use serde::Deserialize;
use velopack::bundle::Manifest;
use velopack::sources::UpdateSource;
use velopack::{Error, VelopackAsset, VelopackAssetFeed};

use super::https;

/// A GitHub repository's releases, each carrying `releases.<channel>.json`
/// and the packages (as Velopack's `GithubSource`).
pub struct GitHub {
    agent: ureq::Agent,
    /// `https://api.github.com/repos/<owner>/<repo>/releases`, or GitHub
    /// Enterprise's `/api/v3/…`.
    releases: String,
    token: Option<String>,
    prerelease: bool,
}

#[derive(Deserialize)]
struct Release {
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    url: Option<String>,
    browser_download_url: Option<String>,
    name: Option<String>,
}

impl GitHub {
    /// `repo` is `https://github.com/<owner>/<repo>` ([`super::feed::is_github_repo`]).
    pub fn new(repo: &str, token: Option<String>, prerelease: bool) -> GitHub {
        GitHub { agent: https::agent().clone(), releases: releases_url(repo), token, prerelease }
    }

    fn get(&self, url: &str, accept: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let request = self.agent.get(url).header("Accept", accept);
        match &self.token {
            Some(token) => request.header("Authorization", format!("Bearer {token}")),
            None => request,
        }
    }

    /// The newest 10 releases, newest first (pre-releases only on beta).
    fn releases(&self) -> Result<Vec<Release>, Error> {
        let url = format!("{}?per_page=10&page=1", self.releases);
        let json = self.get(&url, "application/vnd.github.v3+json").call()?.body_mut().read_to_string()?;
        let mut releases: Vec<Release> = serde_json::from_str(&json)?;
        releases.sort_by(|a, b| b.published_at.cmp(&a.published_at));
        if !self.prerelease {
            releases.retain(|release| !release.prerelease);
        }
        Ok(releases)
    }

    /// Where `release`'s file `name` downloads from: the API's address
    /// with a token (a private repository's), else the public one.
    fn asset_url(&self, release: &Release, name: &str) -> Option<String> {
        let asset =
            release.assets.iter().find(|asset| asset.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)))?;
        match self.token {
            None => asset.browser_download_url.clone().or_else(|| asset.url.clone()),
            Some(_) => asset.url.clone(),
        }
    }
}

/// A release's page and its files' download addresses, as a browser
/// gets them ([`super::notice`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub page: String,
    /// Each file's name and public address.
    pub files: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Tagged {
    html_url: String,
    assets: Vec<Asset>,
}

impl GitHub {
    /// The release tagged `tag`, if there is one.
    pub fn release(&self, tag: &str) -> Result<Option<Listed>, Error> {
        let url = format!("{}/tags/{tag}", self.releases);
        let mut response = match self.get(&url, "application/vnd.github.v3+json").call() {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let tagged: Tagged = serde_json::from_str(&response.body_mut().read_to_string()?)?;
        let files =
            tagged.assets.into_iter().filter_map(|asset| Some((asset.name?, asset.browser_download_url?))).collect();
        Ok(Some(Listed { page: tagged.html_url, files }))
    }
}

/// The API's releases address for a repository's.
fn releases_url(repo: &str) -> String {
    let repo = repo.trim_end_matches('/');
    let (host, path) =
        repo.split_once("://").map(|(_, rest)| rest).unwrap_or(repo).split_once('/').unwrap_or((repo, ""));
    if host.eq_ignore_ascii_case("github.com") {
        format!("https://api.github.com/repos/{path}/releases")
    } else {
        let scheme = repo.split_once("://").map(|(scheme, _)| scheme).unwrap_or("https");
        format!("{scheme}://{host}/api/v3/repos/{path}/releases")
    }
}

impl UpdateSource for GitHub {
    /// Every listed release's feed for `channel`, merged (releases without one skipped).
    fn get_release_feed(&self, channel: &str, _app: &Manifest, _staged: &str) -> Result<VelopackAssetFeed, Error> {
        let name = format!("releases.{channel}.json");
        let mut feed = VelopackAssetFeed::default();
        for release in self.releases()? {
            let Some(url) = self.asset_url(&release, &name) else { continue };
            let json = match self.get(&url, "application/octet-stream").call() {
                Ok(mut response) => response.body_mut().read_to_string()?,
                Err(_) => continue,
            };
            if let Ok(found) = serde_json::from_str::<VelopackAssetFeed>(&json) {
                feed.Assets.extend(found.Assets);
            }
        }
        Ok(feed)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        file: &Path,
        progress: Option<Sender<i16>>,
    ) -> Result<(), Error> {
        let releases = self.releases()?;
        let url = releases
            .iter()
            .find_map(|release| self.asset_url(release, &asset.FileName))
            .ok_or_else(|| Error::Other(format!("Could not find asset '{}' in any GitHub release.", asset.FileName)))?;
        download(self.get(&url, "application/octet-stream"), file, progress)
    }
}

/// A web server (or `MTG_UPDATE_FEED`'s URL) with `releases.<channel>.json`
/// and the packages side by side (as Velopack's `HttpSource`).
pub struct Web {
    agent: ureq::Agent,
    base: String,
}

impl Web {
    pub fn new(url: &str) -> Web {
        Web { agent: https::agent().clone(), base: format!("{}/", url.trim_end_matches('/')) }
    }
}

impl UpdateSource for Web {
    fn get_release_feed(&self, channel: &str, app: &Manifest, staged: &str) -> Result<VelopackAssetFeed, Error> {
        let url = format!(
            "{}releases.{channel}.json?localVersion={}&id={}&stagingId={staged}",
            self.base, app.version, app.id
        );
        let json = self.agent.get(&url).call()?.body_mut().read_to_string()?;
        Ok(serde_json::from_str(&json)?)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        file: &Path,
        progress: Option<Sender<i16>>,
    ) -> Result<(), Error> {
        let url = format!("{}{}", self.base, asset.FileName);
        download(self.agent.get(&url), file, progress)
    }
}

/// Writes the response to `request` into `file`, telling `progress` each 5%.
fn download(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    file: &Path,
    progress: Option<Sender<i16>>,
) -> Result<(), Error> {
    let mut response = request.call()?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().as_reader();
    let mut out = std::fs::File::create(file)?;
    let mut buffer = vec![0; 1 << 20];
    let (mut done, mut told) = (0u64, 0i16);
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read])?;
        done += read as u64;
        if let (Some(total), Some(progress)) = (total.filter(|&total| total > 0), &progress) {
            let percent = (done * 20 / total) as i16 * 5;
            if percent > told {
                told = percent;
                let _ = progress.send(percent);
            }
        }
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_address_of_a_repository() {
        assert_eq!(
            releases_url("https://github.com/fc-io/mtg-ai-set-creator/"),
            "https://api.github.com/repos/fc-io/mtg-ai-set-creator/releases"
        );
        assert_eq!(releases_url("https://git.example.com/a/b"), "https://git.example.com/api/v3/repos/a/b/releases");
    }

    #[test]
    fn a_token_downloads_through_the_api() {
        let release = Release {
            prerelease: true,
            published_at: None,
            assets: vec![Asset {
                url: Some("https://api.github.com/assets/1".into()),
                browser_download_url: Some("https://github.com/a/b/releases/download/v1/releases.osx-beta.json".into()),
                name: Some("releases.osx-beta.json".into()),
            }],
        };
        let public = GitHub::new("https://github.com/a/b", None, true);
        let private = GitHub::new("https://github.com/a/b", Some("t".into()), true);
        assert_eq!(
            public.asset_url(&release, "RELEASES.osx-beta.json").unwrap(),
            "https://github.com/a/b/releases/download/v1/releases.osx-beta.json"
        );
        assert_eq!(private.asset_url(&release, "releases.osx-beta.json").unwrap(), "https://api.github.com/assets/1");
        assert_eq!(public.asset_url(&release, "releases.win-beta.json"), None);
    }

    /// A feed and a package from a web server (a local one, plain HTTP).
    #[test]
    fn a_web_feed_and_its_package_download() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/feed", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut request = [0u8; 4096];
                let read = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..read]).to_string();
                let body = if request.starts_with("GET /feed/releases.osx-beta.json?localVersion=1.0.0") {
                    r#"{"Assets":[{"PackageId":"App","Version":"1.1.0","Type":"Full","FileName":"App-1.1.0-full.nupkg","Size":5}]}"#
                } else if request.starts_with("GET /feed/App-1.1.0-full.nupkg ") {
                    "hello"
                } else {
                    "?"
                };
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    .unwrap();
            }
        });
        // Straight to it, even where HTTPS_PROXY is set.
        let agent = ureq::Agent::config_builder().proxy(None).build().into();
        let web = Web { agent, ..Web::new(&format!("{base}/")) };
        let app = Manifest { id: "App".into(), version: semver::Version::new(1, 0, 0), ..Default::default() };
        let feed = web.get_release_feed("osx-beta", &app, "s").unwrap();
        assert_eq!(feed.Assets.len(), 1);
        assert_eq!(feed.Assets[0].Version, "1.1.0");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("package");
        let (sender, told) = std::sync::mpsc::channel();
        web.download_release_entry(&feed.Assets[0], &file, Some(sender)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hello");
        assert_eq!(told.try_iter().last(), Some(100));
    }
}
