//! The volumes' stubs Linux takes: no drive letters or Windows' network drives (Linux puts its own in
//! place of what it has: `platform/linux/volumes.rs`, `mounts.rs`, `trash.rs`).

use std::io;
use std::path::{Path, PathBuf};

use super::unsupported;
use crate::platform::volumes::{HotplugDevice, VolumeId, VolumeRoot};

pub fn connect_network_drive(
    _root: &str,
    _share: &str,
    _login: Option<(&str, &str)>,
) -> io::Result<()> {
    unsupported()
}

pub fn credentials_refused(_error: &io::Error) -> bool {
    false
}

pub fn disconnect_network_drive(_root: &str, _forget: bool) -> io::Result<()> {
    unsupported()
}

pub fn eject_media(_root: &str, _removable: bool) -> io::Result<()> {
    unsupported()
}

pub fn hotplug_device(_root: &str) -> Option<HotplugDevice> {
    None
}

pub fn is_ejectable_media(_root: &str) -> bool {
    false
}

pub fn is_persistent_network_drive(_root: &str) -> bool {
    false
}

pub fn load_media(_root: &str) -> io::Result<()> {
    unsupported()
}

pub fn device_name(_root: &str) -> Option<String> {
    None
}

pub fn network_name(_root: &str) -> Option<String> {
    None
}

pub fn remove_hotplug_device(_device: &HotplugDevice) -> io::Result<()> {
    unsupported()
}

pub fn remove_subst(_root: &str) -> io::Result<()> {
    unsupported()
}

pub fn cd_type(_root: &str) -> crate::platform::volumes::CdType {
    crate::platform::volumes::CdType::CdRom
}

pub fn storage_device(_root: &str) -> Option<crate::platform::volumes::StorageDevice> {
    None
}

/// The terminal's bell (far2l's console beep): BEL to it.
pub fn beep() {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(b"\x07").and_then(|()| out.flush());
}

pub fn virtual_disk_file(_root: &str) -> Option<String> {
    None
}

pub fn detach_virtual_disk(_root: &str) -> io::Result<()> {
    unsupported()
}

pub fn set_volume_label(_root: &str, _label: &str) -> io::Result<()> {
    unsupported()
}

pub fn shell_name(_root: &str) -> Option<String> {
    None
}

pub fn file_type_name(_name: &str) -> Option<String> {
    None
}

pub fn subst_target(_root: &str) -> Option<String> {
    None
}

pub fn universal_name(path: &Path) -> PathBuf {
    path.to_path_buf()
}

pub fn unmounted_volumes() -> Vec<String> {
    Vec::new()
}

/// No device's coming or going is heard on Linux (Windows' `WM_DEVICECHANGE`): the drive menu is read
/// again as it opens and on Ctrl+R.
pub fn take_device_changes() -> Vec<String> {
    Vec::new()
}

pub fn volume_id(path: &Path) -> VolumeId {
    VolumeId::Root(crate::platform::volumes::volume_of(path))
}

pub fn volume_roots() -> Vec<VolumeRoot> {
    Vec::new()
}
