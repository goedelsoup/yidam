//! The tree and functions of `yaml`, held against the parser underneath.
//!
//! Every call site used the backend's own `Value` before this module existed, and moving
//! them here was meant to change nothing. These tests are that claim. For one battery of
//! documents, what this module reads, prints, orders and writes is what the backend's own
//! tree reads, prints, orders and writes.

use super::backend::{lift, lower};
use super::*;
use serde_yaml_ng as lib;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Documents the backend reads. Between them: every scalar resolution the parity contract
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

/// Text the backend refuses, each for a different reason.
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
    // Past 64 bits and within 128, an integer is refused, not rounded to a float.
    "123456789012345678901234567890",
    "-123456789012345678901234567890",
    "- [\n",
];

fn ours(text: &str) -> Value {
    from_str(text).unwrap_or_else(|e| panic!("{text:?} does not read: {e}"))
}

fn theirs(text: &str) -> lib::Value {
    lib::from_str(text).unwrap_or_else(|e| panic!("{text:?} does not read: {e}"))
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn a_document_reads_to_the_tree_the_backend_reads() {
    for text in DOCUMENTS {
        let (mine, backend) = (ours(text), theirs(text));
        assert_eq!(mine, lift(backend.clone()), "{text:?}");
        assert_eq!(lower(mine), backend, "{text:?}");
    }
}

#[test]
fn bytes_read_as_the_text_does() {
    for text in DOCUMENTS {
        let from_bytes: Value = from_slice(text.as_bytes()).unwrap();
        assert_eq!(from_bytes, ours(text), "{text:?}");
    }
    let error = from_slice::<Value>(&[0xff, 0xfe]).unwrap_err();
    let backend = lib::from_slice::<lib::Value>(&[0xff, 0xfe]).unwrap_err();
    assert_eq!(error.to_string(), backend.to_string());
}

#[test]
fn a_tree_prints_as_the_backends_does() {
    for text in DOCUMENTS {
        let (mine, backend) = (ours(text), theirs(text));
        assert_eq!(format!("{mine:?}"), format!("{backend:?}"), "{text:?}");
        assert_eq!(format!("{mine:#?}"), format!("{backend:#?}"), "{text:?}");
    }
}

#[test]
fn a_tree_is_written_to_the_bytes_the_backend_writes() {
    let mut refused = Vec::new();
    for text in DOCUMENTS {
        let (mine, backend) = (ours(text), theirs(text));
        let written = to_string(&mine).map_err(|e| e.to_string());
        assert_eq!(
            written,
            lib::to_string(&backend).map_err(|e| e.to_string()),
            "{text:?}"
        );
        if written.is_err() {
            refused.push(*text);
        }
    }
    // The emitter has one tree it reads and cannot write: a mapping used as a key.
    assert_eq!(refused, ["? {k: v}\n: nested key\n"]);
}

#[test]
fn what_is_written_reads_back_equal() {
    for text in DOCUMENTS {
        let mine = ours(text);
        let Ok(written) = to_string(&mine) else {
            continue;
        };
        assert_eq!(ours(&written), mine, "{text:?} wrote {written:?}");
    }
}

#[test]
fn refused_text_is_refused_with_the_backends_message_and_position() {
    for text in REFUSED {
        let mine = from_str::<Value>(text).expect_err(text);
        let backend = lib::from_str::<lib::Value>(text).expect_err(text);
        assert_eq!(mine.to_string(), backend.to_string(), "{text:?}");
        assert_eq!(format!("{mine:?}"), format!("{backend:?}"), "{text:?}");
        assert_eq!(
            mine.location()
                .map(|at| (at.index(), at.line(), at.column())),
            backend
                .location()
                .map(|at| (at.index(), at.line(), at.column())),
            "{text:?}"
        );
    }
}

#[test]
fn an_error_says_where() {
    let error = from_str::<Value>("a: 1\nb: [1, 2\nc: 3\n").unwrap_err();
    let at = error.location().expect("a scan error has a position");
    assert_eq!((at.line(), at.column()), (3, 2));
    assert!(error.to_string().contains("line 3 column 2"), "{error}");
}

#[test]
fn a_repeated_key_is_named_in_the_error() {
    for (text, named) in [
        ("a: 1\na: 2\n", "duplicate entry with key \"a\""),
        ("1: x\n1: y\n", "duplicate entry with key 1"),
        ("true: x\ntrue: y\n", "duplicate entry with key `true`"),
        ("~: x\n~: y\n", "duplicate entry with null key"),
        ("[a]: x\n[a]: y\n", "duplicate entry in YAML map"),
    ] {
        let mine = from_str::<Value>(text).unwrap_err().to_string();
        let backend = lib::from_str::<lib::Value>(text).unwrap_err().to_string();
        assert_eq!(mine, backend, "{text:?}");
        assert!(mine.contains(named), "{text:?} said {mine:?}");
    }
}

#[test]
fn two_trees_order_as_the_backends_do() {
    let mine: Vec<Value> = DOCUMENTS.iter().map(|text| ours(text)).collect();
    let backend: Vec<lib::Value> = DOCUMENTS.iter().map(|text| theirs(text)).collect();
    for (i, a) in mine.iter().enumerate() {
        for (j, b) in mine.iter().enumerate() {
            let pair = (DOCUMENTS[i], DOCUMENTS[j]);
            assert_eq!(a == b, backend[i] == backend[j], "{pair:?}");
            assert_eq!(
                a.partial_cmp(b),
                backend[i].partial_cmp(&backend[j]),
                "{pair:?}"
            );
            if a == b {
                assert_eq!(hash_of(a), hash_of(b), "{pair:?}");
            }
        }
    }
}

#[test]
fn every_document_of_a_stream_is_read_in_order() {
    for text in [
        "",
        "a: 1\n",
        "---\na: 1\n---\nb: 2\n---\n- c\n",
        "a: 1\n---\n---\nb: 2\n",
        "---\na: 1\n...\n---\nb: 2\n",
        "---\na: 1\n---\nb: [\n",
        "---\na: 1\n---\nb: 2\nb: 3\n---\nc: 4\n",
        "---\na: 1\n---\nb: *missing\nc: 2\n---\nd: 3\n",
    ] {
        let mine: Vec<Result<Value, String>> = documents(text)
            .map(|document| document.map_err(|e| e.to_string()))
            .collect();
        // The backend's stream, up to and including its first error. Past a scan error it
        // repeats that error without end, so it cannot be collected whole.
        let mut backend: Vec<Result<Value, String>> = Vec::new();
        for document in lib::Deserializer::from_str(text) {
            let read = lib::Value::deserialize(document)
                .map(lift)
                .map_err(|e| e.to_string());
            let failed = read.is_err();
            backend.push(read);
            if failed {
                break;
            }
        }
        assert_eq!(mine, backend, "{text:?}");
    }
}

#[test]
fn a_stream_ends_at_the_first_document_that_does_not_read() {
    let read: Vec<Result<Value, Error>> = documents("---\na: 1\n---\nb: [\n").collect();
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].as_ref().unwrap(), &ours("a: 1"));
    let error = read[1].as_ref().unwrap_err();
    assert_eq!(error.location().map(|at| at.line()), Some(5));

    // A document that scans but does not read ends the stream too.
    let read: Vec<_> = documents("---\na: 1\na: 2\n---\nb: 2\n").collect();
    assert_eq!(read.len(), 1);
    assert!(read[0].is_err());
}

