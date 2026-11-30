//! Secrets off Windows, as far2l's NetRocks keeps its sites' passwords (owner, ADR-0023 addendum S7.5e:
//! over the Secret Service keyring, which WSL and servers mostly lack): obfuscated, not encrypted -
//! NetRocks' `StringObfuscate` (`SitesConfig.cpp`): a random salt of 3 to 7 bytes, its length first
//! (XORed with the key's last byte), then each byte XORed with the key, the key `/etc/machine-id`'s text
//! (else NetRocks' `DummyObfuscationKey`). Whoever reads the file reads the secret, as with far2l: the
//! file is the user's alone. The caller's entropy (DPAPI's) is not used: NetRocks has none.

use std::io;

/// NetRocks' key: this machine's id, as `/etc/machine-id` holds it (its line end too).
fn key() -> Vec<u8> {
    std::fs::read("/etc/machine-id")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| b"DummyObfuscationKey".to_vec())
}

/// `count` random bytes (the system's `/dev/urandom`).
fn random(count: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0u8; count];
    io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut bytes)?;
    Ok(bytes)
}

/// `data` obfuscated with `key` and `salt` (3 to 7 bytes).
fn obfuscated(data: &[u8], key: &[u8], salt: &[u8]) -> Vec<u8> {
    let last = key.last().copied().unwrap_or(0);
    let length = u8::try_from(salt.len()).unwrap_or(7);
    let mut out = vec![length ^ last];
    out.extend_from_slice(salt);
    out.extend(
        data.iter()
            .zip(key.iter().cycle())
            .map(|(byte, k)| byte ^ k),
    );
    out
}

/// What `kept` holds with `key`; none when its salt's length is past 7 (NetRocks' check).
fn plain(kept: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let (&first, rest) = kept.split_first()?;
    let salt = usize::from(first ^ key.last().copied().unwrap_or(0));
    (salt <= 7 && salt <= rest.len()).then(|| {
        (rest[salt..].iter().zip(key.iter().cycle()))
            .map(|(byte, k)| byte ^ k)
            .collect()
    })
}

/// `data` kept as NetRocks keeps a password.
pub fn protect(data: &[u8], _entropy: &[u8]) -> io::Result<Vec<u8>> {
    // NetRocks' `RandomStringBuffer(salt, 3, 7)`: a length of 3 to 7, then that many bytes.
    let length = 3 + usize::from(random(1)?[0] % 5);
    Ok(obfuscated(data, &key(), &random(length)?))
}

/// What `kept` holds; an error when it is no obfuscated secret.
pub fn unprotect(kept: &[u8], _entropy: &[u8]) -> io::Result<Vec<u8>> {
    plain(kept, &key()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a secret"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_reads_back_and_differs_each_time() {
        let kept = protect(b"p@ss word", b"").unwrap();
        assert_eq!(unprotect(&kept, b"").unwrap(), b"p@ss word");
        assert_ne!(
            kept,
            protect(b"p@ss word", b"").unwrap(),
            "a salt of its own"
        );
        assert!(!kept.windows(4).any(|part| part == b"word"), "not plain");
        assert!(unprotect(&[0xFF ^ key().last().unwrap()], b"").is_err());
    }

    /// NetRocks' layout: the salt's length XORed with the key's last byte, the salt, the data XORed.
    #[test]
    fn the_layout_is_netrocks() {
        let key = b"ab";
        let kept = obfuscated(b"xyz", key, &[1, 2, 3]);
        assert_eq!(
            kept,
            [3 ^ b'b', 1, 2, 3, b'x' ^ b'a', b'y' ^ b'b', b'z' ^ b'a']
        );
        assert_eq!(plain(&kept, key).unwrap(), b"xyz");
        assert_eq!(plain(&[8 ^ b'b'], key), None, "a salt past 7");
    }
}
