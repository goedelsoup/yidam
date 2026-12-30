//! Every file yidam writes and reads back is in one table (#3283).
//!
//! `surface/formats.toml` has a row for each: where it is kept, the constant that holds its
//! version, who reads it, and what a reader does with one a later yidam wrote. Before it there
//! were about thirty, numbered under a dozen constant names, and five of them lost a later
//! yidam's data before anybody looked (#3280, #3281, #3282, #3292, #3296).
//!
//! # What makes a source file answer for itself
//!
//! [`marks`] looks for three things in the code under `src/` that ships:
//!
//! - a constant whose name ends in `VERSION` or `FORMAT` and whose value is a number;
//! - a type that derives both `Serialize` and `Deserialize`, which is one written and read back;
//! - a call that writes a file.
//!
//! A source file with any of them is in a row, or under `elsewhere` with the reason it writes no
//! format. Each version constant is named, so a second number in a file that has a row is seen
//! too. A version written as a literal is refused, because nothing could name it.
//!
//! # What it does not see
//!
//! - A second file with no version, written by a source file that already has a row.
//! - One written through `cmd/operational.rs` or as a git object, by a type that derives only
//!   one of the two.
//! - Whether a test named in `shown_by` still shows what the row says. It has to exist, and that
//!   is all.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::common;

