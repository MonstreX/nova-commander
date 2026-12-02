//! A release's package unpacked (ADR-0036 §3): Windows' zip, Linux's tar.gz, each one folder of the
//! program's files. The folder is left out (its files' paths start below it); a name that leaves it
//! (`..`, a root, a drive) refuses the whole package. Only files are taken (folders are made for them,
//! links and the rest passed over); a tar keeps its files' modes (the program's executable bit).

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// The end of a zip package's name.
pub const ZIP: &str = ".zip";
/// The end of a tar.gz package's name.
pub const TAR_GZ: &str = ".tar.gz";

/// `archive` (its kind by its name's end, `ZIP` or `TAR_GZ`) unpacked into `into`: the files' paths
/// below the package's folder, in the archive's order.
pub fn unpack(archive: &Path, kind: &str, into: &Path) -> io::Result<Vec<PathBuf>> {
    fs::create_dir_all(into)?;
    match kind {
        ZIP => unzip(archive, into),
        TAR_GZ => untar(archive, into),
        _ => Err(broken(&format!("not a package: {kind}"))),
    }
}

fn broken(why: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the package is broken: {why}"),
    )
}

/// An entry's name below the package's folder `top` (set by the first entry): none for the folder
/// itself; an error for a name that leaves it.
fn inner_path(name: &str, top: &mut Option<String>) -> io::Result<Option<PathBuf>> {
    let path = Path::new(name);
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return Err(broken(name)),
        }
    }
    if name.contains(['\\', ':']) || parts.is_empty() {
        return Err(broken(name));
    }
    let first = parts.remove(0);
    match top {
        Some(top) if *top != first => return Err(broken(name)),
        Some(_) => {}
        None => *top = Some(first),
    }
    // The updater's own folder is never written from a package.
    if parts
        .first()
        .is_some_and(|part| part == super::install::FOLDER)
    {
        return Err(broken(name));
    }
    Ok((!parts.is_empty()).then(|| parts.iter().collect()))
}

fn unzip(archive: &Path, into: &Path) -> io::Result<Vec<PathBuf>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?).map_err(io::Error::other)?;
    let mut top = None;
    let mut files = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(io::Error::other)?;
        // Links and the rest passed over before their names count (the package's folder is a file's or
        // a folder's).
        if !entry.is_file() && !entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(io::Error::other)?.into_owned();
        let Some(inner) = inner_path(&name, &mut top)? else {
            continue;
        };
        if !entry.is_file() {
            continue;
        }
        let target = into.join(&inner);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        io::copy(&mut entry, &mut fs::File::create(&target)?)?;
        files.push(inner);
    }
    Ok(files)
}

fn untar(archive: &Path, into: &Path) -> io::Result<Vec<PathBuf>> {
    let gz = flate2::read::GzDecoder::new(io::BufReader::new(fs::File::open(archive)?));
    let mut tar = tar::Archive::new(gz);
    let mut top = None;
    let mut files = Vec::new();
    for entry in tar.entries()? {
        let mut entry = entry?;
        // Links, pax headers and the rest passed over before their names count.
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            continue;
        }
        let name = entry.path()?.to_string_lossy().into_owned();
        let Some(inner) = inner_path(&name, &mut top)? else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        let target = into.join(&inner);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        entry.unpack(&target)?;
        files.push(inner);
    }
    Ok(files)
}

#[cfg(test)]
#[path = "package_tests.rs"]
pub mod tests;
