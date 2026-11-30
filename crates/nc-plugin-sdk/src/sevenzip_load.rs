//! 7-Zip's library found and loaded as arclite does (`ArcAPI::load`, `load_libs`): every `*.dll` of the
//! plugin's folder that exports `CreateObject` and either `GetNumberOfFormats` with `GetHandlerProperty2`
//! or `GetHandlerProperty`; when none, `7z.dll` of the folder 7-Zip's registry key names (the user's, then
//! the machine's); when none, `7z.dll` on the search path; then `Formats\*.format` beside it. Its formats
//! read from it (`GetHandlerProperty2`), one per class id (the newer library's), in the class ids' order.
//! On Linux as far2l's arclite: `*7z*.so` of the plugin's folder, else of the first of far2l's system
//! folders with one; their interface told by `GetModuleProp` (ADR-0022 addendum S7.5e).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use super::com::{Guid, HResult, PropVariant, Raw, S_OK};
use super::{Format, Module, Prop, handler};

#[path = "sevenzip_load_system.rs"]
mod system;

use system::{Handle, Proc};

pub(super) type CreateObject =
    unsafe extern "system" fn(*const Guid, *const Guid, *mut Raw) -> HResult;
type NumberOfFormats = unsafe extern "system" fn(*mut u32) -> HResult;
type HandlerProperty = unsafe extern "system" fn(u32, *mut PropVariant) -> HResult;
type HandlerProperty2 = unsafe extern "system" fn(u32, u32, *mut PropVariant) -> HResult;
/// 7-Zip's `Func_IsArc`: a quick look at the bytes a signature starts.
pub(super) type IsArc = unsafe extern "system" fn(*const u8, usize) -> u32;
type GetIsArc = unsafe extern "system" fn(u32, *mut Option<IsArc>) -> HResult;

/// 7-Zip's `Func_GetModuleProp` (7-Zip 23+; p7zip has none).
#[cfg(not(windows))]
type GetModuleProp = unsafe extern "system" fn(u32, *mut PropVariant) -> HResult;
/// `NModulePropID::kInterfaceType`: 1 when `IUnknown` has a virtual destructor.
#[cfg(not(windows))]
const INTERFACE_TYPE: u32 = 0;
/// `NModulePropID::kVersion`: `major << 16 | minor`.
#[cfg(not(windows))]
const MODULE_VERSION: u32 = 1;

/// One library loaded, freed when dropped (its handle, the last field).
pub(super) struct Loaded {
    pub path: PathBuf,
    pub version: u64,
    pub create_object: CreateObject,
    number_of_formats: Option<NumberOfFormats>,
    handler_property: Option<HandlerProperty>,
    handler_property2: Option<HandlerProperty2>,
    get_is_arc: Option<GetIsArc>,
    #[cfg(not(windows))]
    module_prop: Option<GetModuleProp>,
    handle: Handle,
}

/// A format with what is needed to use it.
pub(super) struct Found {
    pub format: Format,
    pub is_arc: Option<IsArc>,
}

/// Every library found and the formats they give.
#[derive(Default)]
pub(super) struct Libraries {
    pub loaded: Vec<Loaded>,
    pub folder: Option<PathBuf>,
    pub formats: Vec<Found>,
    /// The SFX modules found with the library (arclite's `sfx_modules`).
    pub sfx: Vec<PathBuf>,
    /// The imports changed for the configuration's code pages (put back before the libraries go).
    pub patched: std::cell::RefCell<Vec<super::codepage::Patched>>,
}

impl Libraries {
    /// arclite's `Patch7zCP::SetCP`: the code pages answered from now on; `7z.dll`'s imports changed
    /// once, the first time they differ from the system's.
    pub fn set_code_pages(&self, oem: u32, ansi: u32) {
        let differ = super::codepage::set(oem, ansi);
        let mut patched = self.patched.borrow_mut();
        if !differ || !patched.is_empty() {
            return;
        }
        for lib in &self.loaded {
            let named = (lib.path.file_name())
                .is_some_and(|name| name.eq_ignore_ascii_case(system::LIBRARY));
            if named {
                // SAFETY: the library is loaded (its `Loaded` holds the handle).
                patched.extend(unsafe { super::codepage::patch(lib.handle.raw()) });
            }
        }
    }
}

