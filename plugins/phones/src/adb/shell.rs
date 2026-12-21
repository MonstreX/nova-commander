//! Commands of the phone's own shell, run by its `exec:` service: what `sync:` has no request for.

use super::server::Server;
use crate::phone::Fault;

/// `text` as one word of the shell's.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// What went wrong, by the system's words (a phone's shell speaks English only).
pub fn fault_of(text: &str) -> Fault {
    let faults = [
        ("no such file", Fault::NotFound),
        ("not a directory", Fault::NotFound),
        ("permission denied", Fault::Denied),
        ("not permitted", Fault::Denied),
        ("read-only file system", Fault::Denied),
        ("not empty", Fault::NotEmpty),
        ("file exists", Fault::Exists),
        ("no space left", Fault::Full),
    ];
    let lower = text.to_lowercase();
    let known = faults.into_iter().find(|(words, _)| lower.contains(words));
    known.map_or_else(|| Fault::Other(text.trim().to_string()), |(_, fault)| fault)
}

/// What `command` writes, once it has ended well; else what went wrong.
pub fn run(server: Server, serial: &str, command: &str) -> Result<String, Fault> {
    // Its number comes last, on a line of its own.
    let whole = format!("exec:{{ {command}; }} 2>&1 </dev/null; printf '\\n%s' $?");
    let said = server.service(serial, &whole)?.rest()?;
    match said.rsplit_once('\n') {
        Some((text, "0")) => Ok(text.to_string()),
        Some((text, number)) if number.parse::<u8>().is_ok() => Err(fault_of(text)),
        // Cut short: the phone is gone.
        _ => Err(Fault::Gone),
    }
}

/// A storage of the phone's: its folder, its free room and the whole of it in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub folder: String,
    pub room: Option<(u64, u64)>,
}

/// The phone's memory first, then its cards, each with `df`'s line of it.
pub const VOLUMES: &str = "for d in /sdcard /storage/*; do case \"$d\" in \
    /storage/emulated|/storage/self|'/storage/*') continue;; esac; \
    echo \"@$d\"; df -k \"$d/\" 2>/dev/null | tail -n 1; done";

pub fn volumes(said: &str) -> Vec<Volume> {
    let mut volumes: Vec<Volume> = Vec::new();
    for line in said.lines() {
        if let Some(folder) = line.strip_prefix('@') {
            volumes.push(Volume {
                folder: folder.to_string(),
                room: None,
            });
        } else if let Some(volume) = volumes.last_mut() {
            volume.room = room(line);
        }
    }
    volumes
}

/// `/dev/fuse 115234816 46080 115188736 1% /storage/emulated`: the free and the whole.
fn room(line: &str) -> Option<(u64, u64)> {
    let mut numbers = line.split_whitespace().skip(1);
    let whole: u64 = numbers.next()?.parse().ok()?;
    let free: u64 = numbers.nth(1)?.parse().ok()?;
    Some((free.checked_mul(1024)?, whole.checked_mul(1024)?))
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod tests;
