use super::*;

/// Bencode written down.
pub(crate) fn string(text: &str) -> Vec<u8> {
    [format!("{}:", text.len()).as_bytes(), text.as_bytes()].concat()
}

pub(crate) fn int(number: i64) -> Vec<u8> {
    format!("i{number}e").into_bytes()
}

pub(crate) fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [b"l".to_vec(), items.concat(), b"e".to_vec()].concat()
}

pub(crate) fn dict(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let entries: Vec<Vec<u8>> = (entries.iter())
        .map(|(key, value)| [string(key), value.clone()].concat())
        .collect();
    [b"d".to_vec(), entries.concat(), b"e".to_vec()].concat()
}

fn file(path: &[&str], size: i64) -> Vec<u8> {
    let path: Vec<Vec<u8>> = path.iter().map(|name| string(name)).collect();
    dict(&[("length", int(size)), ("path", list(&path))])
}

/// A v1 torrent of three files (one for padding) with everything told.
pub(crate) fn full() -> Vec<u8> {
    let padding = dict(&[
        ("attr", string("p")),
        ("length", int(6)),
        ("path", list(&[string(".pad"), string("6")])),
    ]);
    let info = dict(&[
        (
            "files",
            list(&[
                file(&["a.txt"], 10),
                padding,
                file(&["sub", "b.bin"], 5_000_000_000),
            ]),
        ),
        ("name", string("Some name")),
        ("piece length", int(16384)),
        ("pieces", string(&"x".repeat(60))),
        ("private", int(1)),
        ("source", string("here")),
    ]);
    dict(&[
        ("announce", string("http://one/announce")),
        (
            "announce-list",
            list(&[
                list(&[string("http://one/announce"), string("udp://two:80")]),
                list(&[]),
                list(&[string("http://three/")]),
            ]),
        ),
        ("comment", string("A comment\nof two lines")),
        ("created by", string("a program")),
        ("creation date", int(1_600_000_000)),
        ("info", info),
        ("nodes", list(&[list(&[string("host"), int(6881)]), int(1)])),
        ("url-list", string("http://seed/")),
    ])
}

fn item(path: &[&str], size: u64) -> Item {
    Item {
        path: path.iter().map(ToString::to_string).collect(),
        size,
    }
}

#[test]
fn a_torrent_of_many_files() {
    let torrent = parse(&full()).unwrap();
    assert_eq!((torrent.name.as_str(), torrent.folder), ("Some name", true));
    let files = [item(&["a.txt"], 10), item(&["sub", "b.bin"], 5_000_000_000)];
    assert_eq!(torrent.files, files);
    assert_eq!(torrent.size(), 5_000_000_010);
    assert_eq!((torrent.piece_length, torrent.pieces), (16384, 3));
    assert_eq!((torrent.private, torrent.source.as_str()), (true, "here"));
    assert_eq!(torrent.created, Some(1_600_000_000));
    assert_eq!(torrent.created_by, "a program");
    assert_eq!(torrent.comment, "A comment\nof two lines");
    let tiers = [
        vec![
            "http://one/announce".to_string(),
            "udp://two:80".to_string(),
        ],
        vec!["http://three/".to_string()],
    ];
    assert_eq!(torrent.trackers, tiers);
    assert_eq!(torrent.web_seeds, ["http://seed/"]);
    assert_eq!(torrent.nodes, ["host:6881"]);
}

#[test]
fn the_info_hash_is_the_infos_own_bytes() {
    let info = b"d6:lengthi3e4:name1:a12:piece lengthi16384e6:pieces20:xxxxxxxxxxxxxxxxxxxxe";
    let data = [b"d8:announce3:url4:info", &info[..], b"e"].concat();
    let torrent = parse(&data).unwrap();
    assert_eq!(torrent.files, [item(&["a"], 3)]);
    assert_eq!((torrent.folder, torrent.pieces), (false, 1));
    assert_eq!(torrent.trackers, [["url"]]);
    let sum = hex(&sha1::Sha1::digest(info));
    assert_eq!((torrent.v1, torrent.v2), (Some(sum), None));
}

fn leaf(size: i64) -> Vec<u8> {
    dict(&[("", dict(&[("length", int(size))]))])
}

fn second(tree: Vec<u8>, pieces: Option<&str>) -> Vec<u8> {
    let mut info = vec![
        ("file tree", tree),
        ("meta version", int(2)),
        ("name", string("root")),
        ("piece length", int(100)),
    ];
    info.extend(pieces.map(|pieces| ("pieces", string(pieces))));
    dict(&[("info", dict(&info))])
}