impl Drop for Libraries {
    fn drop(&mut self) {
        // SAFETY: the libraries are still loaded: their handles are freed after this, with the fields.
        unsafe { super::codepage::restore(&self.patched.borrow()) };
        if !self.loaded.is_empty() {
            LIVE.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The sets of libraries alive: while one is, the interface its objects were made with stays (review
/// of the Linux implementation A8: it was fixed for the process, so a 7-Zip of the other kind found
/// later needed a restart).
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The interface the libraries found now agree on; none until the first of them says (Unix).
#[cfg(not(windows))]
static AGREED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

/// A new search: with no set of libraries alive, the next library found chooses the interface again.
#[cfg(not(windows))]
fn begin_search() {
    if LIVE.load(std::sync::atomic::Ordering::Relaxed) == 0 {
        *AGREED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

/// Whether a library of `destructor`'s kind goes with those found: the first one sets the kind.
#[cfg(not(windows))]
fn agree(agreed: &mut Option<bool>, destructor: bool) -> bool {
    *agreed.get_or_insert(destructor) == destructor
}

/// The libraries found as arclite finds them, `plugin_folder` first; the SFX modules with them (its
/// `find_sfx_modules`: the plugin's folder's, else those beside the library found after it).
#[cfg(windows)]
pub(super) fn find(_preferred: Option<&Path>, plugin_folder: &Path) -> Libraries {
    let mut loaded = load_all(&files_in(plugin_folder, system::EXTENSION));
    let mut sfx = sfx_in(plugin_folder);
    let mut folder = Some(plugin_folder.to_path_buf());
    if (loaded.is_empty() || sfx.is_empty())
        && let Some(path) = system::seven_zip_path()
    {
        let at = PathBuf::from(path);
        if loaded.is_empty() {
            loaded = load_all(&[at.join("7z.dll")]);
            folder = Some(at.clone());
        }
        sfx_beside(&loaded, &mut sfx, &at);
    }
    if loaded.is_empty()
        && let Some(path) = system::search_path("7z.dll")
    {
        loaded = load_all(std::slice::from_ref(&path));
        folder = path.parent().map(Path::to_path_buf);
        sfx_beside(
            &loaded,
            &mut sfx,
            folder.as_deref().unwrap_or(plugin_folder),
        );
    }
    found(loaded, folder, sfx)
}

/// The libraries found as far2l's arclite finds them (`ArcAPI::load`): `*7z*.so` of the preferred folder
/// (its SFX modules with them), else of the plugin's folder, else of the first of far2l's system folders
/// that has one; the SFX modules of the folder they came from when none were found before.
#[cfg(not(windows))]
pub(super) fn find(preferred: Option<&Path>, plugin_folder: &Path) -> Libraries {
    let named = |folder: &Path| -> Vec<PathBuf> {
        (files_in(folder, system::EXTENSION).into_iter())
            .filter(|path| {
                (path.file_name()).is_some_and(|name| name.to_string_lossy().contains("7z"))
            })
            .collect()
    };
    begin_search();
    let mut sfx = preferred.map(sfx_in).unwrap_or_default();
    let folders = (preferred.map(Path::to_path_buf).into_iter())
        .chain([plugin_folder.to_path_buf()])
        .chain(system::system_folders());
    for folder in folders {
        let loaded = load_all(&named(&folder));
        if !loaded.is_empty() {
            sfx_beside(&loaded, &mut sfx, &folder);
            return found(loaded, Some(folder), sfx);
        }
    }
    if sfx.is_empty() {
        sfx = sfx_in(plugin_folder);
    }
    found(Vec::new(), None, sfx)
}

/// The libraries with the formats of `Formats` beside them (none: no library, the SFX modules kept).
fn found(mut loaded: Vec<Loaded>, folder: Option<PathBuf>, sfx: Vec<PathBuf>) -> Libraries {
    if loaded.is_empty() {
        let mut none = Libraries::default();
        none.sfx = sfx;
        return none;
    }
    if let Some(folder) = &folder {
        loaded.extend(load_all(&files_in(&folder.join("Formats"), "format")));
    }
    let formats = formats(&loaded);
    LIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Libraries {
        loaded,
        folder,
        formats,
        sfx,
        patched: std::cell::RefCell::default(),
    }
}

/// The SFX modules of `folder` when a library was loaded from there and none were found before it.
fn sfx_beside(loaded: &[Loaded], sfx: &mut Vec<PathBuf>, folder: &Path) {
    if !loaded.is_empty() && sfx.is_empty() {
        *sfx = sfx_in(folder);
    }
}

/// The `*.sfx` files of `folder` that are programs (their first two bytes `MZ`), in the system's order
/// (arclite's `find_sfx_modules`).
fn sfx_in(folder: &Path) -> Vec<PathBuf> {
    (files_in(folder, "sfx").into_iter())
        .filter(|path| {
            let mut start = [0u8; 2];
            std::fs::File::open(path)
                .and_then(|mut file| io::Read::read_exact(&mut file, &mut start))
                .is_ok_and(|()| &start == b"MZ")
        })
        .collect()
}

/// The files of `folder` with the extension `extension` (whatever its case), in the system's order.
fn files_in(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            (path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
                && path.is_file()
        })
        .collect()
}

/// Those of `paths` that are 7-Zip's libraries, loaded; the others let go.
fn load_all(paths: &[PathBuf]) -> Vec<Loaded> {
    paths.iter().filter_map(|path| load(path)).collect()
}

/// The export `name` as the type 7-Zip's `IArchive.h` gives it.
///
/// # Safety
/// `F` must be the export's function type.
unsafe fn export<F>(handle: &Handle, name: &std::ffi::CStr) -> Option<F> {
    const { assert!(size_of::<Option<F>>() == size_of::<Proc>()) };
    let proc = handle.export(name);
    // SAFETY: the caller's type; a function pointer or none, of one size.
    unsafe { std::mem::transmute_copy::<Proc, Option<F>>(&proc) }
}

fn load(path: &Path) -> Option<Loaded> {
    let handle = Handle::open(path)?;
    // SAFETY: each export as the type 7-Zip's headers give it; `Loaded` frees the handle.
    let loaded = unsafe {
        Loaded {
            path: path.to_path_buf(),
            version: system::file_version(path).unwrap_or(0),
            create_object: export::<CreateObject>(&handle, c"CreateObject")?,
            number_of_formats: export(&handle, c"GetNumberOfFormats"),
            handler_property: export(&handle, c"GetHandlerProperty"),
            handler_property2: export(&handle, c"GetHandlerProperty2"),
            get_is_arc: export(&handle, c"GetIsArc"),
            #[cfg(not(windows))]
            module_prop: export(&handle, c"GetModuleProp"),
            handle,
        }
    };
    let formats_known = (loaded.number_of_formats.is_some() && loaded.handler_property2.is_some())
        || loaded.handler_property.is_some();
    if !formats_known {
        return None;
    }
    #[cfg(not(windows))]
    let loaded = interface_agreed(loaded)?;
    Some(loaded)
}

/// far2l's `load_libs` on Unix: the library's interface (`kInterfaceType`; none: p7zip's, with the
/// virtual destructor) and version (`kVersion`); the first library of a search with no set alive sets
/// the interface for all (`com::VIRTUAL_DESTRUCTOR`), one of the other is let go.
#[cfg(not(windows))]
fn interface_agreed(mut loaded: Loaded) -> Option<Loaded> {
    use std::sync::atomic::Ordering;
    let mut destructor = true;
    if let Some(module_prop) = loaded.module_prop {
        let number = |id| {
            let mut value = PropVariant::empty();
            // SAFETY: the library's export; the variant lives through the call and is freed after.
            let result = unsafe { module_prop(id, &raw mut value) };
            match (result, value.read(false)) {
                (S_OK, Prop::U32(number)) => Some(number),
                _ => None,
            }
        };
        if let Some(version) = number(MODULE_VERSION) {
            loaded.version = u64::from(version);
        }
        destructor = number(INTERFACE_TYPE).is_some_and(|kind| kind != 0);
    }
    let mut agreed = AGREED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let first = agreed.is_none();
    let goes = agree(&mut agreed, destructor);
    if first {
        super::com::VIRTUAL_DESTRUCTOR.store(destructor, Ordering::Relaxed);
    }
    goes.then_some(loaded)
}

/// The libraries' formats, one per class id (the newer library's when two give it), in their ids' order.
fn formats(loaded: &[Loaded]) -> Vec<Found> {
    let mut by_id: BTreeMap<Vec<u8>, (u64, Found)> = BTreeMap::new();
    for (library, lib) in loaded.iter().enumerate() {
        for index in 0..number_of_formats(lib) {
            let Some(found) = format(lib, library, index) else {
                continue;
            };
            let newer = by_id
                .get(&found.format.class_id)
                .is_none_or(|(version, _)| *version < lib.version);
            if newer {
                by_id.insert(found.format.class_id.clone(), (lib.version, found));
            }
        }
    }
    by_id.into_values().map(|(_, found)| found).collect()
}

fn number_of_formats(lib: &Loaded) -> u32 {
    let Some(number_of_formats) = lib.number_of_formats else {
        return 1;
    };
    let mut count = 0u32;
    // SAFETY: the library's export; the count's place lives through the call.
    let result = unsafe { number_of_formats(&raw mut count) };
    if result == S_OK { count } else { 0 }
}

/// The property `id` of the format `index`; none when the library fails it.
fn handler_prop(lib: &Loaded, index: u32, id: u32, binary: bool) -> Option<Prop> {
    let mut value = PropVariant::empty();
    // SAFETY: the library's exports; the variant lives through the call and is freed after.
    let result = unsafe {
        match (lib.handler_property2, lib.handler_property) {
            (Some(property2), _) => property2(index, id, &raw mut value),
            (None, Some(property)) => property(id, &raw mut value),
            (None, None) => return None,
        }
    };
    (result == S_OK).then(|| value.read(binary))
}

/// arclite's reading of a format (`ArcAPI::load`): none without a class id.
fn format(lib: &Loaded, library: usize, index: u32) -> Option<Found> {
    let class_id = match handler_prop(lib, index, handler::CLASS_ID, true)? {
        Prop::Bytes(bytes) => bytes,
        _ => return None,
    };
    let text = |id| match handler_prop(lib, index, id, false) {
        Some(Prop::Text(text)) => text,
        _ => String::new(),
    };
    let flag = |id| matches!(handler_prop(lib, index, id, false), Some(Prop::Bool(true)));
    let number = |id| match handler_prop(lib, index, id, false) {
        Some(Prop::U32(value)) => Some(value),
        _ => None,
    };
    let bytes = |id| match handler_prop(lib, index, id, true) {
        Some(Prop::Bytes(bytes)) => bytes,
        _ => Vec::new(),
    };
    let flags = number(handler::FLAGS).unwrap_or_else(|| old_flags(&flag));
    let signature = bytes(handler::SIGNATURE);
    let signatures = if signature.is_empty() {
        split_signatures(&bytes(handler::MULTI_SIGNATURE))
    } else {
        vec![signature]
    };
    let format = Format {
        class_id,
        name: text(handler::NAME),
        updatable: flag(handler::UPDATE),
        extensions: words(&text(handler::EXTENSION)),
        add_extensions: words(&text(handler::ADD_EXTENSION)),
        flags,
        signatures,
        signature_offset: number(handler::SIGNATURE_OFFSET).unwrap_or(0),
        library,
    };
    Some(Found {
        format,
        is_arc: is_arc(lib, index),
    })
}

/// The flags of a library before 9.31 (no `kFlags`): from its single answers.
fn old_flags(flag: &dyn Fn(u32) -> bool) -> u32 {
    let mut flags = 0;
    for (id, bit) in [
        (handler::KEEP_NAME, super::flags::KEEP_NAME),
        (handler::ALT_STREAMS, super::flags::ALT_STREAMS),
        (handler::NT_SECURE, super::flags::NT_SECURE),
    ] {
        if flag(id) {
            flags |= bit;
        }
    }
    flags
}

/// The format's quick check of its signature (`GetIsArc`), when the library has one.
fn is_arc(lib: &Loaded, index: u32) -> Option<IsArc> {
    let get_is_arc = lib.get_is_arc?;
    let mut is_arc: Option<IsArc> = None;
    // SAFETY: the library's export; the function's place lives through the call.
    let result = unsafe { get_is_arc(index, &raw mut is_arc) };
    if result == S_OK { is_arc } else { None }
}

/// A list split at spaces, no empty words.
fn words(text: &str) -> Vec<String> {
    text.split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// 7-Zip's `kMultiSignature`: each signature after its length byte (arclite's `ParseSignatures`); a
/// length past the end ends the list empty.
pub(super) fn split_signatures(mut data: &[u8]) -> Vec<Vec<u8>> {
    let mut signatures = Vec::new();
    while let Some((&length, rest)) = data.split_first() {
        let length = usize::from(length);
        if length > rest.len() {
            return Vec::new();
        }
        signatures.push(rest[..length].to_vec());
        data = &rest[length..];
    }
    signatures
}

/// The modules loaded, as "7z library info" lists them.
pub(super) fn modules(libraries: &Libraries) -> Vec<Module> {
    (libraries.loaded.iter())
        .map(|lib| Module {
            path: lib.path.clone(),
            version: lib.version,
        })
        .collect()
}

#[cfg(test)]
#[path = "sevenzip_load_tests.rs"]
mod tests;
