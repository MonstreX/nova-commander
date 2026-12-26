//! The host's functions beyond the panels and the windows (API 3, P6.0e; FAR's `AdvControl`,
//! `FileFilterControl`, `CopyToClipboard`, `ShowHelp`): `NcHost::synchro` (any thread), `post_keys`,
//! `screen`, `filter`, `clipboard`, `paste` (API 15), `clipboard_picture` (API 21), `panel_file` (API
//! 22) and `show_help` (the plugin's thread), each asked of the program as the panels' requests are and
//! its answer waited for.

use std::ffi::c_void;

use nc_plugin_api::{
    NcEntry, NcScreen, NcStr, PANEL_FILE_COPYING, PANEL_FILE_READY, PLUGINS_FIND, PLUGINS_LOAD,
    PLUGINS_UNLOAD, TRANSFER_MOVE, TRANSFER_UPLOAD,
};

use super::calls::{MOST_VALUES, context, shared, slice};
use super::panel_calls::entry;
use super::panel_control_calls::{ask, which};
use super::text;
use crate::plugin_host::Event;
use crate::plugin_host::panel_requests::{
    ClipboardPicture, PanelAnswer, PanelFile, PanelRequest, PluginsAction, TransferRequest,
};

/// `NcHost::synchro` (FAR's `ACTL_SYNCHRO`): any thread of the plugin's; the program sends the plugin's
/// thread the call back.
pub unsafe extern "C" fn synchro(context: *mut c_void, param: u64) {
    // SAFETY: the host's own context, handed back by the plugin; its sender is any thread's.
    let context = unsafe { shared(context) };
    // A plugin let go asks nothing of the program any more.
    if context.calls.is_let_go() {
        return;
    }
    let _ = context.events.send(Event::Synchro {
        plugin: context.plugin.to_string(),
        param,
    });
}

/// `request` asked on the plugin's thread: done (0) or not (-1).
fn done(raw: *mut c_void, request: PanelRequest) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { context(raw) }) else {
        return -1;
    };
    match ask(context, request) {
        Some(PanelAnswer::Done(true)) => 0,
        _ => -1,
    }
}

/// `NcHost::post_keys` (FAR's `ACTL_POSTKEYSEQUENCE`).
pub unsafe extern "C" fn post_keys(context: *mut c_void, keys: NcStr) -> i32 {
    done(context, PanelRequest::PostKeys(text(keys)))
}

/// `NcHost::transfer` (API 9, NetBox's "Transfer on background"): the copy handed to the program's
/// background tasks.
pub unsafe extern "C" fn transfer(
    context: *mut c_void,
    instance: NcStr,
    folder: NcStr,
    names: *const NcStr,
    count: usize,
    disk: NcStr,
    flags: u32,
) -> i32 {
    // R7 review A5: no names with a count is refused, not read from address zero; more than the most
    // read at once too (review R1v A3: read as none, an empty task was "started").
    if count > MOST_VALUES || (names.is_null() && count > 0) {
        return -1;
    }
    // SAFETY: the plugin promises `count` texts at `names`, alive through the call.
    let names = unsafe { slice(names, count) }
        .iter()
        .map(|name| text(*name));
    let request = PanelRequest::Transfer(Box::new(TransferRequest {
        instance: text(instance),
        folder: text(folder),
        names: names.collect(),
        disk: text(disk),
        upload: flags & TRANSFER_UPLOAD != 0,
        moving: flags & TRANSFER_MOVE != 0,
    }));
    done(context, request)
}

/// `NcHost::clipboard` (FAR's `CopyToClipboard`).
pub unsafe extern "C" fn clipboard(context: *mut c_void, value: NcStr) -> i32 {
    done(context, PanelRequest::Clipboard(text(value)))
}

