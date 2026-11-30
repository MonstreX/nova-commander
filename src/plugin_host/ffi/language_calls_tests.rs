//! A plugin's texts as its thread asks the host: its folder's file of the language chosen, the user's
//! `.custom` in the settings over it, none for its own English, the language changed at once.

use std::collections::BTreeMap;
use std::sync::mpsc::channel;

use super::*;
use crate::plugin_host::ffi::{HostContext, text};
use crate::plugin_host::log::PluginLog;

/// A plugin's context with its folder and the settings' folder under `temp`, the language `chosen`.
fn context(temp: &Path, chosen: &str) -> HostContext {
    let (sender, _events) = channel();
    // Under the test program's file: a folder that cannot be made, so nothing is ever written.
    let log = PluginLog::new(&std::env::current_exe().unwrap().join("Logs"), "align");
    HostContext::new("align", sender, &temp.join("align"), log)
        .with_language(chosen, &temp.join("settings"))
}

/// The texts as the plugin reads them: the language's name and its texts by key.
fn asked(context: &HostContext) -> Option<(String, BTreeMap<String, String>)> {
    let mut language = NcStr::EMPTY;
    let mut texts: *const NcText = std::ptr::null();
    let mut count = 0;
    let raw = std::ptr::from_ref(context).cast_mut().cast();
    // SAFETY: the context lives through the call, made on this thread; the answer is copied before
    // the next call.
    let answered = unsafe { self::texts(raw, &raw mut language, &raw mut texts, &raw mut count) };
    if answered != 0 {
        return None;
    }
    let pairs = if count == 0 {
        &[][..]
    } else {
        // SAFETY: `count` texts at `texts`, valid until the next call.
        unsafe { std::slice::from_raw_parts(texts, count) }
    };
    let pairs = (pairs.iter())
        .map(|pair| (text(pair.key), text(pair.text)))
        .collect();
    Some((text(language), pairs))
}

#[test]
fn the_plugins_file_of_the_language_chosen_by_key_the_users_custom_over_it() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("align");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(temp.path().join("settings")).unwrap();
    std::fs::write(
        folder.join("AlignEng.lng"),
        ".Language=English,English\nAlignTitle=\"Align block\"\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("AlignRus.lng"),
        ".Language=Russian,Russian (Русский)\nAlignTitle=\"Выровнять блок\"\nAlignMargin=\"&Отступ\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("settings").join("AlignRus.lng.custom"),
        "AlignMargin=\"Мой отступ\"\n",
    )
    .unwrap();
    let context = context(temp.path(), "Russian");
    let (name, texts) = asked(&context).unwrap();
    assert_eq!(name, "Russian");
    assert_eq!(texts["AlignTitle"], "Выровнять блок");
    assert_eq!(texts["AlignMargin"], "Мой отступ", "the user's custom file");

    context.language.choose("English");
    let (name, texts) = asked(&context).unwrap();
    assert_eq!(name, "English");
    assert!(texts.is_empty(), "its own English: {texts:?}");
}

#[test]
fn a_plugin_without_files_keeps_its_english_and_another_thread_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let context = context(temp.path(), "Russian");
    let (name, texts) = asked(&context).unwrap();
    assert_eq!(name, "Russian");
    assert!(texts.is_empty());
    let _ = context.thread.set(std::thread::current().id());
    let address = std::ptr::from_ref(&context) as usize;
    let other = std::thread::spawn(move || {
        let mut count = 0;
        // SAFETY: the context outlives this thread (joined below); the call must not touch it.
        unsafe {
            self::texts(
                address as *mut c_void,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut count,
            )
        }
    });
    assert_eq!(
        other.join().unwrap(),
        -1,
        "review R45: the plugin's own thread only"
    );
}
