//! A plugin's texts in the language chosen (`NcHost::texts`, API 12; FAR's `GetMsg`, ADR-0033): the
//! host reads the plugin's language files in its folder (`lang::plugin_texts`: the file whose header
//! names the language, the user's `.custom` over it) each time the plugin asks, as it starts and when
//! the language changes (`NcPlugin::language`, FAR's `ReloadLanguage`).

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use nc_plugin_api::{NcStr, NcText};

use super::calls::context;

/// The language the plugin's texts are read in, and the last answer, whose texts the plugin reads.
#[derive(Debug, Default)]
pub struct Language {
    /// The language chosen, by its name (FAR's `Language.Main`).
    chosen: RefCell<String>,
    /// The settings' folder, where the user's `.custom` files come last.
    settings: PathBuf,
    answer: RefCell<Answer>,
}

#[derive(Debug, Default)]
struct Answer {
    name: String,
    texts: Vec<(String, String)>,
    raw: Raw,
}

/// The texts as the plugin reads them: pointers into the answer's own strings.
#[derive(Debug, Default)]
struct Raw(Vec<NcText>);

// SAFETY: the pointers are into the strings of the answer they belong to (their heap buffers stay
// where they are as it moves): the context moves to the plugin's thread before any is made, and only
// that thread reads them.
unsafe impl Send for Raw {}

impl Language {
    pub fn new(chosen: &str, settings: &Path) -> Self {
        Self {
            chosen: RefCell::new(chosen.to_string()),
            settings: settings.to_path_buf(),
            answer: RefCell::default(),
        }
    }

    /// The language chosen is now `name`: the plugin's next `texts` reads it.
    pub fn choose(&self, name: &str) {
        self.chosen.replace(name.to_string());
    }
}

/// `NcHost::texts`.
pub unsafe extern "C" fn texts(
    context: *mut c_void,
    language: *mut NcStr,
    texts: *mut *const NcText,
    count: *mut usize,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        // Another thread of the plugin's (review R45).
        return -1;
    };
    let state = &context.language;
    let chosen = state.chosen.borrow().clone();
    let found = crate::lang::plugin_texts(Path::new(&context.folder), &state.settings, &chosen);
    let found = match found {
        Ok(found) => found.unwrap_or_default(),
        Err(error) => {
            context.log.write(&error);
            return -1;
        }
    };
    let mut answer = state.answer.borrow_mut();
    let answer = &mut *answer;
    answer.name = chosen;
    answer.texts = found.into_iter().collect();
    answer.raw = Raw((answer.texts.iter())
        .map(|(key, text)| NcText {
            key: NcStr::new(key),
            text: NcStr::new(text),
        })
        .collect());
    // SAFETY: the plugin hands writable places or null; the texts stay in the context until its next
    // `texts` replaces them.
    unsafe {
        if !language.is_null() {
            language.write(NcStr::new(&answer.name));
        }
        if !texts.is_null() {
            texts.write(answer.raw.0.as_ptr());
        }
        if !count.is_null() {
            count.write(answer.raw.0.len());
        }
    }
    0
}

#[cfg(test)]
#[path = "language_calls_tests.rs"]
mod tests;
