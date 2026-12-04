//! The program updated from its GitHub releases (ADR-0036): the newest release above this version read
//! from the releases' list; its package for this system downloaded, checked, unpacked and put in place
//! of the program's files. No UI: `app::updates` asks and tells.

pub mod install;
pub mod package;
pub mod ready;
pub mod release;
#[cfg(test)]
pub mod test_server;
pub mod web;

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::AtomicU64;

use sha2::{Digest, Sha256};

use crate::lang::msg;
use crate::platform::net;

pub use install::clear_leftovers;
pub use release::Release;

/// The public repository's releases, newest first (`/releases/latest` skips pre-releases).
pub const RELEASES: &str =
    "https://api.github.com/repos/MonstreX/nova-commander/releases?per_page=30";

/// The public repository's web pages (its releases' feed and files), read when the API refuses.
pub const WEB: &str = "https://github.com/MonstreX/nova-commander";

/// The file beside the settings keeping the day of the last daily check (days since 1970, UTC).
pub const LAST_CHECK_FILE: &str = "update-check";

/// The most a releases' list may be.
const MOST_LIST: usize = 8 << 20;

/// This program's version. A debug build may be told an older one by `NC_PRETEND_VERSION` (the e2e
/// stands update a copy of it from the real releases); a release build never.
pub fn this_version() -> semver::Version {
    let pretended = (cfg!(debug_assertions))
        .then(|| std::env::var("NC_PRETEND_VERSION").ok())
        .flatten()
        .and_then(|version| semver::Version::parse(&version).ok());
    pretended.unwrap_or_else(|| {
        semver::Version::parse(env!("CARGO_PKG_VERSION"))
            .unwrap_or_else(|_| semver::Version::new(0, 0, 0))
    })
}

/// What the program tells a server of itself: its name and version, nothing of the user.
pub fn agent() -> String {
    format!("nova-commander/{}", env!("CARGO_PKG_VERSION"))
}

/// Where the releases are read: the REST API's list, and the repository's web pages (`<web>/releases.atom`,
/// `<web>/releases/expanded_assets/<tag>`) for when the API refuses (U8a).
#[derive(Debug, Clone)]
pub struct Source {
    pub api: String,
    pub web: String,
}

/// The public repository's.
pub fn github() -> Source {
    Source {
        api: RELEASES.to_string(),
        web: WEB.to_string(),
    }
}

/// What a check found: the newest release above this version with a package for this system, and
/// what the releases tell of this version (U8j: its day and notes, told when it is the newest).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    pub newer: Option<Release>,
    pub this: Option<release::Published>,
}

/// The newest release above `current` with a package for this system ([`check`]'s); none when there is
/// none.
pub fn newest(
    source: &Source,
    current: &semver::Version,
    stop: &dyn Fn() -> bool,
) -> io::Result<Option<Release>> {
    check(source, current, stop).map(|checked| checked.newer)
}

/// The releases read from `source`'s API, else (refused: GitHub's 60 requests an hour from one
/// address) from its web pages: the newest above `current` and what they tell of `current` (nothing
/// where this system has no packages). `stop` ends the reading.
pub fn check(
    source: &Source,
    current: &semver::Version,
    stop: &dyn Fn() -> bool,
) -> io::Result<Checked> {
    let Some(package) = net::RELEASE_PACKAGE else {
        return Ok(Checked::default());
    };
    match from_api(&source.api, current, package, stop) {
        Err(refused) if matches!(net::status_of(&refused), Some(403 | 429)) => {
            from_web(&source.web, current, package, stop).map_err(|error| {
                match net::is_stopped(&error) {
                    true => error,
                    false => limited(&refused, &error),
                }
            })
        }
        found => found,
    }
}

/// The check from the REST API's list at `url`.
fn from_api(
    url: &str,
    current: &semver::Version,
    package: &str,
    stop: &dyn Fn() -> bool,
) -> io::Result<Checked> {
    let headers = [
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
    ];
    let list = read(url, &headers, stop)?;
    Ok(Checked {
        newer: release::newest(&list, current, package)?,
        this: release::published(&list, current)?,
    })
}

/// The check from the repository's web pages at `web` (`https://github.com/<owner>/<repo>`): the feed's
/// newest version, its package from its files' page.
fn from_web(
    web: &str,
    current: &semver::Version,
    package: &str,
    stop: &dyn Fn() -> bool,
) -> io::Result<Checked> {
    let feed = read(&format!("{web}/releases.atom"), &[], stop)?;
    let this = (web::entries(&feed)?.into_iter())
        .find(|entry| entry.version == *current)
        .map(|entry| release::Published {
            version: entry.version,
            date: entry.date,
            notes: entry.notes,
        });
    let Some(entry) = web::newest_entry(&feed, current)? else {
        return Ok(Checked { newer: None, this });
    };
    let safe = |byte: u8| byte.is_ascii_alphanumeric() || b".-_+".contains(&byte);
    if !entry.tag.bytes().all(safe) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, entry.tag));
    }
    let page = read(
        &format!("{web}/releases/expanded_assets/{}", entry.tag),
        &[],
        stop,
    )?;
    let at = web.find("://").map_or(0, |at| at + 3);
    let (origin, path) = web.split_at(web[at..].find('/').map_or(web.len(), |slash| at + slash));
    let downloads = format!("{path}/releases/download/");
    let page = String::from_utf8_lossy(&page);
    // Review U8: a page whose files cannot be read (its markup changed) is no "newest version".
    if !page.contains("Box-row") {
        let text = format!("the files of the release {} could not be read", entry.tag);
        return Err(io::Error::new(io::ErrorKind::InvalidData, text));
    }
    let asset = web::asset_of(&page, package, origin, &downloads);
    let newer = asset.map(|package| Release {
        version: entry.version,
        notes: entry.notes,
        published: entry.date,
        package,
    });
    Ok(Checked { newer, this })
}

