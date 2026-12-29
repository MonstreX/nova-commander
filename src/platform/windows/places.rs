//! The user's and the system's special folders (`SHGetKnownFolderPath`) and a path kept in the registry.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_CommonStartMenu, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads,
    FOLDERID_Favorites, FOLDERID_Fonts, FOLDERID_LocalAppData, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
    FOLDERID_PublicDesktop, FOLDERID_PublicDocuments, FOLDERID_PublicMusic,
    FOLDERID_PublicPictures, FOLDERID_PublicVideos, FOLDERID_Recent, FOLDERID_RoamingAppData,
    FOLDERID_SendTo, FOLDERID_StartMenu, FOLDERID_Startup, FOLDERID_Templates, FOLDERID_Videos,
    FOLDERID_Windows, SHGetKnownFolderPath,
};
use windows_sys::core::GUID;

// `windows-sys` takes it from `combase.dll`, which Windows 7 has not (ADR-0044).
#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *const std::ffi::c_void);
}

/// The special folders this system has, in the order they are offered.
pub const SPECIAL_FOLDERS: &[&str] = &[
    "home",
    "desktop",
    "documents",
    "downloads",
    "pictures",
    "music",
    "videos",
    "favorites",
    "recent",
    "sendTo",
    "templates",
    "startMenu",
    "startup",
    "appData",
    "localAppData",
    "publicDesktop",
    "publicDocuments",
    "publicPictures",
    "publicMusic",
    "publicVideos",
    "commonStartMenu",
    "programData",
    "programFiles",
    "programFilesX86",
    "windows",
    "fonts",
];

/// A registry has paths to read here.
pub const READS_REGISTRY: bool = true;

fn folder_id(name: &str) -> Option<GUID> {
    Some(match name {
        "home" => FOLDERID_Profile,
        "desktop" => FOLDERID_Desktop,
        "documents" => FOLDERID_Documents,
        "downloads" => FOLDERID_Downloads,
        "pictures" => FOLDERID_Pictures,
        "music" => FOLDERID_Music,
        "videos" => FOLDERID_Videos,
        "favorites" => FOLDERID_Favorites,
        "recent" => FOLDERID_Recent,
        "sendTo" => FOLDERID_SendTo,
        "templates" => FOLDERID_Templates,
        "startMenu" => FOLDERID_StartMenu,
        "startup" => FOLDERID_Startup,
        "appData" => FOLDERID_RoamingAppData,
        "localAppData" => FOLDERID_LocalAppData,
        _ => return system_folder_id(name),
    })
}

/// The folders every user has in common and the system's.
fn system_folder_id(name: &str) -> Option<GUID> {
    Some(match name {
        "publicDesktop" => FOLDERID_PublicDesktop,
        "publicDocuments" => FOLDERID_PublicDocuments,
        "publicPictures" => FOLDERID_PublicPictures,
        "publicMusic" => FOLDERID_PublicMusic,
        "publicVideos" => FOLDERID_PublicVideos,
        "commonStartMenu" => FOLDERID_CommonStartMenu,
        "programData" => FOLDERID_ProgramData,
        "programFiles" => FOLDERID_ProgramFiles,
        "programFilesX86" => FOLDERID_ProgramFilesX86,
        "windows" => FOLDERID_Windows,
        "fonts" => FOLDERID_Fonts,
        _ => return None,
    })
}

/// Where the special folder `name` (of [`SPECIAL_FOLDERS`]) is, also one moved by the user; none when the
/// system has no such folder.
pub fn special_folder(name: &str) -> Option<PathBuf> {
    let id = folder_id(name)?;
    let mut path: *mut u16 = std::ptr::null_mut();
    // SAFETY: `id` outlives the call; no user's token is given (the process's own); `path` receives a
    // string of the shell's, freed below whatever the answer, as its documentation says.
    let status =
        unsafe { SHGetKnownFolderPath(&raw const id, 0, std::ptr::null_mut(), &raw mut path) };
    let found = (status >= 0 && !path.is_null()).then(|| {
        // SAFETY: on success `path` is a NUL-terminated string.
        let length = (0..)
            .take_while(|&at| unsafe { *path.add(at) } != 0)
            .count();
        // SAFETY: the `length` units before its NUL.
        OsString::from_wide(unsafe { std::slice::from_raw_parts(path, length) })
    });
    // SAFETY: `path` is the shell's string or null, both of which it takes.
    unsafe { CoTaskMemFree(path.cast_const().cast()) };
    found.map(PathBuf::from)
}

/// The text of a registry value written as `HKCU\Key\Value` (the roots by their short or long names, an
/// empty value's name the key's default one), its variables as they are kept; none: no such text.
pub fn registry_text(place: &str) -> Option<String> {
    let (root, rest) = place.trim().split_once('\\')?;
    let (key, value) = rest.rsplit_once('\\')?;
    super::registry::unexpanded(root_key(root)?, key, value)
}

fn root_key(name: &str) -> Option<HKEY> {
    Some(match name.to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
        "HKU" | "HKEY_USERS" => HKEY_USERS,
        "HKCC" | "HKEY_CURRENT_CONFIG" => HKEY_CURRENT_CONFIG,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_special_folder_offered_is_known_to_the_system() {
        for name in SPECIAL_FOLDERS {
            assert!(folder_id(name).is_some(), "{name}");
        }
        let windows = special_folder("windows").unwrap();
        assert!(windows.join("System32").is_dir(), "{}", windows.display());
        assert!(special_folder("home").unwrap().is_dir());
        assert_eq!(special_folder("nowhere"), None);
    }

    #[test]
    fn a_registry_text_is_read_by_its_root_key_and_value_with_its_variables_kept() {
        let key = r"Software\Microsoft\Windows NT\CurrentVersion";
        let root = registry_text(&format!(r"HKLM\{key}\SystemRoot")).unwrap();
        assert!(std::path::Path::new(&root).is_dir(), "{root}");
        let long = registry_text(&format!(r"hkey_local_machine\{key}\SystemRoot"));
        assert_eq!(long.as_deref(), Some(root.as_str()));
        // A `REG_EXPAND_SZ` every Windows has: as it is kept.
        let devices = registry_text(&format!(r"HKLM\{key}\ProfileList\ProgramData")).unwrap();
        assert!(devices.contains('%'), "{devices}");
        assert_eq!(registry_text(&format!(r"HKLM\{key}\NoSuchValue")), None);
        assert_eq!(registry_text(r"HKXX\Software\Value"), None);
        assert_eq!(registry_text("HKLM"), None);
    }
}
