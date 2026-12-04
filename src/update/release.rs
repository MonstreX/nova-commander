//! The releases as GitHub's REST API lists them (`GET /repos/{owner}/{repo}/releases`): each one's tag,
//! notes and files; the newest above the program's version chosen by semver's order, pre-releases
//! included, drafts not.

use std::io;

use semver::Version;
use serde::Deserialize;

/// A release the program may be updated to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Its notes (the release's body), line breaks as `\n`.
    pub notes: String,
    /// The day it was published (`2026-12-04`), when told.
    pub published: Option<String>,
    /// Its package for this system.
    pub package: Asset,
}

/// What the releases tell of a version (the one running, U8j): its day and its notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub version: Version,
    pub date: Option<String>,
    pub notes: String,
}

/// A release's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// Where it is downloaded from (`https` only).
    pub url: String,
    /// Its SHA-256 as GitHub gives it, lower-case hex; none when not given.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ListedAsset>,
}

#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// The newest release in `list` (the API's JSON) above `current` with a file whose name ends with
/// `package`; none when there is none.
pub fn newest(list: &[u8], current: &Version, package: &str) -> io::Result<Option<Release>> {
    let listed = parsed(list)?;
    let newest = (listed.into_iter())
        .filter(|release| !release.draft)
        .filter_map(|release| release_of(release, package))
        .filter(|release| release.version > *current)
        .max_by(|one, other| one.version.cmp(&other.version));
    Ok(newest)
}

fn parsed(list: &[u8]) -> io::Result<Vec<Listed>> {
    serde_json::from_slice(list).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// What `list` (the API's JSON) tells of the release `version`; none when it lists none.
pub fn published(list: &[u8], version: &Version) -> io::Result<Option<Published>> {
    let found = (parsed(list)?.into_iter())
        .filter(|release| !release.draft)
        .find_map(|release| {
            let listed = Version::parse(release.tag_name.trim_start_matches('v')).ok()?;
            (listed == *version).then(|| Published {
                version: listed,
                date: release.published_at.as_deref().and_then(day_of),
                notes: release.body.unwrap_or_default().replace("\r\n", "\n"),
            })
        });
    Ok(found)
}

/// The day of a GitHub time: `2026-12-04T06:55:00Z` -> `2026-12-04`; none for anything else.
pub fn day_of(time: &str) -> Option<String> {
    let day = time.trim().get(..10)?;
    let bytes = day.as_bytes();
    let digits = [0, 1, 2, 3, 5, 6, 8, 9]
        .iter()
        .all(|&at| bytes[at].is_ascii_digit());
    (digits && bytes[4] == b'-' && bytes[7] == b'-').then(|| day.to_string())
}

/// A listed release with its version (the tag without its `v`) and its package; none without either.
fn release_of(listed: Listed, package: &str) -> Option<Release> {
    let version = Version::parse(listed.tag_name.trim_start_matches('v')).ok()?;
    let published = listed.published_at.as_deref().and_then(day_of);
    let asset = (listed.assets.into_iter()).find(|asset| {
        asset.name.ends_with(package) && asset.browser_download_url.starts_with("https://")
    })?;
    Some(Release {
        version,
        notes: listed.body.unwrap_or_default().replace("\r\n", "\n"),
        published,
        package: Asset {
            name: asset.name,
            size: asset.size,
            url: asset.browser_download_url,
            sha256: asset.digest.as_deref().and_then(sha256_of),
        },
    })
}

/// `sha256:<hex>`'s hex, lower-case; none for another sum or a malformed one.
fn sha256_of(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;
