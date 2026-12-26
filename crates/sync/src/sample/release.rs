//! Picking the sample set among a repository's GitHub releases: the
//! newest `sample-set-v<N>` (by N, not by date) that has its zip and its
//! manifest, leaving out drafts and the app's own releases.

use serde_json::Value;

use super::TAG_PREFIX;

/// A release asset, downloaded through the API by its id (which works for
/// private repositories too, with a token).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub size: u64,
}

/// A published sample set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: u32,
    pub tag: String,
    pub zip: Asset,
    pub manifest: Asset,
}

/// N of a `sample-set-v<N>` tag.
pub fn tag_version(tag: &str) -> Option<u32> {
    tag.strip_prefix(TAG_PREFIX)?.parse().ok()
}

fn asset(release: &Value, name: &str) -> Option<Asset> {
    release["assets"].as_array()?.iter().find(|asset| asset["name"].as_str() == Some(name)).map(|asset| Asset {
        id: asset["id"].as_u64().unwrap_or(0),
        name: name.to_string(),
        size: asset["size"].as_u64().unwrap_or(0),
    })
}

/// The sample sets among the releases GitHub listed (`GET
/// /repos/{owner}/{repo}/releases`), newest first.
pub fn sample_releases(releases: &Value) -> Vec<Release> {
    let mut found: Vec<Release> = releases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|release| !release["draft"].as_bool().unwrap_or(false))
        .filter_map(|release| {
            let tag = release["tag_name"].as_str()?;
            let version = tag_version(tag)?;
            Some(Release {
                version,
                tag: tag.to_string(),
                zip: asset(release, &super::zip_name(version))?,
                manifest: asset(release, &super::manifest_name(version))?,
            })
        })
        .collect();
    found.sort_by_key(|release| std::cmp::Reverse(release.version));
    found
}

/// The newest sample set among the releases.
pub fn newest(releases: &Value) -> Option<Release> {
    sample_releases(releases).into_iter().next()
}
