//! Every kind of file a person writes, held to its parser, its schema and the public roster
//! (#2764, #2765). `src/file_keys.rs` says how. This half is under `cmd/` because some of the
//! files are parsed there.
//!
//! [`every_strict_type_is_on_the_roster_or_says_why_not`] is what makes a new file arrive here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::file_keys::{File, Probe};
use crate::tiers::{heard, Deprecation, Kind, Surface, Tier, SURFACES};

/// Every file kind but `.yidam/config.toml`, whose schema `src/config.rs` derives.
fn files() -> Vec<File> {
    let mut files = super::intersect::keys::files();
    files.extend(super::bench::keys::files());
    files.extend([
        crate::deps::keys::file(),
        crate::capabilities::keys::file(),
        super::gather::keys::file(),
        super::dispatch::keys::file(),
        crate::authorship::keys::file(),
        crate::warehouse::feeds::keys::file(),
        crate::sources::manifest::keys::file(),
        crate::projection::keys::file(),
        crate::universal::keys::file(),
        crate::kuten::keys::file(),
        #[cfg(feature = "serve-http")]
        super::serve::oauth::keys::file(),
    ]);
    files
}

fn surface(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("surface")
        .join(file)
}

#[test]
fn every_kind_of_file_has_an_entry() {
    let mut have: Vec<&str> = files().iter().map(File::section).collect();
    have.push(Kind::Config.section());
    if !cfg!(feature = "serve-http") {
        have.push(Kind::Oauth.section());
    }
    have.sort_unstable();
    let mut want = Kind::FILES.map(Kind::section);
    want.sort_unstable();
    assert_eq!(have, want);
}

/// `UPDATE_GOLDENS=1` rewrites each, and the roster is written from them after.
#[test]
fn the_committed_schemas_are_what_the_types_derive() {
    for file in files() {
        let actual = serde_json::to_string_pretty(&file.schema).unwrap() + "\n";
        let path = surface(&format!("{}.schema.json", file.section()));
        crate::golden::assert(&path, &actual);
    }
}

/// What the parser names, table by table, is what the schema declares and what the roster lists.
#[test]
fn the_parser_the_schema_and_the_roster_name_the_same_keys() {
    let roster = std::fs::read_to_string(surface("roster.json")).unwrap();
    let roster: Value = serde_json::from_str(&roster).unwrap();
    for file in files() {
        let probe = Probe::of(&file);
        assert_eq!(
            probe.unlisted,
            file.unlisted.keys().copied().collect(),
            "{}: an `unlisted` entry for a table whose parser lists its names",
            file.section()
        );
        for name in &file.second {
            assert!(
                probe.found.contains(*name),
                "{}: a second type reads `{name}`, which the schema lacks",
                file.section()
            );
        }
        // The roster is written by the binary's tests, which run after these.
        if crate::golden::updating() {
            continue;
        }
        let listed: BTreeSet<String> = roster[file.section()]
            .as_array()
            .unwrap_or_else(|| panic!("the roster has no `{}`", file.section()))
            .iter()
            .flat_map(|entry| {
                let name = entry["name"].as_str().unwrap();
                let values = entry["values"].as_array().into_iter().flatten();
                std::iter::once(name.to_string())
                    .chain(values.map(move |v| format!("{name} = {}", v.as_str().unwrap())))
            })
            .collect();
        assert_eq!(
            probe.found,
            listed,
            "the parser and `{}` on the roster; run the tests with UPDATE_GOLDENS=1",
            file.section()
        );
    }
}

/// Every function that parses one of these files says when it sets a deprecated key. Every key
/// of a file is deprecated here, so this is also that each path on the roster finds its key.
#[test]
fn every_reader_of_a_file_warns_of_a_deprecated_key() {
    for file in files() {
        let keys = Probe::of(&file).found;
        let keys = keys.into_iter().filter(|name| !name.contains(" = "));
        let table: Vec<Surface> = keys
            .map(|name| Surface {
                kind: file.kind,
                name: name.leak(),
                tier: Tier::Stable,
                deprecated: Some(Deprecation {
                    leaves: "cli/v2.0.0",
                    replacement: "new",
                }),
            })
            .collect();
        let table: &'static [Surface] = table.leak();
        let label = file.kind.label();
        let want: Vec<String> = table
            .iter()
            .map(|s| {
                let name = s.name;
                format!(
                    "warning: the {label} `{name}` is deprecated and leaves in cli/v2.0.0; use `new`"
                )
            })
            .collect();
        assert!(!file.readers.is_empty(), "{label}: no reader is listed");
        for (name, read) in &file.readers {
            assert_eq!(heard::during(table, || read(file.full)), want, "{name}");
            // Two reads of a key, as `intersect diff` makes, are one line.
            let twice = || {
                read(file.full);
                read(file.full);
            };
            assert_eq!(heard::during(table, twice), want, "{name}, twice");
            assert_eq!(heard::during(&[], || read(file.full)), [""; 0], "{name}");
            // Nothing is deprecated today, and an experimental key says nothing. `serve` reads
            // its file with one of these.
            let today = heard::during(SURFACES, || read(file.full));
            assert_eq!(today, [""; 0], "{name}");
        }
    }
}