/// `NcHost::paste` (API 15, FAR's `PasteFromClipboard`): the clipboard's text, empty when it holds
/// none, kept in the context until the next answer.
pub unsafe extern "C" fn paste(raw: *mut c_void, out: *mut NcStr) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { context(raw) }) else {
        return -1;
    };
    let Some(PanelAnswer::Text(pasted)) = ask(context, PanelRequest::Paste) else {
        return -1;
    };
    let mut answer = context.answer.borrow_mut();
    *answer = pasted;
    if !out.is_null() {
        // SAFETY: the plugin hands a writable `NcStr` or null; the text stays in the context until the
        // next answer replaces it.
        unsafe { out.write(NcStr::new(&answer)) };
    }
    0
}

/// The most pixels of a picture put on the clipboard (a camera's 134 megapixels), and of its PNG's bytes.
const MOST_PICTURE_PIXELS: usize = 1 << 27;
const MOST_PNG: usize = 1 << 30;

/// `NcHost::clipboard_picture` (API 21, U10b): the pixels and the PNG copied and put by the program;
/// pixels that are not the size's, or none, are refused.
pub unsafe extern "C" fn clipboard_picture(
    raw: *mut c_void,
    width: u32,
    height: u32,
    rgba: *const u8,
    png: *const u8,
    png_len: usize,
) -> i32 {
    let pixels = usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(usize::MAX);
    let sound = !rgba.is_null()
        && !png.is_null()
        && pixels > 0
        && pixels <= MOST_PICTURE_PIXELS
        && png_len > 0
        && png_len <= MOST_PNG;
    if !sound {
        return -1;
    }
    // SAFETY: the plugin hands `width * height * 4` bytes at `rgba` and `png_len` at `png`, alive
    // through the call; both are copied before it returns.
    let (rgba, png) = unsafe {
        (
            std::slice::from_raw_parts(rgba, pixels * 4).to_vec(),
            std::slice::from_raw_parts(png, png_len).to_vec(),
        )
    };
    let picture = ClipboardPicture {
        width,
        height,
        rgba,
        png,
    };
    done(raw, PanelRequest::ClipboardPicture(Box::new(picture)))
}

/// `NcHost::panel_file` (API 22, U13a): the panel's file on a disk, its path kept in the context until
/// the next answer.
pub unsafe extern "C" fn panel_file(
    raw: *mut c_void,
    which_raw: u32,
    name: NcStr,
    path: *mut NcStr,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { context(raw) }) else {
        return -1;
    };
    let Some(which) = which(which_raw) else {
        return -1;
    };
    let name = text(name);
    let here = match ask(context, PanelRequest::File { which, name }) {
        Some(PanelAnswer::File(PanelFile::Here(here))) => here,
        Some(PanelAnswer::File(PanelFile::Copying)) => return PANEL_FILE_COPYING,
        _ => return -1,
    };
    let mut answer = context.answer.borrow_mut();
    *answer = here;
    if !path.is_null() {
        // SAFETY: the plugin hands a writable `NcStr` or null; the text stays in the context until the
        // next answer replaces it.
        unsafe { path.write(NcStr::new(&answer)) };
    }
    PANEL_FILE_READY
}

/// `NcHost::show_help` (FAR's `ShowHelp`): the topic as a link into the plugin's file (none: its
/// contents, as FAR's `apiShowHelp`).
pub unsafe extern "C" fn show_help(raw: *mut c_void, topic: NcStr) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(folder) = (unsafe { context(raw) }).map(|context| context.folder.clone()) else {
        return -1;
    };
    let topic = Some(text(topic)).filter(|topic| !topic.is_empty());
    let topic = topic.unwrap_or_else(|| "Contents".to_string());
    let link = crate::plugin_host::windows::help_link(&folder, &topic).unwrap_or(topic);
    done(raw, PanelRequest::Help(link))
}

/// `NcHost::plugins_control` (FAR's `PluginsControl`); an action this build does not know: -1.
pub unsafe extern "C" fn plugins_control(context: *mut c_void, action: u32, value: NcStr) -> i32 {
    let action = match action {
        PLUGINS_FIND => PluginsAction::Find,
        PLUGINS_LOAD => PluginsAction::Load,
        PLUGINS_UNLOAD => PluginsAction::Unload,
        _ => return -1,
    };
    done(context, PanelRequest::Plugins(action, text(value)))
}

