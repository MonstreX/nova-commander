//! The languages chosen and the texts of the interface's: the process's (FAR's `Opt.strLanguage` and
//! `far_language::instance()`), each test thread's own in tests. A language's texts are read once and
//! kept for the program's life, so a text handed out stays valid when the language changes again
//! (one table per language chosen, never more).

use std::collections::HashMap;

use super::files::{self, Language};
use super::{Chosen, ENGLISH, Place, first_language};

type Texts = HashMap<&'static str, &'static str>;

#[derive(Debug)]
struct State {
    place: Place,
    main: String,
    help: String,
    /// The texts shown: none for the code's English.
    texts: Option<&'static Texts>,
    /// The languages read before, by their names in lower case.
    loaded: HashMap<String, Option<&'static Texts>>,
    /// Why the start's language could not be read, told after the first screen (L4).
    start_error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            place: Place::default(),
            main: ENGLISH.to_string(),
            help: ENGLISH.to_string(),
            texts: None,
            loaded: HashMap::new(),
            start_error: None,
        }
    }
}

#[cfg(not(test))]
static STATE: std::sync::LazyLock<std::sync::RwLock<State>> =
    std::sync::LazyLock::new(Default::default);

#[cfg(not(test))]
fn read<R>(look: impl FnOnce(&State) -> R) -> R {
    look(
        &STATE
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[cfg(not(test))]
fn write<R>(change: impl FnOnce(&mut State) -> R) -> R {
    change(
        &mut STATE
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[cfg(test)]
thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::default();
}

#[cfg(test)]
fn read<R>(look: impl FnOnce(&State) -> R) -> R {
    STATE.with(|state| look(&state.borrow()))
}

#[cfg(test)]
fn write<R>(change: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|state| change(&mut state.borrow_mut()))
}

/// The text of `key` in the language chosen; none: the code's English.
pub(super) fn text_of(key: &str) -> Option<&'static str> {
    read(|state| state.texts.and_then(|texts| texts.get(key).copied()))
}

/// The program's start: the languages of the settings, a first start's (none named) by the user's
/// own (`user`: an ISO 639 code, far2l's `ru_RU` check); the interface's texts read. A file that cannot
/// be read (or none of that language) leaves English shown and the name kept, the reason kept for
/// [`take_start_error`]; a first start's guess with no such file is English, nothing to tell (a
/// copy of the program without its language files). Returns the languages chosen, to be saved.
pub fn start(main: &str, help: &str, place: Place, user: &str) -> Chosen {
    let guessed = main.trim().is_empty();
    let first = first_language(user);
    let pick = |name: &str| {
        if name.trim().is_empty() {
            first.to_string()
        } else {
            name.to_string()
        }
    };
    let (main, help) = (pick(main), pick(help));
    write(|state| state.place = place);
    if let Err(error) = choose_main(&main) {
        let (kept, error) = match guessed {
            true => (ENGLISH.to_string(), None),
            false => (main, Some(error)),
        };
        write(|state| {
            state.main = kept;
            state.start_error = error;
        });
    }
    choose_help(&help);
    chosen()
}

/// Why the start's language could not be read, once (the program tells it after its first screen).
pub fn take_start_error() -> Option<String> {
    write(|state| state.start_error.take())
}

/// Options > Languages' first menu: `name` becomes the interface's language at once, its texts
/// read (FAR's `far_language::load`); an error leaves the language as it was.
pub fn choose_main(name: &str) -> Result<(), String> {
    let id = name.to_lowercase();
    let known = read(|state| state.loaded.get(&id).copied());
    let texts = match known {
        Some(texts) => texts,
        None => {
            let place = read(|state| state.place.clone());
            let named = |one: &files::Language| one.name.eq_ignore_ascii_case(name);
            if !files::is_english(name) && !files::languages(&place.program).iter().any(named) {
                return Err(crate::lang::msg!(
                    LangNoFile,
                    "No readable language file of {0} in {1}"
                )
                .fill(&[&name, &place.program.display()]));
            }
            let texts = files::texts(&place, name, Some(files::ENGLISH_FILE))?.map(kept);
            write(|state| state.loaded.insert(id, texts));
            texts
        }
    };
    write(|state| {
        state.main = name.to_string();
        state.texts = texts;
    });
    Ok(())
}

/// Options > Languages' second menu: the help's language.
pub fn choose_help(name: &str) {
    write(|state| state.help = name.to_string());
}

/// The languages chosen.
pub fn chosen() -> Chosen {
    read(|state| Chosen {
        main: state.main.clone(),
        help: state.help.clone(),
    })
}

/// The settings' folder, where the user's `.custom` files come last (a plugin's too).
pub fn settings_folder() -> std::path::PathBuf {
    read(|state| state.place.settings.clone())
}

/// The program's folder, where its language and help files are.
pub fn program_folder() -> std::path::PathBuf {
    read(|state| state.place.program.clone())
}

/// The interface's languages: the files beside the program, English always.
pub fn interface_languages() -> Vec<Language> {
    files::languages(&read(|state| state.place.program.clone()))
}

/// Texts kept for the program's life (`State`'s note).
fn kept(texts: HashMap<String, String>) -> &'static Texts {
    let texts: Texts = (texts.into_iter())
        .map(|(key, text)| (&*key.leak(), &*text.leak()))
        .collect();
    Box::leak(Box::new(texts))
}
