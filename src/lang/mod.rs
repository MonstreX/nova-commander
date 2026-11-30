//! The interface's languages (ADR-0033), as FAR's language files (`far/language.cpp`): each text the
//! user sees is `msg!(Key, "English")`, its key and its English; the language chosen (Options >
//! Languages, `language.main`) gives the text of each key from its file (`NovaRus.lng`, FAR's format
//! read by key: `lang::files`), the user's `<file>.lng.custom` over it, the English for a key missing.
//! The English file (`NovaEng.lng`) is made from the code (`xtask`), so English is never read back.
//!
//! The language is the process's, as FAR's (`Opt.strLanguage`, `far_language::instance()`): a text is
//! looked up where it is shown, so a change shows at once. Each test thread has a language of its
//! own, English unless the test chooses another, so tests running together never see another's.

mod files;
mod state;

use std::fmt;
use std::path::PathBuf;

pub use files::Language;
pub use state::{
    choose_help, choose_main, chosen, interface_languages, program_folder, settings_folder, start,
    take_start_error,
};

/// A plugin's texts (ADR-0033, L3; FAR's `GetMsg` reading the plugin's own files): those of
/// `language` among the language files in its `folder`, the user's `<file>.custom` beside them or in
/// `settings` over them; `None` when its own English is shown.
pub fn plugin_texts(
    folder: &std::path::Path,
    settings: &std::path::Path,
    language: &str,
) -> Result<Option<std::collections::HashMap<String, String>>, String> {
    let place = Place {
        program: folder.to_path_buf(),
        settings: settings.to_path_buf(),
    };
    files::texts(&place, language, None)
}

/// A text the user sees: its key in the language files and its English (`msg!`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Msg {
    key: &'static str,
    english: &'static str,
}

impl Msg {
    pub const fn new(key: &'static str, english: &'static str) -> Self {
        Self { key, english }
    }

    pub fn key(self) -> &'static str {
        self.key
    }

    /// The text in the language chosen; its English when the language has none for the key.
    pub fn text(self) -> &'static str {
        state::text_of(self.key).unwrap_or(self.english)
    }

    /// The text with `{0}`, `{1}`... given `arguments` in turn (`{{` and `}}`: the braces), so a
    /// language may put them in its own order.
    pub fn fill(self, arguments: &[&dyn fmt::Display]) -> String {
        fill(self.text(), arguments)
    }
}

impl std::ops::Deref for Msg {
    type Target = str;

    fn deref(&self) -> &str {
        self.text()
    }
}

/// Shown as its text, a width and an alignment asked for kept (`{:<8}`).
impl fmt::Display for Msg {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.pad(self.text())
    }
}

/// A text compared with a string as it is shown.
impl PartialEq<&str> for Msg {
    fn eq(&self, other: &&str) -> bool {
        self.text() == *other
    }
}

impl PartialEq<Msg> for &str {
    fn eq(&self, other: &Msg) -> bool {
        *self == other.text()
    }
}

impl PartialEq<Msg> for String {
    fn eq(&self, other: &Msg) -> bool {
        self == other.text()
    }
}

impl From<Msg> for String {
    fn from(text: Msg) -> Self {
        text.text().to_string()
    }
}

/// A text the user sees: `msg!(CopyTitle, "Copy")`, the key and the English (the English language
/// file is made from these, `xtask`); usable in a `const`, the language's text taken where it is shown.
macro_rules! msg {
    ($key:ident, $english:literal) => {
        $crate::lang::Msg::new(stringify!($key), $english)
    };
}
pub(crate) use msg;

/// `template` with `{N}` replaced by the `N`th of `arguments` and `{}` by the next one in turn (FAR's
/// `format` places; `{{`, `}}`: a brace); a place with no argument is left as it is written.
fn fill(template: &str, arguments: &[&dyn fmt::Display]) -> String {
    let mut filled = String::with_capacity(template.len());
    let mut rest = template;
    let mut next = 0;
    while let Some(at) = rest.find(['{', '}']) {
        filled.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            filled.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let place = (tail.strip_prefix('{'))
            .and_then(|inner| inner.split_once('}'))
            .and_then(|(number, after)| {
                let number = if number.is_empty() {
                    next += 1;
                    next - 1
                } else {
                    number.parse::<usize>().ok()?
                };
                Some((number, after))
            });
        match place.and_then(|(number, after)| Some((arguments.get(number)?, after))) {
            Some((argument, after)) => {
                filled.push_str(&argument.to_string());
                rest = after;
            }
            None => {
                filled.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    filled.push_str(rest);
    filled
}

/// The ending of "item" after `count` (FAR's `copy.cpp`: `MCMLItems0` after 1, 21, 31...;
/// `MCMLItemsS` after 0, 5..9 and 11..19; `MCMLItemsA` otherwise): English "", "s", "s"; Russian
/// "", "а", "ов".
pub fn items_ending(count: usize) -> &'static str {
    let count = u64::try_from(count).unwrap_or(u64::MAX);
    plural(
        count,
        [
            msg!(CMLItems0, ""),
            msg!(CMLItemsA, "s"),
            msg!(CMLItemsS, "s"),
        ],
    )
}

/// The form of a word after `count` (English: "file", "files", "files"; Russian: "файл", "файла",
/// "файлов"): a language's by FAR's rule (`copy.cpp`'s endings) - `one` after 1, 21, 31..., `many`
/// after 0, 5..9 and 11..19, `few` otherwise; the code's English (`one` not translated) by English's,
/// `one` after 1 only (L4: "21 files", not FAR's "21 file").
pub fn plural(count: u64, [one, few, many]: [Msg; 3]) -> &'static str {
    if state::text_of(one.key).is_none() {
        return if count == 1 { one.text() } else { many.text() };
    }
    let last = count % 10;
    let teen = count % 100 / 10 == 1;
    if teen || last >= 5 || last == 0 {
        many.text()
    } else if last == 1 {
        one.text()
    } else {
        few.text()
    }
}

/// A sentence on `count` things in its form for the count ([`plural`]), the count at its `{0}`.
pub fn counted(count: usize, forms: [Msg; 3]) -> String {
    let count = u64::try_from(count).unwrap_or(u64::MAX);
    fill(plural(count, forms), &[&count])
}

/// Where the language files are: the program's own folder (its `*.lng`, FAR's place) and the
/// settings' folder (a `<file>.lng.custom` there comes first, FAR's profile).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Place {
    pub program: PathBuf,
    pub settings: PathBuf,
}

/// The two languages chosen: the interface's and the help's (FAR's `Language.Main`, `Language.Help`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub main: String,
    pub help: String,
}

/// The language every text is written in in the code, FAR's fallback.
pub const ENGLISH: &str = "English";
/// The language a Russian user starts in (far2l's `ru_RU`, ADR-0033).
pub const RUSSIAN: &str = "Russian";

/// The languages a first start takes for a user whose interface speaks `user` (an ISO 639 code, as
/// `platform::locale::user_language` gives it): Russian for Russian, English otherwise.
pub fn first_language(user: &str) -> &'static str {
    if user.eq_ignore_ascii_case("ru") {
        RUSSIAN
    } else {
        ENGLISH
    }
}

#[cfg(test)]
mod tests;
