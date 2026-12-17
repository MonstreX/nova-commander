use super::*;

fn parsed(text: &str) -> Result<Tree, Failure> {
    parse(Source::Memory(text.as_bytes().to_vec()), &mut |_| true)
}

fn tree(text: &str) -> Tree {
    match parsed(text) {
        Ok(tree) => tree,
        Err(failure) => panic!("{text}: {failure:?}"),
    }
}

fn listed(tree: &Tree, path: &str) -> Vec<(String, Kind, u64)> {
    let folder = tree.find(path).unwrap();
    (tree.nodes[folder].children.iter())
        .map(|&child| {
            let node = &tree.nodes[child];
            (node.name.clone(), node.kind, node.size)
        })
        .collect()
}

fn raw<'a>(text: &'a str, tree: &Tree, path: &str) -> &'a str {
    let node = &tree.nodes[tree.find(path).unwrap()];
    &text[node.start as usize..node.end as usize]
}

fn own(name: &str, kind: Kind, size: u64) -> (String, Kind, u64) {
    (name.to_string(), kind, size)
}

const BOOKS: &str = r#"<?xml version="1.0"?>
<!-- the list -->
<books shop="main &amp; only">
  <book id="1"><title>Rust &amp; C</title><year>2024</year></book>
  <book id="2">
    <title><![CDATA[<Big> one]]></title>
    <note/>
    text <b>bold</b> tail
  </book>
</books>
"#;

#[test]
fn elements_are_folders_attributes_and_text_their_files() {
    let tree = tree(BOOKS);
    let span = |open: &str, close: &str| {
        let start = BOOKS.find(open).unwrap();
        (BOOKS[start..].find(close).unwrap() + close.len()) as u64
    };
    assert_eq!(
        listed(&tree, "/"),
        [
            own(COMMENT, Kind::Comment, 10),
            own("books", Kind::Element, span("<books", "</books>"))
        ]
    );
    assert_eq!(
        listed(&tree, "/books"),
        [
            own("@shop", Kind::Attribute, 11),
            own("book[1]", Kind::Element, span("<book id=\"1\"", "</book>")),
            own("book[2]", Kind::Element, span("<book id=\"2\"", "</book>")),
        ]
    );
    assert_eq!(
        listed(&tree, "/books/book[1]"),
        [
            own("@id", Kind::Attribute, 1),
            own("title", Kind::Leaf, "Rust & C".len() as u64),
            own("year", Kind::Leaf, 4),
        ]
    );
    let second = listed(&tree, "/books/book[2]");
    let names: Vec<_> = second.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(names, ["@id", "title", "note", "#text[1]", "b", "#text[2]"]);
    assert_eq!(
        second[1],
        own("title", Kind::Leaf, "<Big> one".len() as u64),
        "CDATA's text"
    );
    assert_eq!(second[2], own("note", Kind::Leaf, 0), "an empty element");
    assert_eq!(raw(BOOKS, &tree, "/books/book[1]/title"), "Rust &amp; C");
    assert!(raw(BOOKS, &tree, "/books/book[1]").starts_with("<book id=\"1\">"));
    assert!(raw(BOOKS, &tree, "/books/book[1]").ends_with("</book>"));
    assert_eq!(raw(BOOKS, &tree, &format!("/{COMMENT}")), " the list ");
    let shop = tree.find("/books/@shop").unwrap();
    assert_eq!(tree.nodes[shop].value.as_deref(), Some("main & only"));
}

#[test]
fn text_reads_its_references_and_cdata_as_the_parse_counted() {
    let tree = tree(BOOKS);
    for path in ["/books/book[1]/title", "/books/book[2]/title"] {
        let node = &tree.nodes[tree.find(path).unwrap()];
        let text = text_of(raw(BOOKS, &tree, path).as_bytes());
        assert_eq!(text.len() as u64, node.size, "{path}");
    }
    assert_eq!(
        text_of(b"a &lt;b&gt; &#65;&#x42; &unknown; & c"),
        b"a <b> AB &unknown; & c"
    );
    assert_eq!(text_of(b"x<![CDATA[ <y> ]]>z<![CDATA[cut"), b"x <y> zcut");
}

#[test]
fn failures_tell_where_and_what() {
    assert!(matches!(
        parsed("<a><b></a>"),
        Err(Failure::Syntax { offset: 6, .. })
    ));
    match parsed("<a><b>") {
        Err(Failure::Bad { offset, what }) => assert_eq!((offset, what.key()), (6, "XmlUnclosed")),
        other => panic!("{other:?}"),
    }
    match parsed("<!-- only -->") {
        Err(Failure::Bad { what, .. }) => assert_eq!(what.key(), "XmlNoElement"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_leaf_root_and_blank_text_between_elements() {
    let tree = tree("<root>just text</root>");
    assert_eq!(listed(&tree, "/"), [own("root", Kind::Leaf, 9)]);
    let tree = tree_spaced();
    assert_eq!(
        listed(&tree, "/r"),
        [own("a", Kind::Leaf, 1), own("b", Kind::Leaf, 1)],
        "blanks between elements are no text"
    );
}

/// Only text makes an element a file: one with a comment alone stays a folder.
#[test]
fn an_element_with_a_comment_alone_is_a_folder() {
    let text = "<r><a><!--c--></a><b>t</b></r>";
    let tree = tree(text);
    assert_eq!(
        listed(&tree, "/r"),
        [own("a", Kind::Element, 15), own("b", Kind::Leaf, 1)]
    );
    assert_eq!(listed(&tree, "/r/a"), [own(COMMENT, Kind::Comment, 1)]);
    // The root folder is the document whole.
    assert_eq!((tree.nodes[0].end, tree.nodes[0].size), (30, 30));
}

fn tree_spaced() -> Tree {
    tree("<r>\n  <a>1</a>\n  <b>2</b>\n</r>")
}

#[test]
fn the_parse_stops_when_asked() {
    let text = format!("<r>{}</r>", "<a>1</a>".repeat(300_000));
    let mut ticks = 0;
    let mut tick = |_| {
        ticks += 1;
        ticks < 2
    };
    let stopped = parse(Source::Memory(text.into_bytes()), &mut tick);
    assert!(matches!(stopped, Err(Failure::Stopped)));
}
