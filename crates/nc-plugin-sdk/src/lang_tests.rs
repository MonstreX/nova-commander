use std::ffi::c_void;

use super::*;
use crate::api::API_VERSION;

/// The host's texts: none until a language is chosen; -1 when it fails.
pub(crate) unsafe extern "C" fn no_texts(
    _context: *mut c_void,
    _language: *mut NcStr,
    _texts: *mut *const NcText,
    count: *mut usize,
) -> i32 {
    // SAFETY: the SDK passes a place for the count.
    unsafe { *count = 0 };
    0
}

/// What a fake host answers: the language's name and its texts.
struct Fake {
    language: std::cell::Cell<&'static str>,
    texts: Vec<NcText>,
    fails: bool,
}

impl Fake {
    fn new(language: &'static str, texts: Vec<NcText>, fails: bool) -> Self {
        Self {
            language: std::cell::Cell::new(language),
            texts,
            fails,
        }
    }
}

unsafe extern "C" fn fake_texts(
    context: *mut c_void,
    language: *mut NcStr,
    texts: *mut *const NcText,
    count: *mut usize,
) -> i32 {
    // SAFETY: the test's fake, alive through the call.
    let fake = unsafe { &*context.cast::<Fake>() };
    if fake.fails {
        return -1;
    }
    let english = fake.language.get() == "English";
    // SAFETY: the SDK passes places for the answers.
    unsafe {
        *language = NcStr::new(fake.language.get());
        *texts = fake.texts.as_ptr();
        *count = if english { 0 } else { fake.texts.len() };
    }
    0
}

struct Titled;

impl crate::Plugin for Titled {
    fn new(_host: crate::Host) -> Self {
        Self
    }

    fn info(&self) -> crate::Info {
        crate::Info {
            title: TITLE.to_string(),
            ..crate::Info::default()
        }
    }
}

#[test]
fn the_plugin_starts_with_the_hosts_texts_and_reads_them_again_when_told() {
    let fake = Fake::new("Russian", vec![pair("AlignTitle", "Выровнять блок")], false);
    let host = NcHost {
        context: std::ptr::from_ref(&fake).cast_mut().cast(),
        texts: fake_texts,
        ..crate::tests::host(API_VERSION)
    };
    let title = |table: *const crate::api::NcPlugin| {
        // SAFETY: the table's own state, one call at a time, before its release.
        let info = unsafe { ((*table).info)((*table).state) };
        crate::tests::text(info.title)
    };
    // SAFETY: the host and its fake live until the plugin is released at the end; one call at a time.
    unsafe {
        let table = crate::entry::<Titled>(&raw const host);
        assert_eq!(title(table), "Выровнять блок", "read as it starts");
        fake.language.set("English");
        ((*table).language)((*table).state);
        assert_eq!(title(table), "Align block", "told the language changed");
        ((*table).release)((*table).state);
    }
}

fn pair(key: &'static str, text: &'static str) -> NcText {
    NcText {
        key: NcStr::new(key),
        text: NcStr::new(text),
    }
}

/// The texts of `fake` read as the plugin starts or the language changes.
fn read_from(fake: &Fake) {
    let table = NcHost {
        context: std::ptr::from_ref(fake).cast_mut().cast(),
        texts: fake_texts,
        ..crate::tests::host(API_VERSION)
    };
    // SAFETY: the table and its fake live through the call, on this thread.
    unsafe { read(&raw const table) };
}

const TITLE: Msg = Msg::new("AlignTitle", "Align block");
const MARGIN: Msg = Msg::new("AlignMargin", "Right &margin");

#[test]
fn a_text_is_its_english_until_the_host_gives_the_language() {
    assert_eq!(TITLE.text(), "Align block");
    assert_eq!(TITLE.key(), "AlignTitle");
    assert_eq!(TITLE, "Align block");
    assert_eq!(String::from(TITLE), "Align block");
    assert_eq!(
        format!("[{:<14}]", TITLE),
        "[Align block   ]",
        "a width kept"
    );
    assert_eq!(format!("[{:>12}]", TITLE), "[ Align block]");
}

