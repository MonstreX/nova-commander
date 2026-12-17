use nc_plugin_sdk::system::registry::kinds;

use super::*;
use crate::store::tests::{Own, STORE};
use crate::work::tests::Fake;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn where_a_path_typed_points() {
    let folder = tempfile::tempdir().unwrap();
    let base = folder.path();
    fs::create_dir(base.join("sub")).unwrap();
    let reg = |path: &str| Out::of(path, base, true, "x.reg");
    assert_eq!(reg("a.reg"), Out::Reg(base.join("a.reg")));
    assert_eq!(reg("sub"), Out::Reg(base.join("sub").join("x.reg")));
    assert_eq!(reg(r"new\"), Out::Reg(base.join("new").join("x.reg")));
    assert_eq!(reg(r#""C:\a b.reg""#), Out::Reg(r"C:\a b.reg".into()));
    let values = Out::of("sub", base, false, "x.reg");
    assert_eq!(values, Out::Values(base.join("sub")));
}

#[test]
fn values_are_files_and_keys_reg_files() {
    let own = Own::new("files-out");
    own.set("key", "x", kinds::SZ, &data::text_bytes("in the key"));
    own.set("", "a:b", kinds::SZ, &data::text_bytes("one"));
    own.set("", "a?b", kinds::DWORD, &[2, 0, 0, 0]);
    let folder = tempfile::tempdir().unwrap();
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let all = names(&["a:b", "a?b", "key"]);
    let written = work.write_files(&own.0, &all, folder.path()).unwrap();
    assert_eq!(read(&folder.path().join("a_b")), "one");
    assert_eq!(read(&folder.path().join("a_b (2)")), "2");
    let key = regfile::parse(&fs::read(folder.path().join("key.reg")).unwrap()).unwrap();
    assert_eq!(key[0].place, own.0.join("key"));
    assert!(written[2].1.is_none());
    let edited = written[1].1.as_ref().unwrap();
    assert_eq!((edited.name.as_str(), edited.kind), ("a?b", kinds::DWORD));
}

#[test]
fn a_value_edited_goes_back_as_it_was() {
    let own = Own::new("files-edit");
    own.set("", "lines", kinds::MULTI_SZ, &data::utf16("a\0b\0\0"));
    own.set("", "n", kinds::DWORD, &[1, 0, 0, 0]);
    let folder = tempfile::tempdir().unwrap();
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let written = work
        .write_files(&own.0, &names(&["lines", "n"]), folder.path())
        .unwrap();
    let back = |index: usize, text: &str| {
        let (path, edited) = &written[index];
        fs::write(path, text).unwrap();
        work.put_back(edited.as_ref().unwrap(), path)
    };
    back(0, "a\r\nc\r\nd").unwrap();
    let lines = STORE.value(&own.0, "lines").unwrap().unwrap();
    assert_eq!(lines.kind, kinds::MULTI_SZ);
    assert_eq!(lines.data, data::utf16("a\0c\0d\0\0"));
    back(1, "0x10\r\n").unwrap();
    assert!(back(1, "ten").is_err());
    let number = STORE.value(&own.0, "n").unwrap().unwrap();
    assert_eq!(number.data, [16, 0, 0, 0]);
}

#[test]
fn an_export_is_imported_once_agreed() {
    let own = Own::new("files-reg");
    own.set(r"key\deep", "x", kinds::SZ, &data::text_bytes("x"));
    own.set("", "value", kinds::SZ, &data::text_bytes("v"));
    own.set("", "left", kinds::SZ, &data::text_bytes("l"));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("new").join("out.reg");
    let yes = Fake::pressing(Some(0));
    let work = Work::new(STORE, &yes);
    let both = names(&["key", "value"]);
    // Moved: exported, then gone.
    work.copy_out(&own.0, &both, &Out::Reg(file.clone()), true)
        .unwrap();
    assert_eq!(own.names(), ["left"]);
    let no = Fake::pressing(Some(1));
    let refused = Work::new(STORE, &no).take(None, std::slice::from_ref(&file), true);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(file.is_file() && own.names() == ["left"]);
    assert!(no.asked.borrow()[0].ends_with("Keys written: 3, deleted: 0"));
    work.take(None, std::slice::from_ref(&file), true).unwrap();
    assert!(!file.exists(), "moved");
    assert_eq!(own.names(), ["key", "left", "value"]);
    assert!(STORE.has_key(&own.0.join(r"key\deep")));
    let whole = regfile::parse(&work.reg_file(&own.0, &[]).unwrap()).unwrap();
    assert_eq!(whole.len(), 3, "the key itself with all under it");
}

#[test]
fn an_import_names_the_keys_it_deletes() {
    let own = Own::new("files-names");
    own.set("Foo", "x", kinds::SZ, &[]);
    own.set("Foo ", "x", kinds::SZ, &[]);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.reg");
    let gone = own.0.join("Foo ");
    let body = regfile::write(&[regfile::Section::deleted(gone.clone())]).unwrap();
    fs::write(&path, body).unwrap();
    let yes = Fake::pressing(Some(0));
    Work::new(STORE, &yes).import(&path).unwrap();
    let asked = yes.asked.borrow();
    assert!(asked[0].ends_with(&format!("deleted: 1\n{}", gone.text())));
    assert_eq!(own.names(), ["Foo"], "the one named, not its neighbour");
}

/// What another program writes while the question stands is in the file, or it is not deleted.
#[test]
fn a_move_to_the_disk_loses_nothing_written_meanwhile() {
    let own = Own::new("files-meanwhile");
    own.set("key", "x", kinds::SZ, &data::text_bytes("old"));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("key.reg");
    fs::write(&path, "there").unwrap();
    let yes = Fake::pressing(Some(0));
    let key = own.0.join("key");
    let late = regfile::Section::key(key).value("late", Some((kinds::SZ, data::text_bytes("l"))));
    let written = late.clone();
    *yes.meanwhile.borrow_mut() = Some(Box::new(move || {
        STORE
            .apply(std::slice::from_ref(&late), &mut |_| false)
            .unwrap();
    }));
    Work::new(STORE, &yes)
        .copy_out(&own.0, &names(&["key"]), &Out::Reg(path.clone()), true)
        .unwrap();
    assert!(own.names().is_empty());
    let sections = regfile::parse(&fs::read(&path).unwrap()).unwrap();
    assert!(sections[0].values.contains(&written.values[0]));
}

#[test]
fn a_file_on_the_disk_is_written_over_once_agreed() {
    let own = Own::new("files-over");
    own.set("", "value", kinds::SZ, &data::text_bytes("new"));
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("value"), "old").unwrap();
    let out = Out::Values(folder.path().to_path_buf());
    let one = names(&["value"]);
    let no = Fake::pressing(None);
    assert!(
        Work::new(STORE, &no)
            .copy_out(&own.0, &one, &out, true)
            .is_err()
    );
    assert_eq!(read(&folder.path().join("value")), "old");
    assert_eq!(own.names(), ["value"], "not moved either");
    let yes = Fake::pressing(Some(0));
    Work::new(STORE, &yes)
        .copy_out(&own.0, &one, &out, false)
        .unwrap();
    assert_eq!(read(&folder.path().join("value")), "new");
}

#[test]
fn files_become_values() {
    let own = Own::new("files-in");
    own.set("", "n", kinds::DWORD, &[1, 0, 0, 0]);
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str, data: &[u8]| {
        let path = folder.path().join(name);
        fs::write(&path, data).unwrap();
        path
    };
    let sources = [
        file("text", "é".as_bytes()),
        file("bytes", &[0, 1]),
        file("(Default)", b"d"),
        file("n", b"7"),
    ];
    let yes = Fake::pressing(Some(0));
    let work = Work::new(STORE, &yes);
    work.take(Some(&own.0), &sources, false).unwrap();
    assert_eq!(*yes.asked.borrow(), ["Already there:\nn"]);
    let value = |name: &str| STORE.value(&own.0, name).unwrap().unwrap();
    assert_eq!(value("text").data, data::text_bytes("é"));
    assert_eq!(value("bytes").kind, kinds::BINARY);
    assert_eq!(value("").data, data::text_bytes("d"));
    assert_eq!(
        (value("n").kind, value("n").data),
        (kinds::DWORD, vec![7, 0, 0, 0])
    );
    assert!(sources[0].exists());
    let top = work.take(None, &sources[..1], false).unwrap_err();
    assert_eq!(top.kind, ErrorKind::Unsupported);
    let whole = [folder.path().to_path_buf()];
    assert!(work.take(Some(&own.0), &whole, false).is_err());
    assert!(work.take(Some(&own.0), &[file("n", b"x")], true).is_err());
    assert!(folder.path().join("n").exists(), "not taken, not gone");
}

/// Names in any case are one to the disk: each file gets a number of its own.
#[test]
fn a_files_name_is_numbered_while_it_is_taken() {
    let mut used = HashSet::new();
    let names: Vec<String> = ["x", "X", "x", "x (2)"]
        .iter()
        .map(|name| unused(name, "", &mut used))
        .collect();
    assert_eq!(names, ["x", "X (2)", "x (3)", "x (2) (2)"]);
    let mut used = HashSet::new();
    assert_eq!(unused("k", ".reg", &mut used), "k.reg");
    assert_eq!(unused("K", ".reg", &mut used), "K (2).reg");
}

/// A file of the most bytes a value takes is read; one byte more is refused before it is read.
#[test]
fn a_file_too_big_for_a_value_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let sized = |name: &str, size: u64| {
        let path = folder.path().join(name);
        fs::File::create(&path).unwrap().set_len(size).unwrap();
        path
    };
    let most = small_file(&sized("most", MOST_BYTES)).unwrap();
    assert_eq!(u64::try_from(most.len()).unwrap(), MOST_BYTES);
    let error = small_file(&sized("more", MOST_BYTES + 1)).unwrap_err();
    assert!(error.message.contains("too big"), "{}", error.message);
}

#[test]
fn a_bad_reg_file_changes_nothing() {
    let own = Own::new("files-bad");
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bad.reg");
    let body = format!("REGEDIT4\n[{}]\n\"a\"=\"b\"\n\"c\"=oops\n", own.0.text());
    fs::write(&path, body).unwrap();
    let yes = Fake::pressing(Some(0));
    let error = Work::new(STORE, &yes).import(&path).unwrap_err();
    assert!(error.message.contains("line 4"), "{}", error.message);
    assert!(yes.asked.borrow().is_empty() && own.names().is_empty());
}
