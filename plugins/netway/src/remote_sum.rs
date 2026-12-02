//! A remote file's checksum computed on the server (ADR-0035, U3e; WinSCP's `CalculateFilesChecksum`,
//! which NetBox's panels do not offer): an SSH session's by the shell's `md5sum`, `sha1sum`,
//! `sha224sum`, `sha256sum`, `sha384sum`, `sha512sum` (WinSCP's `GetShellChecksumAlgDefs`), FTP's by
//! `HASH` with the sums its `FEAT` lists (after `OPTS HASH`) or by the `XCRC`, `XMD5`, `XSHA1`,
//! `XSHA256`, `XSHA512` it lists; WebDAV and S3 none. The command of NetBox's menu (Alt+Shift+W) asks
//! the sum, computes it for the selected files and shows the lines as `sha256sum` writes them, to copy.

use nc_plugin_sdk::{Menu, MenuItem, Message, msg};

use crate::NetWay;
use crate::sftp::child;
use crate::shell::quoted;

/// A sum the server may compute: its name (WinSCP's, IANA's), the shell's program, FTP's `X` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sum {
    pub name: &'static str,
    pub tool: Option<&'static str>,
    pub x_command: Option<&'static str>,
}

/// The sums in the menu's order.
pub const SUMS: [Sum; 7] = [
    Sum {
        name: "CRC32",
        tool: None,
        x_command: Some("XCRC"),
    },
    Sum {
        name: "MD5",
        tool: Some("md5sum"),
        x_command: Some("XMD5"),
    },
    Sum {
        name: "SHA-1",
        tool: Some("sha1sum"),
        x_command: Some("XSHA1"),
    },
    Sum {
        name: "SHA-224",
        tool: Some("sha224sum"),
        x_command: None,
    },
    Sum {
        name: "SHA-256",
        tool: Some("sha256sum"),
        x_command: Some("XSHA256"),
    },
    Sum {
        name: "SHA-384",
        tool: Some("sha384sum"),
        x_command: None,
    },
    Sum {
        name: "SHA-512",
        tool: Some("sha512sum"),
        x_command: Some("XSHA512"),
    },
];

/// The sum offered first.
pub const DEFAULT: &str = "SHA-256";

/// The sums a shell computes.
pub fn shell_sums() -> Vec<Sum> {
    SUMS.into_iter().filter(|sum| sum.tool.is_some()).collect()
}

/// The sums an FTP server computes: those its `HASH` lists, those whose `X` command it lists.
pub fn ftp_sums(hashes: &[String], commands: &[String]) -> Vec<Sum> {
    let listed =
        |name: &str, list: &[String]| list.iter().any(|one| one.eq_ignore_ascii_case(name));
    (SUMS.into_iter())
        .filter(|sum| {
            listed(sum.name, hashes)
                || sum
                    .x_command
                    .is_some_and(|command| listed(command, commands))
        })
        .collect()
}

