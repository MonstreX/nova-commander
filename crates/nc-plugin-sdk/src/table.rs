//! The plugin's table for the host (ADR-0016): the library's entry that builds it, and the calls that
//! are about the plugin as a whole (its information, its last error, its release).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::api::{self, API_VERSION, NcHost, NcPlugin, NcPluginInfo, NcStr};
use crate::{
    Host, Kept, Plugin, State, editor, files, get, items, keys, lang, open, own_ops, panel,
    program, put, state, transfer,
};

unsafe extern "C" fn info<P: Plugin>(raw: *mut c_void) -> NcPluginInfo {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { state::<P>(raw) };
    state.kept.clear();
    let info = catch_unwind(AssertUnwindSafe(|| state.plugin.info())).unwrap_or_default();
    NcPluginInfo {
        title: state.keep(info.title),
        description: state.keep(info.description),
        author: state.keep(info.author),
        version: state.keep(info.version),
    }
}

unsafe extern "C" fn last_error<P: Plugin>(raw: *mut c_void) -> NcStr {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { state::<P>(raw) };
    NcStr::new(&state.error)
}

unsafe extern "C" fn release<P: Plugin>(raw: *mut c_void) {
    // SAFETY: the host's last call: the state `entry` boxed goes back to its box once.
    let state = unsafe { Box::from_raw(raw.cast::<State<P>>()) };
    let (table, generation) = (state.table, state.generation);
    // A panic in the plugin's drop stays here.
    let _ = catch_unwind(AssertUnwindSafe(move || drop(state)));
    program::released(generation);
    // SAFETY: the table `entry` boxed, not read by the host after this call.
    drop(unsafe { Box::from_raw(table) });
}

/// The library's entry for plugin `P` ([`export_plugin!`] calls it): its table, null for a host of another
/// API version or another build of it (a table of another size) or a plugin that panicked starting.
///
/// # Safety
/// `host` is null or the host's table, alive until the plugin is released.
pub unsafe fn entry<P: Plugin>(host: *const NcHost) -> *const NcPlugin {
    if host.is_null() {
        return std::ptr::null();
    }
    // SAFETY: the caller promises a live host table; its version and size come first in any build's.
    let (version, size) = unsafe { ((*host).api_version, (*host).size) };
    // The size exactly (review R3): a smaller table lacks functions the plugin calls, and the ABI's other
    // structs carry no size of their own, so another build of them would be written and read wrongly.
    // SAFETY: as above; read once the size says the field is there (R7 review A3: the other structs).
    if version != API_VERSION || size != size_of::<NcHost>() || unsafe { (*host).abi } != api::ABI {
        return std::ptr::null();
    }
    let generation = program::loaded(host);
    // Its texts first: `new` may already show some.
    // SAFETY: as above, on the plugin's thread.
    unsafe { lang::read(host) };
    let Ok(plugin) = catch_unwind(|| P::new(Host { table: host })) else {
        program::released(generation);
        return std::ptr::null();
    };
    let table = Box::into_raw(Box::new(NcPlugin {
        api_version: API_VERSION,
        size: size_of::<NcPlugin>(),
        abi: api::ABI,
        state: std::ptr::null_mut(),
        info: info::<P>,
        item_count: items::item_count::<P>,
        item: items::item::<P>,
        run_item: items::run_item::<P>,
        last_error: last_error::<P>,
        release: release::<P>,
        list: panel::list::<P>,
        panel_info: panel::panel_info::<P>,
        close_panel: panel::close_panel::<P>,
        stat: files::stat::<P>,
        read: files::read::<P>,
        write: files::write::<P>,
        make_dir: files::make_dir::<P>,
        rename: files::rename::<P>,
        remove: files::remove::<P>,
        panel_key: keys::panel_key::<P>,
        put: put::put::<P>,
        delete_files: own_ops::delete_files::<P>,
        make_folder: own_ops::make_folder::<P>,
        open_new: own_ops::open_new::<P>,
        process_host_file: own_ops::process_host_file::<P>,
        open_command: open::open_command::<P>,
        open_file: open::open_file::<P>,
        find_list: open::find_list::<P>,
        set_times: files::set_times::<P>,
        synchro: program::synchro::<P>,
        get: get::get::<P>,
        editor_key: editor::editor_key::<P>,
        language: lang::language::<P>,
        transfer_settings: transfer::transfer_settings::<P>,
        checksum: transfer::checksum::<P>,
        view: crate::view::view::<P>,
        coming: files::coming::<P>,
    }));
    let state = Box::into_raw(Box::new(State {
        table,
        host,
        generation,
        plugin,
        kept: Kept::default(),
        labels: Default::default(),
        entries: Vec::new(),
        modes: Vec::new(),
        keys: Vec::new(),
        info_lines: Vec::new(),
        view_pixels: Vec::new(),
        error: String::new(),
    }));
    // SAFETY: the table was just boxed; it is the host's until `release` frees it with the state.
    unsafe {
        (*table).state = state.cast();
    }
    table
}
