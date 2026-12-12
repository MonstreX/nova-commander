//! The files a word or a dialog's path line is completed to: the folder a bare drive means, the cap.

use super::*;

#[cfg(windows)]
#[test]
fn a_bare_drive_means_the_panels_folder_on_that_drive() {
    let dir = Path::new(r"C:\work\dir");
    assert_eq!(folder_to_read(dir, "c:"), Some(dir.to_path_buf()));
    assert_eq!(folder_to_read(dir, "D:"), Some(PathBuf::from(r"D:\")));
    assert_eq!(folder_to_read(dir, r"D:\x\"), Some(PathBuf::from(r"D:\x\")));
    assert_eq!(folder_to_read(dir, r"C:sub\"), None);
    assert_eq!(folder_to_read(dir, r"sub\"), Some(dir.join("sub")));
}

#[test]
fn a_cap_keeps_the_start_of_the_alphabet() {
    let temp = tempfile::tempdir().unwrap();
    for index in (0..MOST_FILES + 5).rev() {
        std::fs::write(temp.path().join(format!("zz{index:05}")), "").unwrap();
    }
    let names = files_for("zz", temp.path(), &Environment::default());
    assert_eq!(names.len(), MOST_FILES);
    assert_eq!(names[0], "zz00000");
}
