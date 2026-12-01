use super::*;

fn file(name: &str, topic: Option<&str>) -> Asked {
    Asked::File(name.to_string(), topic.map(str::to_string))
}

#[test]
fn a_name_and_a_topic_after_a_blank() {
    assert_eq!(parse(""), Asked::Usage);
    assert_eq!(parse("   "), Asked::Usage);
    assert_eq!(parse("Brackets.hlf"), file("Brackets.hlf", None));
    assert_eq!(
        parse(" Brackets.hlf  Config "),
        file("Brackets.hlf", Some("Config"))
    );
    assert_eq!(
        parse("Brackets.hlf @Config"),
        file("Brackets.hlf", Some("Config"))
    );
    assert_eq!(
        parse("Brackets.hlf @"),
        file("Brackets.hlf", None),
        "an empty topic"
    );
}

#[test]
fn a_quoted_name_keeps_its_blanks_and_its_topic() {
    assert_eq!(parse(r#""my help.hlf""#), file("my help.hlf", None));
    assert_eq!(
        parse(r#""C:\my help\x.hlf" Topic"#),
        file(r"C:\my help\x.hlf", Some("Topic"))
    );
    assert_eq!(parse(r#""unclosed name"#), file("unclosed name", None));
}

#[test]
fn a_topic_alone_is_the_programs_and_braces_name_a_plugin() {
    assert_eq!(parse("@Editor"), Asked::Program("Editor".to_string()));
    assert_eq!(parse("@ Editor"), Asked::Program("Editor".to_string()));
    assert_eq!(parse("@"), Asked::Program(String::new()), "its contents");
    assert_eq!(
        parse("{brackets} Config"),
        Asked::Plugin("brackets".to_string(), Some("Config".to_string()))
    );
    assert_eq!(
        parse("{brackets}"),
        Asked::Plugin("brackets".to_string(), None)
    );
    assert_eq!(
        parse("{} Viewer"),
        Asked::Program("Viewer".to_string()),
        "FAR's empty GUID: its own help"
    );
}

#[test]
fn environment_names_are_expanded_and_unknown_ones_kept() {
    let path = std::env::var("PATH").unwrap_or_default();
    assert_eq!(expand("%PATH%"), path);
    assert_eq!(expand("a%PATH%b"), format!("a{path}b"));
    assert_eq!(expand("%NO_SUCH_HLF_VARIABLE%x"), "%NO_SUCH_HLF_VARIABLE%x");
    assert_eq!(expand("50% off"), "50% off");
    assert_eq!(expand("%%"), "%%");
}

#[test]
fn a_bare_name_is_looked_for_here_then_in_the_program_then_in_the_plugins() {
    let temp = tempfile::tempdir().unwrap();
    let (current, program) = (temp.path().join("cur"), temp.path().join("prog"));
    let deep = program.join("plugins").join("b").join("help");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::create_dir_all(&current).unwrap();
    std::fs::create_dir_all(program.join("plugins").join("a")).unwrap();
    std::fs::write(deep.join("Deep.hlf"), "").unwrap();
    assert_eq!(
        locate("deep.HLF", &current, &program),
        Some(deep.join("Deep.hlf")),
        "in a plugin's subfolder, any case"
    );
    std::fs::write(program.join("deep.hlf"), "").unwrap();
    assert_eq!(
        locate("deep.hlf", &current, &program),
        Some(program.join("deep.hlf"))
    );
    std::fs::write(current.join("deep.hlf"), "").unwrap();
    assert_eq!(
        locate("deep.hlf", &current, &program),
        Some(current.join("deep.hlf"))
    );
    assert_eq!(locate("none.hlf", &current, &program), None);
}

#[test]
fn a_name_with_a_folder_is_that_file() {
    let temp = tempfile::tempdir().unwrap();
    let sub = temp.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("x.hlf"), "").unwrap();
    let whole = sub.join("x.hlf");
    assert_eq!(
        locate(
            &whole.to_string_lossy(),
            Path::new("/elsewhere"),
            temp.path()
        ),
        Some(whole.clone())
    );
    let relative = format!("sub{}x.hlf", std::path::MAIN_SEPARATOR);
    assert_eq!(
        locate(&relative, temp.path(), Path::new("/elsewhere")),
        Some(whole),
        "from the current folder"
    );
    assert_eq!(locate("sub/none.hlf", temp.path(), temp.path()), None);
}
