//! The prompt's codes, its cut, and the setting that turns the format on.

use super::*;
use crate::settings::Settings;

fn shown(format: &str, folder: &str, columns: usize) -> String {
    let facts = Facts {
        folder,
        pushed: 2,
        now: SystemTime::now(),
        administrator: &|| true,
        share: &|root| root.starts_with('N').then(|| r"\\server\share".to_string()),
    };
    read(format, &facts).fitted(columns)
}

#[test]
fn the_signs_are_cmds_and_an_unknown_code_is_nothing() {
    assert_eq!(shown("$a$b$c$f$G$l$q$s$$x$", "d", 80), "&|()><= $x$");
    assert_eq!(shown("a$~b$+", "d", 80), "ab++");
    assert_eq!(
        shown("ab$h$h$hc", "d", 80),
        "c",
        "nothing before: nothing goes"
    );
}

#[test]
fn the_administrator_is_told_between_the_two_signs() {
    assert_eq!(shown("$@[] x", "d", 80), "[Administrator] x");
    assert_eq!(
        shown("x$@[", "d", 80),
        "x",
        "without the second one nothing"
    );
}

#[test]
fn the_date_and_the_time_are_the_regions() {
    let (date, time) = locale::date_time(SystemTime::now(), true, 8);
    let text = shown("$d $t", "d", 80);
    assert_eq!(
        text.chars().count(),
        date.chars().count() + 1 + time.chars().count()
    );
    assert!(text.starts_with(&date));
}

/// FAR's codes: far2l has others under the same letters.
#[cfg(windows)]
#[test]
fn fars_folders_are_cut_and_the_rest_stays() {
    let folder = r"C:\Program Files\Common Files\deep";
    assert_eq!(shown("$p$g", folder, 80), format!("{folder}>"));
    assert_eq!(
        shown("$p$g", folder, 40),
        r"C:\…mmon Files\deep>",
        "half of 40"
    );
    assert_eq!(shown("$n: $w$g", folder, 80), "C: deep>");
    assert_eq!(shown("$n", r"\\server\share\dir", 80), "?");
    assert_eq!(shown("$m$g", r"N:\dir", 80), r"\\server\share>");
    assert_eq!(shown("$m$g", r"C:\dir", 80), ">");
}

#[cfg(windows)]
#[test]
fn the_prompts_share_of_the_line_is_the_formats() {
    let folder = r"C:\Program Files\Common Files\deep";
    assert_eq!(shown("$#90$p$g", folder, 50), format!("{folder}>"));
    assert_eq!(cells(&shown("$#20$p$g", folder, 50)), 10);
    assert_eq!(cells(&shown("$#1$p$g", folder, 100)), 5, "FAR's least");
    assert_eq!(cells(&shown("$#0$p$g", folder, 50)), 25, "FAR's own");
    assert_eq!(
        cells(&shown("0123456789012", "d", 20)),
        10,
        "no folder: cut all the same"
    );
}

#[cfg(not(windows))]
#[test]
fn far2ls_codes_and_its_cut_on_the_left() {
    assert_eq!(shown("$r $# ", "/usr/share", 80), "/usr/share # ");
    assert_eq!(shown("$r$# ", "/usr/share/doc/packages", 20), "…ackages# ");
    assert!(!shown("$n", "/", 80).is_empty());
}

#[test]
fn the_format_is_taken_only_when_it_is_on_and_its_variables_are_put_in() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path(), 200, 24, &Settings::default());
    let default = app.prompt();
    assert!(default.starts_with(&*prompt_path(&app.command_folder())));
    app.config.command_line.prompt_format = "one$s".to_string();
    assert_eq!(app.prompt(), default);
    app.config.command_line.use_prompt_format = true;
    assert_eq!(app.prompt(), "one ");
    let sign = crate::platform::process::VARIABLE_SIGN;
    let end = if sign == '%' { "%" } else { "" };
    app.config.command_line.prompt_format = format!("{sign}NC_PROMPT{end}$g");
    app.terminal.environment.set("NC_PROMPT", "two");
    assert_eq!(app.prompt(), "two>");
}