/// `url`'s body, no more than [`MOST_LIST`].
fn read(url: &str, headers: &[(&str, &str)], stop: &dyn Fn() -> bool) -> io::Result<Vec<u8>> {
    let agent = agent();
    let request = net::Request {
        url,
        agent: &agent,
        headers,
    };
    let mut body = Limited(Vec::new());
    net::get(&request, &mut body, &AtomicU64::new(0), stop)?;
    Ok(body.0)
}

/// The API's refusal told as what it is.
fn limited(refused: &io::Error, pages: &io::Error) -> io::Error {
    let status = net::status_of(refused).unwrap_or_default();
    let text = msg!(
        UpdLimited,
        "GitHub refused the check (status {0}): it answers no more than 60 checks an hour from one address, and others sharing yours (a VPN, a provider's shared address) may have used them up. Try again in an hour. Its web pages could not be read either: {1}"
    );
    io::Error::other(text.fill(&[&status, pages]))
}

/// `release`'s package downloaded into the program's folder `program` (`done` counting its bytes, `stop`
/// ending it), its SHA-256 checked against the release's, unpacked and put in place of the program's
/// files. Its work folder is removed however it ends.
pub fn update_to(
    release: &Release,
    program: &Path,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    let Some(sum) = release.package.sha256.as_deref() else {
        let text = msg!(
            UpdNoSum,
            "The release does not give its package's checksum: it is not installed."
        );
        return Err(io::Error::other(text.text()));
    };
    let kind = ([package::ZIP, package::TAR_GZ].into_iter())
        .find(|kind| release.package.name.ends_with(kind))
        .ok_or_else(|| io::Error::other(format!("{}?", release.package.name)))?;
    // Each attempt's own folder: one let go by Esc and still ending never meets the next one's.
    let attempt = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
        .map_or(0, |since| since.as_nanos());
    let stage =
        (program.join(install::FOLDER)).join(format!("stage-{}-{attempt}", std::process::id()));
    if let Err(error) = fs::create_dir_all(&stage) {
        let text = msg!(
            UpdCannotWrite,
            "The program's folder {0} cannot be written ({1}): update it as it was installed."
        );
        return Err(io::Error::new(
            error.kind(),
            text.fill(&[&program.display(), &error]),
        ));
    }
    let archive = stage.join(format!("package{kind}"));
    let unpacked = stage.join("package");
    let most = release.package.size;
    // Stopped up to the files' moving, which is never stopped half-way.
    let not_stopped = || match stop() {
        true => Err(net::stopped()),
        false => Ok(()),
    };
    let updated = download(&release.package.url, &archive, most, done, stop)
        .and_then(|()| check_sum(&archive, sum))
        .and_then(|()| not_stopped())
        .and_then(|()| package::unpack(&archive, kind, &unpacked))
        .and_then(|files| not_stopped().map(|()| files))
        .and_then(|files| install::put_in_place(program, &unpacked, &files));
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir(program.join(install::FOLDER));
    updated
}

/// `url`'s body written whole into `file`: no more than `most` bytes (the release's size; 0: no bound).
fn download(
    url: &str,
    file: &Path,
    most: u64,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    let agent = agent();
    let request = net::Request {
        url,
        agent: &agent,
        headers: &[("Accept", "application/octet-stream")],
    };
    let mut written = Bounded {
        file: io::BufWriter::new(fs::File::create(file)?),
        left: if most == 0 { u64::MAX } else { most },
    };
    net::get(&request, &mut written, done, stop)?;
    written
        .file
        .into_inner()
        .map_err(io::Error::from)?
        .sync_all()
}

/// A file written no further than `left` more bytes.
struct Bounded {
    file: io::BufWriter<fs::File>,
    left: u64,
}

impl io::Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if count > self.left {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                msg!(
                    UpdTooLong,
                    "The package is longer than the release says: it is not installed."
                )
                .text(),
            ));
        }
        self.left -= count;
        self.file.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Whether `file`'s SHA-256 is `sum` (lower-case hex): an error when not.
fn check_sum(file: &Path, sum: &str) -> io::Result<()> {
    let mut hasher = Sha256::new();
    let mut read = fs::File::open(file)?;
    let mut block = vec![0u8; 1 << 16];
    loop {
        let count = read.read(&mut block)?;
        if count == 0 {
            break;
        }
        hasher.update(&block[..count]);
    }
    let found: String = (hasher.finalize().iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match found == sum {
        true => Ok(()),
        false => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            msg!(
                UpdBadSum,
                "The downloaded package's checksum differs from the release's: it is not installed."
            )
            .text(),
        )),
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

/// A body kept in memory up to [`MOST_LIST`].
struct Limited(Vec<u8>);

impl io::Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > MOST_LIST {
            return Err(io::Error::other("the releases' list is too long"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
