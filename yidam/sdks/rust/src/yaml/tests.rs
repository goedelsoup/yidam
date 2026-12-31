//! The tree and functions of `yaml`, held to what they read, write and refuse.
//!
//! These were held against `serde_yaml_ng`, the parser underneath until #991, document for
//! document. With it gone, what it read is recorded instead: `battery.golden` holds every
//! document of [`DOCUMENTS`] as it read under the old parser, and the switch regenerated it, so
//! the switch's diff of that file is the whole of what changed. [`decided`] holds each
//! difference the switch made on purpose, one test each.

use super::*;
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

/// Documents this module reads. Between them: every scalar resolution the parity contract
/// names, keys that are not strings, tags, anchors, merge keys, and block scalars.
const DOCUMENTS: &[&str] = &[
    "",
    "~",
    "null",
    "true",
    "False",
    "yes",
    "no",
    "on",
    "42",
    "-7",
    "0",
    "+3",
    "18446744073709551615",
    "-9223372036854775808",
    "1234567890123456789012345678901234567890123",
    "1.0",
    "1.5e3",
    "-0.0",
    "1e400",
    ".inf",
    "-.inf",
    ".nan",
    ".NaN",
    "0x1F",
    "0o17",
    "0b101",
    "00060",
    "1_000",
    "'quoted'",
    "\"7\"",
    "plain text",
    "- a\n- 1\n- true\n- ~\n- 1.5\n",
    "a: 1\nb: two\nc: [1, 2, 3]\n",
    "z: 1\na: 2\nm: 3\n",
    "2024: year\ntrue: flag\n1.5: half\n~: nothing\n",
    "? [a, b]\n: pair\n",
    "? {k: v}\n: nested key\n",
    "outer:\n  inner:\n    - x: 1\n      y: 2\n    - []\n    - {}\n",
    "text: |\n  line one\n  line two\n",
    "folded: >\n  one\n  two\n",
    "keep: |+\n  kept\n\nstrip: |-\n  stripped\n",
    "empty:\nlist: []\nmap: {}\n",
    "!custom value",
    "tagged: !thing\n  a: 1\n",
    "- !a 1\n- !b [2]\n- !c {d: 3}\n- !d\n",
    "str: !!str 7\nint: !!int '7'\n",
    "anchor: &x {a: 1}\nalias: *x\n",
    "base: &b {a: 1, b: 2}\nderived:\n  <<: *b\n  c: 3\n",
    "date: 2024-01-02\ntime: 2024-01-02T03:04:05Z\n",
    "'yes': 'no'\n'1': one\n",
    "unicode: \"caf\\u00e9 \\U0001F600\"\n",
    "s: \"multi\\nline\"\n",
    "colon: 'a: b'\nhash: 'a #b'\ndash: '- a'\nempty: ''\nspace: ' '\n",
    "~: ~\n",
    "# only a comment\n",
    "---\nonly: one\n",
    "a: 1 # trailing\n",
    "nested: [[1, [2, [3]]], {a: {b: {c: ~}}}]\n",
];

/// Text this module refuses, each for a different reason.
const REFUSED: &[&str] = &[
    "a: [1, 2",
    "a: 1\n b: 2\n",
    "a: b: c",
    "a: 1\na: 2\n",
    "{a: 1, a: 2}",
    "1: x\n1: y\n",
    "---\na: 1\n---\nb: 2\n",
    "key: *missing\n",
    "- a\nb: c\n",
    "\"unterminated",
    "a:\n\t- tab\n",
    "x: !!int text\n",
    "- [\n",
];

fn ours(text: &str) -> Value {
    from_str(text).unwrap_or_else(|e| panic!("{text:?} does not read: {e}"))
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

// ── the battery, recorded ─────────────────────────────────────────────────────
//
// What each document of [`DOCUMENTS`] reads to, and what that tree writes back as, in
// `battery.golden` beside this file. The parser changed under this module once (#991), and the
// golden is how that change was reviewed: it was recorded under the old parser first, then
// regenerated under the new one, and the diff between the two is every difference the switch
// made to these documents. `UPDATE_GOLDENS=1` rewrites it.

fn battery() -> String {
    let mut out = String::new();
    for (i, text) in DOCUMENTS.iter().enumerate() {
        let read = from_str::<Value>(text);
        let tree = match &read {
            Ok(value) => format!("{value:?}"),
            Err(error) => format!("refused: {error}"),
        };
        let written = match read.map(|value| to_string(&value)) {
            Ok(Ok(text)) => format!("{text:?}"),
            Ok(Err(error)) => format!("unwritable: {error}"),
            Err(_) => "-".to_string(),
        };
        out.push_str(&format!(
            "--- {}\ntext:    {text:?}\nread:    {tree}\nwritten: {written}\n",
            i + 1
        ));
    }
    out
}

#[test]
fn every_document_reads_and_writes_as_recorded() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/yaml/battery.golden");
    let now = battery();
    // The CLI suite's one golden variable (`yidam/cli/tests/common/golden.rs`).
    const UPDATE: &str = "UPDATE_GOLDENS";
    if std::env::var_os(UPDATE).is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        now == recorded,
        "a document of the battery reads or writes differently from {}; rerun with \
         UPDATE_GOLDENS=1 and review the diff:\n{now}",
        path.display()
    );
}

