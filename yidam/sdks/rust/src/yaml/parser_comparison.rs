//! The shipped parser held against the one #991 moves to, over everything this repository
//! tracks, and over the cases no tracked file exercises.
//!
//! **Why this is a test.** Before the parser changes, the question is whether any document
//! reads differently. A throwaway comparison answered it once: over 17,935 documents in 20
//! repositories, with the option set in [`backend_saphyr::options`], none did. A report is
//! true on the day it is written. This is the same comparison, over this repository's own
//! tracked YAML, and it fails when someone adds a file the new parser would read differently,
//! which is the day that is cheap to find out.
//!
//! **What is compared.** Every tracked document, read by both backends into [`Value`]. The
//! trees must be equal, or both backends must refuse the document. One reading and one
//! refusing fails, because that is a file that works today and stops working (or the other
//! way round) on the day of the switch.
//!
//! **What is a document.** The files of [`tracked`]: each `.yml` or `.yaml` as a whole, the
//! frontmatter of each `.md` that opens one, and the `content` of the parity fixtures that
//! hold YAML. `examples/` and the conformance cases are `.yml` and `.md`, so they are in
//! without being named. Sibling checkouts are not read: a derived repository is not in CI.
//!
//! **What this does not hold:** the typed reads. Every corpus node also reads to the same
//! struct under these options, and that was measured once; [`probes`] below hold the typed
//! differences that no file shows, one test each, and each asserts what the two backends do
//! today. Change 4 edits a probe when it decides what that difference should be.

use super::backend_saphyr;
use super::{from_str, Value};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR = yidam/sdks/rust/
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Which parity fixtures hold a YAML document in `input.content`. The others hold Markdown
/// (`parse_markers`, `update_regen`), JSON or nothing a parser reads.
const FIXTURES_WITH_YAML: &[&str] = &[
    "compile_class_schema",
    "compose_embed_text",
    "parse_instance",
    "read_aliases",
];

/// One tracked document: where it is, and its text.
struct Document {
    label: String,
    text: String,
}

/// The line of a fence, as `parse::split_frontmatter` in the CLI reads it: `---`, with a
/// trailing `\r` or blanks tolerated. Repeated here because this crate cannot see the CLI.
fn is_fence(line: &str) -> bool {
    line.trim_end() == "---"
}

/// The YAML between a Markdown file's fences, if it opens a header and closes it.
fn frontmatter(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let first = text.find('\n')?;
    if !is_fence(&text[..first]) {
        return None;
    }
    let start = first + 1;
    let mut at = start;
    while at < text.len() {
        let newline = text[at..].find('\n').map(|i| at + i);
        let end = newline.unwrap_or(text.len());
        if is_fence(&text[at..end]) {
            return Some(&text[start..at]);
        }
        at = end + 1;
    }
    None
}

/// The `input.content` of a parity fixture, if it has one.
fn fixture_content(text: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    table
        .get("input")?
        .get("content")?
        .as_str()
        .map(str::to_string)
}

/// Every YAML document `git ls-files` lists. From git and not a directory walk, so that
/// `.DS_Store`, build output and a developer's scratch are not documents, which is what
/// every other suite here does for the same reason.
fn tracked() -> Vec<Document> {
    let root = repo_root();
    let listed = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "-z"])
        .output()
        .expect("git runs");
    assert!(
        listed.status.success(),
        "`git ls-files` failed in {}: this test reads the repository it is in, and cannot run \
         from a copy of the crate that has no `.git`",
        root.display()
    );

    let mut documents = Vec::new();
    for path in String::from_utf8(listed.stdout)
        .expect("tracked paths are UTF-8")
        .split('\0')
        .filter(|p| !p.is_empty())
    {
        let extension = path.rsplit('.').next().unwrap_or("");
        let in_fixtures = path
            .strip_prefix("yidam/sdks/parity/fixtures/")
            .and_then(|rest| rest.split('/').next())
            .is_some_and(|dir| FIXTURES_WITH_YAML.contains(&dir));
        let holds_yaml =
            matches!(extension, "yml" | "yaml" | "md") || (in_fixtures && extension == "toml");
        if !holds_yaml {
            continue;
        }
        // A tracked file that was deleted and not yet committed is not a document.
        let Ok(bytes) = std::fs::read(root.join(path)) else {
            continue;
        };
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|_| panic!("{path} is tracked YAML and is not UTF-8"));
        match extension {
            "md" => {
                if let Some(yaml) = frontmatter(&text) {
                    documents.push(Document {
                        label: format!("{path} (frontmatter)"),
                        text: yaml.to_string(),
                    });
                }
            }
            "toml" => {
                if let Some(content) = fixture_content(&text) {
                    documents.push(Document {
                        label: format!("{path} (input.content)"),
                        text: content,
                    });
                }
            }
            _ => documents.push(Document {
                label: path.to_string(),
                text,
            }),
        }
    }
    documents
}

