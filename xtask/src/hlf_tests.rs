use std::path::PathBuf;

use super::*;

#[test]
fn the_index_lists_the_titled_topics_by_title_as_mkhlf_does() {
    let text = ".Language=English,English\n@Alias=Beta\n\n@Contents\n$^#Nova Commander#\n x\n\
                @Beta\n$ #Beta topic#\n y\n@Alpha\n$ #Alpha topic#\n@Apple\n$ #Apples#\n\
                @Centred\n$^#Not indexed#\n@Warn\n$ #Warning: careful#\n@Index\n$ #Index help file#\n\
                <%INDEX%>\n";
    let filled = fill_index(text);
    let index: Vec<&str> = filled
        .lines()
        .skip_while(|line| *line != "$ #Index help file#")
        .skip(1)
        .collect();
    assert_eq!(
        index,
        [
            " ~Nova Commander~@Contents@",
            "",
            " ~Alpha topic~@Alpha@",
            " ~Apples~@Apple@",
            "",
            " ~Beta topic~@Beta@",
        ],
        "a centred title, a warning and the index itself left out"
    );
    assert_eq!(fill_index("@T\n x\n"), "@T\n x\n", "no mark: as it was");
}

#[test]
fn a_files_topics_and_the_links_inside_it() {
    let text = "@A=B\n@B\n see ~b~@B@, ~other~@<plugins\\>Contents@, ~own~@:Help@\n\
                ~web~@https://example.com@ ~~not~~ ~at~@x@@y@\n@-\n@+\n";
    assert_eq!(topics(text), ["A", "B"]);
    assert_eq!(links(text), ["B", "x@y"]);
}

/// The topics a help file has, in lower case.
fn file_topics(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    topics(&fill_index(&text))
        .iter()
        .map(|topic| topic.to_lowercase())
        .collect()
}

/// A folder's help files: each English one's other languages have its topics and no other, and
/// every link of a file leads to one of its topics.
fn check_folder(dir: &Path, failures: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = (entries.flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "hlf"))
        .collect();
    files.sort();
    for path in &files {
        let text = fill_index(&std::fs::read_to_string(path).unwrap());
        let known = file_topics(path);
        for link in links(&text) {
            if !known.contains(&link.to_lowercase()) {
                failures.push(format!(
                    "{}: a link to {link}, no such topic",
                    path.display()
                ));
            }
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix("Eng.hlf") else {
            continue;
        };
        for other in files.iter().filter(|other| *other != path) {
            let other_name = other.file_name().unwrap().to_string_lossy().into_owned();
            if other_name.len() != name.len() || !other_name.starts_with(stem) {
                continue;
            }
            let theirs = file_topics(other);
            for topic in known.iter().filter(|topic| !theirs.contains(topic)) {
                failures.push(format!("{other_name}: no topic {topic} of {name}"));
            }
            for topic in theirs.iter().filter(|topic| !known.contains(topic)) {
                failures.push(format!("{other_name}: a topic {topic} {name} has not"));
            }
        }
    }
}

/// The program's topics a file links to (`~text~@:Topic@`).
fn program_links(text: &str) -> Vec<String> {
    (text.match_indices("~@:"))
        .filter_map(|(at, _)| text[at + 3..].split('@').next())
        .map(str::to_string)
        .collect()
}

/// The topics a plugin's code names as text (`.help("Topic")`, `show_help("Topic")`) in its
/// sources under `dir`, its tests' left out.
fn code_topics(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            code_topics(&path, found);
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for call in [".help(\"", "show_help(\""] {
            for (at, _) in text.match_indices(call) {
                let topic = text[at + call.len()..]
                    .split('"')
                    .next()
                    .unwrap_or_default();
                if !topic.is_empty() && !topic.starts_with([':', '<']) {
                    found.push((path.clone(), topic.to_string()));
                }
            }
        }
    }
}

/// Review H1f: the topics each plugin's code names are in each of its help files, and the program's
/// topics its files link to are in the program's.
#[test]
fn the_topics_the_plugins_name_are_there() {
    assert_eq!(
        program_links("a ~x~@:Editor@ b ~y~@Own@ ~z~@:Help@"),
        ["Editor", "Help"]
    );
    let root = crate::workspace_root().unwrap();
    let help = HELP_DIR
        .iter()
        .fold(root.clone(), |path, part| path.join(part));
    let program = file_topics(&help.join("NovaEng.hlf"));
    let mut failures = Vec::new();
    let mut named = 0;
    for entry in std::fs::read_dir(root.join("plugins")).unwrap().flatten() {
        let Ok(files) = std::fs::read_dir(entry.path().join(PLUGIN_HELP_DIR)) else {
            continue;
        };
        let files: Vec<PathBuf> = (files.flatten())
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "hlf"))
            .collect();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            for topic in program_links(&text) {
                if !program.contains(&topic.to_lowercase()) {
                    failures.push(format!("{}: :{topic}, no such topic", file.display()));
                }
            }
        }
        let mut topics = Vec::new();
        code_topics(&entry.path().join("src"), &mut topics);
        named += topics.len();
        for file in &files {
            let known = file_topics(file);
            for (source, topic) in &topics {
                if !known.contains(&topic.to_lowercase()) {
                    failures.push(format!(
                        "{}: {topic} not in {}",
                        source.display(),
                        file.display()
                    ));
                }
            }
        }
    }
    assert!(named > 10, "the plugins' code names topics: {named}");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The program's help files and each plugin's (ADR-0034): the Russian one has every topic of the
/// English one and no other, and no link leads nowhere.
#[test]
fn the_help_files_share_their_topics_and_their_links_lead_somewhere() {
    let root = crate::workspace_root().unwrap();
    let mut failures = Vec::new();
    let help = HELP_DIR
        .iter()
        .fold(root.clone(), |path, part| path.join(part));
    assert!(help.join("NovaEng.hlf").is_file() && help.join("NovaRus.hlf").is_file());
    check_folder(&help, &mut failures);
    for entry in std::fs::read_dir(root.join("plugins")).unwrap().flatten() {
        check_folder(&entry.path().join(PLUGIN_HELP_DIR), &mut failures);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