/// A small file of deep folders and many files would be many times its size as paths.
#[test]
fn a_tree_is_bounded_by_what_its_paths_take() {
    let files: Vec<(String, Vec<u8>)> = (0..4000).map(|at| (at.to_string(), leaf(1))).collect();
    let files: Vec<(&str, Vec<u8>)> = (files.iter())
        .map(|(name, leaf)| (name.as_str(), leaf.clone()))
        .collect();
    let name = "n".repeat(70_000);
    let mut deep = dict(&files);
    for _ in 0..100 {
        deep = dict(&[(name.as_str(), deep)]);
    }
    assert!(deep.len() < 8 << 20);
    assert_eq!(parse(&second(deep, None)), Err(Failure::NoTorrent));
    let lengthless = dict(&[("a", dict(&[("", dict(&[]))]))]);
    assert_eq!(parse(&second(lengthless, None)), Err(Failure::NoTorrent));
}

#[test]
fn a_second_version_torrent_by_its_tree() {
    let tree = dict(&[("a", leaf(101)), ("sub", dict(&[("b", leaf(7))]))]);
    let torrent = parse(&second(tree.clone(), None)).unwrap();
    assert_eq!(torrent.files, [item(&["a"], 101), item(&["sub", "b"], 7)]);
    assert_eq!((torrent.folder, torrent.pieces), (true, 3));
    assert_eq!(torrent.v1, None);
    assert_eq!(torrent.v2.map(|sum| sum.len()), Some(64));
    // A hybrid one has both hashes.
    let hybrid = parse(&second(tree, Some(&"x".repeat(40)))).unwrap();
    assert!(hybrid.v1.is_some() && hybrid.v2.is_some());
    assert_eq!(hybrid.pieces, 2);
    let single = parse(&second(dict(&[("root", leaf(1))]), None)).unwrap();
    assert!(!single.folder);
    let folder = parse(&second(dict(&[("other", leaf(1))]), None)).unwrap();
    assert!(folder.folder);
}

#[test]
fn old_texts_by_their_utf_8_twin() {
    let info = dict(&[
        ("length", int(1)),
        ("name", string("raw")),
        ("name.utf-8", string("Імʼя")),
    ]);
    let torrent = parse(&dict(&[("info", info)])).unwrap();
    assert_eq!(torrent.name, "Імʼя");
    assert_eq!(torrent.pieces, 0);
    // What is no UTF-8 is read all the same.
    assert_eq!(text(b"a\xE9").chars().count(), 2);
}

/// A file at the tree's top has no name of its own: it is no file of the torrent's.
#[test]
fn a_nameless_file_at_the_trees_top_is_left_out() {
    let tree = dict(&[("", dict(&[("length", int(5))])), ("a", leaf(1))]);
    let torrent = parse(&second(tree, None)).unwrap();
    assert_eq!(torrent.files, [item(&["a"], 1)]);
}

/// Only `private` 1 is a private torrent; with none told it is a public one, with no trackers.
#[test]
fn what_a_torrent_leaves_untold() {
    let info = |private: Option<i64>| {
        let mut entries = vec![("length", int(1)), ("name", string("x"))];
        entries.extend(private.map(|private| ("private", int(private))));
        dict(&[("info", dict(&entries))])
    };
    for private in [None, Some(0), Some(2)] {
        let torrent = parse(&info(private)).unwrap();
        assert!(!torrent.private, "{private:?}");
        assert!(torrent.trackers.is_empty() && torrent.web_seeds.is_empty());
        assert_eq!((torrent.created, torrent.comment.as_str()), (None, ""));
    }
}

/// Seeds of both kinds, one or a list; an empty text is none.
#[test]
fn web_seeds_of_both_kinds() {
    let info = dict(&[("length", int(1)), ("name", string("x"))]);
    let data = dict(&[
        ("announce", string("")),
        ("httpseeds", list(&[string("http://b/"), string("")])),
        ("info", info),
        ("url-list", list(&[string("http://a/")])),
    ]);
    let torrent = parse(&data).unwrap();
    assert_eq!(torrent.web_seeds, ["http://a/", "http://b/"]);
    assert!(torrent.trackers.is_empty(), "{:?}", torrent.trackers);
}

#[test]
fn what_is_no_torrent() {
    assert_eq!(parse(b"not one"), Err(Failure::Broken(0)));
    assert_eq!(parse(b"d1:ai1ee"), Err(Failure::NoTorrent));
    let none = dict(&[("info", dict(&[("name", string("x"))]))]);
    assert_eq!(parse(&none), Err(Failure::NoTorrent));
    let negative = dict(&[("files", list(&[file(&["a"], -1)])), ("name", string("x"))]);
    assert_eq!(parse(&dict(&[("info", negative)])), Err(Failure::NoTorrent));
    let nameless = dict(&[("files", list(&[file(&[], 1)])), ("name", string("x"))]);
    assert_eq!(parse(&dict(&[("info", nameless)])), Err(Failure::NoTorrent));
}
