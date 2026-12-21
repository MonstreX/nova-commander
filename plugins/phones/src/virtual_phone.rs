//! A phone for the live stands, in a build with the feature `virtual-phone` only (never a shipped one):
//! `NC_VIRTUAL_PHONE` names a folder whose folders are the phone's storages.

use std::sync::Once;

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};

/// The phone plugged in, once.
pub fn plug_in() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let Some(folder) = std::env::var_os("NC_VIRTUAL_PHONE") else {
            return;
        };
        let storages = (std::fs::read_dir(folder).into_iter().flatten().flatten())
            .filter(|entry| entry.path().is_dir())
            .map(|entry| VirtualStorageConfig {
                description: entry.file_name().to_string_lossy().into_owned(),
                capacity: 128 << 30,
                backing_dir: entry.path(),
                read_only: false,
            })
            .collect();
        let _ = register_virtual_device(&VirtualDeviceConfig {
            manufacturer: "Google".to_string(),
            model: "Virtual Pixel".to_string(),
            serial: "nc-stand".to_string(),
            storages,
            ..VirtualDeviceConfig::default()
        });
    });
}