#[test]
fn the_hosts_texts_are_shown_a_key_missing_in_english_and_a_change_at_once() {
    let russian = Fake::new("Russian", vec![pair("AlignTitle", "Выровнять блок")], false);
    read_from(&russian);
    assert_eq!(TITLE.text(), "Выровнять блок");
    assert_eq!(format!("{TITLE}"), "Выровнять блок");
    assert_eq!(&*MARGIN, "Right &margin", "a key the language has not");

    let english = Fake::new("English", Vec::new(), false);
    read_from(&english);
    assert_eq!(TITLE.text(), "Align block", "English: the code's");

    // A text handed out stays valid whatever is read after it.
    read_from(&russian);
    let handed = TITLE.text();
    let same = Fake::new("russian", vec![pair("AlignTitle", "Выровнять блок")], false);
    read_from(&same);
    assert!(
        std::ptr::eq(TITLE.text(), handed),
        "the same texts: the same table"
    );
    // Review R1v A8: texts changed since (a `.lng.custom` edited) are shown, not the first ones.
    let changed = Fake::new("russian", vec![pair("AlignTitle", "Other")], false);
    read_from(&changed);
    assert_eq!(TITLE.text(), "Other");
    assert_eq!(handed, "Выровнять блок");
}

#[test]
fn the_hosts_failure_leaves_the_texts_as_they_were() {
    let russian = Fake::new(
        "Russian",
        vec![pair("AlignMargin", "&Отступ справа")],
        false,
    );
    read_from(&russian);
    let failing = Fake::new("English", Vec::new(), true);
    read_from(&failing);
    assert_eq!(MARGIN.text(), "&Отступ справа");
}

#[test]
fn a_text_fills_its_places_in_the_languages_order() {
    let found = Msg::new("Found", "{0} of {1}");
    assert_eq!(found.fill(&[&3, &7]), "3 of 7");
    let russian = Fake::new(
        "Russian",
        vec![pair("Found", "из {1} найдено {0}, {{ok}} {}{}")],
        false,
    );
    read_from(&russian);
    assert_eq!(found.fill(&[&3, &7]), "из 7 найдено 3, {ok} 37");
    assert_eq!(
        Msg::new("Lone", "{2} {").fill(&[&1]),
        "{2} {",
        "no argument"
    );
}

#[test]
fn a_counted_sentence_takes_its_form_and_the_count() {
    let forms = [
        Msg::new("One", "{0} файл"),
        Msg::new("Few", "{0} файла"),
        Msg::new("Many", "{0} файлов"),
    ];
    let english: Vec<String> = [1, 2, 21].map(|count| counted(count, forms)).to_vec();
    assert_eq!(
        english,
        ["1 файл", "2 файлов", "21 файлов"],
        "untranslated: English's rule (L4)"
    );
    let forms_given = vec![
        pair("One", "{0} файл"),
        pair("Few", "{0} файла"),
        pair("Many", "{0} файлов"),
    ];
    read_from(&Fake::new("Russian", forms_given, false));
    let said: Vec<String> = [1, 2, 5, 11, 21, 22, 0, 112]
        .into_iter()
        .map(|count| counted(count, forms))
        .collect();
    assert_eq!(
        said,
        [
            "1 файл",
            "2 файла",
            "5 файлов",
            "11 файлов",
            "21 файл",
            "22 файла",
            "0 файлов",
            "112 файлов"
        ]
    );
    assert_eq!(plural(3, forms), "{0} файла");
}

#[test]
fn the_macro_names_the_key_and_the_english() {
    const BUILT: Msg = crate::msg!(Built, "Made by the macro");
    assert_eq!((BUILT.key(), BUILT.text()), ("Built", "Made by the macro"));
}