/// `NcHost::confirmation` (FAR's `FSSF_CONFIRMATIONS`): 1, 0, -1 for a name not known.
pub unsafe extern "C" fn confirmation(context: *mut c_void, name: NcStr) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    match ask(context, PanelRequest::Confirmation(text(name))) {
        Some(PanelAnswer::Confirms(Some(asks))) => i32::from(asks),
        _ => -1,
    }
}

/// `NcHost::match_masks` (FAR's `ProcessName` with `PN_CMPNAMELIST`): 1, 0, -1 for masks with errors.
pub unsafe extern "C" fn match_masks(context: *mut c_void, masks: NcStr, name: NcStr) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    let request = PanelRequest::MatchMasks {
        masks: text(masks),
        name: text(name),
    };
    match ask(context, request) {
        Some(PanelAnswer::Confirms(Some(matches))) => i32::from(matches),
        _ => -1,
    }
}

/// `NcHost::generate_name` (FAR's `ProcessName` with `PN_GENERATENAME`, API 24): the name made in the
/// context's answer until the plugin's next call.
pub unsafe extern "C" fn generate_name(
    raw: *mut c_void,
    name: NcStr,
    mask: NcStr,
    part: usize,
    out: *mut NcStr,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(raw) }) else {
        return -1;
    };
    let request = PanelRequest::GenerateName {
        name: text(name),
        mask: text(mask),
        part: (part > 0).then_some(part),
    };
    let Some(PanelAnswer::Text(made)) = ask(context, request) else {
        return -1;
    };
    let mut answer = context.answer.borrow_mut();
    *answer = made;
    if !out.is_null() {
        // SAFETY: the plugin hands a writable `NcStr` or null; the text stays in the context until the
        // next answer replaces it.
        unsafe { out.write(NcStr::new(&answer)) };
    }
    0
}

/// `NcHost::screen` (FAR's `ACTL_GETFARRECT`, `ACTL_GETFARHWND`).
pub unsafe extern "C" fn screen(context: *mut c_void, out: *mut NcScreen) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    let Some(PanelAnswer::Screen { columns, rows }) = ask(context, PanelRequest::Screen) else {
        return -1;
    };
    if !out.is_null() {
        let screen = NcScreen {
            columns: u32::from(columns),
            rows: u32::from(rows),
            window: crate::platform::process::console_window(),
        };
        // SAFETY: the plugin hands a writable place or null.
        unsafe { out.write(screen) };
    }
    0
}

/// `NcHost::filter` (FAR's `FileFilterControl` with `FFT_PANEL`).
pub unsafe extern "C" fn filter(
    context: *mut c_void,
    which_raw: u32,
    entries: *const NcEntry,
    count: usize,
    results: *mut u8,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    let Some(which) = which(which_raw) else {
        return -1;
    };
    // More than the most read at once: asked in batches (a larger one would be read as none).
    if count > MOST_VALUES || (count > 0 && (results.is_null() || entries.is_null())) {
        return -1;
    }
    // SAFETY: the plugin hands `count` entries at `entries` (not null when there are any, checked above),
    // their texts alive through the call; each is copied now.
    let raw = unsafe { slice(entries, count) };
    let entries = (raw.iter().enumerate())
        .map(|(at, raw)| entry(raw, at))
        .collect();
    let Some(PanelAnswer::Matches(matches)) = ask(context, PanelRequest::Filter { which, entries })
    else {
        return -1;
    };
    if matches.len() != count {
        return -1;
    }
    for (at, taken) in matches.into_iter().take(count).enumerate() {
        // SAFETY: the plugin hands `count` writable results; `at` is below it.
        unsafe { results.add(at).write(u8::from(taken)) };
    }
    0
}

#[cfg(test)]
#[path = "program_calls_tests.rs"]
mod tests;