#[test]
fn empty_text_is_one_null_document() {
    let read: Vec<Value> = documents("").map(Result::unwrap).collect();
    assert_eq!(read, [Value::Null]);
    assert_eq!(documents("---\na: 1\n---\nb: 2\n").count(), 2);
}

/// A node as the corpus types read one: named fields, and every other key kept in order.
/// `M` is this module's mapping or the backend's, so both sides read the same struct.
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

type BackendNode = Node<lib::Mapping>;

const NODES: &[&str] = &[
    "id: a\n",
    "id: a\ncount: 3\nlinks: [b, c]\nnote: hello\n",
    "id: a\nzeta: 1\nalpha: [x, {y: 2}]\nlinks:\n",
    "id: a\nsite: 00060\nflag: yes\nratio: .inf\nwhen: 2024-01-02\n",
    "id: a\nnote: ~\nnested:\n  deep:\n    - 1\n    - two\n",
];

#[test]
fn a_struct_with_flattened_extra_reads_and_writes_as_before() {
    for text in NODES {
        let mine: Node<Mapping> = from_str(text).unwrap();
        let backend: BackendNode = lib::from_str(text).unwrap();
        assert_eq!(
            (&mine.id, mine.count, &mine.links, &mine.note),
            (&backend.id, backend.count, &backend.links, &backend.note),
            "{text:?}"
        );
        assert_eq!(
            Value::Mapping(mine.extra.clone()),
            lift(lib::Value::Mapping(backend.extra.clone())),
            "{text:?}"
        );
        assert_eq!(
            to_string(&mine).unwrap(),
            lib::to_string(&backend).unwrap(),
            "{text:?}"
        );
    }
}

