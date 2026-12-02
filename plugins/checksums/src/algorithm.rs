//! The sums (Integrity Checker's `SupportedHashes`, ADR-0035): their names, the hash lists' extensions,
//! the BSD lists' names, the length of their text; a file's sum read in blocks, each block told to the
//! caller, which may stop it.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::Digest;

/// A sum, in Integrity Checker's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Crc32,
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Sha3_512,
}

/// Every sum, in the dialogs' order (Integrity Checker's less its Whirlpool).
pub const ALL: [Algorithm; 6] = [
    Algorithm::Crc32,
    Algorithm::Md5,
    Algorithm::Sha1,
    Algorithm::Sha256,
    Algorithm::Sha512,
    Algorithm::Sha3_512,
];

/// The bytes read at a time.
const BLOCK: usize = 256 * 1024;

impl Algorithm {
    /// The name shown and kept in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Crc32 => "CRC32",
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
            Self::Sha3_512 => "SHA3-512",
        }
    }

    /// Its hash list's extension.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Crc32 => ".sfv",
            Self::Md5 => ".md5",
            Self::Sha1 => ".sha1",
            Self::Sha256 => ".sha256",
            Self::Sha512 => ".sha512",
            Self::Sha3_512 => ".sha3",
        }
    }

    /// Its name in a BSD list (`SHA256 (name) = hash`, RHash's `GetAlgoBsdName`).
    pub fn bsd_name(self) -> &'static str {
        match self {
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
            other => other.name(),
        }
    }

    /// The hexadecimal digits of its sum.
    pub fn hex_length(self) -> usize {
        match self {
            Self::Crc32 => 8,
            Self::Md5 => 32,
            Self::Sha1 => 40,
            Self::Sha256 => 64,
            Self::Sha512 | Self::Sha3_512 => 128,
        }
    }

    /// A list's sums are written after their names (SFV), not before.
    pub fn sfv(self) -> bool {
        self == Self::Crc32
    }

    /// The one named `name` (its name, any case).
    pub fn by_name(name: &str) -> Option<Self> {
        ALL.into_iter()
            .find(|one| one.name().eq_ignore_ascii_case(name.trim()))
    }

    /// Its place in [`ALL`].
    pub fn index(self) -> usize {
        ALL.iter().position(|one| *one == self).unwrap_or(0)
    }
}

/// A sum being computed.
pub enum Hasher {
    Crc32(crc32fast::Hasher),
    Md5(md5::Context),
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
    Sha3_512(sha3::Sha3_512),
}

impl Hasher {
    pub fn new(algorithm: Algorithm) -> Self {
        match algorithm {
            Algorithm::Crc32 => Self::Crc32(crc32fast::Hasher::new()),
            Algorithm::Md5 => Self::Md5(md5::Context::new()),
            Algorithm::Sha1 => Self::Sha1(sha1::Sha1::new()),
            Algorithm::Sha256 => Self::Sha256(sha2::Sha256::new()),
            Algorithm::Sha512 => Self::Sha512(sha2::Sha512::new()),
            Algorithm::Sha3_512 => Self::Sha3_512(sha3::Sha3_512::new()),
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Crc32(hasher) => hasher.update(bytes),
            Self::Md5(context) => context.consume(bytes),
            Self::Sha1(hasher) => hasher.update(bytes),
            Self::Sha256(hasher) => hasher.update(bytes),
            Self::Sha512(hasher) => hasher.update(bytes),
            Self::Sha3_512(hasher) => hasher.update(bytes),
        }
    }

    /// The sum in lower-case hexadecimal digits (a CRC32's most significant first, as RHash prints it).
    pub fn finish(self) -> String {
        match self {
            Self::Crc32(hasher) => format!("{:08x}", hasher.finalize()),
            Self::Md5(context) => hex(&context.finalize().0),
            Self::Sha1(hasher) => hex(&hasher.finalize()),
            Self::Sha256(hasher) => hex(&hasher.finalize()),
            Self::Sha512(hasher) => hex(&hasher.finalize()),
            Self::Sha3_512(hasher) => hex(&hasher.finalize()),
        }
    }
}

/// Bytes as lower-case hexadecimal digits.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Why a file has no sum.
#[derive(Debug)]
pub enum Failed {
    /// The caller stopped it.
    Stopped,
    /// It could not be read (a device or a pipe is not: its read may never end).
    Unread(io::Error),
}

/// The sum of the file `path`; `block` is told each block's bytes and answers false to stop.
pub fn file_sum(
    path: &Path,
    algorithm: Algorithm,
    block: &mut dyn FnMut(u64) -> bool,
) -> Result<String, Failed> {
    let metadata = std::fs::metadata(path).map_err(Failed::Unread)?;
    if !metadata.is_file() {
        let not_file = io::Error::new(io::ErrorKind::InvalidInput, "not a file");
        return Err(Failed::Unread(not_file));
    }
    let mut file = File::open(path).map_err(Failed::Unread)?;
    let mut hasher = Hasher::new(algorithm);
    let mut buffer = vec![0u8; BLOCK];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => return Ok(hasher.finish()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Failed::Unread(error)),
        };
        hasher.update(&buffer[..read]);
        if !block(read as u64) {
            return Err(Failed::Stopped);
        }
    }
}

/// The sum of `bytes` (the benchmark's and the tests').
pub fn sum_of(algorithm: Algorithm, bytes: &[u8]) -> String {
    let mut hasher = Hasher::new(algorithm);
    hasher.update(bytes);
    hasher.finish()
}

/// The sums whose text `text` could be (all hexadecimal digits, the length of theirs), Integrity
/// Checker's `DetectHashAlgo`.
pub fn could_be(text: &str) -> Vec<Algorithm> {
    if text.is_empty() || !text.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Vec::new();
    }
    (ALL.into_iter())
        .filter(|one| one.hex_length() == text.len())
        .collect()
}

/// Two sums' texts the same, ignoring case.
pub fn same_sum(one: &str, other: &str) -> bool {
    one.trim().eq_ignore_ascii_case(other.trim())
}

#[cfg(test)]
#[path = "algorithm_tests.rs"]
mod tests;