/// The strict types whose keys are not on the roster: the file, the type, and why.
const NOT_PROMISED: [(&str, &str, &str); 10] = [
    (
        "corpus/class.rs",
        "Interval",
        "a table of a class file, whose other tables ignore an unknown key",
    ),
    (
        "kuten.rs",
        "PolicySlot",
        "a table of a kuten profile, which the template ships",
    ),
    (
        "cmd/routes.rs",
        "Routes",
        "`routes.yml`, which the template ships",
    ),
    (
        "cmd/routes.rs",
        "Occasion",
        "`routes.yml`, which the template ships",
    ),
    (
        "cmd/routes.rs",
        "Entry",
        "`routes.yml`, which the template ships",
    ),
    (
        "cmd/init_example.rs",
        "History",
        "an example's `history.toml`, which the template ships",
    ),
    (
        "cmd/init_example.rs",
        "HistoryCommit",
        "an example's `history.toml`, which the template ships",
    ),
    (
        "cmd/cluster/draft.rs",
        "Draft",
        "a record `serve --drafts` writes",
    ),
    (
        "derive/records.rs",
        "Package",
        "a landed record, which the CLI writes",
    ),
    (
        "derive/records.rs",
        "PackageFile",
        "a landed record, which the CLI writes",
    ),
];

/// Every type under `src/` that refuses an unknown key, by file, and whether it derives a schema.
fn strict_types(dir: &Path, base: &Path, out: &mut Vec<(String, String, bool)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            strict_types(&path, base, out);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let file = crate::paths::slash(path.strip_prefix(base).unwrap());
        let (mut strict, mut derives) = (false, false);
        for line in text.lines().map(str::trim) {
            strict |= line.starts_with("#[serde(") && line.contains("deny_unknown_fields");
            derives |= line.starts_with("#[") && line.contains("schemars::JsonSchema");
            let mut words = line.split(|c: char| !c.is_alphanumeric() && c != '_');
            let is_type = !line.starts_with(['#', '/'])
                && words.by_ref().any(|w| w == "struct" || w == "enum");
            if is_type {
                if strict {
                    out.push((file.clone(), words.next().unwrap().to_string(), derives));
                }
                (strict, derives) = (false, false);
            }
        }
    }
}

/// A new strict parser of a file a person writes has to come with a section, or a line above.
///
/// Read off the source, by the type's bare name: one that shares a name with a type already in a
/// schema, and derives a schema of its own, passes here without a section.
#[test]
fn every_strict_type_is_on_the_roster_or_says_why_not() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sadhana/config.schema.json");
    let config = std::fs::read_to_string(config).unwrap();
    let config: Value = serde_json::from_str(&config).unwrap();
    // The config's own root, and the shape its `CorpusMode` is read through.
    let mut listed = BTreeSet::from(["YidamConfig", "RawCorpusConfig"].map(String::from));
    let mut schemas = vec![config];
    for file in files() {
        listed.insert(file.root.to_string());
        schemas.push(file.schema);
    }
    if !cfg!(feature = "serve-http") {
        listed.insert("Settings".to_string());
    }
    for schema in &schemas {
        let below = schema["definitions"].as_object().into_iter().flatten();
        listed.extend(below.map(|(name, _)| name.clone()));
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    strict_types(&src, &src, &mut found);
    assert!(found.len() > 50, "the source was not read: {found:?}");
    let excused = |file: &str, name: &str| {
        let mut lines = NOT_PROMISED.iter();
        lines.any(|(f, n, _)| *f == file && *n == name)
    };
    for (file, name, derives) in &found {
        let on_roster = *derives && listed.contains(name);
        assert!(
            on_roster != excused(file, name),
            "`{name}` in src/{file} refuses a key it does not know. Give the file it parses an \
             entry in `file_keys::files`, or a line in NOT_PROMISED, and not both"
        );
    }
    for (file, name, _) in NOT_PROMISED {
        assert!(
            found.iter().any(|(f, n, _)| f == file && n == name),
            "NOT_PROMISED has `{name}` in src/{file}, which is not a strict type"
        );
    }
}