#[test]
fn bytes_read_as_the_text_does() {
    for text in DOCUMENTS {
        let from_bytes: Value = from_slice(text.as_bytes()).unwrap();
        assert_eq!(from_bytes, ours(text), "{text:?}");
    }
    assert!(from_slice::<Value>(&[0xff, 0xfe]).is_err());
}

#[test]
fn what_is_written_reads_back_equal() {
    for text in DOCUMENTS {
        let mine = ours(text);
        let written = to_string(&mine).unwrap_or_else(|e| panic!("{text:?} does not write: {e}"));
        assert_eq!(ours(&written), mine, "{text:?} wrote {written:?}");
    }
}

/// Every refusal is a refusal, and where the text itself is malformed it says where.
#[test]
fn refused_text_is_refused_and_a_scan_error_has_a_position() {
    for text in REFUSED {
        let error = from_str::<Value>(text).expect_err(text);
        assert!(!error.to_string().is_empty(), "{text:?}");
    }
    for text in ["a: [1, 2", "a: 1\n b: 2\n", "\"unterminated", "- [\n"] {
        let error = from_str::<Value>(text).expect_err(text);
        assert!(error.location().is_some(), "{text:?}: {error}");
    }
}

#[test]
fn an_error_says_where() {
    let error = from_str::<Value>("a: 1\nb: [1, 2\nc: 3\n").unwrap_err();
    let at = error.location().expect("a scan error has a position");
    // The flow sequence runs on into line 3, and `c: 3` is where it stops making sense.
    assert_eq!((at.line(), at.column()), (3, 2));
    assert!(error.to_string().contains("line 3, column 2"), "{error}");
    assert_eq!(&"a: 1\nb: [1, 2\nc: 3\n"[at.index()..=at.index()], ":");
}

#[test]
fn a_repeated_key_is_named_in_the_error() {
    for (text, named) in [
        ("a: 1\na: 2\n", "duplicate mapping key: a"),
        ("1: x\n1: y\n", "duplicate mapping key: 1"),
        ("true: x\ntrue: y\n", "duplicate mapping key: true"),
    ] {
        let error = from_str::<Value>(text).unwrap_err().to_string();
        assert!(error.contains(named), "{text:?} said {error:?}");
    }
    for text in ["~: x\n~: y\n", "[a]: x\n[a]: y\n"] {
        assert!(from_str::<Value>(text).is_err(), "{text:?}");
    }
}

/// Equality, order and hashing agree with each other over the whole battery.
#[test]
fn two_trees_order_and_hash_consistently() {
    let mine: Vec<Value> = DOCUMENTS.iter().map(|text| ours(text)).collect();
    for (i, a) in mine.iter().enumerate() {
        for (j, b) in mine.iter().enumerate() {
            let pair = (DOCUMENTS[i], DOCUMENTS[j]);
            if a == b {
                assert_eq!(hash_of(a), hash_of(b), "{pair:?}");
                assert_eq!(
                    a.partial_cmp(b),
                    Some(std::cmp::Ordering::Equal),
                    "{pair:?}"
                );
            } else {
                assert_ne!(
                    a.partial_cmp(b),
                    Some(std::cmp::Ordering::Equal),
                    "{pair:?}"
                );
            }
        }
    }
}

fn stream(text: &str) -> Vec<Result<Value, ()>> {
    documents(text).map(|d| d.map_err(|_| ())).collect()
}

