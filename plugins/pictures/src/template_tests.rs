use super::*;

fn facts() -> Facts {
    Facts {
        name: "holiday.png".to_string(),
        folder: "C:\\photos\\".to_string(),
        width: 640,
        height: 480,
        bits: 24,
        format: "PNG".to_string(),
        pages: 1,
        zoom: 50,
        millis: 12,
        index: 2,
        count: 5,
        ..Facts::default()
    }
}

#[test]
fn the_facts_are_printed_by_their_letters() {
    let f = facts();
    assert_eq!(print("\\W\u{d7}\\H\u{d7}\\Bb", &f), "640\u{d7}480\u{d7}24b");
    assert_eq!(print("\\W0 \\H0 \\B0", &f), "640 480 24");
    assert_eq!(print("\\N in \\Q", &f), "holiday.png in C:\\photos\\");
    assert_eq!(print("\\Z% \\Tms \\E", &f), "50% 12ms 12+0+0+0");
    assert_eq!(print("\\I \\P \\F \\D \\R", &f), "2/5 1/1 PNG image cells");
    assert_eq!(print("a\\\\b\\Xc", &f), "a\\bc");
    assert_eq!(print("end\\", &f), "end");
    let sixel = Facts {
        display: "sixel",
        ..facts()
    };
    assert_eq!(print("\\R", &sixel), "sixel");
}

#[test]
fn decoding_hides_the_numbers() {
    let f = Facts {
        decoding: true,
        ..facts()
    };
    assert_eq!(print("\\Z \\T \\E \\I", &f), "? ? ? ?/?");
}

#[test]
fn conditions_show_their_text_only_when_the_fact_is_there() {
    let mut f = facts();
    assert_eq!(print("[\\{P p\\}]", &f), "[]");
    assert_eq!(print("[\\{p one page\\}]", &f), "[ one page]");
    f.pages = 3;
    f.page = 1;
    assert_eq!(print("[\\{P \\P\\}]", &f), "[ 2/3]");
    f.animated = true;
    assert_eq!(print("\\P", &f), "~3");
    assert_eq!(print("\\{S* \\}x", &f), "x");
    f.marked = true;
    assert_eq!(print("\\{S* \\}x", &f), "* x");
    assert_eq!(print("\\{C\\C\\}\\{M\\M\\}\\{F\\F\\}", &f), "PNG");
    assert_eq!(print("\\{t?\\}\\{T!\\}\\{w-\\}\\{W+\\}", &f), "!+");
}

#[test]
fn conditions_nest() {
    let mut f = facts();
    assert_eq!(print("\\{T a\\{P b\\} c\\} d", &f), " a c d");
    f.decoding = true;
    assert_eq!(print("\\{T a\\{P b\\} c\\} d", &f), " d");
    assert_eq!(print("\\{I \\I\\}", &f), "");
    assert_eq!(print("\\{T unclosed", &f), "");
}

#[test]
fn a_long_name_is_cut_keeping_its_extension() {
    assert_eq!(cut_name("short.png", 12), "short.png");
    assert_eq!(cut_name("a_very_long_name.jpeg", 12), "a_very_…jpeg");
    assert_eq!(cut_name("a_very_long_name_without", 12), "a_very_long…");
    assert_eq!(cut_name("name.extensionthatislong", 12), "name.extens…");
    assert_eq!(cut_name("abcdefghijklmnopq.png", 5), "abcdefgh…png");
    let f = Facts {
        name: "a_very_long_name.jpeg".to_string(),
        ..facts()
    };
    assert_eq!(print("\\NL12|", &f), "a_very_…jpeg|");
    assert_eq!(print("\\NL|", &f), "a_very_…jpeg|");
}
