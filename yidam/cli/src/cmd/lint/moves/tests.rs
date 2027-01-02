use super::super::testkit::node;
use super::*;

fn gage(name: &str, more: &str) -> Node {
    let rel = format!(".yidam/corpus/gage/{name}.yml");
    node(&rel, &format!("class: gage\nlabel: {name}\n{more}"))
}

/// The id of the node that left `gage/<old>`.
fn left(nodes: &[Node], old: &str) -> Option<String> {
    let went = Moves::over(nodes).of_id(&format!("gage/{old}"));
    went.map(|w| w.id())
}

const FROM: &str = "moved-from: ../gage/outlet.yml\n";

#[test]
fn one_node_that_left_a_path_is_the_answer() {
    let nodes = [gage("mouth", FROM), gage("other", "")];
    assert_eq!(left(&nodes, "outlet").as_deref(), Some("gage/mouth"));
    assert_eq!(left(&nodes, "mouth"), None);
    assert_eq!(left(&nodes, "never"), None);
}

#[test]
fn two_that_left_it_or_one_that_is_there_again_is_no_answer() {
    assert_eq!(
        left(&[gage("mouth", FROM), gage("bar", FROM)], "outlet"),
        None
    );
    // A third claim does not bring the answer back.
    let three = [gage("a", FROM), gage("b", FROM), gage("c", FROM)];
    assert_eq!(left(&three, "outlet"), None);
    assert_eq!(
        left(&[gage("mouth", FROM), gage("outlet", "")], "outlet"),
        None
    );
}

/// The second rename overwrote the first name, so only the last move is followed.
#[test]
fn only_the_last_move_is_followed() {
    let nodes = [gage("delta", "moved-from: ../gage/mouth.yml\n")];
    assert_eq!(left(&nodes, "mouth").as_deref(), Some("gage/delta"));
    assert_eq!(left(&nodes, "outlet"), None);
}

/// A list, a path outside the corpus and an empty value each say nothing about a node.
#[test]
fn a_line_that_names_no_node_is_not_a_move() {
    for line in [
        "moved-from: [../gage/outlet.yml]\n",
        "moved-from: ../../catalog/outlet.md\n",
        "moved-from:\n",
    ] {
        let moves = [gage("mouth", line)];
        assert_eq!(left(&moves, "outlet"), None, "{line}");
        let moves = Moves::over(&moves);
        assert!(moves.of_path(".yidam/catalog/outlet.md").is_none());
    }
}

/// An entry names a node in a directory below its class by its last two segments.
#[test]
fn a_reference_is_answered_by_the_last_two_segments() {
    let moved = |rel: &str, from: &str| {
        node(
            &format!(".yidam/corpus/{rel}.yml"),
            &format!("class: gage\nmoved-from: {from}\n"),
        )
    };
    let id = |nodes: &[Node], path: &str| {
        let went = Moves::over(nodes).of_reference(path);
        went.map(|w| w.id())
    };
    let deep = || moved("gage/upper/mouth", "outlet.yml");
    assert_eq!(
        id(&[deep()], "upper/outlet").as_deref(),
        Some("gage/upper/mouth")
    );
    // Another node left a path that ends the same way.
    let twin = moved("reach/upper/bar", "outlet.yml");
    assert_eq!(id(&[deep(), twin], "upper/outlet"), None);
    // The new name would be another node's too.
    let twin = node(".yidam/corpus/reach/upper/mouth.yml", "class: reach\n");
    assert_eq!(id(&[deep(), twin], "upper/outlet"), None);
}

fn edit(text: &str, near: usize, place: &[Step]) -> Option<(usize, usize)> {
    let made = scalar_edit(("n.yml", text, near), place, ("a/b", "a/c"))?;
    assert_eq!(made.found, "a/b");
    Some((made.line, made.start))
}

/// The parse decides which of the places the words are written is the one meant.
#[test]
fn an_edit_changes_one_scalar_and_nothing_else() {
    let second = [Step::Key("expect"), Step::At(1)];
    for (text, at) in [
        ("# a/b\nexpect:\n  - z/a/b\n  - a/b # a/b\n", Some((4, 4))),
        ("expect:\n  - a/b\n  - a/b\n", Some((3, 4))),
        ("expect: [a/b, \"a/b\"]\n", Some((1, 15))),
        ("expect: [é, 'a/b']\r\n", Some((1, 14))),
        // The words are in the file, and not as the entry has them.
        ("expect:\n  - x\n  - \"a\\/b\" # a/b\n", None),
        // One anchor is two entries.
        ("expect:\n  - &it a/b\n  - *it\n", None),
        ("expect:\n  - x\n", None),
        ("expect: [\n", None),
    ] {
        for near in [0, 1, 3, 99] {
            assert_eq!(edit(text, near, &second), at, "{text:?} from {near}");
        }
    }
}

/// A new name that YAML would read as something else is not written.
#[test]
fn an_edit_that_would_not_read_back_is_none() {
    let text = "node: a/b\n";
    let made = |to| scalar_edit(("n.yml", text, 1), &[Step::Key("node")], ("a/b", to));
    assert!(made("a/c").is_some());
    assert!(made("a/c #2").is_none());
    assert!(made("a: c").is_none());
}
