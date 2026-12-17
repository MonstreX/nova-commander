use super::*;

fn node(name: &str) -> Node {
    Node::new(name.to_string(), Kind::Plain, 0)
}

fn names(nodes: &[Node]) -> Vec<&str> {
    nodes.iter().map(|node| node.name.as_str()).collect()
}

#[test]
fn repeated_names_are_told_apart_as_each_format_writes_them() {
    let mut nodes: Vec<Node> = ["a", "b", "a", "a"].iter().map(|name| node(name)).collect();
    unique_names(&mut nodes, &[0, 1, 2, 3], Format::Json);
    assert_eq!(names(&nodes), ["a", "b", "a (2)", "a (3)"]);
    let mut nodes: Vec<Node> = ["item", "x", "item"]
        .iter()
        .map(|name| node(name))
        .collect();
    unique_names(&mut nodes, &[0, 1, 2], Format::Xml);
    assert_eq!(names(&nodes), ["item[1]", "x", "item[2]"]);
    let mut nodes: Vec<Node> = ["a", "b"].iter().map(|name| node(name)).collect();
    unique_names(&mut nodes, &[0, 1], Format::Xml);
    assert_eq!(names(&nodes), ["a", "b"], "unique names stay");
}

/// A key may itself be written as a number would make another.
#[test]
fn a_number_given_is_one_no_key_has() {
    let mut nodes: Vec<Node> = ["a", "a", "a (2)", "a"]
        .iter()
        .map(|name| node(name))
        .collect();
    let sorted = unique_names(&mut nodes, &[0, 1, 2, 3], Format::Json);
    assert_eq!(names(&nodes), ["a", "a (3)", "a (2)", "a (4)"]);
    assert_eq!(sorted, [0, 2, 1, 3]);
    let keys: Vec<&str> = nodes.iter().map(Node::key).collect();
    assert_eq!(keys, ["a", "a", "a (2)", "a"]);
}

/// A key the panel shows by another name keeps it when a number is added; XML's names are their own.
#[test]
fn a_renamed_entry_keeps_the_documents_key() {
    let pointer = |name: &str| Node {
        key: Some("a/b".into()),
        ..node(name)
    };
    let mut nodes = vec![pointer("a~1b"), pointer("a~1b")];
    unique_names(&mut nodes, &[0, 1], Format::Json);
    assert_eq!(names(&nodes), ["a~1b", "a~1b (2)"]);
    let keys: Vec<&str> = nodes.iter().map(Node::key).collect();
    assert_eq!(keys, ["a/b", "a/b"]);
    let mut nodes: Vec<Node> = ["item", "item"].iter().map(|name| node(name)).collect();
    let sorted = unique_names(&mut nodes, &[0, 1], Format::Xml);
    assert!(nodes.iter().all(|node| node.key.is_none()));
    assert_eq!(sorted, [0, 1]);
}

/// A folder of many entries finds each by its name at once, in the order the document has them.
#[test]
fn a_big_folder_finds_its_entries_by_name() {
    let count = 50_000;
    let mut nodes = vec![Node::new(String::new(), Kind::Object, 0)];
    nodes.extend((0..count).map(|at| node(&format!("k{}", count - at))));
    let children: Vec<usize> = (1..=count).collect();
    let sorted = unique_names(&mut nodes, &children, Format::Json);
    (nodes[0].children, nodes[0].sorted) = (children, sorted);
    let tree = Tree {
        format: Format::Json,
        source: Source::Memory(Vec::new()),
        nodes,
    };
    for at in 1..=count {
        assert_eq!(tree.child(0, &format!("k{}", count + 1 - at)), Some(at));
    }
    assert_eq!(tree.child(0, "k0"), None);
    assert_eq!(tree.child(0, "zzz"), None);
}

#[test]
fn keys_are_written_as_a_pointer_writes_them() {
    assert_eq!(key_name("a/b~c"), "a~1b~0c");
    assert_eq!(key_name(""), "\"\"");
    assert_eq!(key_name(".."), "\"..\"");
    assert_eq!(key_name("."), "\".\"");
    assert_eq!(key_name("plain"), "plain");
}

#[test]
fn a_path_finds_its_node_an_array_by_its_index() {
    let mut nodes = vec![Node::new(String::new(), Kind::Object, 0)];
    let mut list = Node::new("list".to_string(), Kind::Array, 1);
    list.children = vec![2, 3];
    nodes[0].children = vec![1];
    nodes.push(list);
    nodes.push(node("0"));
    nodes.push(node("1"));
    let tree = Tree {
        format: Format::Json,
        source: Source::Memory(Vec::new()),
        nodes,
    };
    assert_eq!(tree.find("/"), Some(0));
    assert_eq!(tree.find(""), Some(0));
    assert_eq!(tree.find("/list"), Some(1));
    assert_eq!(tree.find("/list/1"), Some(3));
    assert_eq!(tree.find("/list/2"), None);
    // An index is found as the panel writes it, never as another number of the same value.
    assert_eq!(tree.find("/list/01"), None);
    assert_eq!(tree.find("/list/+1"), None);
    assert_eq!(tree.find("/list/x"), None);
    assert_eq!(tree.find("/none"), None);
    assert_eq!(tree.path_in("/", Some("a")), "/a");
    assert_eq!(tree.path_in("/list", Some("1")), "/list/1");
    assert_eq!(tree.path_in("/list/", None), "/list");
    assert_eq!(tree.path_in("/", None), "/");
    assert_eq!(tree.path_in("", None), "/");
}

#[test]
fn only_objects_arrays_and_elements_are_folders() {
    for kind in [Kind::Object, Kind::Array, Kind::Element] {
        assert!(kind.is_container(), "{kind:?}");
    }
    for kind in [
        Kind::Str,
        Kind::Plain,
        Kind::Leaf,
        Kind::Attribute,
        Kind::Text,
        Kind::Comment,
    ] {
        assert!(!kind.is_container(), "{kind:?}");
    }
}
