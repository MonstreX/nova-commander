//! Ctrl+A's Windows-only changes on the other systems (ADR-0011): its attributes, compression,
//! encryption, sparseness and reparse points, and its properties window; none of them exists there.
//! Unix's own model is Linux's (`platform/linux/properties.rs`; the stubs in `replaced`).

use std::io;
use std::path::Path;

use super::unsupported;
use crate::platform::files::Attributes;

pub fn set_attributes(_path: &Path, _attributes: Attributes) -> io::Result<()> {
    unsupported()
}

pub fn set_compressed(_path: &Path, _on: bool) -> io::Result<()> {
    unsupported()
}

pub fn set_encrypted(_path: &Path, _on: bool) -> io::Result<()> {
    unsupported()
}

pub fn set_sparse(_path: &Path, _on: bool) -> io::Result<()> {
    unsupported()
}

pub fn remove_reparse_point(_path: &Path) -> io::Result<()> {
    unsupported()
}

/// Windows' properties window; a desktop's file manager on the port, maybe.
pub fn show_properties(_path: &Path, _folder: bool) -> io::Result<()> {
    unsupported()
}
