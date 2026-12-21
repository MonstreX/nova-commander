use super::*;

#[test]
fn a_name_is_one_word_whatever_is_in_it() {
    assert_eq!(quoted("a b"), "'a b'");
    assert_eq!(quoted("it's $(rm)"), r"'it'\''s $(rm)'");
}

#[test]
fn the_systems_words_are_faults() {
    let of = |text: &str| fault_of(text);
    assert_eq!(of("mkdir: '/x': File exists"), Fault::Exists);
    assert_eq!(of("rmdir: '/x': Directory not empty"), Fault::NotEmpty);
    assert_eq!(of("ls: /x: Permission denied"), Fault::Denied);
    assert_eq!(of("mv: bad '/x': Read-only file system"), Fault::Denied);
    assert_eq!(
        of("open failed: No such file or directory"),
        Fault::NotFound
    );
    assert_eq!(of("write failed: No space left on device"), Fault::Full);
    assert_eq!(of("odd\n"), Fault::Other("odd".to_string()));
}

#[test]
fn the_storages_have_their_free_room() {
    let said = "@/sdcard\n/dev/fuse 115234816 46080 115188736 1% /storage/emulated\n\
        @/storage/1A2B-3C4D\n@/storage/old\nFilesystem Size Used Free Blksize\n";
    let volumes = volumes(said);
    let folders: Vec<&str> = volumes
        .iter()
        .map(|volume| volume.folder.as_str())
        .collect();
    assert_eq!(folders, ["/sdcard", "/storage/1A2B-3C4D", "/storage/old"]);
    assert_eq!(
        volumes[0].room,
        Some((115_188_736 * 1024, 115_234_816 * 1024))
    );
    assert_eq!((volumes[1].room, volumes[2].room), (None, None));
}