const TABLE: &str = "surface/formats.toml";
const OPEN: &str = "<!-- GENERATED: file formats -->";
const CLOSE: &str = "<!-- /GENERATED -->";

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    format: Vec<Format>,
    elsewhere: Vec<Elsewhere>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Format {
    path: String,
    version: Option<String>,
    kept: Kept,
    read_by: String,
    newer: String,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    shown_by: Vec<String>,
    gap: Option<String>,
    #[serde(default)]
    foreign: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kept {
    Committed,
    Local,
    Passed,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Elsewhere {
    why: String,
    sources: Vec<String>,
    #[serde(default)]
    constants: Vec<String>,
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn table() -> Table {
    let text = std::fs::read_to_string(crate_dir().join(TABLE)).expect(TABLE);
    toml::from_str(&text).unwrap_or_else(|e| panic!("{TABLE}: {e}"))
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

/// `#[cfg(test)]`, or an `any` or `all` that starts with it, and the `mod` below it.
static TEST_MOD: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?m)^#\[cfg\((?:(?:all|any)\()?test\b[^\n]*\n(?:#\[[^\n]*\n)*(?:pub(?:\([^)]*\))? )?mod (\w+)( \{|;)",
    )
});
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"const (\w*(?:VERSION|FORMAT)): (?:u\d+|&(?:'static )?str) = "?(\d+)"?;"#)
});
static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?:format|bundle)_version(?:(?:\\?")?\s*[:=]\s*(?:\\?")?|\\t| )\d"#));
static DERIVE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)#\[derive\(([^)]*)\)\]"));
static WRITE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bfs::write\(|\bwrite_whole\(|\bFile::create(?:_new)?\(|\bOpenOptions::new\(")
});

/// Each source file that ships, by its path from `yidam/cli/`, without its comments and its
/// test modules.
fn sources() -> BTreeMap<String, String> {
    let dir = crate_dir();
    let mut all: BTreeMap<String, String> = common::repo_walk(&dir.join("src"))
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .map(|e| {
            let rel = e.path().strip_prefix(&dir).unwrap().to_string_lossy();
            let text = std::fs::read_to_string(e.path()).expect("source is readable");
            (rel.replace('\\', "/"), text)
        })
        .collect();
    let mut tests = Vec::new();
    for (file, text) in &all {
        for module in TEST_MOD.captures_iter(text) {
            let path = Path::new(file);
            let beside = match path.file_name().and_then(|n| n.to_str()) {
                Some("mod.rs" | "lib.rs" | "main.rs") => path.parent().unwrap().to_path_buf(),
                _ => path.with_extension(""),
            };
            let at = beside.join(&module[1]).to_string_lossy().replace('\\', "/");
            tests.push((format!("{at}.rs"), format!("{at}/")));
        }
    }
    all.retain(|file, _| {
        !tests
            .iter()
            .any(|(one, under)| file == one || file.starts_with(under))
    });
    for text in all.values_mut() {
        *text = shipped(text);
    }
    all
}

/// `text` without its test modules and its comments. A module at the top level ends at the first
/// line that is a brace alone, which is how `cargo fmt` leaves it.
fn shipped(text: &str) -> String {
    let mut code = String::new();
    let mut from = 0;
    for module in TEST_MOD.captures_iter(text).filter(|m| &m[2] == " {") {
        let start = module.get(0).unwrap().start();
        let end = text[start..].find("\n}\n").map(|at| start + at + 3);
        code.push_str(&text[from..start]);
        from = end.unwrap_or(text.len());
    }
    code.push_str(&text[from..]);
    let lines = code.lines();
    lines
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Why `text` has to be in the table, or nothing.
fn marks(text: &str) -> Vec<&'static str> {
    let both = DERIVE.captures_iter(text).any(|m| {
        let has = |name: &str| {
            m[1].split(',')
                .any(|d| d.trim().rsplit("::").next() == Some(name))
        };
        has("Serialize") && has("Deserialize")
    });
    [
        (
            VERSION.is_match(text) || LITERAL.is_match(text),
            "states a version",
        ),
        (both, "has a type that is both written and read"),
        (WRITE.is_match(text), "writes a file"),
    ]
    .into_iter()
    .filter_map(|(found, why)| found.then_some(why))
    .collect()
}

/// The version `constant` holds, where it is `src/<file>.rs#NAME` and that file has it.
fn version_of(sources: &BTreeMap<String, String>, constant: &str) -> Option<String> {
    let (file, name) = constant.split_once('#')?;
    let text = sources.get(file)?;
    let value = re(&format!(r#"const {name}: [^=]+ = "?([^";]+)"?;"#));
    let value = value.captures(text)?[1].to_string();
    let number = value.rsplit(' ').next()?;
    number.parse::<u32>().ok().map(|n| n.to_string())
}

impl Format {
    /// Every source file this row answers for.
    fn covers(&self) -> impl Iterator<Item = &str> {
        let stated = self.version.iter().filter_map(|v| v.split('#').next());
        stated.chain(self.sources.iter().map(String::as_str))
    }
}

#[test]
fn every_source_file_that_holds_a_format_is_in_the_table() {
    let (table, sources) = (table(), sources());
    // One source file may hold two formats, and so be in two rows.
    let rows: BTreeSet<&str> = table.format.iter().flat_map(Format::covers).collect();
    let others = table.elsewhere.iter().flat_map(|e| &e.sources);
    let others: BTreeSet<&str> = others.map(String::as_str).collect();
    let mut wrong: Vec<String> = rows
        .intersection(&others)
        .map(|file| format!("{file} is in a row, and under `elsewhere`"))
        .collect();
    let mut listed: BTreeSet<&str> = rows.union(&others).copied().collect();
    for (file, text) in &sources {
        let marks = marks(text);
        match listed.remove(file.as_str()) {
            false if !marks.is_empty() => wrong.push(format!("{file} {}", marks.join(", and "))),
            true if marks.is_empty() => {
                wrong.push(format!(
                    "{file} is listed, and holds nothing to list it for"
                ));
            }
            _ => {}
        }
    }
    wrong.extend(
        listed
            .iter()
            .map(|f| format!("{f} is listed, and is not there")),
    );
    assert!(
        wrong.is_empty(),
        "{TABLE} does not match the source:\n  {}\n\nA file that yidam writes and reads back \
         needs a `[[format]]` row. Anything else goes under `[[elsewhere]]`, with the reason.",
        wrong.join("\n  ")
    );
}

#[test]
fn every_version_constant_is_named_once() {
    let (table, sources) = (table(), sources());
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    let rows = table.format.iter().filter_map(|f| f.version.as_ref());
    for constant in rows.chain(table.elsewhere.iter().flat_map(|e| &e.constants)) {
        *named.entry(constant).or_default() += 1;
    }
    let mut wrong: Vec<String> = Vec::new();
    for (constant, times) in &named {
        if version_of(&sources, constant).is_none() {
            wrong.push(format!(
                "{constant} is named, and is no version in the source"
            ));
        }
        if *times > 1 {
            wrong.push(format!("{constant} is named {times} times"));
        }
    }
    for (file, text) in &sources {
        for found in VERSION.captures_iter(text) {
            let constant = format!("{file}#{}", &found[1]);
            if !named.contains_key(constant.as_str()) {
                wrong.push(format!("{constant} is not named"));
            }
        }
        for line in text.lines().filter(|l| LITERAL.is_match(l)) {
            let ours = |c: &&str| {
                let (at, name) = c.split_once('#').unwrap();
                at == file && line.contains(&format!("const {name}:"))
            };
            if !named.keys().any(ours) {
                wrong.push(format!(
                    "{file} writes a version as a literal: {}",
                    line.trim()
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{TABLE} does not name each version once:\n  {}\n\nPut the constant in the `version` of \
         the format's row.",
        wrong.join("\n  ")
    );
}

#[test]
fn every_row_says_what_shows_it() {
    let mut wrong = Vec::new();
    let mut paths = BTreeSet::new();
    for row in &table().format {
        let at = &row.path;
        if !paths.insert(at) {
            wrong.push(format!("`{at}` has two rows"));
        }
        let said = [!row.shown_by.is_empty(), row.gap.is_some(), row.foreign];
        if said.iter().filter(|s| **s).count() != 1 {
            wrong.push(format!(
                "`{at}` needs one of `shown_by`, `gap` and `foreign`: a test that shows what a \
                 reader does with a newer one, an issue, or that yidam does not read it"
            ));
        }
        if row.version.is_none() && row.sources.is_empty() {
            wrong.push(format!("`{at}` names no source"));
        }
        let number = |g: &String| {
            g.strip_prefix('#')
                .is_some_and(|n| n.parse::<u32>().is_ok())
        };
        if row.gap.as_ref().is_some_and(|g| !number(g)) {
            wrong.push(format!("`{at}`: a gap is an issue, as `#3283`"));
        }
        for test in &row.shown_by {
            if !is_a_test(test) {
                wrong.push(format!("`{at}`: there is no test `{test}`"));
            }
        }
    }
    let reasons = table().elsewhere;
    wrong.extend(
        reasons
            .iter()
            .filter(|e| e.why.trim().is_empty())
            .map(|e| format!("{:?} are listed with no reason", e.sources)),
    );
    assert!(wrong.is_empty(), "{TABLE}:\n  {}", wrong.join("\n  "));
}

/// Whether `<path from yidam/>::<name>` is a test: a `#[test]` function, or `test('<name>'` in
/// an editor's suite.
fn is_a_test(named: &str) -> bool {
    let Some((file, name)) = named.split_once("::") else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(common::repo_root().join("yidam").join(file)) else {
        return false;
    };
    if file.ends_with(".rs") {
        let name = regex::escape(name);
        return re(&format!(
            r"(?m)^\s*#\[test\]\n(?:\s*(?:#\[|//)[^\n]*\n)*\s*(?:async )?fn {name}\("
        ))
        .is_match(&text);
    }
    text.contains(&format!("test('{name}'"))
}

// ── the page ──────────────────────────────────────────────────────────────────

/// A name of a file as the page writes it. One that says more than a path has its own backticks.
fn named(path: &str) -> String {
    match path.contains(' ') {
        true => path.to_string(),
        false => format!("`{path}`"),
    }
}

fn section(table: &Table, sources: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (kept, title) in [
        (Kept::Committed, "Committed"),
        (Kept::Local, "Kept in one checkout, or on one machine"),
        (Kept::Passed, "Passed from one process to another"),
    ] {
        let _ = writeln!(
            out,
            "\n**{title}**\n\n| File | Version | Read by | One that a later yidam wrote |\n\
             |---|---|---|---|"
        );
        for row in table.format.iter().filter(|f| f.kept == kept) {
            let version = match &row.version {
                Some(v) => version_of(sources, v).unwrap_or_else(|| panic!("{v} has no version")),
                None => "none".to_string(),
            };
            let gap = row.gap.as_ref().map_or(String::new(), |g| {
                let n = g.trim_start_matches('#');
                format!(" Open: [{g}](https://github.com/goedelsoup/yidam/issues/{n}).")
            });
            let cells = [named(&row.path), version, row.read_by.clone()];
            let cells = cells.join(" | ");
            let _ = writeln!(out, "| {cells} | {}{gap} |", row.newer);
        }
    }
    out.push('\n');
    out
}

/// `docs/versioning.md` prints the table. `UPDATE_GOLDENS=1 cargo test --test gates
/// file_formats::` writes it.
#[test]
fn the_page_prints_the_table() {
    let path = common::repo_root().join("docs/versioning.md");
    let page = std::fs::read_to_string(&path).unwrap();
    let (before, rest) = page.split_once(OPEN).expect("the page has the block");
    let (_, after) = rest.split_once(CLOSE).expect("the block is closed");
    let body = section(&table(), &sources());
    common::golden::assert(&path, &format!("{before}{OPEN}\n{body}{CLOSE}{after}"));
}

// ── the detectors ─────────────────────────────────────────────────────────────

#[test]
fn the_detectors_see_what_they_look_for() {
    let sources = sources();
    assert!(sources.len() > 200, "{} source files", sources.len());
    assert!(!sources.contains_key("src/cmd/run/kit.rs"));

    assert_eq!(
        marks("const FORMAT: u32 = 1;"),
        ["states a version"],
        "a number"
    );
    assert_eq!(marks("pub const A_VERSION: &str = \"2\";").len(), 1);
    assert!(marks("const VERSION: &str = env!(\"CARGO_PKG_VERSION\");").is_empty());
    assert_eq!(
        marks("#[derive(\n    Debug, serde::Serialize,\n    serde::Deserialize,\n)]").len(),
        1
    );
    assert!(marks("#[derive(Debug, Serialize)]\n#[derive(Deserialize)]").is_empty());
    for write in [
        "std::fs::write(p, t)",
        "write_whole(p, t)",
        "File::create(p)",
    ] {
        assert_eq!(marks(write), ["writes a file"], "{write}");
    }

    let two = "a\n#[cfg(test)]\nmod args {\n  fs::write(b)\n}\nb\n#[cfg(test)]\nmod tests;";
    assert_eq!(shipped(two), "a\nb\n#[cfg(test)]\nmod tests;");
    let text = "const FORMAT: u32 = 1;\n// fs::write(a)\n#[cfg(test)]\nmod tests {\n  fs::write(b)";
    assert_eq!(shipped(text), "const FORMAT: u32 = 1;");

    for literal in [
        r#""format_version": "1","#,
        r#""format_version 1""#,
        r#""format_version = 1\n""#,
        r#"{\"format_version\":1}"#,
    ] {
        assert!(LITERAL.is_match(literal), "{literal}");
    }
    for other in [
        r#""format_version": FORMAT_VERSION,"#,
        r#"built with format_version \"1\", one row per node"#,
    ] {
        assert!(!LITERAL.is_match(other), "{other}");
    }
}
