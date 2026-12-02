use super::*;
use crate::app::fileops::tests::app_in;
use crate::vfs::VfsPath;

/// A friend's report: the title kept the folder the program was started from. As FAR's: the active
/// panel's folder in braces, changing with the panel and the side; none while a command fills the console.
#[test]
fn the_panels_title_follows_the_active_panels_folder() {
    let temp = tempfile::tempdir().unwrap();
    let inner = temp.path().join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let mut app = app_in(temp.path());
    let braced = |path: &Path| format!("{{{}}}", VfsPath::local(path));
    assert_eq!(app.panels_title(), Some(braced(temp.path())));
    let _ = app.panels[0].change_dir(&VfsPath::local(&inner), None);
    assert_eq!(app.panels_title(), Some(braced(&inner)));
    app.active = app.active.other();
    let other = app.active_panel().path.to_string();
    assert_eq!(app.panels_title(), Some(format!("{{{other}}}")));
    app.layout.main_view = MainView::CommandOutput;
    assert_eq!(app.panels_title(), None, "the command's own title");
    assert_eq!(app.screen_title(), None);
}

#[test]
fn the_viewer_and_the_editor_name_their_file_as_far() {
    let path = Path::new("dir").join("notes.txt");
    assert_eq!(file_title("view", &path), "view notes.txt");
    assert_eq!(file_title("edit", &path), "edit notes.txt");
}
