//! The elevated helper's OS side (ADR-0007): the helper process started with the administrator's
//! rights and the named pipe the program talks to it over. What goes through the pipe is
//! `vfs::local::elevated`'s business.

pub use super::os::{
    HelperProcess, PipeListener, PipeStream, askpass_socket, can_elevate, connect_pipe,
    decode_path, encode_path, is_administrator, needs_rights, new_pipe_name, run_askpass,
    set_password_asker, start_helper,
};
use crate::lang::{Msg, msg};

/// What asks the user for `sudo`'s password (Linux, far2l's askpass): the prompt in, the answer out
/// (none: cancelled).
pub type PasswordAsker = dyn Fn(&str) -> Option<String> + Send + Sync;

/// The system's "access denied" (Windows' `ERROR_ACCESS_DENIED`, Unix's `EACCES`): the tests' stand-in
/// for a refusal the rights cure.
#[cfg(test)]
pub const ACCESS_DENIED: i32 = if cfg!(windows) { 5 } else { 13 };

/// Whether this process passes every permission check already (Unix's root): a test that needs a refusal
/// cannot make one then (review of the Linux implementation E11: the elevation tests failed as root, in
/// CI's containers). Windows' tests deny through ACLs that bind an administrator too.
#[cfg(test)]
pub fn rights_bypassed() -> bool {
    #[cfg(unix)]
    {
        rustix::process::geteuid().is_root()
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// A group this user is not in, for a refused `chgrp` (Unix; review E11: in a container's group root
/// "root" was the user's own): the first of `/etc/group` that is none of the user's.
#[cfg(all(test, unix))]
pub fn foreign_group() -> String {
    let own: Vec<u32> = (rustix::process::getgroups().unwrap_or_default().into_iter())
        .map(rustix::process::Gid::as_raw)
        .chain([rustix::process::getgid().as_raw()])
        .collect();
    let table = std::fs::read_to_string("/etc/group").unwrap_or_default();
    (table.lines())
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let gid: u32 = fields.nth(1)?.parse().ok()?;
            (!own.contains(&gid)).then(|| name.to_string())
        })
        .next()
        .unwrap_or_else(|| "root".to_string())
}

/// The elevation question's first line: FAR's on Windows, far2l's on Unix ("Operation requires
/// privileges elevation": review of the Linux implementation D11).
pub const RIGHTS_NEEDED: Msg = if cfg!(windows) {
    msg!(
        ElevationRequired,
        "You need to provide administrator permission"
    )
} else {
    msg!(
        TrOperationRequiresPrivilegesElevation,
        "Operation requires privileges elevation"
    )
};

/// F7 through the helper while it waits.
pub const MAKING_FOLDER: Msg = if cfg!(windows) {
    msg!(ElevMakingFolderAdmin, "Making the folder as administrator…")
} else {
    msg!(
        ElevMakingFolderElevated,
        "Making the folder with privileges elevation…"
    )
};

/// Who may open a pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeAccess {
    /// Only Administrators (FAR's `create_named_pipe`): what the program and its helper use.
    Administrators,
    /// The current user: tests run unelevated and cannot open the real kind.
    #[cfg(test)]
    CurrentUser,
}