#[test]
fn every_document_of_a_stream_is_read_in_order() {
    let a = ours("a: 1");
    let b = ours("b: 2");
    assert_eq!(stream(""), [Ok(Value::Null)]);
    assert_eq!(stream("a: 1\n"), [Ok(a.clone())]);
    assert_eq!(
        stream("---\na: 1\n---\nb: 2\n---\n- c\n"),
        [Ok(a.clone()), Ok(b.clone()), Ok(ours("[c]"))]
    );
    assert_eq!(
        stream("---\na: 1\n...\n---\nb: 2\n"),
        [Ok(a.clone()), Ok(b.clone())]
    );
    // A document that is only null between two others is not yielded (#991).
    assert_eq!(stream("a: 1\n---\n---\nb: 2\n"), [Ok(a.clone()), Ok(b)]);
    assert_eq!(stream("---\na: 1\n---\nb: [\n"), [Ok(a.clone()), Err(())]);
    assert_eq!(
        stream("---\na: 1\n---\nb: 2\nb: 3\n---\nc: 4\n"),
        [Ok(a.clone()), Err(())]
    );
    assert_eq!(
        stream("---\na: 1\n---\nb: *missing\nc: 2\n---\nd: 3\n"),
        [Ok(a), Err(())]
    );
}

#[test]
fn a_stream_ends_at_the_first_document_that_does_not_read() {
    let read: Vec<Result<Value, Error>> = documents("---\na: 1\n---\nb: [\n").collect();
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].as_ref().unwrap(), &ours("a: 1"));
    let error = read[1].as_ref().unwrap_err();
    assert_eq!(error.location().map(|at| at.line()), Some(4));
}

#[test]
fn empty_text_is_one_null_document() {
    let read: Vec<Value> = documents("").map(Result::unwrap).collect();
    assert_eq!(read, [Value::Null]);
    assert_eq!(documents("---\na: 1\n---\nb: 2\n").count(), 2);
}

/// A node as the corpus types read one: named fields, and every other key kept in order.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Node<M> {
    id: String,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    links: Vec<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(flatten)]
    extra: M,
}

const NODES: &[&str] = &[
    "id: a\n",
    "id: a\ncount: 3\nlinks: [b, c]\nnote: hello\n",
    "id: a\nzeta: 1\nalpha: [x, {y: 2}]\nlinks:\n",
    "id: a\nsite: 00060\nflag: yes\nratio: .inf\nwhen: 2024-01-02\n",
    "id: a\nnote: ~\nnested:\n  deep:\n    - 1\n    - two\n",
];

#[test]
fn a_struct_with_flattened_extra_reads_and_writes_back() {
    for text in NODES {
        let mine: Node<Mapping> = from_str(text).unwrap();
        let tree = ours(text);
        assert_eq!(mine.id, tree["id"].as_str().unwrap(), "{text:?}");
        for (key, value) in &mine.extra {
            assert_eq!(&tree[key], value, "{text:?}");
        }
        let written = to_string(&mine).unwrap();
        assert_eq!(
            from_str::<Node<Mapping>>(&written).unwrap(),
            mine,
            "{text:?}"
        );
    }
    let mine: Node<Mapping> = from_str(NODES[3]).unwrap();
    assert_eq!(
        to_string(&mine).unwrap(),
        "id: a\ncount: 0\nlinks: []\nnote: null\nsite: \"00060\"\nflag: \"yes\"\nratio: .inf\nwhen: \"2024-01-02\"\n"
    );
}

