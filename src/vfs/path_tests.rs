use super::*;

fn local(text: &str) -> VfsPath {
    VfsPath::local(text)
}

#[cfg(windows)]
#[test]
fn resolves_relative_and_parent_components() {
    let base = local("C:\\work\\project");
    assert_eq!(base.resolve("src"), local("C:\\work\\project\\src"));
    assert_eq!(base.resolve("src "), local("C:\\work\\project\\src"));
    assert_eq!(base.resolve_exact("src "), local("C:\\work\\project\\src "));
    assert_eq!(base.resolve(".."), local("C:\\work"));
    assert_eq!(base.resolve("..\\..\\.."), local("C:\\"));
    assert_eq!(base.resolve(".\\a\\..\\b"), local("C:\\work\\project\\b"));
}

#[cfg(unix)]
#[test]
fn resolves_relative_and_parent_components_with_slashes() {
    let base = local("/work/project");
    assert_eq!(base.resolve("src"), local("/work/project/src"));
    assert_eq!(base.resolve("src "), local("/work/project/src"));
    assert_eq!(base.resolve_exact("src "), local("/work/project/src "));
    assert_eq!(base.resolve(".."), local("/work"));
    assert_eq!(base.resolve("../../.."), local("/"));
    assert_eq!(base.resolve("./a/../b"), local("/work/project/b"));
    assert_eq!(
        base.resolve(r"a\b"),
        local(r"/work/project/a\b"),
        "`\\` a name's"
    );
}

#[cfg(windows)]
#[test]
fn absolute_paths_and_drives_replace_the_base() {
    let base = local("C:\\work");
    assert_eq!(base.resolve("D:\\data"), local("D:\\data"));
    assert_eq!(base.resolve("d:"), local("d:\\"));
    assert_eq!(base.resolve("\\"), local("C:\\"));
}

#[cfg(unix)]
#[test]
fn an_absolute_path_replaces_the_base() {
    let base = local("/work");
    assert_eq!(base.resolve("/data"), local("/data"));
    assert_eq!(base.resolve("/"), local("/"));
}

#[test]
fn strips_quotes_and_spaces() {
    let root = std::path::MAIN_SEPARATOR_STR;
    let base = local(&format!("{root}work"));
    assert_eq!(
        base.resolve("  \"My Files\"  "),
        local(&format!("{root}work{root}My Files"))
    );
}

#[test]
fn provider_paths_parse_and_show_as_written() {
    for text in [
        "sftp://user@host:22/home/user",
        "sftp://host/",
        "zip:D:\\a.zip!/dir/sub",
        "zip:sftp://user@host/a.zip!/dir",
        "zip:zip:D:\\a.zip!/b.zip!/",
    ] {
        let path = VfsPath::parse(text);
        assert!(path.as_local().is_none(), "{text}");
        assert_eq!(path.to_string(), text);
    }
    assert_eq!(
        VfsPath::parse("SFTP://host"),
        VfsPath::Mounted {
            provider: "sftp".to_string(),
            base: Base::Session("host".to_string()),
            path: "/".to_string(),
        }
    );
    // A drive letter, a share, a stream name, a `!` and end spaces in a local name stay local.
    for text in [
        "C:\\x",
        "d:",
        "\\\\server\\share\\dir",
        "notes.txt:stream",
        "C:\\a!\\b",
        "C:\\name ",
    ] {
        assert_eq!(VfsPath::parse(text), local(text), "{text}");
    }
}