#[test]
fn a_struct_becomes_the_value_the_backend_makes_of_it() {
    for text in NODES {
        let mine: Node<Mapping> = from_str(text).unwrap();
        let backend: BackendNode = lib::from_str(text).unwrap();
        let value = to_value(&mine).unwrap();
        assert_eq!(value, lift(lib::to_value(&backend).unwrap()), "{text:?}");
        assert_eq!(
            from_value::<Node<Mapping>>(value).unwrap(),
            mine,
            "{text:?}"
        );
    }
    let error = from_value::<Node<Mapping>>(Value::from("not a node")).unwrap_err();
    let backend = lib::from_value::<BackendNode>(lib::Value::from("not a node")).unwrap_err();
    assert_eq!(error.to_string(), backend.to_string());
}

#[test]
fn a_typed_read_refuses_what_the_backend_refuses() {
    for text in [
        "count: 3\n",
        "id: a\ncount: many\n",
        "id: a\ncount: -1\n",
        "id: [a]\n",
        "- id: a\n",
        "id: a\nid: b\n",
    ] {
        let mine = from_str::<Node<Mapping>>(text).expect_err(text);
        let backend = lib::from_str::<BackendNode>(text).expect_err(text);
        assert_eq!(mine.to_string(), backend.to_string(), "{text:?}");
    }
}

