//! Downloads' stub.

use super::unsupported;
use crate::platform::net::Request;
use std::io::{self, Write};
use std::sync::atomic::AtomicU64;

pub fn http_get(
    _request: &Request,
    _sink: &mut dyn Write,
    _done: &AtomicU64,
    _stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    unsupported()
}
