//! "Verify the copies" with a server's side by the server's sum (ADR-0037; the tech-debt's FTP checksum
//! question): the server computes its file's sum (`HASH`, `XSHA256`, `sha256sum` ...), the program the
//! disk's side - an upload's source as it was written, a download's copy - and the two are compared,
//! without reading anything back over the network. Where the server computes none of the sums the
//! program counts, a download went as text (its two sides differ) or an append is checked, the copy is
//! read back as before.

use std::io::{self, Read};

use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

use super::engine::Run;
use super::server::goes_as_text;
use crate::vfs::{VfsPath, provider_for};

/// The sums the program counts, best first.
pub(super) const ALGORITHMS: [&str; 4] = ["SHA-256", "SHA-512", "SHA-384", "SHA-224"];
const CHUNK: usize = 1024 * 1024;

/// `reader`'s sum in `algorithm` in lower-case hexadecimal; none for one the program does not count.
/// `report(done)` false stops it.
pub(super) fn local_sum(
    algorithm: &str,
    reader: &mut dyn Read,
    report: &mut dyn FnMut(u64) -> bool,
) -> io::Result<Option<String>> {
    match algorithm.to_ascii_uppercase().as_str() {
        "SHA-256" => digest::<Sha256>(reader, report).map(Some),
        "SHA-512" => digest::<Sha512>(reader, report).map(Some),
        "SHA-384" => digest::<Sha384>(reader, report).map(Some),
        "SHA-224" => digest::<Sha224>(reader, report).map(Some),
        _ => Ok(None),
    }
}

fn digest<D: Digest>(
    reader: &mut dyn Read,
    report: &mut dyn FnMut(u64) -> bool,
) -> io::Result<String> {
    let mut hasher = D::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        hasher.update(&buffer[..read]);
        done += read as u64;
        if !report(done) {
            return Err(io::Error::other("copy cancelled"));
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

impl Run<'_> {
    /// The copy checked by the server's sum: whether the sums are the same; none when it is to be read
    /// back instead.
    pub(super) fn verify_by_sum(
        &mut self,
        source: &VfsPath,
        copy: &VfsPath,
        skip: u64,
    ) -> Option<io::Result<bool>> {
        let settings = self.server().filter(|_| skip == 0)?;
        let upload = copy.as_local().is_none() && source.as_local().is_some();
        let download = source.as_local().is_none() && copy.as_local().is_some();
        let server = match (upload, download) {
            (true, _) => copy,
            (_, true) if !goes_as_text(settings, source) => source,
            _ => return None,
        };
        let (algorithm, sum) = provider_for(server)
            .and_then(|provider| provider.checksum(server, &ALGORITHMS))
            .ok()??;
        let local = match upload {
            true => self.open_source(source, copy, false),
            false => provider_for(copy).and_then(|provider| provider.open_read(copy)),
        };
        let mut local = match local {
            Ok(local) => local,
            Err(error) => return Some(Err(error)),
        };
        let Run { host, stopped, .. } = self;
        let counted = local_sum(&algorithm, local.as_mut(), &mut |done| {
            host.progress(&mut |progress| progress.verified = Some(done));
            *stopped = host.cancelled();
            !*stopped
        });
        match counted {
            Ok(Some(counted)) => Some(Ok(counted == sum)),
            Ok(None) => None,
            Err(error) => Some(Err(error)),
        }
    }
}

#[cfg(test)]
#[path = "sums_tests.rs"]
mod tests;