#[test]
fn a_number_prints_as_the_backends_does() {
    for text in [
        "0",
        "42",
        "-7",
        "18446744073709551615",
        "-9223372036854775808",
        "1.0",
        "1.5",
        "-0.0",
        "1e21",
        "1.5e-7",
        "1234567890123456789012345678901234567890123",
        ".inf",
        "-.inf",
        ".nan",
    ] {
        let (Value::Number(mine), lib::Value::Number(backend)) = (ours(text), theirs(text)) else {
            panic!("{text:?} is not a number");
        };
        assert_eq!(mine.to_string(), backend.to_string(), "{text:?}");
        assert_eq!(format!("{mine:?}"), format!("{backend:?}"), "{text:?}");
        assert_eq!(mine.is_i64(), backend.is_i64(), "{text:?}");
        assert_eq!(mine.is_u64(), backend.is_u64(), "{text:?}");
        assert_eq!(mine.is_f64(), backend.is_f64(), "{text:?}");
        assert_eq!(mine.as_i64(), backend.as_i64(), "{text:?}");
        assert_eq!(mine.as_u64(), backend.as_u64(), "{text:?}");
        assert_eq!(mine.is_nan(), backend.is_nan(), "{text:?}");
        assert_eq!(mine.is_infinite(), backend.is_infinite(), "{text:?}");
        assert_eq!(mine.is_finite(), backend.is_finite(), "{text:?}");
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
fn mapping_edits_match_the_backends() {
    let mut mine = Mapping::new();
    let mut backend = lib::Mapping::new();
    for key in ["z", "a", "m", "q", "b"] {
        mine.insert(key.into(), Value::from(key.len()));
        backend.insert(key.into(), lib::Value::from(key.len()));
    }
    mine.remove("a");
    backend.remove("a");
    mine.insert(Value::from(3), Value::Null);
    backend.insert(lib::Value::from(3), lib::Value::Null);
    mine.remove(Value::from("z"));
    backend.remove(lib::Value::from("z"));
    assert_eq!(to_string(&mine).unwrap(), lib::to_string(&backend).unwrap());
    assert_eq!(format!("{mine:?}"), format!("{backend:?}"));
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

    let mut backend = lib::Value::Null;
    backend["a"]["b"] = lib::Value::from(1);
    backend["a"]["c"] = lib::Value::from(vec![1, 2]);
    backend["a"]["c"][0] = lib::Value::from("first");
    assert_eq!(value, lift(backend));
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
    let mut backend = theirs("a: 1");
    backend[0] = lib::Value::from("zero");
    assert_eq!(value, lift(backend));
    assert_eq!(to_string(&value).unwrap(), "a: 1\n0: zero\n");
}

#[test]
#[should_panic(expected = "cannot access index 0 of YAML string")]
fn writing_a_position_into_a_scalar_panics() {
    let mut value = Value::from("text");
    value[0] = Value::Null;
}

#[test]
fn a_tag_is_kept_and_the_value_under_it_is_still_read() {
    let value = ours("thing: !unit\n  amount: 3\nplain: !label text\n");
    let Value::Tagged(tagged) = &value["thing"] else {
        panic!("a custom tag is kept: {value:?}");
    };
    assert_eq!(tagged.tag, "!unit");
    assert_eq!(tagged.tag, "unit");
    assert_eq!(tagged.tag, Tag::new("unit"));
    assert_eq!(tagged.tag.to_string(), "!unit");
    assert_eq!(tagged.value["amount"], 3);
    // The accessors look through the tag, as the backend's do.
    assert_eq!(value["thing"]["amount"], 3);
    assert!(value["thing"].is_mapping());
    assert_eq!(value["plain"].as_str(), Some("text"));
    assert_eq!(
        to_string(&value).unwrap(),
        "thing: !unit\n  amount: 3\nplain: !label text\n"
    );
}

#[test]
fn accessors_answer_as_the_backends_do() {
    for text in DOCUMENTS {
        let (mine, backend) = (ours(text), theirs(text));
        assert_eq!(mine.is_null(), backend.is_null(), "{text:?}");
        assert_eq!(mine.as_bool(), backend.as_bool(), "{text:?}");
        assert_eq!(mine.as_i64(), backend.as_i64(), "{text:?}");
        assert_eq!(mine.as_u64(), backend.as_u64(), "{text:?}");
        assert_eq!(mine.is_f64(), backend.is_f64(), "{text:?}");
        assert_eq!(mine.is_number(), backend.is_number(), "{text:?}");
        assert_eq!(mine.as_str(), backend.as_str(), "{text:?}");
        assert_eq!(mine.is_sequence(), backend.is_sequence(), "{text:?}");
        assert_eq!(mine.is_mapping(), backend.is_mapping(), "{text:?}");
        assert_eq!(
            mine.as_sequence().map(Vec::len),
            backend.as_sequence().map(Vec::len),
            "{text:?}"
        );
        assert_eq!(
            mine.as_mapping().map(Mapping::len),
            backend.as_mapping().map(lib::Mapping::len),
            "{text:?}"
        );
    }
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
    if std::env::var_os("UPDATE_GOLDENS").is_some() {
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
