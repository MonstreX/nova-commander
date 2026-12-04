//! What an update needs, checked before it is offered (U8i, the owner: "check every requirement before
//! the update and give a clear report"): the release's package for this system, its checksum, the
//! program's folder that can be written and the space for the download and its unpacking. Each item
//! told with whether it is met and why not; the update is offered only when all are.

use std::fs;
use std::io;
use std::path::Path;

use super::install;
use super::release::Release;
use crate::lang::msg;
use crate::platform;

/// One requirement and how it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub met: bool,
    /// What it is and what was found ("Free space: 1.2 GB, about 64.0 MB needed").
    pub text: String,
}

/// How much more than its package an update takes on the disk at once: the package and its files
/// unpacked (a program packs to about a third).
const SPACE_FACTOR: u64 = 4;

/// The space asked for when the release tells no size.
const SPACE_UNKNOWN: u64 = 64 << 20;

/// `release`'s requirements for an update of the program in `program` (none known: its folder unknown,
/// `program`'s error), each checked.
pub fn checks(release: &Release, program: Result<&Path, &io::Error>) -> Vec<Check> {
    let package = &release.package;
    let size = match package.size {
        0 => String::new(),
        bytes => format!(" ({})", size_text(bytes)),
    };
    let mut checks = vec![Check {
        met: true,
        text: msg!(UpdReadyPackage, "Package for this system: {0}")
            .fill(&[&format!("{}{size}", package.name)]),
    }];
    checks.push(match package.sha256 {
        Some(_) => Check {
            met: true,
            text: msg!(
                UpdReadySum,
                "Checksum (SHA-256): given, the download is checked against it"
            )
            .to_string(),
        },
        None => Check {
            met: false,
            text: msg!(
                UpdReadyNoSum,
                "Checksum (SHA-256): the release gives none, so the download cannot be checked"
            )
            .to_string(),
        },
    });
    match program {
        Ok(program) => {
            checks.push(folder_check(program));
            checks.push(space_check(program, package.size));
        }
        Err(error) => checks.push(Check {
            met: false,
            text: msg!(UpdReadyNoFolder, "The program's folder is not known: {0}").fill(&[&error]),
        }),
    }
    checks
}

/// Whether all `checks` are met.
pub fn all_met(checks: &[Check]) -> bool {
    checks.iter().all(|check| check.met)
}

/// The program's folder written to as the update writes it (its work folder made, a file in it, both
/// removed).
fn folder_check(program: &Path) -> Check {
    match try_writing(program) {
        Ok(()) => Check {
            met: true,
            text: msg!(UpdReadyFolder, "The program's folder can be written: {0}").fill(&[&program.display()]),
        },
        Err(error) => Check {
            met: false,
            text: msg!(
                UpdReadyNoWrite,
                "The program's folder {0} cannot be written ({1}): run the program as a user who may change it, or update it as it was installed"
            )
            .fill(&[&program.display(), &error]),
        },
    }
}

fn try_writing(program: &Path) -> io::Result<()> {
    let folder = program.join(install::FOLDER);
    let made = !folder.exists();
    fs::create_dir_all(&folder)?;
    let probe = folder.join(format!("probe-{}", std::process::id()));
    let written = fs::write(&probe, b"probe");
    // A probe or folder left (a scanner holding it) is the update's work folder, removed by the
    // update's own end and by the next start's cleanup (`install::clear_leftovers`): nothing to tell.
    let _ = fs::remove_file(&probe);
    if made {
        let _ = fs::remove_dir(&folder);
    }
    written
}

/// The free space on `program`'s disk against what an update of a `size` package takes.
fn space_check(program: &Path, size: u64) -> Check {
    let needed = match size {
        0 => SPACE_UNKNOWN,
        size => size.saturating_mul(SPACE_FACTOR),
    };
    match platform::volumes::free_space(program) {
        Some(free) if free >= needed => Check {
            met: true,
            text: msg!(UpdReadySpace, "Free space: {0}, about {1} needed")
                .fill(&[&size_text(free), &size_text(needed)]),
        },
        Some(free) => Check {
            met: false,
            text: msg!(
                UpdReadyNoSpace,
                "Free space: {0}, but about {1} is needed: free some space on the program's disk"
            )
            .fill(&[&size_text(free), &size_text(needed)]),
        },
        // Not told (a disk that does not say): the update itself finds out.
        None => Check {
            met: true,
            text: msg!(
                UpdReadySpaceUnknown,
                "Free space: the disk does not tell, about {0} needed"
            )
            .fill(&[&size_text(needed)]),
        },
    }
}

/// `bytes` as a person reads them: "812 bytes", "15.2 MB", "1.2 GB".
pub fn size_text(bytes: u64) -> String {
    let units = [(1u64 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")];
    match units.iter().find(|(scale, _)| bytes >= *scale) {
        Some((scale, unit)) => {
            let tenths = bytes.saturating_mul(10) / scale;
            format!("{}.{} {unit}", tenths / 10, tenths % 10)
        }
        None => format!("{bytes} bytes"),
    }
}

#[cfg(test)]
#[path = "ready_tests.rs"]
mod tests;