/// `to_value` is the tree of what `to_string` writes, read back.
#[test]
fn a_struct_becomes_the_value_its_text_reads_as() {
    for text in NODES {
        let mine: Node<Mapping> = from_str(text).unwrap();
        let value = to_value(&mine).unwrap();
        assert_eq!(value, ours(&to_string(&mine).unwrap()), "{text:?}");
        assert_eq!(
            from_value::<Node<Mapping>>(value).unwrap(),
            mine,
            "{text:?}"
        );
    }
    let error = from_value::<Node<Mapping>>(Value::from("not a node")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "invalid type: string \"not a node\", expected struct Node"
    );
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Shape {
    Unit,
    Newtype(u32),
    Tuple(u32, String),
    Struct { side: u32 },
}

/// A variant with data is `{Variant: data}`, written, read and converted alike.
#[test]
fn an_enum_round_trips_through_text_and_tree() {
    for shape in [
        Shape::Unit,
        Shape::Newtype(3),
        Shape::Tuple(1, "a".into()),
        Shape::Struct { side: 2 },
    ] {
        let text = to_string(&shape).unwrap();
        let value = to_value(&shape).unwrap();
        assert_eq!(value, ours(&text), "{shape:?} wrote {text:?}");
        assert_eq!(from_str::<Shape>(&text).unwrap(), shape);
        assert_eq!(from_value::<Shape>(value).unwrap(), shape);
    }
    assert_eq!(to_string(&Shape::Newtype(3)).unwrap(), "Newtype: 3\n");
    // The old writer's shape, a tag, still converts.
    let tagged = Value::Tagged(Box::new(TaggedValue {
        tag: Tag::new("Newtype"),
        value: Value::from(3),
    }));
    assert_eq!(from_value::<Shape>(tagged).unwrap(), Shape::Newtype(3));
}

#[test]
fn a_typed_read_refuses_what_does_not_fit() {
    for text in [
        "count: 3\n",
        "id: a\ncount: many\n",
        "id: a\ncount: -1\n",
        "id: [a]\n",
        "- id: a\n",
        "id: a\nid: b\n",
    ] {
        assert!(from_str::<Node<Mapping>>(text).is_err(), "{text:?}");
    }
    let error = from_str::<Node<Mapping>>("id: a\ncount: many\n").unwrap_err();
    assert!(
        error.location().is_some(),
        "a typed error keeps its position: {error}"
    );
}

#[test]
fn a_mapping_keeps_the_order_it_was_written_in() {
    let value = ours("z: 1\na: 2\nm: 3\n");
    let mapping = value.as_mapping().unwrap();
    let keys: Vec<&str> = mapping.keys().filter_map(Value::as_str).collect();
    assert_eq!(keys, ["z", "a", "m"]);
    assert_eq!(to_string(&value).unwrap(), "z: 1\na: 2\nm: 3\n");
}

#[test]
fn two_mappings_are_equal_whatever_order_their_keys_are_in() {
    let (one, other) = (ours("a: 1\nb: [2]\n"), ours("b: [2]\na: 1\n"));
    assert_eq!(one, other);
    assert_eq!(hash_of(&one), hash_of(&other));
    assert_eq!(
        one.partial_cmp(&other),
        Some(std::cmp::Ordering::Equal),
        "order is taken over sorted entries"
    );
    assert_ne!(one, ours("a: 1\nb: [3]\n"));
    assert_ne!(one, ours("a: 1\n"));
}

#[test]
fn a_mapping_is_looked_up_by_text_or_by_value() {
    let value = ours("name: x\n2024: year\ntrue: flag\n? [a, b]\n: pair\n");
    let mapping = value.as_mapping().unwrap();
    assert_eq!(mapping.get("name"), Some(&Value::from("x")));
    assert_eq!(mapping.get(String::from("name")), Some(&Value::from("x")));
    assert_eq!(mapping.get(Value::from("name")), Some(&Value::from("x")));
    let key = Value::from("name");
    assert_eq!(mapping.get(&key), Some(&Value::from("x")));
    assert_eq!(mapping.get(Value::from(2024)), Some(&Value::from("year")));
    assert_eq!(mapping.get(Value::from(true)), Some(&Value::from("flag")));
    assert_eq!(
        mapping.get(Value::from(vec!["a", "b"])),
        Some(&Value::from("pair"))
    );
    // A key is its type as well as its text: `2024` the number is not `"2024"`.
    assert_eq!(mapping.get("2024"), None);
    assert_eq!(mapping.get("true"), None);
    assert!(mapping.contains_key("name"));
    assert!(!mapping.contains_key("missing"));
    assert_eq!(mapping["name"], Value::from("x"));
    assert_eq!(value["name"], "x");
    assert_eq!(value.get("name").and_then(Value::as_str), Some("x"));
    // A position asked of a mapping is the number key, as in the backend.
    assert_eq!(value.get(2024), Some(&Value::from("year")));
    assert_eq!(value.get(7), None);
}

#[test]
fn a_mapping_is_edited_in_place() {
    let mut mapping = Mapping::new();
    assert!(mapping.is_empty());
    assert_eq!(mapping.insert("a".into(), 1.into()), None);
    assert_eq!(mapping.insert("b".into(), 2.into()), None);
    assert_eq!(mapping.insert("c".into(), 3.into()), None);
    assert_eq!(mapping.insert("a".into(), 10.into()), Some(Value::from(1)));
    assert_eq!(mapping.len(), 3);

    *mapping.get_mut("b").unwrap() = Value::from("two");
    mapping["c"] = Value::Null;
    mapping.entry("d".into()).or_insert(4.into());
    mapping
        .entry("d".into())
        .and_modify(|v| *v = 5.into())
        .or_insert(Value::Null);
    assert_eq!(
        to_string(&mapping).unwrap(),
        "a: 10\nb: two\nc: null\nd: 5\n"
    );

    // `shift_remove` keeps the order of what is left; `remove` is the backend's, which
    // moves the last entry into the gap.
    let mut shifted = mapping.clone();
    assert_eq!(shifted.shift_remove("a"), Some(Value::from(10)));
    assert_eq!(to_string(&shifted).unwrap(), "b: two\nc: null\nd: 5\n");
    assert_eq!(mapping.remove("a"), Some(Value::from(10)));
    assert_eq!(to_string(&mapping).unwrap(), "d: 5\nb: two\nc: null\n");
    assert_eq!(mapping.remove("a"), None);

    mapping.retain(|key, _| key != "c");
    let pairs: Vec<(Value, Value)> = mapping.clone().into_iter().collect();
    assert_eq!(pairs, [("d".into(), 5.into()), ("b".into(), "two".into())]);
    assert_eq!(pairs.into_iter().collect::<Mapping>(), mapping);
    for (_, value) in &mut mapping {
        *value = Value::Null;
    }
    assert!(mapping.values().all(Value::is_null));
}

#[test]
fn mapping_edits_write_in_order() {
    let mut mine = Mapping::new();
    for key in ["z", "a", "m", "q", "b"] {
        mine.insert(key.into(), Value::from(key.len()));
    }
    mine.remove("a");
    mine.insert(Value::from(3), Value::Null);
    mine.remove(Value::from("z"));
    // `remove` moves the last entry into the gap, as `swap_remove` does.
    assert_eq!(to_string(&mine).unwrap(), "3: null\nb: 1\nm: 1\nq: 1\n");
}

#[test]
fn a_missing_index_reads_as_null() {
    let value = ours("a:\n  b: [1, 2]\n");
    assert_eq!(value["a"]["b"][1], 2);
    assert!(value["a"]["missing"].is_null());
    assert!(value["a"]["b"][9].is_null());
    assert!(value["a"]["b"]["not a mapping"].is_null());
    assert!(value["missing"]["deeper"][0].is_null());
}

#[test]
fn writing_through_an_index_makes_the_mapping() {
    let mut value = Value::Null;
    value["a"]["b"] = Value::from(1);
    value["a"]["c"] = Value::from(vec![1, 2]);
    value["a"]["c"][0] = Value::from("first");
    assert_eq!(
        to_string(&value).unwrap(),
        "a:\n  b: 1\n  c:\n  - first\n  - 2\n"
    );
    assert_eq!(value, ours("a: {b: 1, c: [first, 2]}"));
}

#[test]
#[should_panic(expected = "cannot access index 5 of YAML sequence of length 2")]
fn writing_past_the_end_of_a_sequence_panics() {
    let mut value = ours("[1, 2]");
    value[5] = Value::Null;
}

#[test]
#[should_panic(expected = "cannot access key \"a\" in YAML string")]
fn writing_a_key_into_a_scalar_panics() {
    let mut value = Value::from("text");
    value["a"] = Value::Null;
}

#[test]
fn writing_a_position_into_a_mapping_adds_a_number_key() {
    let mut value = ours("a: 1");
    value[0] = Value::from("zero");
    assert_eq!(value, ours("a: 1\n0: zero\n"));
    assert_eq!(to_string(&value).unwrap(), "a: 1\n0: zero\n");
}

#[test]
#[should_panic(expected = "cannot access index 0 of YAML string")]
fn writing_a_position_into_a_scalar_panics() {
    let mut value = Value::from("text");
    value[0] = Value::Null;
}

/// A tag built in code is kept on the tree, and the accessors look through it.
#[test]
fn a_tag_is_kept_on_the_tree_and_the_value_under_it_is_still_read() {
    let mut value = Value::Mapping(Mapping::new());
    value["thing"] = Value::Tagged(Box::new(TaggedValue {
        tag: Tag::new("!unit"),
        value: ours("amount: 3"),
    }));
    let Value::Tagged(tagged) = &value["thing"] else {
        panic!("the tag is kept: {value:?}");
    };
    assert_eq!(tagged.tag, "!unit");
    assert_eq!(tagged.tag, "unit");
    assert_eq!(tagged.tag, Tag::new("unit"));
    assert_eq!(tagged.tag.to_string(), "!unit");
    assert_eq!(value["thing"]["amount"], 3);
    assert!(value["thing"].is_mapping());
}

#[test]
fn a_value_is_made_from_plain_rust() {
    assert_eq!(Value::from("a"), Value::String("a".into()));
    assert_eq!(Value::from(String::from("a")), "a");
    assert_eq!(Value::from(true), true);
    assert_eq!(Value::from(7_u8), 7);
    assert_eq!(Value::from(-7_i64), -7);
    assert_eq!(Value::from(1.5), 1.5);
    assert_eq!(Value::from(vec!["a", "b"]), ours("[a, b]"));
    assert_eq!(Value::from(&[1, 2][..]), ours("[1, 2]"));
    assert_eq!(["a", "b"].into_iter().collect::<Value>(), ours("[a, b]"));
    assert_eq!(Value::from(Mapping::new()), ours("{}"));
    assert_eq!(Value::default(), Value::Null);
}

/// What each number reads as and prints as, recorded under the old parser and unchanged.
#[test]
fn a_number_reads_and_prints_as_it_did() {
    for (text, shown, i64_, u64_) in [
        ("0", "0", Some(0), Some(0)),
        ("42", "42", Some(42), Some(42)),
        ("-7", "-7", Some(-7), None),
        (
            "18446744073709551615",
            "18446744073709551615",
            None,
            Some(u64::MAX),
        ),
        (
            "-9223372036854775808",
            "-9223372036854775808",
            Some(i64::MIN),
            None,
        ),
        ("1.0", "1.0", None, None),
        ("1.5", "1.5", None, None),
        ("-0.0", "-0.0", None, None),
        ("1e21", "1e21", None, None),
        ("1.5e-7", "1.5e-7", None, None),
        (
            "1234567890123456789012345678901234567890123",
            "1.2345678901234567e42",
            None,
            None,
        ),
        (".inf", ".inf", None, None),
        ("-.inf", "-.inf", None, None),
        (".nan", ".nan", None, None),
    ] {
        let Value::Number(n) = ours(text) else {
            panic!("{text:?} is not a number");
        };
        assert_eq!(n.to_string(), shown, "{text:?}");
        assert_eq!(format!("{n:?}"), format!("Number({shown})"), "{text:?}");
        assert_eq!((n.as_i64(), n.as_u64()), (i64_, u64_), "{text:?}");
        assert_eq!(n.is_f64(), i64_.is_none() && u64_.is_none(), "{text:?}");
        assert_eq!(n.is_nan(), text == ".nan", "{text:?}");
        assert_eq!(n.is_infinite(), text.ends_with(".inf"), "{text:?}");
    }
}

#[test]
fn an_integer_and_the_same_float_are_different_numbers() {
    assert_ne!(ours("1"), ours("1.0"));
    assert_eq!(ours(".nan"), ours(".NaN"));
    assert_eq!(Number::from(f64::NAN), Number::from(-f64::NAN));
    assert_eq!(Number::from(7_u8), Number::from(7_i64));
    assert!(Number::from(-1_i32) < Number::from(0_u64));
}

// ── what the switch decided ───────────────────────────────────────────────────
//
// `parser_comparison`'s probes held each typed difference between `serde_yaml_ng` and
// `serde-saphyr` that no tracked file exercised, as both backends answered it. #991's change 4
// decided each one, and these hold the decision. "As before" is the old parser's answer, kept
// by an option or by `backend::from_str`'s fallback through the tree; "new" is the new parser's,
// accepted.
mod decided {
    use super::*;

    fn text(s: &str) -> Value {
        Value::String(s.to_string())
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Header {
        #[serde(default)]
        name: Option<String>,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Text {
        name: String,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Links {
        links: Vec<String>,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Properties {
        properties: BTreeMap<String, String>,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    struct Count {
        n: u32,
    }

    /// New: a tag the schema does not know is read through and dropped. The old parser kept it
    /// as a [`Value::Tagged`]. No tracked document in 20 repositories carries one.
    #[test]
    fn a_custom_tag_is_dropped() {
        assert_eq!(ours("!custom value\n"), text("value"));
        assert_eq!(ours("tagged: !thing\n  a: 1\n"), ours("tagged:\n  a: 1\n"));
    }

    /// As before: `!!binary` is the text written, not the bytes it encodes, in a tree and in a
    /// `String` (`ignore_binary_tag_for_string`).
    #[test]
    fn a_binary_tag_is_the_text_written() {
        assert_eq!(ours("!!binary aGVsbG8=\n"), text("aGVsbG8="));
        assert_eq!(
            from_str::<Text>("name: !!binary aGVsbG8=\n").unwrap(),
            Text {
                name: "aGVsbG8=".into()
            }
        );
    }

    /// New: an integer past 64 bits is a float. The old parser refused one between 64 and 128
    /// bits and rounded one past 128 to a float; now both round.
    #[test]
    fn an_integer_past_64_bits_is_a_float() {
        assert_eq!(
            ours("123456789012345678901234567890\n"),
            Value::Number(Number::from(1.2345678901234568e29))
        );
        assert_eq!(
            ours("-123456789012345678901234567890\n"),
            Value::Number(Number::from(-1.2345678901234568e29))
        );
    }

    /// New: a float past `f64` is infinity. The old parser read `1e400` as the text `"1e400"`.
    #[test]
    fn a_float_past_f64_is_infinite() {
        assert_eq!(ours("1e400\n"), Value::Number(Number::from(f64::INFINITY)));
    }

    /// As before: `name:` with nothing after it is the empty string (`null_as_string`).
    #[test]
    fn null_into_a_string_is_empty() {
        assert_eq!(
            from_str::<Text>("name:\n").unwrap(),
            Text {
                name: String::new()
            }
        );
    }

    /// As before: `links:` with nothing after it is an empty list, through the fallback.
    #[test]
    fn null_into_a_list_is_empty() {
        assert_eq!(
            from_str::<Links>("links:\n").unwrap(),
            Links { links: vec![] }
        );
        assert_eq!(
            from_value::<Links>(ours("links:\n")).unwrap(),
            Links { links: vec![] }
        );
    }

    /// The second read that lets a null list through reads every scalar as the first does:
    /// `name: ~` is `~` beside `links:` with nothing after it, as it is without it.
    #[test]
    fn a_null_list_does_not_change_how_a_string_beside_it_reads() {
        #[derive(Debug, PartialEq, Deserialize)]
        struct Node {
            name: String,
            links: Vec<String>,
            #[serde(default)]
            nested: Option<Links>,
        }
        assert_eq!(
            from_str::<Node>("name: ~\nlinks:\nnested:\n  links:\n").unwrap(),
            Node {
                name: "~".into(),
                links: vec![],
                nested: Some(Links { links: vec![] }),
            }
        );
        assert_eq!(from_str::<Text>("name: ~\n").unwrap().name, "~");
    }

    /// Where a document has a null list and something really wrong, the error is about the
    /// thing that is wrong, with its position.
    #[test]
    fn a_null_list_does_not_hide_the_error_beside_it() {
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Node {
            links: Vec<String>,
            n: u32,
        }
        let error = from_str::<Node>("links:\nn: abc\n").unwrap_err();
        assert_eq!(error.location().map(|at| at.line()), Some(2), "{error}");
    }

    /// A tree cannot tell `name:` from `name: ~`, so a null does not convert to a string, as it
    /// did not under `serde_yaml_ng`. Lists and maps still convert to empty ones.
    #[test]
    fn a_null_tree_does_not_convert_to_a_string() {
        assert!(from_value::<String>(Value::Null).is_err());
        assert!(from_value::<Text>(ours("name:\n")).is_err());
        assert_eq!(
            from_value::<Vec<String>>(Value::Null).unwrap(),
            Vec::<String>::new()
        );
    }

    /// As before: the parser's default budget does not cap a document's size. A computed table
    /// over a large corpus is past its 250,000 nodes, and a stream past its 1,024 documents.
    #[test]
    fn a_large_document_reads() {
        let rows = 100_000;
        let text: String = (0..rows)
            .map(|i| format!("- id: n{i}\n  score: {i}\n"))
            .collect();
        let read: Value = from_str(&text).unwrap();
        assert_eq!(read.as_sequence().map(Vec::len), Some(rows));
        let stream: String = (0..2_000).map(|i| format!("---\na: {i}\n")).collect();
        assert_eq!(documents(&stream).filter(Result::is_ok).count(), 2_000);
    }

    /// New: nesting past 64 levels is refused, where `serde_yaml_ng` allowed 128. It is
    /// refused, and does not overflow the stack: the process goes on.
    #[test]
    fn nesting_past_64_levels_is_refused() {
        let nested = |depth: usize| format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        assert!(from_str::<Value>(&nested(60)).is_ok());
        assert!(from_str::<Value>(&nested(200)).is_err());
        let block: String = (0..200)
            .map(|i| format!("{}a:\n", "  ".repeat(i)))
            .collect();
        assert!(from_str::<Value>(&block).is_err());
    }

    /// As before: the location's index is a byte offset, after characters wider than a byte,
    /// whether the text is read as one document or as a stream.
    #[test]
    fn an_error_index_is_a_byte_offset() {
        let text = "title: caf\u{e9} \u{1f600}\nb: [1, 2\nc: 3\n";
        let error = from_str::<Value>(text).unwrap_err();
        let at = error.location().expect("a scan error has a position");
        assert_eq!(text.get(at.index()..=at.index()), Some(":"), "{at:?}");

        let stream = format!("---\na: 1\n---\n{text}");
        let error = documents(&stream)
            .find_map(Result::err)
            .expect("the second document is refused");
        let at = error.location().expect("a scan error has a position");
        assert_eq!(stream.get(at.index()..=at.index()), Some(":"), "{at:?}");
    }

    /// As before: the same, into a map.
    #[test]
    fn null_into_a_map_is_empty() {
        assert_eq!(
            from_str::<Properties>("properties:\n").unwrap(),
            Properties {
                properties: BTreeMap::new()
            }
        );
    }

    /// As before: a document that is only `---` is a struct with every field absent.
    #[test]
    fn a_document_that_is_only_a_separator_is_an_empty_struct() {
        assert_eq!(from_str::<Header>("---\n").unwrap(), Header { name: None });
        assert_eq!(from_str::<Header>("").unwrap(), Header { name: None });
        assert_eq!(ours("---\n"), Value::Null);
    }

    /// As before: `"7"`, quoted, is text, and a `u32` field refuses it. `serde-saphyr` 2.2.0
    /// read it into the field, and 3.0.0 stopped. A tree always held the string `"7"`, which is
    /// what `property-type` checks.
    #[test]
    fn a_quoted_number_is_refused_by_an_integer_field() {
        assert_eq!(from_str::<Count>("n: 7\n").unwrap(), Count { n: 7 });
        assert!(from_str::<Count>("n: \"7\"\n").is_err());
        assert_eq!(ours("n: \"7\"\n")["n"], text("7"));
        assert!(from_value::<Count>(ours("n: \"7\"\n")).is_err());
    }

    /// As before: an uppercase radix prefix is text (`lowercase_radix_prefixes_only`), and a
    /// number with underscores is too (`allow_numeric_underscores`).
    #[test]
    fn an_uppercase_radix_prefix_and_an_underscore_are_text() {
        assert_eq!(ours("0XFF\n"), text("0XFF"));
        assert_eq!(ours("1_000\n"), text("1_000"));
        assert_eq!(ours("0xFF\n"), Value::Number(Number::from(255_u8)));
    }

    /// A tag on a field's name is dropped, as one on a value is (`reject_tagged_field_names`).
    #[test]
    fn a_tag_on_a_field_name_is_dropped() {
        assert_eq!(from_str::<Count>("!thing n: 7\n").unwrap(), Count { n: 7 });
    }

    /// New: a tab is accepted where it indents a whole document or follows a sequence's dash.
    /// A tab indenting a nested block is still refused.
    #[test]
    fn tab_indentation() {
        assert_eq!(ours("\ta: 1\n"), ours("a: 1\n"));
        assert_eq!(
            ours("- a\n-\tb\n"),
            Value::Sequence(vec![text("a"), text("b")])
        );
        assert!(from_str::<Value>("a:\n\tb: 1\n").is_err());
    }

    /// New: a mapping used as a key can be written. The old writer refused it.
    #[test]
    fn a_mapping_key_is_written() {
        let value = ours("? {k: v}\n: nested key\n");
        assert_eq!(ours(&to_string(&value).unwrap()), value);
    }
}

#[test]
fn syntax_mask_preserves_scalar_offsets_and_only_excludes_root_keys() {
    let text = "items: [{cites: 'café # [keep]'}] # [comment]\r\n'cites': [{span: '[hide]'}]\r\nbody: |\r\n  # [keep too]\r\n";
    let masked = mask_syntax(text, &["cites"]).unwrap();
    assert_eq!(text.len(), masked.len());
    assert_eq!(masked.matches("\r\n").count(), 4);
    for scalar in ["café # [keep]", "# [keep too]"] {
        assert_eq!(masked.find(scalar), text.find(scalar));
    }
    assert_eq!(masked.matches('[').count(), 2);
    assert!(!masked.contains("comment"));
    assert!(!masked.contains("hide"));
    assert!(mask_syntax("plain prose", &[]).is_none());
    assert!(mask_syntax("broken: [", &[]).is_none());
}
