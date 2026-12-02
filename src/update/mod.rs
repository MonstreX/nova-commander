//! The program updated from its GitHub releases (ADR-0036): the newest release above this version read
//! from the releases' list; its package for this system downloaded, checked, unpacked and put in place
//! of the program's files. No UI: `app::updates` asks and tells.

pub mod install;
pub mod package;
pub mod release;
#[cfg(test)]
pub mod test_server;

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

/// The newest release above `current` with a package for this system, read from `url`; none when
/// there is none (or this system has no packages). `stop` ends the reading.
pub fn newest(
    url: &str,
    current: &semver::Version,
    stop: &dyn Fn() -> bool,
) -> io::Result<Option<Release>> {
    let Some(package) = net::RELEASE_PACKAGE else {
        return Ok(None);
    };
    let agent = agent();
    let request = net::Request {
        url,
        agent: &agent,
        headers: &[
            ("Accept", "application/vnd.github+json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
        ],
    };
    let mut list = Limited(Vec::new());
    net::get(&request, &mut list, &AtomicU64::new(0), stop)?;
    release::newest(&list.0, current, package)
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