/// `HASH`'s sums as `FEAT` lists them (`SHA-1;SHA-256*;MD5`, the current one starred).
pub fn hash_names(listed: &str) -> Vec<String> {
    (listed.split(';'))
        .map(|name| name.trim().trim_end_matches('*').to_ascii_uppercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The shell's line for the file `path`.
pub fn shell_line(tool: &str, path: &str) -> String {
    format!("{tool} {}", quoted(path))
}

/// Whether `text` is a sum's hexadecimal digits.
fn is_sum(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// The sum in the shell's output (`hash  name`; GNU's `\hash` for a name with a backslash or a new line).
pub fn shell_sum(output: &str) -> Option<String> {
    let word = output.split_whitespace().next()?;
    let word = word.strip_prefix('\\').unwrap_or(word);
    is_sum(word).then(|| word.to_ascii_lowercase())
}

/// The last line of a reply, its code taken off.
fn reply_text(reply: &str) -> &str {
    let line = reply
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap_or("");
    let line = line.trim();
    match line
        .get(..3)
        .is_some_and(|code| code.chars().all(|ch| ch.is_ascii_digit()))
    {
        true => line[3..].trim_start_matches(['-', ' ']),
        false => line,
    }
}

/// The sum in `HASH`'s reply: `alg range hash name` (`213 SHA-256 0-49 ab12 file`), or `alg hash ...`
/// of the drafts before the range (WinSCP's `DoCalculateFileChecksum`).
pub fn hash_reply_sum(reply: &str) -> Option<String> {
    let mut words = reply_text(reply).split_whitespace().skip(1);
    let second = words.next()?;
    let sum = match second.contains('-') {
        true => words.next()?,
        false => second,
    };
    is_sum(sum).then(|| sum.to_ascii_lowercase())
}

/// The sum in an `X` command's reply: its last word.
pub fn x_reply_sum(reply: &str) -> Option<String> {
    let sum = reply_text(reply).split_whitespace().next_back()?;
    is_sum(sum).then(|| sum.to_ascii_lowercase())
}

/// A file's name for FTP's commands: quoted when it holds a blank (WinSCP's).
pub fn ftp_name(path: &str) -> String {
    match path.contains(' ') {
        true => format!("\"{path}\""),
        false => path.to_string(),
    }
}

/// The result's line of a file: `sum *name` as `sha256sum` writes it, or its failure.
pub fn result_line(name: &str, result: &Result<String, String>) -> String {
    match result {
        Ok(sum) => format!("{sum} *{name}"),
        Err(failure) => format!("{name}: {failure}"),
    }
}

impl NetWay {
    /// NetBox's menu's "Calculate checksum" on the panel `instance`'s selected files at `path`.
    pub(crate) fn checksum(&mut self, instance: &str, path: &str, targets: &[String]) {
        let title = msg!(CalculateChecksum, "Calculate checksum").text();
        let Some(remote) = self.remotes.get(instance) else {
            return;
        };
        let sums = remote.fs.sums();
        if sums.is_empty() {
            let text = msg!(
                NoRemoteChecksum,
                "The session's protocol cannot calculate checksums on the server."
            )
            .text();
            self.say(title, text);
            return;
        }
        if targets.is_empty() {
            self.say(title, msg!(NoFilesSelected, "No files selected").text());
            return;
        }
        let items: Vec<MenuItem> = sums.iter().map(|sum| MenuItem::new(sum.name)).collect();
        let first = sums.iter().position(|sum| sum.name == DEFAULT).unwrap_or(0);
        let menu = Menu::new(title, items).selected(first);
        let Some(chosen) = self.host.menu(&menu).and_then(|chosen| chosen.item) else {
            return;
        };
        let Some(sum) = sums.get(chosen).copied() else {
            return;
        };
        match self.sums_of(instance, path, targets, sum) {
            Ok(lines) => self.show_sums(title, &lines),
            Err(failure) => self.error(&failure),
        }
    }

    /// The selected files' lines (their folders passed over), each computed on the server.
    fn sums_of(
        &self,
        instance: &str,
        path: &str,
        targets: &[String],
        sum: Sum,
    ) -> Result<Vec<String>, String> {
        let lost = || msg!(LostConnection, "Lost connection.").to_string();
        let remote = self.remotes.get(instance).ok_or_else(lost)?;
        let runtime = self.runtime.as_ref().ok_or_else(lost)?;
        let busy = msg!(CalculatingChecksum, "Calculating file checksum").text();
        self.host.busy(
            msg!(CalculateChecksum, "Calculate checksum").text(),
            &[busy],
        );
        let fs = &remote.fs;
        let work = async {
            let items = crate::commands_menu::selected(fs, path, targets, false).await?;
            let mut lines = Vec::new();
            for (name, _) in items.iter().filter(|(_, folder)| !folder) {
                let result = fs.checksum(&child(path, name), sum).await;
                lines.push(result_line(name, &result));
            }
            Ok(lines)
        };
        let host = self.host;
        (runtime.wait(work, &|| host.cancelled()))
            .map_err(|_| msg!(Cancelled, "Cancelled").to_string())?
    }

    /// The lines with "Copy to Clipboard" and "Close".
    fn show_sums(&self, title: &str, lines: &[String]) {
        let shown: Vec<&str> = lines.iter().map(String::as_str).collect();
        let message = Message::new(title, &shown).left_align().buttons(&[
            msg!(CopyToClipboard, "&Copy to Clipboard").text(),
            msg!(Close, "&Close").text(),
        ]);
        if self.host.show(&message) == Some(0) {
            self.host.set_clipboard(&lines.join("\r\n"));
        }
    }
}

#[cfg(test)]
#[path = "remote_sum_tests.rs"]
mod tests;
