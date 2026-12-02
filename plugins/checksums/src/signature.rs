//! Verify Digital Signature (Integrity Checker's `RunVerifySignatures`, Windows only, ADR-0035): each
//! selected file's Authenticode signature checked (the files of selected folders too); one file told
//! at once, several each failure asking Continue or Cancel, then "All files signatures are valid" (the
//! selection cleared) or "Operation complete" (the failed files of the panel's folder no longer
//! selected).

use std::path::Path;

use nc_plugin_sdk::{Host, Message, Which, msg};

use crate::files::{Target, shortened, targets};
use crate::run::{error_title, processing, tell};

/// What Windows' code `status` says of a signature (`GetVerificationErrorText`).
pub fn status_text(status: i32) -> &'static str {
    match status.cast_unsigned() {
        0 => msg!(SignatureOk, "File signature is valid").text(),
        0x800B_0100 => msg!(
            NoSignature,
            "File is not signed or signature is not recognized"
        )
        .text(),
        0x800B_0111 => msg!(
            Distrusted,
            "The certificate was explicitly marked as untrusted by the user."
        )
        .text(),
        0x800B_0004 => msg!(
            NotTrusted,
            "The subject is not trusted for the specified action."
        )
        .text(),
        0x8009_2026 => msg!(
            SecuritySettings,
            "The cryptographic operation failed due to a local security option setting."
        )
        .text(),
        0x8009_2003 => msg!(CannotCalculate, "Can not calculate hash for").text(),
        0x800B_0001 => msg!(ProviderUnknown, "Unknown trust provider.").text(),
        0x800B_0002 => msg!(
            ActionUnknown,
            "The trust provider does not support the specified action."
        )
        .text(),
        0x800B_0003 => msg!(
            FormUnknown,
            "The trust provider does not support the form specified for the subject."
        )
        .text(),
        0x8009_6010 => msg!(
            BadDigest,
            "The digital signature of the object did not verify."
        )
        .text(),
        0x8009_6002 => msg!(
            NoSignerCert,
            "The certificate for the signer of the message is invalid or not found."
        )
        .text(),
        0x800B_0109 => msg!(
            UntrustedRoot,
            "Root certificate is not trusted by the trust provider."
        )
        .text(),
        0x800B_010A => msg!(
            Chaining,
            "A certificate chain could not be built to a trusted root authority."
        )
        .text(),
        _ => msg!(Unrecognized, "Something went wrong. Unrecognized response.").text(),
    }
}

/// Verify Digital Signature on the active panel's selected files.
pub fn verify(host: &Host) {
    let items = host.selected_items(Which::Active);
    let preparing = msg!(PreparingList, "Preparing file list").text();
    host.busy(processing(), &[preparing]);
    let found = targets(&items, true, &|| host.cancelled()).unwrap_or_default();
    if found.is_empty() {
        let text = msg!(NoFilesSelected, "No files selected").text();
        tell(host, error_title(), &[text], true);
        return;
    }
    let title = msg!(ValidationComplete, "Complete").text();
    if let [one] = found.as_slice() {
        let status = check(host, one, (0, 1));
        tell(host, title, &[status_text(status), &one.shown], status != 0);
        return;
    }
    let mut failed: Vec<String> = Vec::new();
    for (index, target) in found.iter().enumerate() {
        let status = check(host, target, (index, found.len()));
        if status == 0 {
            continue;
        }
        failed.push(target.shown.clone());
        if !go_on(host, status, &target.shown) {
            return;
        }
    }
    if failed.is_empty() {
        let text = msg!(AllSignaturesOk, "All files signatures are valid").text();
        tell(host, title, &[text], false);
        let _ = host.select_all(Which::Active, false);
    } else {
        let text = msg!(OperationComplete, "Operation complete").text();
        tell(host, title, &[text], false);
        let here: Vec<String> = (failed.into_iter())
            .filter(|name| !name.contains(['\\', '/']))
            .collect();
        let _ = host.select(Which::Active, &here, false);
    }
}

/// The file's signature checked under a window telling which of how many it is.
fn check(host: &Host, target: &Target, (index, count): (usize, usize)) -> i32 {
    let number = msg!(FileNumber, "File {0} / {1}").fill(&[&(index + 1), &count]);
    host.busy(processing(), &[&number, &shortened(&target.shown, 50)]);
    nc_plugin_sdk::system::verify_signature(Path::new(&target.path))
}

/// A failure among several: true for Continue.
fn go_on(host: &Host, status: i32, shown: &str) -> bool {
    let message = Message::new(error_title(), &[status_text(status), shown])
        .warning()
        .buttons(&[
            msg!(Continue, "&Continue").text(),
            msg!(Cancel, "Cancel").text(),
        ]);
    host.show(&message) == Some(0)
}

#[cfg(test)]
#[path = "signature_tests.rs"]
mod tests;