/// What the two backends did with one document.
#[derive(Debug)]
enum Outcome {
    Same,
    BothRefuse,
    /// Both read it, to trees that are not equal.
    Differ(Box<Value>, Box<Value>),
    /// The shipped backend reads it and the new one refuses.
    OnlyShipped(String),
    /// The new backend reads it and the shipped one refuses.
    OnlyNew(String),
}

fn compare(text: &str) -> Outcome {
    match (from_str::<Value>(text), backend_saphyr::read(text)) {
        (Ok(old), Ok(new)) if old == new => Outcome::Same,
        (Ok(old), Ok(new)) => Outcome::Differ(Box::new(old), Box::new(new)),
        (Err(_), Err(_)) => Outcome::BothRefuse,
        (Ok(_), Err(e)) => Outcome::OnlyShipped(e.to_string()),
        (Err(e), Ok(_)) => Outcome::OnlyNew(e.to_string()),
    }
}

fn clipped(value: &Value) -> String {
    let shown = format!("{value:?}");
    match shown.char_indices().nth(240) {
        Some((at, _)) => format!("{}…", &shown[..at]),
        None => shown,
    }
}

/// Where two trees first part, as a path from the root and the two values found there. A long
/// document can differ only at its end, which `clipped` of the whole tree would never show.
fn first_difference(old: &Value, new: &Value, path: &str) -> String {
    match (old, new) {
        (Value::Mapping(a), Value::Mapping(b)) if a.len() == b.len() => {
            for ((ka, va), (kb, vb)) in a.iter().zip(b.iter()) {
                if ka != kb {
                    return format!("{path}: key {} against key {}", clipped(ka), clipped(kb));
                }
                if va != vb {
                    return first_difference(va, vb, &format!("{path}.{}", clipped(ka)));
                }
            }
            format!("{path}: mappings order differently")
        }
        (Value::Sequence(a), Value::Sequence(b)) if a.len() == b.len() => {
            for (at, (va, vb)) in a.iter().zip(b.iter()).enumerate() {
                if va != vb {
                    return first_difference(va, vb, &format!("{path}[{at}]"));
                }
            }
            format!("{path}: sequences differ")
        }
        _ => format!("{path}: {} against {}", clipped(old), clipped(new)),
    }
}

#[test]
fn no_tracked_document_reads_differently_under_the_new_parser() {
    let documents = tracked();

    let mut same = 0usize;
    let mut both_refuse = 0usize;
    let mut failures = Vec::new();
    for document in &documents {
        match compare(&document.text) {
            Outcome::Same => same += 1,
            Outcome::BothRefuse => both_refuse += 1,
            Outcome::Differ(old, new) => failures.push(format!(
                "  {}\n      first difference, serde_yaml_ng against serde-saphyr, at {}",
                document.label,
                first_difference(&old, &new, "$")
            )),
            Outcome::OnlyShipped(why) => failures.push(format!(
                "  {}\n      read by serde_yaml_ng, refused by serde-saphyr: {why}",
                document.label
            )),
            Outcome::OnlyNew(why) => failures.push(format!(
                "  {}\n      refused by serde_yaml_ng, read by serde-saphyr; the old parser said: {why}",
                document.label
            )),
        }
    }

    // A comparison that read nothing proves nothing. This repository holds hundreds of
    // `.yml` files and thousands of lines of frontmatter, so these floors are far below what
    // is there, and they only trip when the listing or the splitting above stops working.
    // `both_refuse` is the other way to be vacuous: documents that read under neither.
    eprintln!(
        "{} tracked documents: {same} read to the same tree, {both_refuse} refused by both",
        documents.len()
    );
    assert!(
        documents.len() > 300,
        "only {} tracked documents were found; the listing is looking at the wrong tree",
        documents.len()
    );
    assert!(
        same > 300 && same > both_refuse * 10,
        "only {same} of {} documents read under both parsers, and {both_refuse} under neither",
        documents.len()
    );

    assert!(
        failures.is_empty(),
        "{} of {} tracked documents read differently under serde-saphyr, with the options of \
         `backend_saphyr::options`:\n{}\n\n\
         A tree that differs is a file whose meaning changes on the day #991 switches the \
         parser. Either the file is wrong, or an option of `options()` is, or the difference \
         is one to decide, and the decision is recorded on #991.",
        failures.len(),
        documents.len(),
        failures.join("\n")
    );
}

// ── the differences no tracked file shows ─────────────────────────────────────────────────
//
// Each probe reads one input through both backends and asserts what each does today. They are
// pinned as they are, not as they should be: the point is that change 4 cannot switch the
// parser without editing the line that says what changes, and that the edit is reviewed.

/// What a backend did with `text`, as something `assert_eq!` can print.
#[derive(Debug, PartialEq)]
enum Reading<T> {
    Read(T),
    Refused,
}

