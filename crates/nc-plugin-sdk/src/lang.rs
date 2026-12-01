//! The plugin's texts in the language chosen (ADR-0033, API 12; FAR's `GetMsg`): each text the user
//! sees is `msg!(Key, "English")`, its key and its English; the host reads the plugin's language files
//! (`<Plugin>Rus.lng` beside its library, FAR's format) and hands their texts by key as the plugin
//! starts and when the language changes ([`NcHost::texts`]); a key the language has not shows its
//! English. A text is looked up where it is shown, from any of the plugin's threads, so a change shows
//! at once; a language's texts are kept while the library is loaded (one table per language chosen), so
//! a text handed out stays valid. The English file (`<Plugin>Eng.lng`) is made from the code (`xtask`).
//!
//! In the SDK's own tests each thread has its own texts.

use std::collections::HashMap;
use std::fmt;

use crate::api::{NcHost, NcStr, NcText};

/// A text the user sees: its key in the plugin's language files and its English ([`msg!`]).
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
        text_of(self.key).unwrap_or(self.english)
    }

    /// The text with `{0}`, `{1}`... given `arguments` in turn (`{}`: the next one; `{{` and `}}`: the
    /// braces), so a language may put them in its own order.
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

/// A text the user sees: `msg!(AlignTitle, "Align block")`, the key and the English (the plugin's
/// English language file is made from these, `xtask`); usable in a `const`, the language's text taken
/// where it is shown. A key names one text in the plugin.
#[macro_export]
macro_rules! msg {
    ($key:ident, $english:literal) => {
        $crate::Msg::new(stringify!($key), $english)
    };
}

/// The form of a word after `count` (English: "file", "files", "files"; Russian: "файл", "файла",
/// "файлов"): a language's by FAR's rule (`copy.cpp`'s endings) - `one` after 1, 21, 31..., `many`
/// after 0, 5..9 and 11..19, `few` otherwise; the code's English (`one` not translated) by English's,
/// `one` after 1 only (L4: "21 files", not FAR's "21 file").
pub fn plural(count: u64, [one, few, many]: [Msg; 3]) -> &'static str {
    if text_of(one.key).is_none() {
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

type Texts = HashMap<&'static str, &'static str>;

/// The texts shown (none: the code's English) and the languages read before, by their names in
/// lower case.
#[derive(Debug, Default)]
struct Tables {
    shown: Option<&'static Texts>,
    loaded: HashMap<String, Option<&'static Texts>>,
}

#[cfg(not(test))]
static TABLES: std::sync::LazyLock<std::sync::RwLock<Tables>> =
    std::sync::LazyLock::new(Default::default);

#[cfg(not(test))]
fn with_tables<R>(look: impl FnOnce(&mut Tables) -> R) -> R {
    look(
        &mut TABLES
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[cfg(not(test))]
fn text_of(key: &str) -> Option<&'static str> {
    let tables = TABLES
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tables.shown.and_then(|texts| texts.get(key).copied())
}

#[cfg(test)]
thread_local! {
    static TABLES: std::cell::RefCell<Tables> = std::cell::RefCell::default();
}

#[cfg(test)]
fn with_tables<R>(look: impl FnOnce(&mut Tables) -> R) -> R {
    TABLES.with(|tables| look(&mut tables.borrow_mut()))
}

#[cfg(test)]
fn text_of(key: &str) -> Option<&'static str> {
    with_tables(|tables| tables.shown.and_then(|texts| texts.get(key).copied()))
}

/// `NcPlugin::language`: the language chosen changed, its texts read again.
pub(crate) unsafe extern "C" fn language<P: crate::Plugin>(raw: *mut std::ffi::c_void) {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { crate::state::<P>(raw) };
    // SAFETY: the host's table lives while the plugin is loaded; called on the plugin's thread.
    unsafe { read(state.host) };
}

/// The texts of the language chosen asked of the host and shown from now on: a language read before
/// keeps its table; the host's failure leaves the texts as they were.
///
/// # Safety
/// `host` is the host's live table, called on the plugin's thread.
pub(crate) unsafe fn read(host: *const NcHost) {
    let mut language = NcStr::EMPTY;
    let mut texts: *const NcText = std::ptr::null();
    let mut count = 0;
    // SAFETY: the caller promises the host's live table; the answers live until the next call to it.
    let asked = unsafe {
        ((*host).texts)(
            (*host).context,
            &raw mut language,
            &raw mut texts,
            &raw mut count,
        )
    };
    if asked != 0 {
        return;
    }
    // SAFETY: the host's answer, valid until the plugin's next call to it: copied before.
    let name = unsafe { language.as_str() }.to_lowercase();
    let pairs: &[NcText] = if count == 0 || texts.is_null() {
        &[]
    } else {
        // SAFETY: `count` texts at `texts`, the host's until the next call.
        unsafe { std::slice::from_raw_parts(texts, count) }
    };
    // A language read before keeps its table while the host's texts are the same; texts changed since
    // (its `.lng.custom` edited, then the language chosen again) make a new one (review R1v A8: the old
    // texts stayed until the plugin was loaded again). The old table stays: its texts may be in use.
    let known = with_tables(|tables| tables.loaded.get(&name).copied());
    let table = match known {
        Some(table) if same_texts(table, pairs) => table,
        _ => {
            let table = (!pairs.is_empty()).then(|| kept(pairs));
            with_tables(|tables| tables.loaded.insert(name, table));
            table
        }
    };
    with_tables(|tables| tables.shown = table);
}

/// Whether `table` holds just the host's texts `pairs`.
fn same_texts(table: Option<&'static Texts>, pairs: &[NcText]) -> bool {
    let Some(table) = table else {
        return pairs.is_empty();
    };
    table.len() == pairs.len()
        && pairs.iter().all(|pair| {
            // SAFETY: the host's texts, valid until the plugin's next call to it.
            let (key, text) = unsafe { (pair.key.as_str(), pair.text.as_str()) };
            table.get(key).is_some_and(|kept| **kept == *text)
        })
}

/// The host's texts kept while the library is loaded (the module's note).
fn kept(pairs: &[NcText]) -> &'static Texts {
    let texts: Texts = (pairs.iter())
        .map(|pair| {
            // SAFETY: the host's texts, valid until the plugin's next call to it: copied here.
            let (key, text) = unsafe { (pair.key.as_str(), pair.text.as_str()) };
            (&*key.to_string().leak(), &*text.to_string().leak())
        })
        .collect();
    Box::leak(Box::new(texts))
}

#[cfg(test)]
#[path = "lang_tests.rs"]
pub(crate) mod tests;