#[test]
fn a_plugins_panel_path_goes_there_and_back_through_its_text() {
    let made = VfsPath::in_session("Tmp_Panel", "one", "/a/../b");
    assert_eq!(made.to_string(), "tmp_panel://one/b");
    assert_eq!(
        VfsPath::parse(&made.to_string()),
        made,
        "typed, saved, in the history"
    );
    assert_eq!(made.session_path(), Some(("one", "/b")));
    assert_eq!(made.provider(), Some("tmp_panel"));
    assert_eq!(VfsPath::local("C:\\").session_path(), None);
    assert_eq!(VfsPath::local("C:\\").provider(), None);
    let archive = VfsPath::parse(r"zip:D:\a.zip!/dir");
    assert_eq!(archive.session_path(), None, "a container is no session");
    assert_eq!(archive.provider(), Some("zip"));
    let root = VfsPath::in_session("p", "one", "/");
    assert!(root.same_mount(&VfsPath::in_session("P", "one", "/deep")));
    assert!(!root.same_mount(&VfsPath::in_session("p", "two", "/")));
    assert!(!root.same_mount(&VfsPath::in_session("q", "one", "/")));
    assert!(!root.same_mount(&VfsPath::local("C:\\")));
    assert!(VfsPath::local(r"C:\").same_mount(&VfsPath::local(r"D:\x")));
}

#[test]
fn a_providers_paths_are_one_place_only_as_it_spelt_them() {
    let docs = VfsPath::in_session("p", "one", "/Docs");
    assert!(docs.same_place(&VfsPath::in_session("p", "one", "/Docs")));
    assert!(!docs.same_place(&VfsPath::in_session("p", "one", "/docs")));
    assert!(!docs.same_place(&VfsPath::in_session("p", "two", "/Docs")));
    assert!(!docs.same_place(&local(r"C:\Docs")));
    let differ = crate::platform::files::NAMES_DIFFER_BY_CASE;
    assert_eq!(local(r"C:\Work\").same_place(&local(r"c:\work")), !differ);
}

#[test]
fn provider_paths_move_inside_their_provider() {
    let home = VfsPath::parse("sftp://user@host/home/user");
    assert_eq!(home.parent().unwrap().to_string(), "sftp://user@host/home");
    assert_eq!(home.file_name().as_deref(), Some("user"));
    assert_eq!(
        home.join("docs").to_string(),
        "sftp://user@host/home/user/docs"
    );
    assert_eq!(
        home.join("a\\b").to_string(),
        "sftp://user@host/home/user/a\\b",
        "a name is joined as it is"
    );
    let root = VfsPath::parse("sftp://user@host/");
    assert_eq!(root.parent(), None);
    assert_eq!(root.file_name(), None);
    assert_eq!(root.join("x").to_string(), "sftp://user@host/x");
    let archive = VfsPath::parse("zip:D:\\a.zip!/dir");
    assert_eq!(archive.parent().unwrap().to_string(), "zip:D:\\a.zip!/");
}

#[test]
fn typed_paths_resolve_inside_the_provider_or_leave_it_for_the_os() {
    let home = VfsPath::parse("sftp://user@host/home/user");
    assert_eq!(
        home.resolve("../x/./y").to_string(),
        "sftp://user@host/home/x/y"
    );
    // far2l's rule (review R1v E12): on Unix an absolute path may be a local folder, which the
    // caller asks the disk about (`app::typed_local`); the resolve itself is lexical (review R1v.7).
    assert_eq!(home.resolve("/etc").to_string(), "sftp://user@host/etc");
    let candidate = home.local_candidate("/etc");
    if crate::platform::files::SLASH_PATHS_MAY_BE_LOCAL {
        assert_eq!(candidate, Some(local("/etc")));
    } else {
        assert_eq!(candidate, None);
    }
    assert_eq!(home.local_candidate("/"), None, "the root alone stays");
    assert_eq!(
        local("/x").local_candidate("/etc"),
        None,
        "a local panel's own"
    );
    assert_eq!(
        home.resolve("a\\b").to_string(),
        "sftp://user@host/home/user/a/b"
    );
    let root = VfsPath::parse("sftp://user@host/");
    assert_eq!(root.resolve("..").to_string(), "sftp://user@host/");
    // Windows' own paths leave the provider (a drive, a share).
    if cfg!(windows) {
        assert_eq!(home.resolve("C:\\data"), local("C:\\data"));
        assert_eq!(
            home.resolve("\\\\server\\share\\dir"),
            local("\\\\server\\share\\dir")
        );
        assert_eq!(home.resolve("d:"), local("d:\\"));
    }
}

/// A plugin's own folder given by the plugin: `\` in its names kept (typed, it parts names), `..` and
/// `.` folded; another provider's panel, a disk's path or a relative one taken as typed.
#[test]
fn a_folder_the_provider_gives_keeps_its_backslashes() {
    let top = VfsPath::in_session("network", "1", "/");
    let server = top.resolve_given(r"/\\WSL.LOCALHOST", "network");
    assert_eq!(
        server,
        VfsPath::in_session("network", "1", "/").join(r"\\WSL.LOCALHOST")
    );
    assert_eq!(server.parent(), Some(top.clone()));
    assert_eq!(
        top.resolve_given("/a//b/./", "Network"),
        top.join("a").join("b")
    );
    assert_eq!(top.resolve_given("/a/../b/..", "network"), top);
    assert_eq!(top.resolve(r"/\\WSL.LOCALHOST"), top.join("WSL.LOCALHOST"));
    assert_eq!(
        top.resolve_given(r"/a\b", "commands"),
        top.join("a").join("b"),
        "another plugin's text is typed text"
    );
    // A share and a disk's root are Windows' own.
    if cfg!(windows) {
        assert_eq!(
            top.resolve_given(r"\\server\share", "network"),
            local(r"\\server\share")
        );
        assert_eq!(
            local("C:\\work").resolve_given("/x", "network"),
            local("C:\\x")
        );
    } else {
        assert_eq!(local("/work").resolve_given("/x", "network"), local("/x"));
    }
}

#[test]
fn a_path_inside_a_file_tells_the_file_and_its_place() {
    let inside = VfsPath::in_file("Archive", local(r"D:\a.zip"), "/dir/");
    assert_eq!(inside.file_path(), Some((&local(r"D:\a.zip"), "/dir")));
    assert_eq!(inside.provider(), Some("archive"));
    assert_eq!(inside, VfsPath::parse(r"archive:D:\a.zip!/dir"));
    let file = inside.join("x.txt");
    assert_eq!(file.file_path().map(|(_, path)| path), Some("/dir/x.txt"));
    assert_eq!(file.parent(), Some(inside.clone()));
    assert_eq!(inside.session_path(), None);
    assert_eq!(local("C:\\").file_path(), None);
    assert_eq!(VfsPath::in_session("archive", "1", "/").file_path(), None);
    // The place inside with the system's separator: FAR's `\`, far2l's `/`.
    let separator = std::path::MAIN_SEPARATOR;
    assert_eq!(inside.shown(), format!(r"D:\a.zip:{separator}dir"));
    assert_eq!(
        file.parent().map(|dir| dir.root().shown()),
        Some(format!(r"D:\a.zip:{separator}"))
    );
    assert_eq!(local(r"C:\x").shown(), r"C:\x");
}