fn shipped<T: DeserializeOwned>(text: &str) -> Reading<T> {
    from_str(text).map_or(Reading::Refused, Reading::Read)
}

fn candidate<T: DeserializeOwned>(text: &str) -> Reading<T> {
    backend_saphyr::from_str(text).map_or(Reading::Refused, Reading::Read)
}

/// A struct whose every field is optional, as a corpus node's header is.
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

mod probes {
    use super::*;
    use crate::yaml::{Number, Tag, TaggedValue};

    fn text(s: &str) -> Value {
        Value::String(s.to_string())
    }

    /// A tag the schema does not know. The shipped parser keeps it, as a [`Value::Tagged`];
    /// the new one reads through it and the tag is gone.
    #[test]
    fn a_custom_tag() {
        let input = "!custom value\n";
        assert_eq!(
            shipped::<Value>(input),
            Reading::Read(Value::Tagged(Box::new(TaggedValue {
                tag: Tag::new("!custom"),
                value: text("value"),
            })))
        );
        assert_eq!(candidate::<Value>(input), Reading::Read(text("value")));
    }

    /// `!!binary` is a standard tag. The shipped parser reads the base64 as the text it is;
    /// the new one decodes it, so the same file holds different text.
    #[test]
    fn a_binary_tag() {
        let input = "!!binary aGVsbG8=\n";
        assert_eq!(shipped::<Value>(input), Reading::Read(text("aGVsbG8=")));
        assert_eq!(candidate::<Value>(input), Reading::Read(text("hello")));
    }

    /// 30 digits is past `u64` and `i64`, and within `i128`. The shipped parser refuses it as
    /// a [`Value`]; the new one rounds it to a float.
    #[test]
    fn an_integer_past_64_bits() {
        let input = "123456789012345678901234567890\n";
        assert_eq!(shipped::<Value>(input), Reading::Refused);
        assert_eq!(
            candidate::<Value>(input),
            Reading::Read(Value::Number(Number::from(1.2345678901234568e29)))
        );
    }

    /// `name:` with nothing after it, into a `String` that is not an `Option`. The shipped
    /// parser reads the empty string; the new one refuses.
    #[test]
    fn null_into_a_string() {
        let input = "name:\n";
        assert_eq!(
            shipped::<Text>(input),
            Reading::Read(Text {
                name: String::new()
            })
        );
        assert_eq!(candidate::<Text>(input), Reading::Refused);
    }

    /// `links:` with nothing after it, into a `Vec`. Read as empty today, refused by the new
    /// parser.
    #[test]
    fn null_into_a_list() {
        let input = "links:\n";
        assert_eq!(
            shipped::<Links>(input),
            Reading::Read(Links { links: vec![] })
        );
        assert_eq!(candidate::<Links>(input), Reading::Refused);
    }

    /// The same, into a map.
    #[test]
    fn null_into_a_map() {
        let input = "properties:\n";
        assert_eq!(
            shipped::<Properties>(input),
            Reading::Read(Properties {
                properties: BTreeMap::new()
            })
        );
        assert_eq!(candidate::<Properties>(input), Reading::Refused);
    }

    /// A document that is only `---`, read into a struct whose fields are all optional.
    #[test]
    fn a_document_that_is_only_a_separator() {
        let input = "---\n";
        assert_eq!(
            shipped::<Header>(input),
            Reading::Read(Header { name: None })
        );
        assert_eq!(candidate::<Header>(input), Reading::Refused);
    }

    /// `"7"`, quoted, into a `u32`. Refused today; the new parser converts it.
    #[test]
    fn a_quoted_number_into_an_integer() {
        let input = "n: \"7\"\n";
        assert_eq!(shipped::<Count>(input), Reading::Refused);
        assert_eq!(candidate::<Count>(input), Reading::Read(Count { n: 7 }));
    }

    /// A tab where YAML wants spaces. The new parser accepts it in two places the shipped one
    /// refuses: the indentation of a whole document, and after a sequence's dash. A tab
    /// indenting a nested block is refused by both, and is held here so that stays known.
    #[test]
    fn tab_indentation() {
        let mapping = "\ta: 1\n";
        assert_eq!(shipped::<Value>(mapping), Reading::Refused);
        assert_eq!(
            candidate::<Value>(mapping),
            Reading::Read(
                crate::yaml::from_str("a: 1\n").expect("the same mapping, indented with spaces")
            )
        );

        let sequence = "- a\n-\tb\n";
        assert_eq!(shipped::<Value>(sequence), Reading::Refused);
        assert_eq!(
            candidate::<Value>(sequence),
            Reading::Read(Value::Sequence(vec![text("a"), text("b")]))
        );

        let nested = "a:\n\tb: 1\n";
        assert_eq!(shipped::<Value>(nested), Reading::Refused);
        assert_eq!(candidate::<Value>(nested), Reading::Refused);
    }
}
